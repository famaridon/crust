# four-bridge — Architecture (clean architecture, Rust)

Bridge MQTT ↔ API locale Candy simply-Fi pour le four Rosières RFZ7970IN-E (IP 192.168.2.11,
clé XOR `0000000000000000`, module HF-LPB100 capricieux : **toutes** les requêtes HTTP au four
doivent être sérialisées avec un intervalle minimal entre elles).

## Règles projet

- Dépendances : `anyhow`, `ureq` (feature json), `serde`/`serde_json`, `rumqttc`. Pas d'autres deps.
- Qualité : `cargo test`, `cargo clippy -- -D warnings` et `cargo fmt` doivent passer sans erreur ni warning.
- Tests unitaires dans chaque module (`#[cfg(test)] mod tests`), aucun accès réseau/matériel dans les tests.
- Doc en français, commentaires limités aux contraintes non évidentes (timing module, pièges protocole).

## Arborescence cible

```
src/
├── main.rs                  # composition root : config, MQTT, boucle unique, timing/sleeps
├── domain/
│   ├── mod.rs
│   ├── codec.rs             # XOR simply-Fi (pur, testé)
│   ├── commands.rs          # OvenCommand + build_query (pur, testé)
│   ├── status.rs            # OvenStatus : enrichissement JSON brut (pur, testé)
│   └── programs.rs          # mapping Program -> nom (pur, testé)
├── application/
│   ├── mod.rs
│   ├── ports.rs             # traits OvenGateway, EventSink
│   └── orchestrator.rs      # cas d'usage : poll périodique + exécution commandes (testé avec mocks)
└── infrastructure/
    ├── mod.rs
    ├── config.rs            # Config::from_env (injection de la source d'env pour tests)
    ├── oven_http.rs         # OvenGateway via ureq (réel : HTTP vers le four)
    ├── mqtt.rs              # EventSink via rumqttc + forwarding des cmnd -> mpsc<OvenCommand>
    └── discovery.rs         # payloads MQTT discovery Home Assistant
```

## Contrats (à respecter exactement — ils sont consommés par d'autres modules)

### domain::codec
```rust
pub fn xor_cipher(data: &[u8], key: &[u8]) -> Vec<u8>;       // XOR clé répétée
pub fn encrypt_hex(plaintext: &str, key: &[u8]) -> String;   // -> hex majuscule
pub fn parse_body_to_bytes(body: &str) -> Result<Vec<u8>>;   // corps HTTP -> octets (JSON clair ou hex, \x00/espaces/newlines tolérés)
```
Tests obligatoires : trame réelle capturée — plaintext
`Selettore=7&Program=8&TimeProgr=60&RecipeId=NULL&RecipeStep=0&StartStop=1`, clé `gcnlckfilnhcilie`,
hex attendu `34060209171F091B09535F45391E0602150203515B4D3200010B3811060B1B585153483E06080F1909270C5E2739252941310B0F0A1B033A180B185E594A3A1106111A3F170416545D`
(+ roundtrip clé zéro, JSON clair, hex avec déchets, hex impair paddé).

### domain::commands
```rust
pub enum OvenCommand {
    Start { selettore: u32, program: u32, temp_c: Option<f64>, time_s: u32, delay_min: u32 },
    Stop,
    TempSet { temp_c: f64 },
    Raw(String),
}
pub fn build_query(cmd: &OvenCommand) -> String;
```
- Start → `Write=1&Selettore=<s>&Program=<p>&TempSet=<t×10|0>&TimeProgr=<s>&DelayStart=<min>&RecipeId=NULL&RecipeStep=0&StartStop=1`
  (temp_c en °C, arrondi au dixième de °C supérieur : `(t*10).round()` ; None/0 → `TempSet=0`)
- Stop → `Write=1&StartStop=0`
- TempSet → `Write=1&TempSet=<t×10>`
- Raw → chaîne passée telle quelle.

### domain::status
```rust
pub struct OvenStatus { pub value: serde_json::Value, pub program_name: Option<&'static str> }
pub fn enrich(value: serde_json::Value) -> OvenStatus;  // ajoute "ProgramName" si Program parsable
```

### domain::programs
`PROGRAM_NAMES: &[(u32, &str)]` et `program_name(u32) -> Option<&'static str>`
Mapping validé (RFZ7970IN-E) : 1=Dernier programme, 2=Éclairage, 7=Viandes rouges gibiers,
9=Viandes blanches poissons, 24=Pâtisserie légumes, 5=Tartes quiches, 16=Grill,
18=Pièces grillées épaisses, 19=Pièces à la broche, 20=Pièces volumineuses, 23=Pyrolyse,
11=Décongélation.

### application::ports
```rust
pub trait OvenGateway: Send {
    fn read_status(&self) -> anyhow::Result<serde_json::Value>;
    fn write(&self, query: &str) -> anyhow::Result<String>;   // réponse brute du four
}
pub struct WriteResult { pub query: String, pub response: Option<String>, pub error: Option<String>, pub attempts: u32 }
// attempts = nombre total de tentatives (initiale + retries) pour cette commande.
pub trait EventSink: Send {
    fn publish_status(&self, status: &OvenStatus);
    fn publish_write_result(&self, result: &WriteResult);
    fn set_availability(&self, online: bool);
}
```

