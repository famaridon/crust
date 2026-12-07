---
title: Docker
description: Run crust with Docker Compose, from the prebuilt image or from source.
sidebar: { order: 1 }
---

Every release publishes a multi-arch image (`linux/amd64`, `linux/arm64`) to
`ghcr.io/famaridon/crust`. Tags for a `v1.2.3` release: `1.2.3`, `1.2`, `1`,
`sha-<commit>`, and `latest` on published releases.

## Compose file

```yaml title="compose.yml"
services:
  crust:
    image: ghcr.io/famaridon/crust:latest
    container_name: crust
    restart: unless-stopped
    # Host network: required for OVEN_MAC (reads the host's ARP table).
    network_mode: host
    environment:
      OVEN_HOST: "192.168.2.11"
      OVEN_MAC: "F0:FE:6B:xx:xx:xx"   # optional, see below
      ENCRYPT_KEY: "0000000000000000"
      MQTT_HOST: "192.168.1.23"
      MQTT_PORT: "1883"
      # MQTT_USERNAME: "crust"
      # MQTT_PASSWORD: "..."
      # Do not lower REQUEST_GAP_SECS: the oven's Wi-Fi module is fragile.
      POLL_SECS: "20"
      REQUEST_GAP_SECS: "15"
      RUST_LOG: "info"
    logging:
      driver: json-file
      options:
        max-size: "10m"
        max-file: "3"
```

All variables are described in [Configuration](/crust/guides/configuration/).

```sh
docker compose up -d
docker compose logs -f crust
```

## Network

crust only opens **outbound** connections (HTTP to the oven, TCP to the
broker): no port to publish.

- **`network_mode: host`** is required if you set `OVEN_MAC`: the oven's module
  ignores DHCP reservations, and crust finds its new IP in the kernel ARP table,
  which a bridged container cannot see. The Docker host must then be on the
  **same network segment as the oven**.
- Without `OVEN_MAC`, the default bridge network works too, as long as the
  container can reach the oven and the broker.

## Build from source

The repository's `docker-compose.yml` builds the image locally instead of
pulling it:

```sh
git clone https://github.com/famaridon/crust.git
cd crust
# edit the environment block of docker-compose.yml first
docker compose up -d --build
```

## Update

```sh
docker compose pull
docker compose up -d
```
