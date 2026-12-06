//! Bridge configuration: environment variables with defaults.
//!
//! Reading the env is injectable (`from_sources`) so tests run without mutating
//! the real environment variables of the process.

/// Complete bridge configuration.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub oven_host: String,
    /// Optional oven Wi-Fi module MAC (OVEN_MAC). When set, the gateway
    /// re-resolves the oven IP from the kernel ARP table if the module
    /// ignores its DHCP reservation (it has drifted across .11/.105/.110).
    pub oven_mac: Option<String>,
    pub oven_port: u16,
    pub key: String,
    pub mqtt_host: String,
    pub mqtt_port: u16,
    pub mqtt_username: Option<String>,
    pub mqtt_password: Option<String>,
    pub base: String,
    pub device_id: String,
    pub discovery_prefix: String,
    pub poll_secs: u64,
    pub request_gap_secs: u64,
    pub timeout_secs: u64,
    /// Number of retries of a write that failed with a transport error (0 = no retry).
    pub write_retries: u32,
}

impl Config {
    /// Real configuration, from the process environment.
    pub fn from_env() -> Self {
        // Closure (not std::env::var directly) to satisfy the HRTB of from_sources.
        Self::from_sources(|k| std::env::var(k))
    }

    /// Loads the config from an injectable key -> value source.
    /// A missing, empty or unparsable variable falls back to its default.
    pub fn from_sources<E>(get: impl Fn(&str) -> Result<String, E>) -> Self {
        let string = |k: &str, default: &str| -> String {
            match get(k) {
                Ok(v) if !v.trim().is_empty() => v.trim().to_string(),
                _ => default.to_string(),
            }
        };
        let number = |k: &str, default: u64| -> u64 {
            match get(k) {
                Ok(v) => v.trim().parse().unwrap_or(default),
                Err(_) => default,
            }
        };
        let optional = |k: &str| -> Option<String> {
            get(k)
                .ok()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };

        Config {
            oven_host: string("OVEN_HOST", "192.168.2.11"),
            oven_mac: optional("OVEN_MAC").map(|mac| mac.to_ascii_lowercase().replace('-', ":")),
            oven_port: number("OVEN_PORT", 80) as u16,
            key: string("ENCRYPT_KEY", "0000000000000000"),
            mqtt_host: string("MQTT_HOST", "127.0.0.1"),
            mqtt_port: number("MQTT_PORT", 1883) as u16,
            mqtt_username: optional("MQTT_USERNAME"),
            mqtt_password: optional("MQTT_PASSWORD"),
            base: string("MQTT_BASE", "four"),
            device_id: string("DEVICE_ID", "oven"),
            discovery_prefix: string("HA_DISCOVERY_PREFIX", "homeassistant"),
            poll_secs: number("POLL_SECS", 20),
            request_gap_secs: number("REQUEST_GAP_SECS", 15),
            timeout_secs: number("HTTP_TIMEOUT_SECS", 10),
            write_retries: number("WRITE_RETRIES", 2) as u32,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// Test env source: HashMap (missing key = Err, like std::env::var).
    fn source(vars: &[(&str, &str)]) -> impl Fn(&str) -> Result<String, std::env::VarError> {
        let map: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |k: &str| map.get(k).cloned().ok_or(std::env::VarError::NotPresent)
    }

    #[test]
    fn defaults_when_env_empty() {
        let cfg = Config::from_sources(|_| Err(std::env::VarError::NotPresent));
        assert_eq!(cfg.oven_host, "192.168.2.11");
        assert_eq!(cfg.oven_mac, None);
        assert_eq!(cfg.oven_port, 80);
        assert_eq!(cfg.key, "0000000000000000");
        assert_eq!(cfg.mqtt_host, "127.0.0.1");
        assert_eq!(cfg.mqtt_port, 1883);
        assert_eq!(cfg.mqtt_username, None);
        assert_eq!(cfg.mqtt_password, None);
        assert_eq!(cfg.base, "four");
        assert_eq!(cfg.device_id, "oven");
        assert_eq!(cfg.discovery_prefix, "homeassistant");
        assert_eq!(cfg.poll_secs, 20);
        assert_eq!(cfg.request_gap_secs, 15);
        assert_eq!(cfg.timeout_secs, 10);
        assert_eq!(cfg.write_retries, 2);
    }

    #[test]
    fn overrides_are_used() {
        let cfg = Config::from_sources(source(&[
            ("OVEN_HOST", "10.0.0.42"),
            ("OVEN_MAC", "F0-FE-6B-43-57-60"),
            ("OVEN_PORT", "8080"),
            ("ENCRYPT_KEY", "gcnlckfilnhcilie"),
            ("MQTT_HOST", "broker.lan"),
            ("MQTT_PORT", "8883"),
            ("MQTT_USERNAME", "user"),
            ("MQTT_PASSWORD", "secret"),
            ("MQTT_BASE", "cuisine"),
            ("DEVICE_ID", "four1"),
            ("HA_DISCOVERY_PREFIX", "ha"),
            ("POLL_SECS", "5"),
            ("REQUEST_GAP_SECS", "30"),
            ("HTTP_TIMEOUT_SECS", "3"),
            ("WRITE_RETRIES", "4"),
        ]));
        assert_eq!(cfg.oven_host, "10.0.0.42");
        // MAC normalized: lowercase, dashes -> colons.
        assert_eq!(cfg.oven_mac.as_deref(), Some("f0:fe:6b:43:57:60"));
        assert_eq!(cfg.oven_port, 8080);
        assert_eq!(cfg.key, "gcnlckfilnhcilie");
        assert_eq!(cfg.mqtt_host, "broker.lan");
        assert_eq!(cfg.mqtt_port, 8883);
        assert_eq!(cfg.mqtt_username.as_deref(), Some("user"));
        assert_eq!(cfg.mqtt_password.as_deref(), Some("secret"));
        assert_eq!(cfg.base, "cuisine");
        assert_eq!(cfg.device_id, "four1");
        assert_eq!(cfg.discovery_prefix, "ha");
        assert_eq!(cfg.poll_secs, 5);
        assert_eq!(cfg.request_gap_secs, 30);
        assert_eq!(cfg.timeout_secs, 3);
        assert_eq!(cfg.write_retries, 4);
    }

    #[test]
    fn invalid_numbers_fall_back_to_defaults() {
        let cfg = Config::from_sources(source(&[
            ("OVEN_PORT", "not_a_number"),
            ("MQTT_PORT", ""),
            ("POLL_SECS", "-5"),
            ("HTTP_TIMEOUT_SECS", "1.5"),
            ("WRITE_RETRIES", "many"),
        ]));
        assert_eq!(cfg.oven_port, 80);
        assert_eq!(cfg.mqtt_port, 1883);
        assert_eq!(cfg.poll_secs, 20);
        assert_eq!(cfg.timeout_secs, 10);
        assert_eq!(cfg.write_retries, 2);
    }

    #[test]
    fn empty_and_whitespace_values() {
        // Empty value -> default ; value with whitespace -> trimmed.
        let cfg = Config::from_sources(source(&[("OVEN_HOST", "  "), ("DEVICE_ID", " four1 ")]));
        assert_eq!(cfg.oven_host, "192.168.2.11");
        assert_eq!(cfg.device_id, "four1");
    }

    #[test]
    fn credentials_optional_and_independent() {
        let cfg = Config::from_sources(source(&[("MQTT_USERNAME", "user")]));
        assert_eq!(cfg.mqtt_username.as_deref(), Some("user"));
        assert_eq!(cfg.mqtt_password, None);

        let cfg = Config::from_sources(source(&[("MQTT_PASSWORD", "secret")]));
        assert_eq!(cfg.mqtt_username, None);
        assert_eq!(cfg.mqtt_password.as_deref(), Some("secret"));
    }
}
