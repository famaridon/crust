# Oven models

The simply-Fi protocol (encryption, endpoints, frame grammar) is shared by the
whole Candy / Hoover / Rosières family, but the **program codes are not**: each
model and firmware has its own `Selettore` / `Program` pairs. A pair the firmware
does not know is silently ignored (`SUCCESS`, nothing happens).

## Supported models

| Model | Brand | Program map |
|---|---|---|
| [RFZ7970IN-E](RFZ7970IN-E.md) | Rosières | ✅ complete (11 modes) |

crust's Home Assistant labels (`ProgramName`) currently follow the RFZ7970IN-E map
(`src/domain/programs.rs`). Other models still work for reading and for raw
commands, but `ProgramName` may be wrong or missing.

## Why codes differ between models

- `Selettore` is the **physical position** of the mode on the control panel. It
  is consistent from one model to another only in its principle, not in its values.
- `Program` is an **internal code assigned by the cloud**. The full catalog (ECO,
  PIZZA, MEAT, FISH, VEGETABLES, PAELLA, MASTERBAKE, MULTILEVEL, SUPERGRILL,
  HYDROEASY, LEAVENING, LOW_TEMPERATURE_COOKING, COOK_LIGHT, rotisserie 1-5, and a
  diagnostic mode `OV_PROG_CALIBRATION`) is **downloaded from the cloud at pairing
  time**. The codes are specific to each model and are not in the app.
- With the cloud gone, the only reachable modes are those printed on the
  control panel.

## Other known tables (not validated on hardware by this project)

These tables are kept for comparison. Both were **rejected** by the
RFZ7970IN-E firmware.

**Candy FCP602XE0** (community reference):

| Selettore | Program | Mode |
|---|---|---|
| 0 | 1 | Idle |
| 1 | 2 | Lamp |
| 2 | 3 | Defrost |
| 3 | 7 | Convection |
| 4 | 17 | Cook Light |
| 5 | 5 | Sole |
| 6 | 6 | Conventional |
| 7 | 8 | Grill |
| 8 | 18 | Pizza |

**Rosières E-Picurien APK v2.9.1** (`assets/candy_database.sql`, local fallback database of the app):

| Selettore | Program | Mode |
|---|---|---|
| 2 | 9 | Defrost |
| 3 | 14 | Keep warm |
| 4 | 4 | Natural convection |
| 5 | 6 | Fan-assisted |
| 6 | 3 | Sole + fan |
| 7 | 11 | Grill |
| 8 | 13 | Rotisserie |
| 9 | 10 | Pyrolysis |

## Adding a model

The reliable way to get a model's codes is to **capture them from the control
panel**: put the oven in **Read** mode, run `docs/scripts/sel_probe.sh`, then
start each mode from the panel for 20-30 s. It is risk-free and takes about 15
minutes. The full procedure is in
[Reverse engineering § 4.2](../REVERSE-ENGINEERING.md#42-the-decisive-method-capture-from-the-control-panel-zero-risk-15-min-ground-truth).

Then validate each pair remotely (§ 4.3) and open a pull request adding a
`docs/models/<MODEL>.md` page with the same layout as
[RFZ7970IN-E](RFZ7970IN-E.md), plus the raw capture log.
