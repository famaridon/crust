# Candy / Rosières simply-Fi protocol — Local API of ovens (E-Picurien)

How the local API of simply-Fi ovens works (Candy / Hoover / Rosières, Haier Europe
group). Per-model program codes are in [Oven models](models/README.md); how each
point was tested on a real oven is in the [validation log](VALIDATION-LOG.md).

---

## 1. Overview

The oven's Wi-Fi module (an **HF-LPB100** from Shanghai High-Flying Electronics on
the E-Picurien generation) runs a small HTTP server on port **80** of its LAN IP.
Every call is a plain **GET**; there is no authentication and no TLS.

| Endpoint | Role |
|---|---|
| `/http-read.json` | Read the appliance state (telemetry) |
| `/http-write.json` | Send a command (start, stop, setpoint…) |
| `/http-config.json` | Wi-Fi provisioning, only on the pairing SoftAP (`192.168.0.1`) |

Every endpoint takes an `encrypted` parameter:

| Value | Request | Response |
|---|---|---|
| `encrypted=1` | payload passed as `data=<uppercase hex>`, XOR-encrypted (see § 2) | XOR-encrypted hex |
| `encrypted=0` | payload in plaintext in the URL | plaintext JSON |

Use `encrypted=1`: ovens reject plaintext writes with `BAD REQUEST`.

> ⚠️ **Module constraints**: send one request at a time, 15–25 s apart; the module
> stops answering when it is polled too often. If it locks up (connection refused,
> empty responses), cut the oven's power for 30 s.

---

## 2. Encryption

The payload is XORed with a **16-character key** stored in the module at pairing
time, then hex-encoded in uppercase:

```python
def xor_hex(msg: str, key: str) -> str:
    return bytes(b ^ ord(key[i % len(key)]) for i, b in enumerate(msg.encode())).hex().upper()
```

Responses come back as hex XORed with the **same key**. With the key
`0000000000000000` (`'0'` = `0x30`):

```
4B12425543405F5E4355120A1263657373756363124D  →  {"response":"SUCCESS"}
```

- **Choosing the key**: the key is set during provisioning (§ 3). Setting it to
  `0000000000000000` makes every response trivial to decode (XOR `0x30`).
