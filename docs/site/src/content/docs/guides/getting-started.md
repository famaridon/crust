---
title: Getting started
description: Prerequisites, deployment options and first checks.
---

crust is a bridge between the oven's local HTTP API and an MQTT broker. It
polls the oven state, publishes it as JSON, and turns MQTT commands into
encrypted simply-Fi write frames.

## Prerequisites

- The oven is **joined to your Wi-Fi**. If its cloud pairing is gone, you can
  provision it locally (see
  [Wi-Fi provisioning](/crust/protocol/#3-wi-fi-provisioning-local-no-app-or-cloud)).
  Provisioning with `ENCRYPT_KEY=0000000000000000` is recommended.
- An MQTT broker, such as Mosquitto. Home Assistant is optional.
- The oven's IP address. Also note its MAC address if your router ignores
  DHCP reservations.

## Deploy

crust is a single process that must run on an always-on machine that can reach
the oven (and, for `OVEN_MAC`, sits on the same network segment):

- [Docker](/crust/guides/deploy/docker/): prebuilt multi-arch image, for a home
  server or NAS;
- [Raspberry Pi (Alpine)](/crust/guides/deploy/raspberry-pi/): static binary and
  OpenRC service, for a small dedicated board.

To run it from source during development:

```sh
MQTT_HOST=192.168.2.2 OVEN_HOST=192.168.2.11 cargo run --release
```

## Check that it works

```sh
mosquitto_sub -h <broker> -t 'four/oven/#' -v
```

You should see `four/oven/avail online`, then a JSON `four/oven/status` message
every `POLL_SECS` seconds. The oven entities appear in Home Assistant
automatically. See [Home Assistant & MQTT](/crust/guides/home-assistant/).

## Logs

Logs are structured and leveled, printed on stderr, and controlled by
`RUST_LOG`. The default is `info`.

```sh
RUST_LOG=debug cargo run          # full debugging
RUST_LOG=crust=debug cargo run    # this crate only
RUST_LOG=error cargo run          # errors only
```

## Protocol warnings

:::caution[Be gentle with the oven]
- **Do not lower `REQUEST_GAP_SECS`.** The HF-LPB100 Wi-Fi module stops
  responding when requests come too close together. crust sends every request,
  polls and commands alike, through a single serialized queue.
- **`SUCCESS` does not mean the command was applied.** The oven sometimes
  answers `SUCCESS` and does nothing, for example when the door is open or a
  pyrolysis cycle is running. crust re-polls right after each write, so check
  the `status` topic.
- **Writes are retried only on transport errors.** Once the oven sends any
  response, even `BAD REQUEST`, crust does not retry the write. This prevents
  starting a cooking cycle twice.
- If the module locks up (connection refused or empty responses), cut the
  oven's power for 30 seconds.
:::
