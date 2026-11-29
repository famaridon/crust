//! Domain layer: simply-Fi codec, oven commands, enriched state, programs.
//!
//! Everything is pure (no I/O) and covered by unit tests with no network/hardware access.

pub mod codec;
pub mod commands;
pub mod programs;
pub mod status;
