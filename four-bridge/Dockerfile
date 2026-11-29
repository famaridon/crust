# --- Étape de build : compilation du binaire release ---
FROM rust:1-slim AS build
WORKDIR /build

COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release

# --- Étape de runtime : image minimale, binaire seul ---
FROM debian:stable-slim
COPY --from=build /build/target/release/four-bridge /usr/local/bin/four-bridge

# Toutes les communications sont sortantes (HTTP vers le four, MQTT vers le
# broker) : rien à exposer.
ENTRYPOINT ["/usr/local/bin/four-bridge"]
