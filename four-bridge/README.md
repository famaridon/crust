# four-bridge

Bridge MQTT ↔ API locale Candy simply-Fi pour le four **Rosières RFZ7970IN-E**
(module Wi-Fi HF-LPB100, chiffrement XOR simply-Fi).

Le bridge expose le four dans **Home Assistant** via MQTT discovery : lecture
périodique de l'état (température, consigne, temps restant, programme...),
commandes (démarrage, arrêt, consigne de température, query brute).

L'architecture (domain / application / infrastructure) est décrite dans
[`ARCHITECTURE.md`](ARCHITECTURE.md) ; le protocole du four (chiffrement,
endpoints, pièges) est documenté dans [`../protocol.md`](../protocol.md).

## Schéma

```
┌──────────────┐  HTTP (XOR simply-Fi)  ┌─────────────┐   MQTT   ┌──────────┐      ┌────────────────┐
│ Four Rosières│◄──────────────────────►│  four-bridge │◄────────►│  Broker  │◄────►│ Home Assistant │
│  RFZ7970IN-E │  /http-read.json       │   (Rust)     │          │ (Mosquitto)      │  (discovery)   │
└──────────────┘  /http-write.json      └─────────────┘          └──────────┘      └────────────────┘
                 192.168.2.11:80                    1883
```

Le bridge ne fait qu'**initier** des connexions sortantes (HTTP vers le four,
TCP vers le broker) : rien à exposer sur le réseau.

## Topics MQTT

Base par défaut `four`, id par défaut `oven` (`MQTT_BASE` / `DEVICE_ID`) :

| Topic | Sens | Contenu |
|---|---|---|
| `four/oven/status` | bridge → HA | état JSON complet du four (retain), enrichi de `ProgramName` |
| `four/oven/avail` | bridge → HA | `online` / `offline` (retain, LWT `offline`) |
| `four/oven/write_result` | bridge → HA | résultat de la dernière écriture : `{"query": ..., "response": ...}` ou `{"query": ..., "error": ...}` |
| `four/oven/cmnd/start` | HA → bridge | JSON `{"selettore": 7, "program": 8, "temp_c": 180, "time_s": 3600, "delay_min": 0}` |
| `four/oven/cmnd/stop` | HA → bridge | payload ignoré, arrête le four |
| `four/oven/cmnd/temp` | HA → bridge | consigne en °C (ex. `200`) |
| `four/oven/cmnd/raw` | HA → bridge | query claire passée telle quelle (avancé) |

Exemples avec `mosquitto_pub` :

```sh
# Démarrer : sélecteur 7, programme 8, 180 °C, 1 h, sans départ différé
mosquitto_pub -h broker -t four/oven/cmnd/start \
  -m '{"selettore":7,"program":8,"temp_c":180,"time_s":3600,"delay_min":0}'

# Arrêter
mosquitto_pub -h broker -t four/oven/cmnd/stop -m 1

# Changer la consigne
mosquitto_pub -h broker -t four/oven/cmnd/temp -m 200

# Query brute (avancé)
mosquitto_pub -h broker -t four/oven/cmnd/raw -m 'Write=1&StartStop=0'
```

## Entités MQTT discovery (Home Assistant)

Préfixe `homeassistant` (`HA_DISCOVERY_PREFIX`), device
`Four Rosières RFZ7970IN-E` (identifiant `four_oven`) :

- Capteurs : `temp_read` (Température, °C), `temp_set` (Consigne, °C),
  `remaining_time` (Temps restant, s), `delay_start` (Départ différé, min),
  `program`, `program_name` (Mode), `selettore` (Sélecteur),
  `start_stop` (En fonctionnement, on/off), `door_lock` (Porte verrouillée,
  on/off), `wifi_state` (État Wi-Fi).
- Bouton : `stop`.

Toutes les entités lisent le JSON de `four/oven/status` via `value_template`
et partagent `four/oven/avail` comme topic de disponibilité.

## Configuration (variables d'environnement)

| Variable | Défaut | Rôle |
|---|---|---|
| `OVEN_HOST` | `192.168.2.11` | IP du four |
| `OVEN_PORT` | `80` | port HTTP du four |
| `ENCRYPT_KEY` | `0000000000000000` | clé XOR simply-Fi du four |
| `MQTT_HOST` | `127.0.0.1` | broker MQTT |
| `MQTT_PORT` | `1883` | port du broker |
| `MQTT_USERNAME` / `MQTT_PASSWORD` | (aucun) | identifiants MQTT optionnels |
| `MQTT_BASE` | `four` | préfixe des topics |
| `DEVICE_ID` | `oven` | identifiant du four dans les topics |
| `HA_DISCOVERY_PREFIX` | `homeassistant` | préfixe discovery HA |
| `POLL_SECS` | `20` | intervalle entre lectures d'état |
| `REQUEST_GAP_SECS` | `15` | intervalle minimal entre **toutes** requêtes HTTP |
| `HTTP_TIMEOUT_SECS` | `10` | timeout HTTP vers le four |
| `WRITE_RETRIES` | `2` | retries d'une écriture en erreur transport (0 = aucun) |

