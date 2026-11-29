# Rosières RFZ7970IN-E oven — full local WiFi reconnection: ✅ SOLVED

> Recorded on Nov 29 (Vibe session). Oven reconnected to the NIGHTHAWK WiFi without the app or the cloud.

## Final result
- Oven reconnected to NIGHTHAWK, DHCP IP **192.168.2.11**, STA MAC **F0:FE:6B:43:57:60** (SoftAP AP: 43:57:61)
- Encrypted push (simply-Fi APK protocol) via `appliance_manager.py` → `{"response":"SUCCESS"}`
- Local telemetry read: `python3 ~/four/tools/simplyfi.py 192.168.2.11 read 0000000000000000`
  → complete `statusForno` (StatoWiFi=1, TempRead, clock, programs…)
- XOR key programmed into the module: `0000000000000000` → plaintext telemetry in effect (XOR 0x30)

## Hardware & environment
- Machine: laptop, WiFi `wlp1s0` (NIGHTHAWK-5G), LAN 192.168.2.0/24, GW 192.168.2.1
- WiFi USB dongle: Edimax EW-7811Un (RTL8188CUS) = `wlx74da385dff67`, driven by nmcli without sudo
- Oven module: **HF-LPB100** (Shanghai High-Flying), SoftAP `WIFIOVEN-5760` (open, ch 11), IP 192.168.0.1, DHCP client gets 192.168.0.2
- Router: Netgear Nighthawk, 2.4 GHz SSID `NIGHTHAWK` (ch 13, WPA1/WPA2), PSK `<REDACTED>`

## What works / what doesn't
- ✅ Encrypted `provision-softap`: `http://192.168.0.1/http-config.json?encrypted=1&data=<XOR hex>`
  - XOR key = last 8 characters of the SoftAP SSID repeated ×2 → `VEN-5760VEN-5760`
  - payload: `NTW_MODE=3&SSID=NIGHTHAWK&PASSWORD=<REDACTED>&ENCRYPT_KEY=0000000000000000`
  - socket closed immediately = config accepted, module reboots into STA (≈40 s to join the LAN)
- ❌ `http-config.json` in plaintext (encrypted=0): socket closed, ambiguous result, never confirmed
- ❌ Module's web admin interface (port 8080, `admin`/`admin`): POSTs return "Saved Successfully"
  but **nothing persists** after a reboot (the Candy firmware overwrites it) → dead end, do not reuse
- ⚠️ Finicky module: intermittent HTTP (connection refused / timeout between requests), ping OK continuously.
  Do not spam it; wait 20–60 s between calls. Remedy if it locks up: cut the power for 30 s.

## Complete procedure (replayable)
1. Oven: **EXTRA** (long press) → **RESET** with `<`/`>` → **SELECT** (pairing mode, ~5 min window)
2. WiFi dongle: `nmcli device wifi connect WIFIOVEN-5760 ifname wlx74da385dff67` then wait 15 s
3. Push (tool cloned from the `appliance-manager` branch of auanasgheps/home-assistant-candy):
   ```
   python3 tools/appliance_manager.py provision-softap \
     --softap-ssid WIFIOVEN-5760 --target-ssid NIGHTHAWK \
     --target-password <REDACTED> --security 3 --key 0000000000000000
   ```
4. LAN watch: ping sweep then `ip neigh | grep -i f0:fe:6b` → the oven shows up under 192.168.2.x
5. Check: `curl http://<ip>/http-read.json?encrypted=1` (XOR hex with the key) then
   `python3 tools/simplyfi.py <ip> read 0000000000000000`

## Full Control: ✅ DEMONSTRATED (remote start/stop + program)

### Frames validated on THIS oven (encrypted `encrypted=1`, key `0000000000000000`)
- **Convection start** (220 °C default, verified in telemetry TempSet=2200, heat-up observed 28→38 °C):
  `Write=1&Selettore=3&Program=7&TimeProgr=30&RecipeId=NULL&RecipeStep=0&StartStop=1`
- **Stop**: `Write=1&StartStop=0` → StartStop falls back to 0 ✅
- Sent via: `python3 simplyfi.py <ip> write 0000000000000000 '<query>'` (GET `/http-write.json?encrypted=1&data=<XOR hex>`)

