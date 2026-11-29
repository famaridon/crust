# Candy / Rosières simply-Fi protocol — Local API of ovens (E-Picurien)

> Working document — observations validated on a **Rosières RFZ7970IN-E** (68 L pyrolytic oven,
> ~2017, fully touch-sensitive control panel, E-Picurien generation) plus what is publicly
> documented for the simply-Fi family (Candy / Hoover / Rosières, Haier Europe group).
>
> Wi-Fi module: **HF-LPB100** (Shanghai High-Flying Electronics) — *not* an ESP32.
> Observed MAC: `F0:FE:6B:43:57:60` (STA) / `F0:FE:6B:43:57:61` (SoftAP).

---

## 1. Overview

The Wi-Fi module exposes an HTTP server on port **80** of its LAN IP (assigned by the router's
DHCP). The whole API uses **GET**. Two main endpoints:

| Endpoint | Role |
|---|---|
| `/http-read.json` | Telemetry (appliance state) |
| `/http-write.json` | Commands (start/stop/program…) |

Cross-cutting `encrypted` parameter:
- `encrypted=0`: plaintext payload in the URL (reads work; **writes → `BAD REQUEST` on this oven**)
- `encrypted=1`: encrypted payload, passed as `data=<uppercase hex>`

⚠️ This module is **finicky**: space requests 15–25 s apart, never spam it.
If it locks up (connection refused / empty response): cut the power for 30 s.

---

## 2. XOR encryption

- Key: **16 alphanumeric characters**, stored in the module at pairing time.
- `data` = hex (UPPERCASE) of the query string XORed with the repeated key:
  ```python
  def xor_hex(msg: str, key: str) -> str:
      return bytes(b ^ ord(key[i % len(key)]) for i, b in enumerate(msg.encode())).hex().upper()
  ```
- **Responses** with `encrypted=1` come back as XOR hex with the **same key**:
  `4B12425543405F5E4355120A1263657373756363124D` = `{"response":"SUCCESS"}` with key `0000000000000000`
  (because `'0'` = 0x30).
- **Configuration trick**: program `ENCRYPT_KEY=0000000000000000` at pairing time
  → all responses are trivially decodable (XOR with 0x30), with no random key to manage.
- Recovering an unknown key: known-plaintext attack on `{"status` (`MelvinGr/CandySimplyFi-tool`).

---

## 3. Pairing / Wi-Fi provisioning (fully local, no app or cloud)

1. Oven into pairing mode: **EXTRA** (long press) → **RESET** with `<`/`>` → **SELECT**.
   → the module opens an open SoftAP `WIFIOVEN-<xxxx>` (2.4 GHz channel; window of ~5 min).
2. Connect to the SoftAP (the module sits at `192.168.0.1`, the client gets `192.168.0.2`).
3. Wait ~15 s (HTTP server startup), then a **single** GET:

   ```
   http://192.168.0.1/http-config.json?encrypted=1&data=<XOR hex>
   ```
   plaintext payload: `NTW_MODE=3&SSID=<ssid>&PASSWORD=<password>&ENCRYPT_KEY=<16 chars>`
   (`NTW_MODE`: 3 = WPA/WPA2, 2 = WEP, 0 = open; 2.4 GHz SSID only)
   - XOR key of the payload: **last 8 characters of the SoftAP SSID repeated ×2**
     (e.g. `WIFIOVEN-5760` → `VEN-5760VEN-5760`) — see `CandySecurityUtility.calculateEncriptionKeyForConf`.
4. Response: `{"response":"SUCCESS"}` **or the socket closes immediately** (= accepted; the module
   reboots into Station mode) and joins the network in ~40 s.

### What does NOT work (tested)
- `http-config.json?encrypted=0&...` in plaintext: socket closed, unconfirmed result.
- The module's web admin interface (port **8080**, `admin`/`admin`, HF-LPB100 firmware):
  POSTs report "Saved Successfully" but **do not persist** across reboots —
  the Candy firmware overwrites the HF config. Do not use.

### Router watch-outs
- 2.4 GHz only; WPA2; channel ≤ 11 recommended (old IoT modules);
  no Smart Connect (single SSID for 2.4/5 GHz).

---

## 4. Reading — `/http-read.json`

