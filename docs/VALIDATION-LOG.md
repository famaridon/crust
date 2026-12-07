# Validation log — what was tested on a real oven, and how

Last chapter of the story: the [protocol](protocol.md) describes how the API works,
[Reverse engineering](REVERSE-ENGINEERING.md) the method used to trace it, and this
page records **how each point was validated** on our test unit, with the observed
evidence, the dead ends and what is still open.

**Test unit**: Rosières RFZ7970IN-E (68 L pyrolytic oven, ~2017, E-Picurien
generation), HF-LPB100 module (MAC `F0:FE:6B:43:57:60` in station mode,
`F0:FE:6B:43:57:61` as SoftAP), `FWver=0`. Key programmed at pairing:
`0000000000000000`. Tests run on 2026-11-29.

---

## Provisioning

| Test | Result |
|---|---|
| `http-config.json?encrypted=1` with the SoftAP-derived key (`provision-softap`) | ✅ socket closed at once, module rebooted and joined the LAN in ~40 s |
| `http-config.json?encrypted=0` in plaintext | ❌ socket closed, never confirmed |
| HF-LPB100 web admin (port 8080, `admin`/`admin`) | ❌ POSTs report "Saved Successfully" but **nothing persists** after a reboot: the Candy firmware overwrites the HF config. Dead end. |

---

## Writes: encryption and acknowledgements

- **`encrypted=0` → always `{"response":"BAD REQUEST"}`** for writes, whatever the
  frame. Reads work in plaintext. This matches
  [post #139](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/139)
  on a dishwasher.
- **`SUCCESS` proves nothing**: unknown `Selettore` / `Program` pairs and partial
  frames (`StartStop`, `Program` or `TimeProgr` alone while idle) were all
  acknowledged with `SUCCESS` and ignored.
- **Frames of ~120 characters or more** → connection refused or empty response.
  The 94-character start frame with `TempSet` goes through.

---

## Validated frames

**Start** (convection, starts at the 220 °C default):
```
Write=1&Selettore=3&Program=7&TimeProgr=30&RecipeId=NULL&RecipeStep=0&StartStop=1
```

**Start at 180 °C** (`TempSet=1800` persists in the status, `TempRead` climbs):
```
Write=1&Selettore=3&Program=7&TempSet=1800&TimeProgr=30&RecipeId=NULL&RecipeStep=0&StartStop=1
```

**Change the setpoint mid-cooking** (applied on the fly):
```
Write=1&TempSet=2000
```

**Stop**:
```
Write=1&StartStop=0
```

Also validated, detailed below: delayed start (`&DelayStart=5`), duration
(`TimeProgr=120`) and setpoint latched while idle (`Write=1&TempSet=1800`, then a
start without `TempSet`).

The frame grammar comes from the frames sniffed by Craig_McGowan
([post #195](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/195),
[post #266](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/266));
the program codes of this oven were captured from the panel (see
[RFZ7970IN-E](models/RFZ7970IN-E.md)).

---

## Custom temperature (`TempSet`)

Earlier public attempts had failed:
[post #114](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/114)
(`SUCCESS` but no effect) and
[post #118](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/118)
(`TempSet` in a plaintext frame, not applied). The key was to send `TempSet`
**inside an otherwise valid frame**. Three ways were tested:

1. **In the start frame** → the oven starts directly at the setpoint
   (`TempSet=1800` persists in the status, `TempRead` actually climbs).
2. **Alone during a cooking cycle** (`Write=1&TempSet=<value>`) → the setpoint
   changes on the fly.
3. **Alone while idle** → the status keeps showing `TempSet=0`, but the next start
   **without** `TempSet` used 1800 instead of the convection default of 2200: the
   value latches in the firmware.

Also observed: after a stop, `TempSet` reads back as `0`.

---

## Delayed start (`DelayStart`)

`DelayStart=5` in the start frame → the oven started at **T+279 s**. Meanwhile the
status counted down `DelayStart` 5 → 4 → 3 → 2 → 1, then switched to
`StartStop=1` and `DelayStart=0`. Unit: **minute**. `Write=1&StartStop=0` cancels
a pending delayed start.

---

## Cooking duration (`TimeProgr`)

The app code picks seconds or minutes from the firmware; this unit has `FWver=0`,
which falls in the **seconds** branch.

- `TimeProgr=120` → spontaneous auto-stop at **T+83 s**; `TimeProgr` /
  `RemainingTimeProgr` read back as 120 / 60 during cooking. Unit confirmed: seconds.
- `TimeProgr=30` and `TimeProgr=2` never triggered an auto-stop: short values are
  silently ignored.
- A session started with a duration in minutes left both fields at `0`: the
  duration was not accepted.

---

## Open questions

- `TempSetRaggiunta` turns to `1` when the setpoint is reached: to be confirmed
  over a full heat-up.
- Program codes captured from the panel but not yet started remotely: see
  [RFZ7970IN-E — remote validation](models/RFZ7970IN-E.md#remote-validation).
- Lead for anything else: capture the frames of the official app (MITM, the traffic
  is XORed with a known key, or `adb logcat`).