### Discovered constraints
- **`encrypted=0` (plaintext) → always `{"response":"BAD REQUEST"}`**: writes MUST be encrypted
- **`SUCCESS` ≠ applied**: the firmware acks everything and silently ignores unrecognized frames → always re-read the status
- **Long payloads (≥ ~120 chars) → connection refused / empty response** (URL limit of the embedded server) → keep frames short
- `TempSet` in tenths of °C (TempRead=280 → 28.0 °C); the only field that latched while idle
- Space requests ≥ 15-25 s apart (otherwise the module refuses/struggles)
- Program mapping of THIS model (differs per model!): **S3/P7 = convection ✅**; S7/P8 (grill), S5/P5, S2/P3, S1/P2 tested with no effect
- Required panel mode: EXTRA menu → **On** (steady WiFi icon) — not Read (read-only) nor Reset

### Not yet mastered
- Delayed start (DelayStart): untested
- TimeProgr stays at 0 when read even while cooking (duration handled some other way?)

## Custom TempSet: ✅ SOLVED (Nov 29 — first demonstration, never done publicly)
- **TempSet is written in tenths of °C** and works 3 ways (all tested on the oven):
  1. In the start frame: `Write=1&Selettore=3&Program=7&TempSet=1800&TimeProgr=30&RecipeId=NULL&RecipeStep=0&StartStop=1` → starts at 180 °C (persists in the status, TempRead observed climbing 58→68→77 °C)
  2. While cooking, short frame: `Write=1&TempSet=2000` → setpoint changed on the fly ✅
  3. While idle: `Write=1&TempSet=1800` → invisible when read back (status shows 0) but the latch persists;
     at a start WITHOUT TempSet in the frame, the oven uses the latched value (1800, not 2200)
- ⚠️ Always send TempSet explicitly in the start frame (deterministic behavior)
- On stop, TempSet falls back to 0. `TempSetRaggiunta` = setpoint reached (to be confirmed)
- Recorded in `~/protocol.md` § 5

## RFZ7970IN-E program mapping: ✅ COMPLETE (Nov 29, panel capture in Read mode + timestamped probe log)
S2/P2 lighting · S3/P7 red meats & game (Viandes rouges gibiers) 220° · S4/P9 white meats & fish (Viandes blanches poissons) 210° ·
S5/P24 baking & vegetables (Pâtisserie légumes) 180° · S6/P5 tarts & quiches (Tartes quiches) 210° · S7/P16 grill (level 3?) ·
S8/P18 thick grilled cuts (Pièces grillées épaisses) 200° · S9/P19 rotisserie items (Pièces à la broche) (level 5?) ·
S10/P20 large items (Pièces volumineuses) 220° · S11/P23 pyrolysis 430° (⚠️ starts as soon as selected on the
panel, stop OK as long as DoorLock=0) · S12/P11 defrost (Décongélation) 40°
- Program=1 = "restart last program"; any other unknown pair = silent rejection (SUCCESS anyway)
- Full detail: `~/protocol.md` § 5

## Cooking scheduling: ✅ ALL SOLVED (Nov 29)
- **Delayed start**: `DelayStart=<minutes>` in the start frame. Unit = MINUTE
  (DelayStart=5 → start at T+279 s; countdown readable in the status's `DelayStart` field).
  Cancellation: `Write=1&StartStop=0`. After the actual start, DelayStart falls back to 0.
- **Duration**: `TimeProgr=<seconds>` ✅ (TimeProgr=120 → spontaneous auto-stop at T+83 s,
  TimeProgr/RemainingTimeProgr reported when read back). Values too short (<60 s ?)
  silently ignored. Source: APK CandyOvenCommand (unit = seconds for
  FWver=0 / default branch; minutes only for el0+FWver≥004A / tad*/preco*/tft*).
- Observed setpoint overshoot: ~200 °C for TempSet=1800 (+20 °C).

## Remaining exploration
- ✅ S4/P9 and S5/P24 validated remotely (Nov 29)
- ✅ DelayStart (minutes) and TimeProgr (ignored) settled (Nov 29)
- ✅ Pyrolysis S11/P23 captured (Nov 29, fixed 430 °C) — mapping 11/11 COMPLETE
- HA integration (bigmoby) + start/stop scripts with this mapping

## Sources
- auanasgheps/home-assistant-candy (appliance-manager branch): protocol confirmed via the decompiled APK
- bigmoby/home-assistant-candy: HA integration + tools/simplyfi.py (getkey/read/diagnose)
- ofalvai/home-assistant-candy: read-only local API, supported ovens
- HF-LPB100 manual (Shanghai High-Flying): AT commands, web interface, STA/AP modes
