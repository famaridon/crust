//! crust library: domain, application, infrastructure.
//!
//! Lets the layers be compiled/tested independently of the `main.rs` binary
//! (composition root) while the layers are implemented in parallel.

pub mod application;
pub mod domain;
pub mod infrastructure;
