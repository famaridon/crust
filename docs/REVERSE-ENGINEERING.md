# Reverse engineering a Candy / Rosières simply-Fi oven — methodology

> The story of how the [protocol](protocol.md) was traced on a **Rosières RFZ7970IN-E**
> oven, phase by phase, and how to repeat it on another simply-Fi appliance (Candy, Hoover,
> Rosières). Each test and its evidence is recorded in the [validation log](VALIDATION-LOG.md);
> the resulting program codes are in [Oven models](models/README.md).

## 0. Starting assumptions

- The mobile app is a rebrand (Rosières E-Picurien = Candy simply-Fi stack, Haier Europe group).
- The Wi-Fi module (here **HF-LPB100**, Shanghai High-Flying) exposes a **local HTTP API**
  on port 80: `/http-read.json` (telemetry) and `/http-write.json` (commands).
- The encryption is a simple **XOR with a 16-character key** — no authentication,
  no TLS: everything is attackable without touching the cloud.
- The existing Home Assistant integrations are **read-only for ovens**:
  all control must be discovered by yourself.

## 1. Phase 1 — Wi-Fi reconnection without the app

Resulting procedure: [protocol § 3](protocol.md#3-wi-fi-provisioning-local-no-app-or-cloud).

1. Pairing mode from the control panel (EXTRA → RESET → SELECT) → open SoftAP `WIFIOVEN-xxxx`.
2. The XOR key of the config frame = **last 8 characters of the SoftAP SSID repeated ×2**
   (discovered in the decompiled APK code, `CandySecurityUtility.calculateEncriptionKeyForConf`;
   implemented by [auanasgheps/home-assistant-candy](https://github.com/auanasgheps/home-assistant-candy/tree/appliance-manager), `appliance-manager` branch).
3. Push `NTW_MODE=3&SSID=...&PASSWORD=...&ENCRYPT_KEY=0000000000000000` encrypted to
   `http://192.168.0.1/http-config.json`.
4. **Key trick: `ENCRYPT_KEY=0000000000000000`** → all future responses are XOR 0x30,
   trivially decodable, and the random-key management problem disappears.

## 2. Phase 2 — Passive observation (reading)

- Poll `http-read.json` (never more than one request per 15-25 s: the module crashes otherwise).
- Identify the field semantics: `TempRead`/`TempSet` in tenths of °C,
  `StartStop`, `Selettore`/`Program`, `RemainingTimeProgr=65535`=idle, etc.
- Cross-check with public dumps (ofalvai issues [#9](https://github.com/ofalvai/home-assistant-candy/issues/9)/[#35](https://github.com/ofalvai/home-assistant-candy/issues/35)/[#309](https://github.com/ofalvai/home-assistant-candy/issues/309), [discussion #279](https://github.com/ofalvai/home-assistant-candy/discussions/279)) for the
  values of other firmwares — useful but **never decisive**: every model differs.

## 3. Phase 3 — Writing: general method

1. Start from the frames published by the community ([HA thread 136543](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543), posts [#195](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/195)/[#266](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/266) by Craig_McGowan) as
   a **candidate grammar**, not as truth: `Write=1&Selettore=<S>&Program=<P>&TimeProgr=<min>&RecipeId=NULL&RecipeStep=0&StartStop=1`.
2. Test **encrypted only** (`encrypted=1&data=<XOR hex>`; plaintext returns BAD REQUEST).
3. Golden rule: **`{"response":"SUCCESS"}` proves nothing** — the firmware acks everything then
   silently ignores it. Always re-read the status after every write.
4. Frames longer than ~120 characters are rejected (URL limit of the embedded server).
5. Test parameters one by one to isolate what "latches" (here `TempSet` latched
   while idle whereas `Program`/`StartStop` alone were ignored).

### The TempSet discovery (thought impossible by the community)
- Publicly documented failure: TempSet in an **invalid** frame → SUCCESS but nothing happens
  ([post #114](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/114), [post #118](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/118)).
- What worked: TempSet **inside a valid start frame**, or alone **during** a
  cooking cycle, or latched while idle before a start. Lesson: **test each parameter by
  combining it with an already-validated frame**, not by itself.

## 4. Phase 4 — Recovering the program list (the reproducible procedure)

### 4.1 Sources to exhaust first (fast, but often wrong for your model)
1. **Frames sniffed by the community** (HA forum, GitHub) — validate a single pair first;
   if it goes through, test the others. On RFZ7970IN-E, only one matched (and even then:
   it was a "food" program, not a convection mode).
2. **The app's APK** (APKPure/APKFab mirrors):
   - `assets/candy_database.sql` (SQLite despite the extension) → `programs`,
     `parameters`, `parameters_for_programs` tables → `program_number` / `selector_position`
     codes, default temperatures and ranges.
   - `baksmali`/`apktool` on `classes.dex` → `CandyOvenStatus`, `CandyOvenCommand`
     classes: exact names of the write fields.
   - ⚠️ Known limitation: the real program list is **downloaded from the cloud at
     pairing time**; the local database is a fallback that may not match
     (2 out of 3 numbering schemes were wrong for this oven).

### 4.2 The decisive method: capture from the control panel (zero risk, 15 min, ground truth)

Principle: **the real codes are in `statusForno` while a cooking session is actually running**.
Start each mode from the panel while a probe logs the status.

1. Switch the oven to **Read** mode (EXTRA menu → Wi-Fi icon → Read → SELECT):
   the panel becomes the master again, and remote reading keeps working.
2. Start the probe (script `docs/scripts/sel_probe.sh`: polls `http-read.json` every ~18 s,
   timestamped log of changes only):
   ```bash
   bash docs/scripts/sel_probe.sh   # log: /tmp/sel_probe.log
   ```
3. From the panel, **start each mode for ~20-30 s then cancel**, in the order printed on
   the control panel. Write down the list of names in order (photograph the panel!).
4. Correlate the timestamped log with the order of the modes: each range `SS=1 Sel=X Prog=Y
   TempSet=Z` = the code of the corresponding mode.
5. **Do not test pyrolysis / cleaning** (door lock) — its code can stay unknown or be
   inferred from a single very short test once the oven is cold.
6. Put the oven back into **On** mode to allow writes again.

### 4.3 Remote validation of the captured codes

For each captured (S, P) pair:
```
Start  : Write=1&Selettore=<S>&Program=<P>&TimeProgr=30&RecipeId=NULL&RecipeStep=0&StartStop=1
Stop   : Write=1&StartStop=0
```
- Wait ≥ 15-25 s between requests; re-read the status after each write.
- Have someone in front of the oven confirm what the panel displays (the module's status
  alone does not say what the oven is really doing — see SUCCESS ≠ applied).

### 4.4 If some modes refuse to start
- Check the oven is in **On** mode (steady icon): in Read, writes are refused.
- Some programs may be blocked while the cavity is hot (retest cold — see
  `docs/scripts/sweep_cold.sh`, which waits for `TempRead < 45 °C` before sweeping).
- `Program=1` = "restart the last program" on this firmware.
- Exhaustive sweeping (`sweep_programs*.sh`) remains useful as a last resort, but it
  is noisy (really starts the oven): panel capture is always preferable.

## 5. Tools

| File | Role |
|---|---|
| `tools/simplyfi.py` | read/write/stats ([bigmoby](https://github.com/bigmoby/home-assistant-candy) v2.1.0, after [MelvinGr's tool](https://github.com/MelvinGr/CandySimplyFi-tool); copied here to survive /tmp) |
| `docs/scripts/sel_probe.sh` | mapping probe (timestamped polling of status changes) |
| `docs/scripts/sweep_programs.sh` / `2` / `3` | sweeps of (Selettore:Program) pairs with auto stop |
| `docs/scripts/sweep_cold.sh` | sweep after cool-down (< 45 °C) |
| `capture_mapping.log` | actual log of the RFZ7970IN-E mapping capture |
| `/tmp/apkdig/` (session) | Rosières APK 2.9.1 + `candy_database.sql` + smali decompilation |

## 6. Outcome (what this method made possible)

- 100 % local Wi-Fi reconnection, no app or cloud ✅
- Full telemetry reading ✅
- Remote start/stop ✅ (never publicly demonstrated for an oven at that date)
- Remote selection of the 11 cooking modes ✅
- **Remote custom temperature ✅** (thought impossible by the community)
- Delayed start (`DelayStart`, minutes) and cooking duration (`TimeProgr`, seconds on this firmware) ✅
- Pyrolysis code captured from the panel ✅

The evidence for each point, and what is still open, is in the [validation log](VALIDATION-LOG.md).