## Logs

Le logging est structuré et multi-niveaux (`log` + `env_logger`, sorties sur
stderr) ; le niveau se règle via la variable d'environnement `RUST_LOG`
(défaut `info`) :

```sh
# Défaut : info
cargo run

# Débogage complet (détail des échecs read, erreurs MQTT répétées...)
RUST_LOG=debug cargo run

# Uniquement ce crate
RUST_LOG=four_bridge=debug cargo run

# Silencieux (erreurs seules)
RUST_LOG=error cargo run
```

Correspondance niveau / événements :

| Niveau | Événements |
|---|---|
| `error` | erreur fatale au démarrage, échec d'abonnement `cmnd/#` |
| `warn` | échec de publication MQTT (status/avail/write_result/discovery), payload `cmnd` invalide (ignoré), première erreur de connexion au broker, write KO (query + erreur), read KO à partir du 3e échec consécutif |
| `info` | démarrage (four/mqtt/base/id/poll/gap), write OK (query + réponse du four), retour de réponse du four après des échecs |
| `debug` | read KO 1er/2e échec consécutif (détail), erreurs MQTT de connexion répétées (broker injoignable) |

Dans Docker, `RUST_LOG` est fixé à `info` dans `docker-compose.yml` et les
logs sont limités par rotation `json-file` (`max-size`/`max-file`).

## Lancement

### Docker

```sh
docker compose up -d --build
```

Adapter les valeurs de `environment` dans `docker-compose.yml` ; si le broker
et le four sont sur le LAN, décommenter `network_mode: host`.

### Cargo (développement)

```sh
MQTT_HOST=192.168.2.2 OVEN_HOST=192.168.2.11 cargo run --release
```

## CI/CD

Deux workflows GitHub Actions (`.github/workflows/`) couvrent le crate :

| Workflow | Fichier | Déclencheurs | Contenu |
|---|---|---|---|
| **CI** | `ci.yml` | `push` sur `main`, tout `pull_request`, `workflow_dispatch` | job `rust` : `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (cache rust-cache) ; job `docker` : construction de vérification de l'image (tag `four-bridge:ci`, sans push) |
| **Release** | `release.yml` | `push` de tags `v*`, `release` publiée | job `docker` : image multi-arch `linux/amd64` + `linux/arm64` poussée sur ghcr.io ; job `artifacts` : `cargo build --release` (x86_64-unknown-linux-gnu), artefact + asset joint à la release |

Notes :

- **GHCR** : le job `docker` du release publie sur `ghcr.io` et a besoin de la
  permission `packages: write` (le `GITHUB_TOKEN` suffit, aucun secret
  supplémentaire). Le nom d'image est mis en minuscules (`ghcr.io/<owner>/<repo>`).
- Tags d'image pour un tag `v1.2.3` : `1.2.3`, `1.2`, `1`, `sha-<commit>` ;
  `latest` uniquement sur une release publiée.
- La CI utilise `concurrency` avec `cancel-in-progress` : un push qui annule le
  run précédent sur la même branche ne lance pas deux fois les gates.

## ⚠️ Avertissements protocole

- **Ne pas réduire `REQUEST_GAP_SECS`** : le module Wi-Fi HF-LPB100 du four est
  capricieux et cesse de répondre si les requêtes sont trop rapprochées. Toutes
  les requêtes HTTP (poll et commandes) passent par une file unique sérialisée.
- **Sémantique des retries (`WRITE_RETRIES`)** : une écriture n'est retentée que si
  `gateway.write` a renvoyé une **erreur transport** (timeout, connexion refusée,
  réponse illisible). Une **réponse reçue** du four — même `BAD REQUEST` ou
  inattendue — n'est jamais retentée, pour ne jamais redémarrer un four par
  précaution. Chaque tentative respecte le `REQUEST_GAP_SECS`.
- **`SUCCESS` ≠ appliqué** : le four répond parfois `SUCCESS` sans appliquer la
  commande (notamment si l'état ne le permet pas, porte ouverte, pyrolyse...).
  Vérifier l'état réel via le topic `status` (re-poll automatique juste après
  une écriture) et le résultat sur `write_result`.
- La documentation complète du protocole est dans [`../protocol.md`](../protocol.md).
