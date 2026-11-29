//! Couche infrastructure : adaptateurs concrets vers le monde extérieur.
//!
//! - `config` : configuration depuis l'environnement (source injectable pour les tests).
//! - `oven_http` : `OvenGateway` réel via HTTP (ureq) vers le four.
//! - `mqtt` : `EventSink` via rumqttc + acheminement des commandes entrantes.
//! - `discovery` : payloads MQTT discovery Home Assistant.

pub mod config;
pub mod discovery;
pub mod mqtt;
pub mod oven_http;
