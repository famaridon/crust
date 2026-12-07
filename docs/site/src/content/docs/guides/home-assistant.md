---
title: Home Assistant & MQTT
description: MQTT topics, commands and Home Assistant discovery entities exposed by crust.
---

## Topics

With the defaults, `MQTT_BASE=four` and `DEVICE_ID=oven`:

| Topic | Direction | Content |
|---|---|---|
| `four/oven/status` | bridge → HA | Full JSON state of the oven (retained), with an added `ProgramName` field |
| `four/oven/avail` | bridge → HA | `online` / `offline` (retained; the last will message is `offline`) |
| `four/oven/write_result` | bridge → HA | Result of the last write: `{"query": ..., "response": ...}` or `{"query": ..., "error": ...}` |
| `four/oven/cmnd/start` | HA → bridge | JSON `{"selettore": 3, "program": 7, "temp_c": 180, "time_s": 3600, "delay_min": 0}` |
| `four/oven/cmnd/stop` | HA → bridge | Stops the oven (payload ignored) |
| `four/oven/cmnd/temp` | HA → bridge | Temperature setpoint in °C, for example `200` |
| `four/oven/cmnd/raw` | HA → bridge | Plaintext query sent to the oven as-is (advanced) |

## Commands

```sh
# Start "Red meats & game" (selector 3, program 7) at 180 °C for 1 h, no delayed start
mosquitto_pub -h broker -t four/oven/cmnd/start \
  -m '{"selettore":3,"program":7,"temp_c":180,"time_s":3600,"delay_min":0}'

# Stop
mosquitto_pub -h broker -t four/oven/cmnd/stop -m 1

# Change the setpoint
mosquitto_pub -h broker -t four/oven/cmnd/temp -m 200

# Raw query (advanced)
mosquitto_pub -h broker -t four/oven/cmnd/raw -m 'Write=1&StartStop=0'
```

The `selettore` and `program` values depend on the oven model: see
[Oven models](/crust/models/). For the grill and rotisserie modes, `temp_c` is a
level (1-5), not a temperature.

## Discovery entities

crust publishes its discovery messages under the `homeassistant` prefix
(`HA_DISCOVERY_PREFIX`). They describe one device, `Four Rosières RFZ7970IN-E`,
with the identifier `four_oven`:

- **Sensors**
  - `temp_read`: temperature (°C)
  - `temp_set`: setpoint (°C)
  - `remaining_time`: remaining time (s)
  - `delay_start`: delayed start (min)
  - `program`
  - `program_name`: mode
  - `selettore`: selector
  - `start_stop`: running (on/off)
  - `door_lock`: door locked (on/off)
  - `wifi_state`: Wi-Fi state
- **Button**
  - `stop`

All entities read the JSON published on `four/oven/status` through a
`value_template`. They all use `four/oven/avail` as their availability topic.
