# --- Build stage: compile the release binary ---
FROM rust:1-slim AS build
WORKDIR /build

COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release

# --- Runtime stage: minimal image, binary only ---
FROM debian:stable-slim
COPY --from=build /build/target/release/crust /usr/local/bin/crust

# All communications are outbound (HTTP to the oven, MQTT to the
# broker): nothing to expose.
ENTRYPOINT ["/usr/local/bin/crust"]
