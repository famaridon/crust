# Deploying crust on a Raspberry Pi (Alpine Linux)

crust ships as a **single static binary** (musl, no dependency, ~2 MB) and runs
as an OpenRC service. No Docker, no Rust toolchain on the Pi.

| Pi | Alpine architecture | crust binary |
|---|---|---|
| Pi 2 Model B (v1.1 / v1.2) | `armv7` | `crust-armv7-unknown-linux-musleabihf` |
| Pi 3 / 4 / 5, 32-bit Alpine | `armv7` / `armhf` | `crust-armv7-unknown-linux-musleabihf` |
| Pi 3 / 4 / 5, 64-bit Alpine | `aarch64` | `crust-aarch64-unknown-linux-musl` |

The examples below use the `armv7` binary (Pi 2 B).

## Prerequisites

A Raspberry Pi already running Alpine Linux, reachable over SSH. Installing
Alpine itself is out of scope: see the
[Alpine wiki — Raspberry Pi](https://wiki.alpinelinux.org/wiki/Raspberry_Pi).
For this use, we recommend:

- **diskless mode**: the system runs from RAM, which spares the SD card and
  survives power cuts; changes are saved with
  [`lbu`](https://wiki.alpinelinux.org/wiki/Alpine_local_backup) (used below);
- **NTP** (`chrony`): the Pi has no real-time clock, and logs need correct timestamps;
- `openssh`.

> In diskless mode, **only what `lbu` saves survives a reboot**: all of `/etc` by
> default, plus the paths you `lbu include`. The installer (or step 3 below) covers the binary.

> **Network placement**: the Pi must sit on the **same L2 segment as the
> oven** (house segment, e.g. `192.168.2.x`) so that `OVEN_MAC` relocation can
> read the oven in the Pi's ARP table. The broker can be anywhere reachable:
> crust only makes outbound connections.

## Quick install

On the Pi, as root:

```sh
wget -qO- https://famaridon.github.io/crust/install.sh | sh
```

The script ([`deploy/alpine/install.sh`](../deploy/alpine/install.sh)) picks the
binary for the Pi's architecture from the latest release, checks its SHA-256,
creates the `crust` system user, installs the OpenRC service, enables it at boot
and saves everything with `lbu` on a diskless system.

To pre-fill the configuration on a first install and start right away:

```sh
wget -qO- https://famaridon.github.io/crust/install.sh \
  | OVEN_HOST=192.168.2.11 OVEN_MAC=F0:FE:6B:xx:xx:xx \
    MQTT_HOST=192.168.1.23 MQTT_USERNAME=crust MQTT_PASSWORD=secret sh
```

Without `OVEN_HOST` and `MQTT_HOST`, the script stops after writing
`/etc/conf.d/crust`: edit it, then `rc-service crust start` and `lbu commit -d`.

- **Upgrade**: run the same command again. The binary is replaced, the existing
  `/etc/conf.d/crust` is kept and the service restarts.
- **Pin a version**: `… | CRUST_VERSION=v0.3.0 sh`.
- **Install without starting**: `… | CRUST_NO_START=1 sh`.

Prefer to read before running? Download it first:
`wget https://famaridon.github.io/crust/install.sh && less install.sh && sh install.sh`.

The sections below do the same steps by hand.

## Manual install

### 1. Get the binary

**Option A: from a GitHub release** (`v*` tags publish the asset and its
`.sha256`):

```sh
# on the Pi (or on your machine, then scp)
VER=v0.2.0
BIN=crust-armv7-unknown-linux-musleabihf
wget https://github.com/famaridon/crust/releases/download/$VER/$BIN
wget https://github.com/famaridon/crust/releases/download/$VER/$BIN.sha256
sha256sum -c $BIN.sha256
```

**Option B: cross-compile on your machine** (macOS or Linux, no Docker: the
linker comes with rustup, see `.cargo/config.toml`):

```sh
rustup target add armv7-unknown-linux-musleabihf
cargo build --release --target armv7-unknown-linux-musleabihf
# -> target/armv7-unknown-linux-musleabihf/release/crust
#    (ELF 32-bit ARM, statically linked)
scp target/armv7-unknown-linux-musleabihf/release/crust root@<pi-ip>:/tmp/crust
```

### 2. Install crust

```sh
# Binary
install -m 0755 /tmp/crust /usr/local/bin/crust

# Dedicated unprivileged user (no home, no shell)
addgroup -S crust
adduser -S -D -H -h /nonexistent -s /sbin/nologin -G crust crust
```

**Check the binary without touching the oven** (unreachable hosts: it must
start and then log connection errors, without panicking; stop with Ctrl-C):

```sh
OVEN_HOST=127.0.0.1 OVEN_PORT=59998 MQTT_HOST=127.0.0.1 MQTT_PORT=59999 \
  RUST_LOG=debug /usr/local/bin/crust
```

Then install the OpenRC service (files in `deploy/alpine/` of this repo):

```sh
# from your machine
scp deploy/alpine/crust.initd root@<pi-ip>:/etc/init.d/crust
scp deploy/alpine/crust.confd root@<pi-ip>:/etc/conf.d/crust

# on the Pi
chmod 0755 /etc/init.d/crust
chmod 0600 /etc/conf.d/crust   # may hold the MQTT password
vi /etc/conf.d/crust           # set OVEN_HOST, OVEN_MAC, MQTT_*...
```

Configuration variables are listed in the README (*Configuration* table);
in `/etc/conf.d/crust` they must be **`export`ed**.
Find the oven's MAC with `cat /proc/net/arp` once the Pi has talked to it
(e.g. `ping -c1 <oven-ip>`).

### 3. Enable, start, persist

```sh
rc-update add crust default
rc-service crust start
rc-service crust status

# Persist the binary (outside /etc) and commit everything to the SD card
lbu include /usr/local/bin/crust
lbu commit -d
lbu status       # must print nothing pending
```

Reboot once (`reboot`) and check that the service comes back up by itself.

## Logs

The service sends crust's output (stderr) to syslog under the `crust` tag.
With busybox `syslogd` (Alpine default) logs live in a **RAM ring buffer**,
which means no SD wear:

```sh
logread -f | grep crust     # follow
logread | grep crust        # history (since boot, limited buffer)
```

To change the level, edit `RUST_LOG` in `/etc/conf.d/crust`, then
`rc-service crust restart` (and `lbu commit -d` to keep it).

On the Home Assistant side, the `four/oven/avail` topic switches to `online`
as soon as the bridge has connected to the broker.

## Update

Re-run the quick install command, or by hand:

```sh
install -m 0755 /tmp/crust /usr/local/bin/crust
rc-service crust restart
lbu commit -d
```

## Troubleshooting

| Symptom | Check |
|---|---|
| `exec format error` / `not found` when running the binary | wrong target: `uname -m` must be `armv7l` for the armv7 binary (`aarch64` → take the aarch64 binary) |
| service gone after reboot | `lbu include /usr/local/bin/crust` + `lbu commit -d` forgotten; `rc-update show default` must list `crust` |
| `mqtt : I/O: Connection refused` in a loop | `MQTT_HOST`/`MQTT_PORT`, broker reachable from the Pi (`nc -zv <broker> 1883`) |
| oven unreachable after its IP changed | `OVEN_MAC` set? The Pi must be on the oven's segment; `cat /proc/net/arp` must show the MAC |
| wrong timestamps in the logs | NTP: `rc-service chronyd status` |

> ⚠️ Never lower `REQUEST_GAP_SECS` and never script requests to the oven in a
> loop: its Wi-Fi module is fragile (see the README's *Protocol warnings*).
