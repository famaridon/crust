//! Application layer: bridge use cases (periodic poll + command execution).
//!
//! Time is injected (`now: Instant`): no sleep, no `Instant::now()` here;
//! the real loop and the delays stay in `main.rs`.

pub mod orchestrator;
pub mod ports;
