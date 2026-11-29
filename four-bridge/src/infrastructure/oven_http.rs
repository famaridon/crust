//! Accès HTTP réel au four via ureq (implémentation de `application::ports::OvenGateway`).
//!
//! Le module Wi-Fi HF-LPB100 du four est capricieux : un seul `ureq::Agent`
//! est créé et réutilisé, et le séquencement des requêtes (intervalles minimaux)
//! est de la responsabilité de l'orchestrateur, pas de ce passe-plat.

use crate::application::ports::OvenGateway;
use crate::domain::codec;
use anyhow::{Context, Result};
use serde_json::Value;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// Seuil (échecs consécutifs de lecture) à partir duquel le log passe en warn.
const READ_KO_WARN_AFTER: u32 = 3;

/// Passe-plat HTTP vers l'API simply-Fi du four.
pub struct OvenHttpGateway {
    agent: ureq::Agent,
    host: String,
    port: u16,
    key: Vec<u8>,
    /// Échecs consécutifs de lecture (pour échelonner le log read KO) ;
    /// compteur local de logging, sans effet sur la logique métier.
    read_failures: AtomicU32,
    #[allow(dead_code)]
    timeout_secs: u64,
}

impl OvenHttpGateway {
    /// Un seul Agent, timeout global, réutilisé pour toutes les requêtes.
    pub fn new(host: impl Into<String>, port: u16, key: &str, timeout_secs: u64) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(timeout_secs))
            .build();
        OvenHttpGateway {
            agent,
            host: host.into(),
            port,
            key: key.as_bytes().to_vec(),
            read_failures: AtomicU32::new(0),
            timeout_secs,
        }
    }

    /// URL de lecture (pur, testable).
    pub fn read_url(host: &str, port: u16) -> String {
        format!("http://{host}:{port}/http-read.json?encrypted=1")
    }

    /// URL d'écriture avec la query chiffrée en hex (pur, testable).
    pub fn write_url(host: &str, port: u16, encrypted_hex: &str) -> String {
        format!("http://{host}:{port}/http-write.json?encrypted=1&data={encrypted_hex}")
    }

    /// Corps de http-read -> JSON : octets utiles, déchiffrés XOR si hex,
    /// puis parsés (pur, testable).
    pub fn decode_read_body(body: &str, key: &[u8]) -> Result<Value> {
        let bytes = codec::parse_body_to_bytes(body)?;
        // Si le corps est déjà du JSON clair on le garde tel quel, sinon on déchiffre.
        let plain = if bytes.starts_with(b"{") || bytes.starts_with(b"[") {
            bytes
        } else {
            codec::xor_cipher(&bytes, key)
        };
        serde_json::from_slice(&plain).context("réponse du four illisible (JSON invalide)")
    }

    /// Corps de http-write -> réponse brute du four, nettoyée (pur, testable).
    pub fn decode_write_body(body: &str) -> Result<String> {
        let bytes = codec::parse_body_to_bytes(body)?;
        Ok(String::from_utf8_lossy(&bytes).trim().to_string())
    }

    fn fetch_body(&self, url: &str, what: &str) -> Result<String> {
        let response = self
            .agent
            .get(url)
            .call()
            .with_context(|| format!("{what} : requête vers {url}"))?;
        response
            .into_string()
            .with_context(|| format!("{what} : corps non UTF-8"))
    }
}

impl OvenGateway for OvenHttpGateway {
    /// GET /http-read.json?encrypted=1 -> JSON de l'état du four.
    fn read_status(&self) -> Result<Value> {
        let url = Self::read_url(&self.host, self.port);
        match Self::decode_read_body(&self.fetch_body(&url, "http-read")?, &self.key) {
            Ok(value) => {
                if self.read_failures.swap(0, Ordering::Relaxed) > 0 {
                    log::info!("four : read OK, le four répond de nouveau");
                }
                Ok(value)
            }
            Err(e) => {
                let n = self.read_failures.fetch_add(1, Ordering::Relaxed) + 1;
                if n >= READ_KO_WARN_AFTER {
                    log::warn!("four : read KO ({n}e échec consécutif) : {e:#}");
                } else {
                    log::debug!("four : read KO ({n}e échec consécutif) : {e:#}");
                }
                Err(e)
            }
        }
    }

    /// GET /http-write.json?encrypted=1&data=<hex> -> réponse brute (string trim).
    fn write(&self, query: &str) -> Result<String> {
        let hex = codec::encrypt_hex(query, &self.key);
        let url = Self::write_url(&self.host, self.port, &hex);
        let body = self.fetch_body(&url, "http-write")?;
        Self::decode_write_body(&body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Notre four : clé "0000000000000000" (XOR avec '0' par octet).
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
        // La query chiffrée doit être en hexadécimal majuscule.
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
        // Corps réel : hex XORé de l'état JSON -> déchiffré avec la clé.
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
