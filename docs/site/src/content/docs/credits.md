---
title: Sources & credits
description: Where the protocol knowledge behind crust comes from.
---

crust builds on years of public work by the Candy / Hoover / Rosières
community. This page lists, for each piece of protocol knowledge, where it
came from and what this project added.

## Who found what

| Topic | Source | Contribution |
|---|---|---|
| Local HTTP API (`/http-read.json`, `/http-write.json`, `encrypted=1`) | [HA forum thread 136543](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543) | Community discovery of the local API, starting from a Candy dishwasher (2019) |
| XOR encryption of `data=<hex>` | [Post #112](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/112) by dzamlo; [post #114](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/114) (16-char key) | Payload is the hex of the query string XORed with the appliance key |
| Key recovery (known-plaintext attack) | [MelvinGr/CandySimplyFi-tool](https://github.com/MelvinGr/CandySimplyFi-tool) | Original `getkey` / read tool, ported to Python later |
| Diagnostic CLI `tools/simplyfi.py` | [bigmoby/home-assistant-candy](https://github.com/bigmoby/home-assistant-candy) | v2.1.0, vendored in this repo |
| Local Wi-Fi provisioning (`http-config.json`, SoftAP-derived key) | [auanasgheps/home-assistant-candy](https://github.com/auanasgheps/home-assistant-candy/tree/appliance-manager), `appliance-manager` branch | `provision-softap`, built from the decompiled app (`CandySecurityUtility.calculateEncriptionKeyForConf`) |
| Oven write frame grammar (`Selettore`, `Program`, `TimeProgr`, `RecipeId`, `RecipeStep`, `StartStop`) | [Post #195](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/195) and [post #266](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/266) by Craig_McGowan | Frames sniffed from the official app |
| Failed `TempSet` attempts, plaintext writes rejected | [Post #114](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/114), [#118](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/118), [#139](https://community.home-assistant.io/t/dishwasher-candy-simply-fi-cdi-6015-wifi/136543/139) | Documented the dead ends |
| Status fields of other ovens | [ofalvai/home-assistant-candy](https://github.com/ofalvai/home-assistant-candy): issues [#9](https://github.com/ofalvai/home-assistant-candy/issues/9), [#35](https://github.com/ofalvai/home-assistant-candy/issues/35), [#309](https://github.com/ofalvai/home-assistant-candy/issues/309), [discussion #279](https://github.com/ofalvai/home-assistant-candy/discussions/279) | Read-only integration and public status dumps |
| Field names per appliance family | [dandwhelan/candy-hoover-local](https://github.com/dandwhelan/candy-hoover-local) | `PROTOCOL.md`, `extract_programs.py` |
| Write field list, `TimeProgr` unit branches, program database | Rosières E-Picurien APK v2.9.1, a rebrand of [Candy simply-Fi](https://play.google.com/store/apps/details?id=it.candy.simplyfi) | Decompiled (`CandyOvenCommand.getParameterString`, `candy_database.sql`) |

## What this project added

These results were obtained on a Rosières RFZ7970IN-E and are documented in
the [protocol reference](/crust/protocol/), the [validation log](/crust/protocol/validation-log/) and the
[reverse-engineering notes](/crust/protocol/reverse-engineering/):

- the `ENCRYPT_KEY=0000000000000000` provisioning trick (responses become XOR `0x30`);
- custom `TempSet` writes, including the latched value while idle;
- `DelayStart` (minutes) and `TimeProgr` (seconds on this firmware);
- the complete `Selettore` / `Program` map of the 11 control-panel modes of the
  [RFZ7970IN-E](/crust/models/rfz7970in-e/),
  captured from the panel ([raw log](https://github.com/famaridon/crust/blob/main/docs/capture_mapping.log));
- the request pacing and "`SUCCESS` is not applied" rules used by the bridge.

Thanks to everyone above. If you find an attribution that is missing or wrong,
please [open an issue](https://github.com/famaridon/crust/issues).