- **Recovering an unknown key**: known-plaintext attack on the start of a status
  response (`{"status…`), as done by the `getkey` command of
  [MelvinGr/CandySimplyFi-tool](https://github.com/MelvinGr/CandySimplyFi-tool).

> **Sources**: XOR scheme described in the
> [Home Assistant forum thread](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543)
> ([post #112](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/112) by dzamlo;
> 16-character key in [post #114](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/114)),
> implemented by [MelvinGr/CandySimplyFi-tool](https://github.com/MelvinGr/CandySimplyFi-tool) and
> [bigmoby/home-assistant-candy](https://github.com/bigmoby/home-assistant-candy) (`tools/simplyfi.py`).

---

## 3. Wi-Fi provisioning (local, no app or cloud)

1. Put the oven in pairing mode: **EXTRA** (long press) → **RESET** with `<`/`>` → **SELECT**.
   The module opens an open SoftAP `WIFIOVEN-<xxxx>` for about 5 minutes.
2. Join the SoftAP: the module is `192.168.0.1`, the client gets `192.168.0.2`.
3. Wait ~15 s for the HTTP server, then send a **single** request:

   ```
   GET http://192.168.0.1/http-config.json?encrypted=1&data=<XOR hex>
   ```

   Plaintext payload:

   ```
   NTW_MODE=3&SSID=<ssid>&PASSWORD=<password>&ENCRYPT_KEY=<16 chars>
   ```

   | Field | Meaning |
   |---|---|
   | `NTW_MODE` | Wi-Fi security: `3` = WPA/WPA2, `2` = WEP, `0` = open |
   | `SSID` / `PASSWORD` | Home network (2.4 GHz only) |
   | `ENCRYPT_KEY` | 16-character key used for all later requests (§ 2) |

4. The module answers `{"response":"SUCCESS"}` **or closes the socket at once**:
   both mean accepted. It reboots in station mode and joins the network in ~40 s.

**Key of the config request**: the last 8 characters of the SoftAP SSID, repeated
twice (`WIFIOVEN-5760` → `VEN-5760VEN-5760`).

**Router requirements**: 2.4 GHz, WPA2, channel ≤ 11 recommended, and a dedicated
2.4 GHz SSID (no band steering / "Smart Connect").

> **Sources**: key derivation from `CandySecurityUtility.calculateEncriptionKeyForConf` in
> the decompiled app, implemented by `provision-softap` in
> [auanasgheps/home-assistant-candy](https://github.com/auanasgheps/home-assistant-candy/tree/appliance-manager)
> (`appliance-manager` branch).

---

## 4. Reading — `/http-read.json`

```
GET http://<ip>/http-read.json?encrypted=1   →  XOR hex  →  JSON
```

Decoded example (oven idle):

```json
{ "statusForno": {
    "StatoWiFi": "1", "CodiceErrore": "0",
    "RecipeId": "NULL", "RecipeStep": "0",
    "StartStop": "0", "Pausa": "1", "SicurezzaBambini": "0",
    "Selettore": "1", "Program": "1",
    "TempSet": "0", "TempSetRaggiunta": "0", "TempRead": "240",
    "DelayStart": "0", "TimeProgr": "0", "RemainingTimeProgr": "0",
    "ora": "16", "min": "48", "sec": "0",
    "FWver": "0", "DoorLock": "0",
    "MeatProbe": "0", "MeatProbeTempSet": "0", "MeatProbeTempRead": "0"
} }
```

All values are strings.

| Field | Meaning |
|---|---|
| `StartStop` | `1` = cooking, `0` = stopped |
| `Selettore` / `Program` | Current mode (codes per model, see [Oven models](models/README.md)); `1`/`1` = off |
| `TempSet` | Setpoint in tenths of °C (`2200` = 220 °C), or level × 10 for level-based modes |
| `TempSetRaggiunta` | `1` once the setpoint is reached |
| `TempRead` | Cavity temperature in tenths of °C (keeps its last value when stopped) |
| `DelayStart` | Remaining delayed-start time, in minutes (counts down) |
| `TimeProgr` / `RemainingTimeProgr` | Programmed / remaining cooking duration; `65535` = no duration set |
| `DoorLock` | `1` = door locked (pyrolysis) |
| `StatoWiFi` | `1` = connected with remote control enabled |
| `CodiceErrore` | Error code (`0` = none) |
| `ora` / `min` / `sec` | Oven clock |
| `FWver` | Firmware version: selects the `TimeProgr` unit (§ 5) |
| `Pausa`, `SicurezzaBambini`, `MeatProbe*`, `RecipeId`, `RecipeStep` | Pause, child lock, meat probe, recipe (read-only) |

Depending on the firmware, `Selettore` / `Program` arrive as bare integers or with a
prefix (`"S0"`, `"P1"`): parse defensively.

> **Sources**: status dumps of other ovens in
> [ofalvai#9](https://github.com/ofalvai/home-assistant-candy/issues/9),
> [#35](https://github.com/ofalvai/home-assistant-candy/issues/35),
> [#309](https://github.com/ofalvai/home-assistant-candy/issues/309) and
> [discussion #279](https://github.com/ofalvai/home-assistant-candy/discussions/279).

---

## 5. Writing — `/http-write.json`

```
GET http://<ip>/http-write.json?encrypted=1&data=<XOR hex of the frame>
```

A frame is a query string starting with `Write=1`:

```
Write=1&<field>=<value>&<field>=<value>…
```

### Write fields

This is the closed list of writable fields; every other status field is read-only.

| Field | Meaning | Unit / values |
|---|---|---|
| `Selettore` | Mode position on the control panel | model-specific code |
| `Program` | Program code | model-specific code |
| `TempSet` | Setpoint | tenths of °C, or level × 10 for grill and rotisserie modes |
| `TimeProgr` | Cooking duration | seconds or minutes depending on the firmware (below) |
| `DelayStart` | Delayed start | minutes |
| `RecipeId` / `RecipeStep` | Recipe | `NULL` / `0` outside recipes |
| `StartStop` | Start or stop | `1` / `0` |
| `ora` / `min` / `sec` | Clock | sent by the app only when `DelayStart` > 0 |

`TimeProgr` unit: minutes for interface `el0` with `FWver` ≥ `004A` and for the
`tad*` / `preco*` / `tft*` interfaces, seconds otherwise. The app always sends it
(a duration of 0 becomes 18000 s = 5 h).

The `PrL` / `StL` / `TL` / `TmpLow` / `SL` / `DSL` fields are the aliases for
double-cavity ovens.

> **Sources**: field list and `TimeProgr` branches from `CandyOvenCommand.getParameterString`
> in the decompiled app; frame grammar from oven traffic sniffed by Craig_McGowan
> ([post #195](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/195),
> [post #266](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/266)).

### Commands

**Start** a mode:

```
Write=1&Selettore=<S>&Program=<P>&TempSet=<tenths>&TimeProgr=<duration>&DelayStart=<min>&RecipeId=NULL&RecipeStep=0&StartStop=1
```

`TempSet` and `DelayStart` are optional; without `TempSet`, the oven uses the mode's
default (or a value latched earlier, see below).

**Stop**:

```
Write=1&StartStop=0
```

Add `&RecipeId=NULL&RecipeStep=0` to stop a recipe.

**Change the setpoint** while cooking:

```
Write=1&TempSet=<tenths>
```

### Firmware behaviors

- **`SUCCESS` does not mean applied.** The firmware acknowledges every frame and
  silently ignores what it does not recognize (unknown `Selettore` / `Program`
  pair, wrong state, door open…). Always re-read `/http-read.json` after a write.
- **A start needs a complete, recognized frame.** `StartStop`, `Program` or
  `TimeProgr` alone are ignored.
- **`TempSet` latches while idle.** Sent alone while the oven is off, it reads back
  as `0` but is used by the next start that has no `TempSet`. Always send `TempSet`
  in the start frame to get a predictable result.
- **Frame length limit.** Frames of about 120 characters or more get a refused
  connection or an empty response: keep them short.
- **Very short durations are ignored.** `TimeProgr` below ~60 s does not trigger
  an auto-stop.
- **Remote control must be enabled** on the panel (On mode, § 6); in Read mode,
  writes are refused.

### Program codes

`Selettore` / `Program` pairs depend on the model and firmware, and the
"food-based" programs come from the cloud: see [Oven models](models/README.md).

---

## 6. Control panel Wi-Fi modes (EXTRA menu → `<`/`>`)

| Mode | Behavior | Wi-Fi icon |
|---|---|---|
| **Off** | No remote access | off |
| **On** | Remote control enabled: cooking can only be started remotely; the panel can still turn the oven off | **steady** |
| **Reset** | Pairing (5 min, § 3) | blinking |
| **Read** | Status only: remote reads work, writes are refused, the panel controls the oven | 1 s on / 3 s off |

---

## 7. Tools & references

- [auanasgheps/home-assistant-candy](https://github.com/auanasgheps/home-assistant-candy/tree/appliance-manager) (`appliance-manager` branch) → `tools/appliance_manager.py`
  : provision-softap (encrypted, protocol from the decompiled APK), wizard, cloud-list/add/remove.
- [bigmoby/home-assistant-candy](https://github.com/bigmoby/home-assistant-candy) → HA integration + `tools/simplyfi.py`
  (`read/getkey/inspect/remote/stats/write`, XOR key as argument); v2.1.0 is vendored in `tools/`.
- [MelvinGr/CandySimplyFi-tool](https://github.com/MelvinGr/CandySimplyFi-tool) → original C++ tool: XOR decryption and key recovery (`getkey`).
- [ofalvai/home-assistant-candy](https://github.com/ofalvai/home-assistant-candy) → read-only (supported ovens; handles plain JSON
  despite `encrypted=1`, see [issue #35](https://github.com/ofalvai/home-assistant-candy/issues/35)).
- [dandwhelan/candy-hoover-local](https://github.com/dandwhelan/candy-hoover-local) → `PROTOCOL.md` (field names per family) + `extract_programs.py`.
- HA community thread ["Dishwasher - Candy simply FI - CDI 6015 WiFi"](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543) (id 136543),
  posts [#112](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/112) (dzamlo's method), [#114](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/114)/[#118](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/118) (TempSet failures),
  [#139](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/139) (plaintext writes → BAD REQUEST), [#195](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/195)/[#266](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/266) (oven frames sniffed by Craig_McGowan).
- Decompiled app: Rosières E-Picurien APK v2.9.1, a rebrand of the Candy simply-Fi app
  ([`it.candy.simplyfi`](https://play.google.com/store/apps/details?id=it.candy.simplyfi)) →
  `CandySecurityUtility`, `CandyOvenCommand.getParameterString`, `assets/candy_database.sql`.
- HF-LPB100 manual (hi-flying.com): AT commands, web interface, STA/AP modes.
