# crust

MQTT ↔ Candy simply-Fi local API bridge for the **Rosières RFZ7970IN-E** oven
(HF-LPB100 Wi-Fi module, simply-Fi XOR encryption).

The bridge exposes the oven in **Home Assistant** via MQTT discovery: periodic
state polling (temperature, setpoint, remaining time, program...), commands
(start, stop, temperature setpoint, raw query).

The architecture (domain / application / infrastructure) is described in
[`ARCHITECTURE.md`](ARCHITECTURE.md); the oven protocol (encryption,
endpoints, pitfalls) is documented in [`docs/protocol.md`](docs/protocol.md) and the
per-model program codes in [`docs/models/`](docs/models/README.md).

Documentation site: <https://famaridon.github.io/crust/> (sources in [`docs/site/`](docs/site/)).

## Diagram

```
┌──────────────┐  HTTP (XOR simply-Fi)  ┌─────────────┐   MQTT   ┌──────────┐      ┌────────────────┐
│ Rosières oven│◄──────────────────────►│  crust │◄────────►│  Broker  │◄────►│ Home Assistant │
│  RFZ7970IN-E │  /http-read.json       │   (Rust)     │          │ (Mosquitto)      │  (discovery)   │
└──────────────┘  /http-write.json      └─────────────┘          └──────────┘      └────────────────┘
                 192.168.2.11:80                    1883
```

The bridge only **initiates** outbound connections (HTTP to the oven,
TCP to the broker): nothing to expose on the network.

## MQTT topics

Default base `four`, default id `oven` (`MQTT_BASE` / `DEVICE_ID`):

| Topic | Direction | Content |
|---|---|---|
| `four/oven/status` | bridge → HA | full JSON state of the oven (retain), enriched with `ProgramName` |
| `four/oven/avail` | bridge → HA | `online` / `offline` (retain, LWT `offline`) |
| `four/oven/write_result` | bridge → HA | result of the last write: `{"query": ..., "response": ...}` or `{"query": ..., "error": ...}` |
| `four/oven/cmnd/start` | HA → bridge | JSON `{"selettore": 3, "program": 7, "temp_c": 180, "time_s": 3600, "delay_min": 0}` |
| `four/oven/cmnd/stop` | HA → bridge | payload ignored, stops the oven |
| `four/oven/cmnd/temp` | HA → bridge | setpoint in °C (e.g. `200`) |
| `four/oven/cmnd/raw` | HA → bridge | plaintext query passed as-is (advanced) |

Examples with `mosquitto_pub`:

```sh
# Start "Red meats & game" (selector 3, program 7) at 180 °C for 1 h, no delayed start
mosquitto_pub -h broker -t four/oven/cmnd/start \
  -m '{"selettore":3,"program":7,"temp_c":180,"time_s":3600,"delay_min":0}'

# Stop
mosquitto_pub -h broker -t four/oven/cmnd/stop -m 1

# Change the setpoint
mosquitto_pub -h broker -t four/oven/cmnd/temp -m 200

# Raw query (advanced)
mosquitto_pub -h broker -t four/oven/cmnd/raw -m 'Write=1&StartStop=0'
```

## MQTT discovery entities (Home Assistant)

Prefix `homeassistant` (`HA_DISCOVERY_PREFIX`), device
`Four Rosières RFZ7970IN-E` (identifier `four_oven`):

- Sensors: `temp_read` (Temperature, °C), `temp_set` (Setpoint, °C),
  `remaining_time` (Remaining time, s), `delay_start` (Delayed start, min),
  `program`, `program_name` (Mode), `selettore` (Selector),
  `start_stop` (Running, on/off), `door_lock` (Door locked,
  on/off), `wifi_state` (Wi-Fi state).
- Button: `stop`.

All entities read the JSON of `four/oven/status` through `value_template`
and share `four/oven/avail` as availability topic.

## Configuration (environment variables)

| Variable | Default | Role |
|---|---|---|
| `OVEN_HOST` | `192.168.2.11` | oven IP (seed/fallback) |
| `OVEN_MAC` | (none) | oven module MAC: re-resolves the IP from the kernel ARP table when requests fail (needs host networking in Docker; the module ignores DHCP reservations) |
| `OVEN_PORT` | `80` | oven HTTP port |
| `ENCRYPT_KEY` | `0000000000000000` | oven simply-Fi XOR key |
| `MQTT_HOST` | `127.0.0.1` | MQTT broker |
| `MQTT_PORT` | `1883` | broker port |
| `MQTT_USERNAME` / `MQTT_PASSWORD` | (none) | optional MQTT credentials |
| `MQTT_BASE` | `four` | topic prefix |
| `DEVICE_ID` | `oven` | oven identifier in topics |
| `HA_DISCOVERY_PREFIX` | `homeassistant` | HA discovery prefix |
| `POLL_SECS` | `20` | interval between state polls |
| `REQUEST_GAP_SECS` | `15` | minimum interval between **all** HTTP requests |
| `HTTP_TIMEOUT_SECS` | `10` | HTTP timeout to the oven |
| `WRITE_RETRIES` | `2` | retries of a write on transport error (0 = none) |

