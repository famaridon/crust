//! Real HTTP access to the oven via ureq (implementation of `application::ports::OvenGateway`).
//!
//! The oven's HF-LPB100 Wi-Fi module is finicky: a single `ureq::Agent`
//! is created and reused, and request sequencing (minimum intervals)
//! is the orchestrator's responsibility, not this pass-through's.

use crate::application::ports::OvenGateway;
use crate::domain::codec;
use crate::infrastructure::arp::ArpResolver;
use anyhow::{Context, Result};
use serde_json::Value;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::RwLock;
use std::time::Duration;

/// Threshold (consecutive read failures) from which the log escalates to warn.
const READ_KO_WARN_AFTER: u32 = 3;

/// HTTP pass-through to the oven's simply-Fi API.
pub struct OvenHttpGateway {
    agent: ureq::Agent,
    /// Oven host (IP), mutable: re-resolved by MAC when the module drifts
    /// across the subnet despite its DHCP reservation.
    host: RwLock<String>,
    port: u16,
    key: Vec<u8>,
    /// MAC-based resolver (present only when OVEN_MAC is configured).
    resolver: Option<ArpResolver>,
    /// Consecutive read failures (to grade the read KO log);
    /// local logging counter, with no effect on business logic.
    read_failures: AtomicU32,
    #[allow(dead_code)]
    timeout_secs: u64,
}

impl OvenHttpGateway {
    /// A single Agent, global timeout, reused for all requests.
    pub fn new(host: impl Into<String>, port: u16, key: &str, timeout_secs: u64) -> Self {
        Self::with_resolver(host, port, key, timeout_secs, None)
    }

    /// Same, with a MAC resolver: on transport error the oven IP is
    /// re-resolved from the kernel ARP table before the orchestrator's retry.
    pub fn with_resolver(
        host: impl Into<String>,
        port: u16,
        key: &str,
        timeout_secs: u64,
        resolver: Option<ArpResolver>,
    ) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(timeout_secs))
            .build();
        OvenHttpGateway {
            agent,
            host: RwLock::new(host.into()),
            port,
            key: key.as_bytes().to_vec(),
            resolver,
            read_failures: AtomicU32::new(0),
            timeout_secs,
        }
    }

    /// Read URL (pure, testable).
    pub fn read_url(host: &str, port: u16) -> String {
        format!("http://{host}:{port}/http-read.json?encrypted=1")
    }

    /// Write URL with the query encrypted as hex (pure, testable).
    pub fn write_url(host: &str, port: u16, encrypted_hex: &str) -> String {
        format!("http://{host}:{port}/http-write.json?encrypted=1&data={encrypted_hex}")
    }

    /// http-read body -> JSON: useful bytes, XOR-decrypted if hex,
    /// then parsed (pure, testable).
    pub fn decode_read_body(body: &str, key: &[u8]) -> Result<Value> {
        let bytes = codec::parse_body_to_bytes(body)?;
        // If the body is already plain JSON keep it as-is, otherwise decrypt.
        let plain = if bytes.starts_with(b"{") || bytes.starts_with(b"[") {
            bytes
        } else {
            codec::xor_cipher(&bytes, key)
        };
        serde_json::from_slice(&plain).context("unreadable oven response (invalid JSON)")
    }

    /// http-write body -> raw oven response, trimmed (pure, testable).
    pub fn decode_write_body(body: &str) -> Result<String> {
        let bytes = codec::parse_body_to_bytes(body)?;
        Ok(String::from_utf8_lossy(&bytes).trim().to_string())
    }

    fn fetch_body(&self, url: &str, what: &str) -> Result<String> {
        let response = self
            .agent
            .get(url)
            .call()
            .with_context(|| format!("{what}: request to {url}"))
            .inspect_err(|_| self.relocate())?;
        response
            .into_string()
            .with_context(|| format!("{what}: body is not UTF-8"))
    }

    /// Re-resolves the oven IP from its MAC after a transport error (the
    /// module drifts across the subnet at each reconnection). A failure here
    /// never masks the original error: the orchestrator's retry just reuses
    /// the best-known host.
    fn relocate(&self) {
        let Some(resolver) = &self.resolver else {
            return;
        };
        if let Some(ip) = resolver.refresh() {
            let mut host = self.host.write().expect("oven host lock poisoned");
            if *host != ip {
                log::info!("oven: host moved from {host} to {ip} (MAC match)");
                *host = ip;
            }
        }
    }

    fn current_host(&self) -> String {
        self.host.read().expect("oven host lock poisoned").clone()
    }
}

