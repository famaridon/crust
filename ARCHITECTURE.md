# crust — Architecture (clean architecture, Rust)

MQTT ↔ Candy simply-Fi local API bridge for the Rosières RFZ7970IN-E oven (IP 192.168.2.11,
XOR key `0000000000000000`, finicky HF-LPB100 module: **all** HTTP requests to the oven
must be serialized with a minimum interval between them).

## Project rules

- Dependencies: `anyhow`, `ureq` (json feature), `serde`/`serde_json`, `rumqttc`. No other deps.
- Quality: `cargo test`, `cargo clippy -- -D warnings` and `cargo fmt` must pass without errors or warnings.
- Unit tests in each module (`#[cfg(test)] mod tests`), no network/hardware access in tests.
- Documentation in English, comments limited to non-obvious constraints (module timing, protocol pitfalls).

## Target layout

```
src/
├── main.rs                  # composition root: config, MQTT, single loop, timing/sleeps
├── domain/
│   ├── mod.rs
│   ├── codec.rs             # simply-Fi XOR (pure, tested)
│   ├── commands.rs          # OvenCommand + build_query (pure, tested)
│   ├── status.rs            # OvenStatus: raw JSON enrichment (pure, tested)
│   └── programs.rs          # Program -> name mapping (pure, tested)
├── application/
│   ├── mod.rs
│   ├── ports.rs             # traits OvenGateway, EventSink
│   └── orchestrator.rs      # use cases: periodic poll + command execution (tested with mocks)
└── infrastructure/
    ├── mod.rs
    ├── config.rs            # Config::from_env (injectable env source for tests)
    ├── arp.rs               # ArpResolver: oven IP re-resolution by MAC (OVEN_MAC)
    ├── oven_http.rs         # OvenGateway via ureq (real: HTTP to the oven)
    ├── mqtt.rs              # EventSink via rumqttc + forwarding of cmnd -> mpsc<OvenCommand>
    └── discovery.rs         # Home Assistant MQTT discovery payloads
```

## Contracts (to be followed exactly — they are consumed by other modules)

### domain::codec
```rust
pub fn xor_cipher(data: &[u8], key: &[u8]) -> Vec<u8>;       // repeated-key XOR
pub fn encrypt_hex(plaintext: &str, key: &[u8]) -> String;   // -> uppercase hex
pub fn parse_body_to_bytes(body: &str) -> Result<Vec<u8>>;   // HTTP body -> bytes (plain JSON or hex, \x00/spaces/newlines tolerated)
```
Mandatory tests: real captured frame — plaintext
`Selettore=7&Program=8&TimeProgr=60&RecipeId=NULL&RecipeStep=0&StartStop=1`, key `gcnlckfilnhcilie`,
expected hex `34060209171F091B09535F45391E0602150203515B4D3200010B3811060B1B585153483E06080F1909270C5E2739252941310B0F0A1B033A180B185E594A3A1106111A3F170416545D`
(+ zero-key roundtrip, plain JSON, hex with junk, odd hex padded).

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
  (temp_c in °C, rounded up to the nearest tenth of °C: `(t*10).round()` ; None/0 → `TempSet=0`)
- Stop → `Write=1&StartStop=0`
- TempSet → `Write=1&TempSet=<t×10>`
- Raw → string passed as-is.

### domain::status
```rust
pub struct OvenStatus { pub value: serde_json::Value, pub program_name: Option<&'static str> }
pub fn enrich(value: serde_json::Value) -> OvenStatus;  // flattens "statusForno" to the root (status topic + HA templates read root-level fields), then adds "ProgramName" if Program is parseable
```

### domain::programs
`PROGRAM_NAMES: &[(u32, &str)]` and `program_name(u32) -> Option<&'static str>`
Mapping validated on the RFZ7970IN-E (English HA display labels, with the panel's original French
label in parentheses on first occurrence): 1=Last program (Dernier programme), 2=Lighting (Éclairage),
7=Red meats & game (Viandes rouges gibiers), 9=White meats & fish (Viandes blanches poissons),
24=Baking & vegetables (Pâtisserie légumes), 5=Tarts & quiches (Tartes quiches), 16=Grill,
18=Thick grilled cuts (Pièces grillées épaisses), 19=Rotisserie items (Pièces à la broche),
20=Large items (Pièces volumineuses), 23=Pyrolysis (Pyrolyse), 11=Defrost (Décongélation).

### application::ports
```rust
pub trait OvenGateway: Send {
    fn read_status(&self) -> anyhow::Result<serde_json::Value>;
    fn write(&self, query: &str) -> anyhow::Result<String>;   // raw oven response
}
pub struct WriteResult { pub query: String, pub response: Option<String>, pub error: Option<String>, pub attempts: u32 }
// attempts = total number of attempts (initial + retries) for this command.
pub trait EventSink: Send {
    fn publish_status(&self, status: &OvenStatus);
    fn publish_write_result(&self, result: &WriteResult);
    fn set_availability(&self, online: bool);
}
```

### application::orchestrator
```rust
pub struct Orchestrator { /* gateway, sink, command_rx, poll_secs, request_gap_secs, write_retries, internal state */ }
impl Orchestrator {
    pub fn new(gateway: Box<dyn OvenGateway>, sink: Box<dyn EventSink>,
               command_rx: std::sync::mpsc::Receiver<OvenCommand>,
               poll_secs: u64, request_gap_secs: u64, write_retries: u32) -> Self;
    /// Publishes the state if `now` >= next poll ; goes offline after 3 consecutive failures, re-online afterwards.
    pub fn maybe_poll(&mut self, now: std::time::Instant);
    /// Retries a write that failed with a transport error first (pending_retry, with
    /// priority over the queue), otherwise executes an arrived command (try_recv) via
    /// build_query + gateway.write, then blocks the next poll until now + request_gap_secs.
    pub fn poll_command(&mut self, now: std::time::Instant);
}
```
- Time is **injected** (`now: Instant`) to stay testable without sleeps.
- After a successful write, force an immediate poll on the next turn (`next_poll = now`).