## Logs

Logging is structured and leveled (`log` + `env_logger`, output on
stderr); the level is set via the `RUST_LOG` environment variable
(default `info`):

```sh
# Default: info
cargo run

# Full debugging (read failure details, repeated MQTT errors...)
RUST_LOG=debug cargo run

# This crate only
RUST_LOG=crust=debug cargo run

# Quiet (errors only)
RUST_LOG=error cargo run
```

Level / event mapping:

| Level | Events |
|---|---|
| `error` | fatal error at startup, failed `cmnd/#` subscription |
| `warn` | failed MQTT publish (status/avail/write_result/discovery), invalid `cmnd` payload (ignored), first broker connection error, write KO (query + error), read KO from the 3rd consecutive failure on |
| `info` | startup (oven/mqtt/base/id/poll/gap), write OK (query + oven response), oven responding again after failures |
| `debug` | read KO 1st/2nd consecutive failure (detail), repeated MQTT connection errors (broker unreachable) |

In Docker, `RUST_LOG` is set to `info` in `docker-compose.yml` and logs are
limited by `json-file` rotation (`max-size`/`max-file`).

## Running

### Docker

```sh
docker compose up -d --build
```

Adjust the `environment` values in `docker-compose.yml`; if the broker
and the oven are on the LAN, uncomment `network_mode: host`.

### Raspberry Pi / Alpine Linux (static binary, OpenRC)

Static musl binaries (`armv7-unknown-linux-musleabihf` for a Pi 2,
`aarch64-unknown-linux-musl` for 64-bit Pis) are attached to each release;
the OpenRC service lives in `deploy/alpine/`. Step-by-step guide:
[`docs/INSTALL-ALPINE-RPI.md`](docs/INSTALL-ALPINE-RPI.md).

```sh
rustup target add armv7-unknown-linux-musleabihf
cargo build --release --target armv7-unknown-linux-musleabihf   # linker: rust-lld (.cargo/config.toml)
```

### Cargo (development)

```sh
MQTT_HOST=192.168.2.2 OVEN_HOST=192.168.2.11 cargo run --release
```

## CI/CD

Three GitHub Actions workflows (`.github/workflows/`) cover the crate and its docs:

| Workflow | File | Triggers | Content |
|---|---|---|---|
| **CI** | `ci.yml` | `push` to `main`, any `pull_request`, `workflow_dispatch` | `rust` job: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (rust-cache) ; `docker` job: image verification build (tag `crust:ci`, no push) |
| **Release** | `release.yml` | `push` of `v*` tags, published `release` | `docker` job: multi-arch image `linux/amd64` + `linux/arm64` pushed to ghcr.io ; `artifacts` job: `cargo build --release` (x86_64-unknown-linux-gnu), artifact + asset attached to the release ; `artifacts-musl` job: static binaries `armv7-unknown-linux-musleabihf` + `aarch64-unknown-linux-musl` (+ `.sha256`) attached to the release |
| **Docs** | `docs.yml` | `push` to `main` touching `docs/**`, `ARCHITECTURE.md` or `deploy/alpine/**`, matching `pull_request`, `workflow_dispatch` | builds the Astro + Starlight site in `docs/site/` and deploys it to GitHub Pages (`https://famaridon.github.io/crust/`); PRs only build |

Notes:

- **GHCR**: the release `docker` job publishes to `ghcr.io` and needs the
  `packages: write` permission (the `GITHUB_TOKEN` is enough, no extra
  secret). The image name is lowercased (`ghcr.io/<owner>/<repo>`).
- Image tags for a `v1.2.3` tag: `1.2.3`, `1.2`, `1`, `sha-<commit>`;
  `latest` only on a published release.
- The CI uses `concurrency` with `cancel-in-progress`: a push that cancels the
  previous run on the same branch does not run the gates twice.

## ⚠️ Protocol warnings

- **Do not lower `REQUEST_GAP_SECS`**: the oven's HF-LPB100 Wi-Fi module is
  finicky and stops responding if requests are too close together. All
  HTTP requests (polling and commands) go through a single serialized queue.
- **Retry semantics (`WRITE_RETRIES`)**: a write is only retried if
  `gateway.write` returned a **transport error** (timeout, connection refused,
  unreadable response). A **response received** from the oven — even `BAD REQUEST` or
  unexpected — is never retried, so an oven is never restarted by precaution. Each
  attempt respects `REQUEST_GAP_SECS`.
- **`SUCCESS` ≠ applied**: the oven sometimes responds `SUCCESS` without applying the
  command (notably when the state doesn't allow it: door open, pyrolysis...).
  Check the actual state via the `status` topic (automatic re-poll right after
  a write) and the result on `write_result`.
- The complete protocol documentation is in [`../protocol.md`](../docs/protocol.md).
