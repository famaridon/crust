---
title: Configuration
description: Environment variables understood by crust.
---

crust is configured with environment variables only.

## Oven

| Variable | Default | Role |
|---|---|---|
| `OVEN_HOST` | `192.168.2.11` | Oven IP address (seed and fallback) |
| `OVEN_MAC` | (none) | MAC address of the oven's Wi-Fi module. When requests fail, crust looks it up in the kernel ARP table to find the oven's new IP. Requires host networking in Docker. The module ignores DHCP reservations. |
| `OVEN_PORT` | `80` | Oven HTTP port |
| `ENCRYPT_KEY` | `0000000000000000` | simply-Fi XOR key programmed into the module |

## MQTT

| Variable | Default | Role |
|---|---|---|
| `MQTT_HOST` | `127.0.0.1` | MQTT broker |
| `MQTT_PORT` | `1883` | Broker port |
| `MQTT_USERNAME` / `MQTT_PASSWORD` | (none) | Optional broker credentials |
| `MQTT_BASE` | `four` | Topic prefix |
| `DEVICE_ID` | `oven` | Oven identifier in topics |
| `HA_DISCOVERY_PREFIX` | `homeassistant` | Home Assistant discovery prefix |

## Timing and robustness

| Variable | Default | Role |
|---|---|---|
| `POLL_SECS` | `20` | Interval between state polls |
| `REQUEST_GAP_SECS` | `15` | Minimum interval between **all** HTTP requests to the oven |
| `HTTP_TIMEOUT_SECS` | `10` | HTTP timeout for oven requests |
| `WRITE_RETRIES` | `2` | Number of retries for a write that hits a transport error (`0` disables retries) |
| `RUST_LOG` | `info` | Log level (`error`, `warn`, `info`, `debug`) |

:::danger
Keep `REQUEST_GAP_SECS` at 15 seconds or more. The oven's Wi-Fi module crashes
when requests come too close together.
:::