### application::orchestrator
```rust
pub struct Orchestrator { /* gateway, sink, command_rx, poll_secs, request_gap_secs, write_retries, état interne */ }
impl Orchestrator {
    pub fn new(gateway: Box<dyn OvenGateway>, sink: Box<dyn EventSink>,
               command_rx: std::sync::mpsc::Receiver<OvenCommand>,
               poll_secs: u64, request_gap_secs: u64, write_retries: u32) -> Self;
    /// Publie l'état si `now` >= prochain poll ; passe en offline après 3 échecs consécutifs, re-online ensuite.
    pub fn maybe_poll(&mut self, now: std::time::Instant);
    /// Retente d'abord une écriture en erreur transport (pending_retry, prioritaire
    /// sur la file), sinon exécute une commande arrivée (try_recv) via build_query +
    /// gateway.write, puis bloque le prochain poll jusqu'à now + request_gap_secs.
    pub fn poll_command(&mut self, now: std::time::Instant);
}
```
- Le temps est **injected** (`now: Instant`) pour rester testable sans sleep.
- Après une écriture réussie, forcer un poll immédiat au prochain tour (`next_poll = now`).

**Règles de retry des écritures** (sécurité : on ne redémarre jamais un four par précaution) :
- Seule une **erreur transport** (`gateway.write` -> Err : timeout, connexion refusée,
  réponse illisible) déclenche un retry. Une **réponse reçue** — même BAD REQUEST,
  READ ONLY ou texte inattendu — est définitive et n'est **jamais** retentée.
- Chaque tentative (initiale ou retry) respecte l'invariant `last_request +
  request_gap_secs` : après un échec, le retry est programmé à `now + request_gap_secs`
  (`pending_retry.eligible_at`) et `poll_command` ne l'exécute qu'une fois cette date
  atteinte. Aucune nouvelle commande de la file n'est consommée tant qu'un retry est
  en attente (priorité au retry en cours).
- `WriteResult` est publié **une seule fois** par commande : en cas de succès (quelle
  que soit la tentative, avec `attempts` = tentatives effectuées), ou une fois toutes
  les tentatives épuisées (`attempts` = tentatives effectuées, `error` = dernière
  erreur préfixée « abandonné après N tentative(s) : »).

### infrastructure::config
```rust
pub struct Config { pub oven_host: String, pub oven_port: u16, pub key: String,
    pub mqtt_host: String, pub mqtt_port: u16, pub mqtt_username: Option<String>, pub mqtt_password: Option<String>,
    pub base: String, pub device_id: String, pub discovery_prefix: String,
    pub poll_secs: u64, pub request_gap_secs: u64, pub timeout_secs: u64, pub write_retries: u32 }
impl Config {
    pub fn from_env() -> Self { Self::from_sources(std::env::var) }
    pub fn from_sources<E>(get: impl Fn(&str) -> Result<String, E>) -> Self;  // testable
}
```
Défauts : OVEN_HOST=192.168.2.11, OVEN_PORT=80, ENCRYPT_KEY=0000000000000000, MQTT_HOST=127.0.0.1,
MQTT_PORT=1883, MQTT_BASE=four, DEVICE_ID=oven, HA_DISCOVERY_PREFIX=homeassistant, POLL_SECS=20,
REQUEST_GAP_SECS=15, HTTP_TIMEOUT_SECS=10, WRITE_RETRIES=2.

### infrastructure::mqtt + discovery
- Topics : `<base>/<id>/status` (retain, JSON enrichi), `<base>/<id>/avail` (retain, LWT offline),
  `<base>/<id>/write_result` (JSON {query, response|error}), `<base>/<id>/cmnd/{start,stop,temp,raw}`.
- `cmnd/start` : payload JSON {selettore, program, temp_c, time_s, delay_min} → `OvenCommand::Start`.
- `cmnd/stop` → Stop ; `cmnd/temp` payload °C → TempSet ; `cmnd/raw` payload = query claire.
- Discovery (retain) : capteurs temp_read, temp_set, remaining_time (s, duration), delay_start (min),
  program, program_name, selettore, start_stop (on/off), door_lock (on/off), wifi_state + bouton Stop.
  Tous avec `state_topic`/`value_template` sur le JSON de `status`, `availability_topic` sur `avail`,
  `unique_id` `four_<id>_<entity>`, device {identifiers: [four_<id>], name: "Four Rosières RFZ7970IN-E",
  manufacturer: "Rosières (Candy/Haier)", model: "RFZ7970IN-E"}. (Reprendre les templates du fichier
  `src/discovery.rs` historique s'il existe encore.)

### infrastructure::oven_http
`OvenHttpGateway` implémente `OvenGateway` : GET `/http-read.json?encrypted=1` → codec.parse_body_to_bytes
→ si JSON clair tel quel sinon xor_cipher avec la clé → serde_json ; write : encrypt_hex(query) →
`/http-write.json?encrypted=1&data=<hex>` → parse_body_to_bytes → String trim. Timeout via ureq Agent.

### main.rs (composition root)
1. Config::from_env, MqttOptions (client-id `four-bridge-<id>`, keepalive 30 s, LWT avail offline).
2. mpsc::channel::<OvenCommand>, Client rumqttc ; thread connection-events : abonnement `cmnd/#`,
   forwarding Publish → OvenCommand dans le channel ; annonce avail online + discovery (retain).
3. Boucle : `loop { sink_drain; orchestrator.poll_command(Instant::now()); orchestrator.maybe_poll(Instant::now()); sleep(200 ms) }`.
4. Log stderr sur chaque requête (write OK/KO, read KO + compteur d'échecs).

## Répartition des sous-agents

1. **domain** : `src/domain/*` (+ déplacer/mettre à jour le contenu de `src/oven.rs` et `src/programs.rs`
   existants, puis les supprimer) — tests inclus.
2. **application** et **infrastructure** en parallèle (dépendent uniquement des contrats ci-dessus).
3. **wiring** : `main.rs`, Dockerfile (multi-stage), docker-compose.yml, README.md, puis
   `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test` tout vert ; suppression des fichiers obsolètes.