```
GET http://<ip>/http-read.json?encrypted=1   →  XOR hex  →  JSON
```

Decoded example (oven idle):
```json
{ "statusForno": {
    "StatoWiFi": "1",            // 1 = connected (and remote control active)
    "CodiceErrore": "0",         // error code
    "RecipeId": "NULL", "RecipeStep": "0",
    "StartStop": "0",            // 0 = stopped, 1 = cooking in progress
    "Pausa": "1",
    "SicurezzaBambini": "0",
    "Selettore": "1", "Program": "1",
    "TempSet": "0",              // setpoint, tenths of °C (2200 = 220 °C)
    "TempSetRaggiunta": "0",
    "TempRead": "240",           // cavity probe, tenths of °C (keeps the last value when stopped)
    "DelayStart": "0", "TimeProgr": "0", "RemainingTimeProgr": "0",
    "ora": "16", "min": "48", "sec": "0",   // oven clock
    "FWver": "0", "DoorLock": "0",
    "MeatProbe": "0", "MeatProbeTempSet": "0", "MeatProbeTempRead": "0"
} }
```
- `RemainingTimeProgr = 65535` = idle (observed on other simply-Fi ovens).
- Depending on firmware, `Program`/`Selettore` arrive with prefixes (`"P1"`/`"S0"`) or as bare
  integers — parse defensively.

---

## 5. Writing — `/http-write.json`

```
GET http://<ip>/http-write.json?encrypted=1&data=<XOR hex of the plaintext frame>
```

### Frames validated on RFZ7970IN-E

| Action | Plaintext frame |
|---|---|
| **Start cooking** (convection, 220 °C default) | `Write=1&Selettore=3&Program=7&TimeProgr=30&RecipeId=NULL&RecipeStep=0&StartStop=1` |
| **Start cooking at custom temp** (convection 180 °C) ✅ | `Write=1&Selettore=3&Program=7&TempSet=1800&TimeProgr=30&RecipeId=NULL&RecipeStep=0&StartStop=1` |
| **Delayed start** (T+5 min, minutes) ✅ | same frame + `&DelayStart=5` (unit: minute, countdown visible in the status) |
| **Cooking duration** (2 min) ✅ | `TimeProgr=120` in the start frame (unit: **second**; auto-stop verified, RemainingTimeProgr reported) |
| **Change temp mid-cooking** ✅ | `Write=1&TempSet=2000` (short frame, TempSet alone) |
| **Pre-set temp while idle** (applied at the next start) ✅ | `Write=1&TempSet=1800` then a start frame **without** TempSet |
| **Stop** | `Write=1&StartStop=0` |

### Custom TempSet — ✅ SOLVED (Nov 29, first public demonstration)

`TempSet` is written in **tenths of °C** (`TempSet=1800` = 180 °C) and works in 3 tested ways:
1. **In the start frame** (94 characters, under the URL limit) → the oven starts directly
   at the setpoint (verified: TempSet=1800 persists in the status, TempRead actually climbs).
2. **During a cooking cycle**, short frame `Write=1&TempSet=<value>` alone → the setpoint
   changes on the fly.
3. **While idle**: the write is **invisible when reading back** (status shows `TempSet=0`) but the
   value latches in the firmware — at the next start **without** TempSet in the frame, the oven uses
   the latched value (1800 instead of the convection default of 2200).
   ⚠️ consequence: always send TempSet explicitly in the start frame for deterministic
   behavior, otherwise an old latched value may resurface.
- On **stop**, `TempSet` falls back to 0 when read.
- `TempSetRaggiunta` turns to 1 when the setpoint is reached (to be confirmed over a full heat-up).

Details validated experimentally:
- **`encrypted=0` in plaintext → always `{"response":"BAD REQUEST"}`**: write only when encrypted.
- **`{"response":"SUCCESS"}` proves nothing**: the firmware acks everything then silently ignores
  what it does not recognize. → **always re-read** `/http-read.json` after each write.
- **Long frames (~≥ 120 characters) → connection refused / empty response**:
  keep frames short (the embedded HTTP server has a URL length limit).
- While idle, only `TempSet` (invisible but latched, see above) is accepted;
  never `StartStop`/`TimeProgr`/`Program` alone: the start is only accepted in a
  **complete and recognized frame**.