**Write retry rules** (safety: an oven is never restarted by precaution):
- Only a **transport error** (`gateway.write` -> Err: timeout, connection refused,
  unreadable response) triggers a retry. A **received response** — even BAD REQUEST,
  READ ONLY or unexpected text — is final and is **never** retried.
- Each attempt (initial or retry) respects the `last_request +
  request_gap_secs` invariant: after a failure, the retry is scheduled at `now + request_gap_secs`
  (`pending_retry.eligible_at`) and `poll_command` only executes it once that time is
  reached. No new command from the queue is consumed while a retry is
  pending (priority to the ongoing retry).
- `WriteResult` is published **once** per command: on success (whatever
  the attempt, with `attempts` = attempts performed), or once all attempts are
  exhausted (`attempts` = attempts performed, `error` = last error prefixed with "abandoned after N attempt(s): ").

### infrastructure::config
```rust
pub struct Config { pub oven_host: String, pub oven_mac: Option<String>, pub oven_port: u16, pub key: String,
    pub mqtt_host: String, pub mqtt_port: u16, pub mqtt_username: Option<String>, pub mqtt_password: Option<String>,
    pub base: String, pub device_id: String, pub discovery_prefix: String,
    pub poll_secs: u64, pub request_gap_secs: u64, pub timeout_secs: u64, pub write_retries: u32 }
impl Config {
    pub fn from_env() -> Self { Self::from_sources(std::env::var) }
    pub fn from_sources<E>(get: impl Fn(&str) -> Result<String, E>) -> Self;  // testable
}
```
Defaults: OVEN_HOST=192.168.2.11, OVEN_MAC=(none), OVEN_PORT=80, ENCRYPT_KEY=0000000000000000, MQTT_HOST=127.0.0.1,
MQTT_PORT=1883, MQTT_BASE=four, DEVICE_ID=oven, HA_DISCOVERY_PREFIX=homeassistant, POLL_SECS=20,
REQUEST_GAP_SECS=15, HTTP_TIMEOUT_SECS=10, WRITE_RETRIES=2.

### infrastructure::mqtt + discovery
- Topics: `<base>/<id>/status` (retain, enriched JSON), `<base>/<id>/avail` (retain, LWT offline),
  `<base>/<id>/write_result` (JSON {query, response|error}), `<base>/<id>/cmnd/{start,stop,temp,raw}`.
- `cmnd/start`: JSON payload {selettore, program, temp_c, time_s, delay_min} → `OvenCommand::Start`.
- `cmnd/stop` → Stop ; `cmnd/temp` payload in °C → TempSet ; `cmnd/raw` payload = plaintext query.
- Discovery (retain): sensors temp_read, temp_set, remaining_time (s, duration), delay_start (min),
  program, program_name, selettore, start_stop (on/off), door_lock (on/off), wifi_state + Stop button.
  All with `state_topic`/`value_template` on the `status` JSON, `availability_topic` on `avail`,
  `unique_id` `four_<id>_<entity>`, device {identifiers: [four_<id>], name: "Four Rosières RFZ7970IN-E",
  manufacturer: "Rosières (Candy/Haier)", model: "RFZ7970IN-E"}. (Reuse the templates from the legacy
  `src/discovery.rs` file if it still exists.)

### infrastructure::oven_http
`OvenHttpGateway` implements `OvenGateway`: GET `/http-read.json?encrypted=1` → codec.parse_body_to_bytes
→ if plain JSON as-is else xor_cipher with the key → serde_json ; write: encrypt_hex(query) →
`/http-write.json?encrypted=1&data=<hex>` → parse_body_to_bytes → String trim. Timeout via ureq Agent.
When `OVEN_MAC` is set, the gateway holds an `ArpResolver` (arp.rs): after a transport error it
re-resolves the oven IP by MAC in `/proc/net/arp` (a rate-limited TCP sweep on the oven port
populates the table — SYN only, never HTTP) and the orchestrator's retry reuses the new IP.
The oven host is therefore dynamic (`RwLock<String>`), OVEN_HOST is only the seed.

### main.rs (composition root)
1. Config::from_env, MqttOptions (client-id `crust-<id>`, keepalive 30 s, LWT avail offline).
2. mpsc::channel::<OvenCommand>, rumqttc Client ; connection-events thread: subscription to `cmnd/#`,
   forwarding Publish → OvenCommand into the channel ; announce avail online + discovery (retain).
3. Loop: `loop { sink_drain; orchestrator.poll_command(Instant::now()); orchestrator.maybe_poll(Instant::now()); sleep(200 ms) }`.
4. stderr log on every request (write OK/KO, read KO + failure counter).

## Sub-agent split

1. **domain**: `src/domain/*` (+ move/update the content of the existing `src/oven.rs` and `src/programs.rs`,
   then delete them) — tests included.
2. **application** and **infrastructure** in parallel (they only depend on the contracts above).
3. **wiring**: `main.rs`, Dockerfile (multi-stage), docker-compose.yml, README.md, then
   `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test` all green ; delete the obsolete files.