impl OvenGateway for OvenHttpGateway {
    /// GET /http-read.json?encrypted=1 -> JSON of the oven state.
    fn read_status(&self) -> Result<Value> {
        let url = Self::read_url(&self.current_host(), self.port);
        match Self::decode_read_body(&self.fetch_body(&url, "http-read")?, &self.key) {
            Ok(value) => {
                if self.read_failures.swap(0, Ordering::Relaxed) > 0 {
                    log::info!("oven: read OK, the oven responds again");
                }
                Ok(value)
            }
            Err(e) => {
                let n = self.read_failures.fetch_add(1, Ordering::Relaxed) + 1;
                if n >= READ_KO_WARN_AFTER {
                    log::warn!("oven: read KO (consecutive failure #{n}): {e:#}");
                } else {
                    log::debug!("oven: read KO (consecutive failure #{n}): {e:#}");
                }
                Err(e)
            }
        }
    }

    /// GET /http-write.json?encrypted=1&data=<hex> -> raw response (trimmed string).
    fn write(&self, query: &str) -> Result<String> {
        let hex = codec::encrypt_hex(query, &self.key);
        let url = Self::write_url(&self.current_host(), self.port, &hex);
        let body = self.fetch_body(&url, "http-write")?;
        Self::decode_write_body(&body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Our oven: key "0000000000000000" (XOR with '0' per byte).
    const KEY: &[u8] = b"0000000000000000";

    #[test]
    fn read_url_format() {
        assert_eq!(
            OvenHttpGateway::read_url("192.168.2.11", 80),
            "http://192.168.2.11:80/http-read.json?encrypted=1"
        );
    }

    #[test]
    fn write_url_contains_encrypted_data() {
        let hex = codec::encrypt_hex("Write=1&StartStop=0", KEY);
        let url = OvenHttpGateway::write_url("192.168.2.11", 80, &hex);
        assert_eq!(
            url,
            format!("http://192.168.2.11:80/http-write.json?encrypted=1&data={hex}")
        );
        // The encrypted query must be uppercase hexadecimal.
        assert!(hex
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase()));
    }

    #[test]
    fn decode_read_plain_json() {
        let v = OvenHttpGateway::decode_read_body(r#"{"TempRead":210}"#, KEY).unwrap();
        assert_eq!(v["TempRead"], 210);
    }

    #[test]
    fn decode_read_encrypted_hex() {
        // Real body: XORed hex of the JSON state -> decrypted with the key.
        let plain = r#"{"TempRead":210,"TempSet":1800,"Program":"7"}"#;
        let body = codec::encrypt_hex(plain, KEY);
        let v = OvenHttpGateway::decode_read_body(&body, KEY).unwrap();
        assert_eq!(v["TempRead"], 210);
        assert_eq!(v["TempSet"], 1800);
        assert_eq!(v["Program"], "7");
    }

    #[test]
    fn decode_read_encrypted_hex_with_junk() {
        let plain = r#"{"status":1}"#;
        let body = format!("\u{0} {} \n", codec::encrypt_hex(plain, KEY));
        let v = OvenHttpGateway::decode_read_body(&body, KEY).unwrap();
        assert_eq!(v["status"], 1);
    }

    #[test]
    fn decode_read_garbage_is_an_error() {
        assert!(OvenHttpGateway::decode_read_body("!!!", KEY).is_err());
    }

    #[test]
    fn decode_write_trims_response() {
        assert_eq!(
            OvenHttpGateway::decode_write_body("\u{0} 4F4B \n").unwrap(),
            "OK"
        );
        assert_eq!(
            OvenHttpGateway::decode_write_body("  4F4B  ").unwrap(),
            "OK"
        );
    }

    #[test]
    fn decode_write_plain_json_passthrough() {
        assert_eq!(
            OvenHttpGateway::decode_write_body(r#"{"ack":1}"#).unwrap(),
            r#"{"ack":1}"#
        );
    }
}
