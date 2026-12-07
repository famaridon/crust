# AGENTS.md — crust

Instructions for AI coding agents working in this repository.

## What this repo is

`crust` is a 100% local MQTT bridge for a **Rosières RFZ7970IN-E connected oven**
(Candy simply-Fi protocol, HF-LPB100 Wi-Fi module) born from the cloud shutdown
(programmed obsolescence rescue). Rust, clean architecture, Home Assistant
MQTT discovery.

- Protocol reference: [`docs/protocol.md`](docs/protocol.md)
- Reverse-engineering methodology: [`docs/REVERSE-ENGINEERING.md`](docs/REVERSE-ENGINEERING.md)
- Architecture contracts: [`ARCHITECTURE.md`](ARCHITECTURE.md)

## Layout

```
src/           # the Rust bridge (domain / application / infrastructure)
docs/          # protocol, reverse-engineering notes, icons, real capture logs
docs/site/     # Astro + Starlight site (GitHub Pages); syncs docs/*.md at build
docs/scripts/  # exploration scripts (sel_probe, sweep_*, test_*) — run from repo root
tools/         # simplyfi.py diagnostic CLI (bigmoby v2.1.0)
```

## Hard rules

- **Oven safety**: the Wi-Fi module is flaky. ALL requests to the oven are
  serialized with a minimum gap (default 15 s, `REQUEST_GAP_SECS`). Never write
  scripts or tests that hit the oven in a loop. `SUCCESS` from the device does
  NOT mean the command was applied — always re-read the status.
- **Write retries** retry only on transport errors (no response). A received
  response (even `BAD REQUEST`) is never retried — a blind retry could
  double-start a cooking cycle.
- Do not send commands to a real oven without the user's explicit go-ahead.
  Default to unit tests and smoke tests with unreachable hosts.
- `docs/notes-four-rosieres.md` uses `<REDACTED>` for the Wi-Fi PSK — never
  reintroduce real credentials in tracked files.

## Quality gates (blocking before any commit)

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test          # all tests green
```

Unit tests must not touch the network or real time (the orchestrator takes
`now: Instant` as a parameter). A smoke test may run the binary against
unreachable hosts (e.g. `MQTT_HOST=127.0.0.1 MQTT_PORT=59999`) to check clean
startup without panics.

## Conventions

- Language: English for code, comments, docs and logs. The oven's faceplate
  labels keep their original French in parentheses (they are physical labels).
- Wire frames (`Selettore=`, `Write=1&...`), HTTP endpoints, MQTT topics and
  env var names are protocol constants: never rename or translate them.
- Config comes from env vars only (see README for the table).
- Python is a 3.14-era toolchain; no pip/sudo available on the dev machine.

## Subagents (`.vibe/agents/`)

Reusable subagents from this repo's own development are checked in under
`.vibe/agents/`: `domain`, `application`, `infrastructure`, `wiring`,
`logging`, `retry`, `ci`, `translator` (build), and the research agents
`repo-digger`, `forum-digger`, `apk-digger`, `web-digger`, `picto-maker`.
Prefer delegating exploration and web research to subagents — it keeps the
main context small. Copy them to `~/.vibe/agents/` to use them globally.
