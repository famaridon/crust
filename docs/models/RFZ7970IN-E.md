# Rosières RFZ7970IN-E

- **Type**: 68 L pyrolytic built-in oven, fully touch-sensitive control panel
- **Generation**: E-Picurien, ~2017
- **Wi-Fi module**: HF-LPB100 (Shanghai High-Flying Electronics)
- **App (dead)**: Rosières E-Picurien, a rebrand of Candy simply-Fi
- **Status**: ✅ program map complete (captured from the panel, 2026-11-29); start, stop,
  custom temperature, delayed start and duration validated remotely

## Program map

Captured by starting each mode from the control panel (oven in **Read** mode)
while a probe polled `statusForno`; raw log:
[`docs/capture_mapping.log`](../capture_mapping.log). These codes are the
**ground truth of this firmware**: the app's own tables do not match this model
(see [other known tables](README.md#other-known-tables-not-validated-on-hardware-by-this-project)).

| Icon | Mode (control panel label) | Selettore | Program | Default TempSet |
|---|---|---|---|---|
| <img src="../icons/01-eclairage.svg" width="24" alt=""> | Lighting (Éclairage) | 2 | 2 | — |
| <img src="../icons/02-viandes-rouges.svg" width="24" alt=""> | Red meats & game (Viandes rouges gibiers) | 3 | 7 | 2200 (220 °C) |
| <img src="../icons/03-viandes-blanches.svg" width="24" alt=""> | White meats & fish (Viandes blanches poissons) | 4 | 9 | 2100 (210 °C) |
| <img src="../icons/04-patisserie-legumes.svg" width="24" alt=""> | Baking & vegetables (Pâtisserie légumes) | 5 | 24 | 1800 (180 °C) |
| <img src="../icons/05-tartes-quiches.svg" width="24" alt=""> | Tarts & quiches (Tartes quiches) | 6 | 5 | 2100 (210 °C) |
| <img src="../icons/06-grill.svg" width="24" alt=""> | Grill | 7 | 16 | 30 (level 3) |
| <img src="../icons/07-grillees-epaisses.svg" width="24" alt=""> | Thick grilled cuts (Pièces grillées épaisses) | 8 | 18 | 2000 (200 °C) |
| <img src="../icons/08-broche.svg" width="24" alt=""> | Rotisserie items (Pièces à la broche) | 9 | 19 | 50 (level 5) |
| <img src="../icons/09-volumineuses.svg" width="24" alt=""> | Large items (Pièces volumineuses) | 10 | 20 | 2200 (220 °C) |
| <img src="../icons/10-nettoyage.svg" width="24" alt=""> | Cleaning / pyrolysis (Nettoyage) | 11 | 23 | 4300 (430 °C, fixed) |
| <img src="../icons/11-decongelation.svg" width="24" alt=""> | Defrost (Décongélation) | 12 | 11 | 400 (40 °C) |

`TempSet` is in tenths of °C, except for the level-based modes below.

## Remote validation

| Mode | Start | Stop | Custom TempSet |
|---|---|---|---|
| Red meats & game (3/7) | ✅ | ✅ | ✅ |
| White meats & fish (4/9) | ✅ | ✅ | |
| Baking & vegetables (5/24) | ✅ | ✅ | |

The other modes were captured from the panel but not yet started remotely.

Test details and evidence: [validation log](../VALIDATION-LOG.md).

## Mode notes

### Level-based modes

**Grill** (7/16) and **Rotisserie items** (9/19) take a **level** instead of a
temperature: `TempSet = level × 10` (30 = level 3, 50 = level 5). Confirmed by the
app code (`temperatureSteps` and the ×10 in `CandyOvenCommand.getParameterString`).
On other models, the 5 rotisserie variants share the same `Program` and only the
level changes.

Through crust, pass the level as `temp_c` (`"temp_c": 3` → `TempSet=30`).

### Lighting

Turns the lamp on; it does **not** set `StartStop` to 1.

### Cleaning / pyrolysis

⚠️ Fixed at 430 °C and **starts as soon as it is selected on the panel**
(`StartStop=1` immediately): do not select it casually. A remote stop works as
long as `DoorLock=0`.

## Side behaviors

- `Program=1` with `Selettore=3` restarts the last program: `Program=1` means
  "start the last context".
- Any other (`Selettore`, `Program`) pair is **silently rejected** (`SUCCESS`, nothing happens).
- When idle the status returns to `Selettore=1`, `Program=1` (off); after the lamp:
  `Selettore=2`, `Program=2`.

## Example

Start "Baking & vegetables" at 170 °C for 45 min through crust:

```sh
mosquitto_pub -h broker -t four/oven/cmnd/start \
  -m '{"selettore":5,"program":24,"temp_c":170,"time_s":2700,"delay_min":0}'
```

Equivalent plaintext frame (see [protocol § 5](../protocol.md#5-writing--http-writejson)):

```
Write=1&Selettore=5&Program=24&TempSet=1700&TimeProgr=2700&DelayStart=0&RecipeId=NULL&RecipeStep=0&StartStop=1
```
