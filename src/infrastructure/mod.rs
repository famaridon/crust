//! Infrastructure layer: concrete adapters to the outside world.
//!
//! - `config`: configuration from the environment (injectable source for tests).
//! - `oven_http`: real `OvenGateway` over HTTP (ureq) to the oven.
//! - `mqtt`: `EventSink` via rumqttc + routing of incoming commands.
//! - `discovery`: Home Assistant MQTT discovery payloads.

pub mod arp;
pub mod config;
pub mod discovery;
pub mod mqtt;
pub mod oven_http;
