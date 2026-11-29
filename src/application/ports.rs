//! Application-layer ports (interfaces), implemented by the infrastructure.

use crate::domain::status::OvenStatus;

/// Oven access (implemented for real over HTTP in `infrastructure::oven_http`).
pub trait OvenGateway: Send {
    /// Reads the raw oven state (JSON).
    fn read_status(&self) -> anyhow::Result<serde_json::Value>;
    /// Writes a plaintext query (encryption is the implementation's business)
    /// and returns the raw oven response.
    fn write(&self, query: &str) -> anyhow::Result<String>;
}

/// Result of a write, published as-is on `write_result` (once
/// per command, after success or exhausted retries).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriteResult {
    pub query: String,
    pub response: Option<String>,
    pub error: Option<String>,
    /// Total number of attempts performed for this command (initial + retries).
    pub attempts: u32,
}

/// Event output (implemented for real over MQTT in `infrastructure::mqtt`).
pub trait EventSink: Send {
    fn publish_status(&self, status: &OvenStatus);
    fn publish_write_result(&self, result: &WriteResult);
    fn set_availability(&self, online: bool);
}