### Program mapping (RFZ7970IN-E model — ✅ COMPLETE, captured Nov 29)

Method: modes started manually from the control panel (oven in Read mode) while the probe
polled `statusForno` (timestamped log, copied to `capture_mapping.log`) — the codes below are the
**ground truth of THIS firmware** (the Rosières APK table and the Candy FCP602XE0 reference
do NOT match this model; its "food-based" programs come from the cloud).

| Selettore | Icon | Program | Mode (control panel label) | Default TempSet | Notes |
|---|---|---|---|---|---|
| 2 | <img src="icons/01-eclairage.svg" width="24"> | 2 | Lighting (Éclairage) | — | lamp; does not set StartStop to 1 |
| 3 | <img src="icons/02-viandes-rouges.svg" width="24"> | 7 | Red meats & game (Viandes rouges gibiers) | 2200 | ✅ also validated remotely (start/stop/custom TempSet) |
| 4 | <img src="icons/03-viandes-blanches.svg" width="24"> | 9 | White meats & fish (Viandes blanches poissons) | 2100 | ✅ validated remotely (start + stop) |
| 5 | <img src="icons/04-patisserie-legumes.svg" width="24"> | 24 | Baking & vegetables (Pâtisserie légumes) | 1800 | ✅ validated remotely (start + stop) |
| 6 | <img src="icons/05-tartes-quiches.svg" width="24"> | 5 | Tarts & quiches (Tartes quiches) | 2100 | |
| 7 | <img src="icons/06-grill.svg" width="24"> | 16 | Grill | 30 | TempSet = **LEVEL ×10** (30 = level 3; test 10/20/40/50) — confirmed by the APK (`temperatureSteps` + ×10 in `getParameterString`) |
| 8 | <img src="icons/07-grillees-epaisses.svg" width="24"> | 18 | Thick grilled cuts (Pièces grillées épaisses) | 2000 | |
| 9 | <img src="icons/08-broche.svg" width="24"> | 19 | Rotisserie items (Pièces à la broche) | 50 | TempSet = **LEVEL ×10** (50 = level 5; the 5 rotisserie variants of an APK model share the same P, only the "temperature"=level changes) |
| 10 | <img src="icons/09-volumineuses.svg" width="24"> | 20 | Large items (Pièces volumineuses) | 2200 | |
| 11 | <img src="icons/10-nettoyage.svg" width="24"> | 23 | Cleaning / pyrolysis (Nettoyage) | 4300 | Fixed temp 430 °C; **⚠️ starts as soon as selected on the panel** (StartStop=1 immediately) — do not select casually; remote stop works as long as DoorLock=0 |
| 12 | <img src="icons/11-decongelation.svg" width="24"> | 11 | Defrost (Décongélation) | 400 | 40 °C |

Side behaviors:
- `Program=1` with `Selettore=3` → restarts the last program (Prog=7): Program=1 = "start last context".
- Any other (Selettore, Program) pair is **silently rejected** (SUCCESS but nothing happens).
- When idle the status returns to Sel=1 Prog=1 (off); after the lamp: Sel=2 Prog=2.

References NOT applicable to this model (kept for comparison):
- Candy FCP602XE0: P1/S0=Idle, P2/S1=Lamp, P3/S2=Defrost, P7/S3=Convection,
  P17/S4=Cook Light, P5/S5=Sole, P6/S6=Conventional, P8/S7=Grill, P18/S8=Pizza.
- Rosières APK v2.9.1 table (`/tmp/apkdig/`): S2/P9 defrost, S3/P14 keep warm, S4/P4 natural convection,
  S5/P6 fan-assisted, S6/P3 sole+fan, S7/P11 grill, S8/P13 rotisserie, S9/P10 pyro — rejected by this firmware.

### Write fields — closed list (verified in the APK smali, `getParameterString`)
`Selettore`, `Program`, `TempSet` (×10; **or LEVEL ×10** for level-based modes: grill,
rotisserie), `TimeProgr` (seconds on our unit), `DelayStart` (minutes), `RecipeId`,
`RecipeStep`, `StartStop` — plus `ora`/`min`/`sec` (clock) sent only when `DelayStart>0`.
Stop = `StartStop=0` (add `&RecipeId=NULL&RecipeStep=0` for a recipe).
Everything else (`MeatProbe*`, `Pausa`, `DoorLock`, `SicurezzaBambini`…) is **read-only**.
The `PrL`/`StL`/`TL`/`TmpLow`/`SL`/`DSL` fields are the double-cavity aliases — out of scope here.

### Hidden programs
The full catalog (ECO, PIZZA, MEAT, FISH, VEGETABLES, PAELLA, MASTERBAKE, MULTILEVEL,
SUPERGRILL, HYDROEASY, LEAVENING, LOW_TEMPERATURE_COOKING, COOK_LIGHT, rotisserie 1-5,
and a diagnostic mode `OV_PROG_CALIBRATION`) is **downloaded from the cloud at pairing time** —
the `Program` code is specific to each model and cannot be found in the APK. Dead cloud =
the only accessible modes are those printed on the control panel (the 11 above).
`Selettore` = physical position (consistent across models); `Program` = internal cloud code.

### Unsolved (to date, by anyone in the community)
- ~~Delayed start~~ → **SOLVED Nov 29**: `DelayStart=<minutes>` (unit = **minute**,
  verified: DelayStart=5 → start at T+279 s, countdown visible in the status's
  `DelayStart` field 5→4→3→2→1, then `StartStop=1` and `DelayStart` falls back to 0).
  Include it in the start frame; can be cancelled with `Write=1&StartStop=0`.
- ~~Cooking duration~~ → **SOLVED Nov 29: `TimeProgr` in SECONDS** (the unit depends on the
  firmware per the APK — `FWver=0` on our unit = the "seconds" branch). Verified:
  `TimeProgr=120` → spontaneous auto-stop at T+83 s, `TimeProgr`/`RemainingTimeProgr`
  correctly reported when read back (120/60) during cooking.
  ⚠️ Short values (< ~60 s ?) are silently ignored (TimeProgr=30 and 2 never triggered
  an auto-stop). During a cooking session started in "minutes", the fields stayed at 0:
  the duration simply was not accepted.
  Source: `CandyOvenCommand.getParameterString()` in the APK — `TimeProgr` sent
  always (duration 0 → default 18000 s = 5 h); minutes branch only for interfaceType
  `el0` with FWver ≥ `004A` / `tad*` / `preco*` / `tft*`.
  `RemainingTimeProgr=65535` (NO_TIME_SET) on other firmwares.
- Decisive lead: **capture the frames of the official app** (Rosières E-Picurien / Candy simply-Fi) —
  MITM (the traffic is XORed with a key we know) or `adb logcat`.

---

## 6. Control panel modes (EXTRA menu → `<`/`>`)

| Mode | Behavior | Wi-Fi icon |
|---|---|---|
| **Off** | No app control | off |
| **On** | Wi-Fi enabled, **the app controls everything** (cooking impossible from the panel); power-on only from the app | **steady** |
| **Reset** | Pairing (5 min) | blinking |
| **Read** | Status only, no control | 1 s on / 3 s off |

Manual details: after connection, default cooking duration = 5 h (changeable).
In On mode, you can turn the oven off from the panel but not back on.

---

## 7. Tools & references

- `auanasgheps/home-assistant-candy` (`appliance-manager` branch) → `tools/appliance_manager.py`
  : provision-softap (encrypted, protocol from the decompiled APK), wizard, cloud-list/add/remove.
- `bigmoby/home-assistant-candy` → HA integration + `tools/simplyfi.py`
  (`read/getkey/inspect/remote/stats/write`, XOR key as argument).
- `ofalvai/home-assistant-candy` → read-only (supported ovens; handles plain JSON
  despite `encrypted=1`, see issue #35).
- `dandwhelan/candy-hoover-local` → `PROTOCOL.md` (field names per family) + `extract_programs.py`.
- HA community thread "Dishwasher - Candy simply FI - CDI 6015 WiFi" (id 136543),
  posts #112 (dzamlo's method), #114/#118 (TempSet failures), #139, #195/#266 (oven frames sniffed by Craig_McGowan).
- HF-LPB100 manual (hi-flying.com): AT commands, web interface, STA/AP modes.
