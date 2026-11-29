//! MQTT adapter via rumqttc: `EventSink` to publish the state, plus a listener
//! thread that turns `cmnd/#` messages into `OvenCommand` (mpsc channel,
//! consumed and sequenced by the orchestrator — never any HTTP directly here).

use crate::application::ports::{EventSink, WriteResult};
use crate::domain::commands::OvenCommand;
use crate::domain::status::OvenStatus;
use rumqttc::{Client, Connection, Event, LastWill, MqttOptions, Packet, QoS};
use serde_json::json;
use std::sync::mpsc::Sender;
use std::time::Duration;

/// Topics derived from the MQTT base and the oven identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MqttTopics {
    pub status: String,
    pub avail: String,
    pub write_result: String,
    /// Command prefix, with the trailing `/`: `<base>/<id>/cmnd/`.
    pub cmnd_prefix: String,
}

impl MqttTopics {
    pub fn new(base: &str, device_id: &str) -> Self {
        MqttTopics {
            status: format!("{base}/{device_id}/status"),
            avail: format!("{base}/{device_id}/avail"),
            write_result: format!("{base}/{device_id}/write_result"),
            cmnd_prefix: format!("{base}/{device_id}/cmnd/"),
        }
    }
}

/// MqttOptions per the spec: client-id `crust-<device_id>`, keepalive 30 s,
/// LWT on `<base>/<id>/avail` (offline, retain), credentials if provided.
pub fn build_mqtt_options(
    host: &str,
    port: u16,
    device_id: &str,
    username: Option<&str>,
    password: Option<&str>,
    topics: &MqttTopics,
) -> MqttOptions {
    let mut opts = MqttOptions::new(format!("crust-{device_id}"), host, port);
    opts.set_keep_alive(Duration::from_secs(30));
    opts.set_last_will(LastWill::new(
        topics.avail.clone(),
        "offline",
        QoS::AtLeastOnce,
        true,
    ));
    if let Some(user) = username {
        opts.set_credentials(user.to_owned(), password.unwrap_or_default().to_owned());
    }
    opts
}

/// MQTT publishing + topics of the spec, implementation of `application::ports::EventSink`.
pub struct MqttEventSink {
    client: Client,
    topics: MqttTopics,
}

impl MqttEventSink {
    pub fn new(client: Client, topics: MqttTopics) -> Self {
        MqttEventSink { client, topics }
    }

    pub fn topics(&self) -> &MqttTopics {
        &self.topics
    }

    fn publish(&self, topic: &str, payload: String, retain: bool) {
        if let Err(e) = self
            .client
            .publish(topic, QoS::AtLeastOnce, retain, payload)
        {
            log::warn!("mqtt: could not publish to {topic}: {e}");
        }
    }
}

impl EventSink for MqttEventSink {
    fn publish_status(&self, status: &OvenStatus) {
        self.publish(&self.topics.status, status.value.to_string(), true);
    }

    fn publish_write_result(&self, result: &WriteResult) {
        let payload = match &result.response {
            Some(response) => {
                log::info!(
                    "oven: write OK: query={} response={}",
                    result.query,
                    response
                );
                json!({ "query": result.query, "response": response })
            }
            None => {
                log::warn!(
                    "oven: write KO: query={} error={}",
                    result.query,
                    result.error.clone().unwrap_or_default()
                );
                json!({ "query": result.query, "error": result.error.clone().unwrap_or_default() })
            }
        };
        self.publish(&self.topics.write_result, payload.to_string(), false);
    }

    fn set_availability(&self, online: bool) {
        self.publish(
            &self.topics.avail,
            if online { "online" } else { "offline" }.to_string(),
            true,
        );
    }
}

/// Converts an MQTT `cmnd/...` message into a domain command (pure, tested).
/// `suffix` is the part of the topic after `<base>/<id>/cmnd/`.
/// Returns None for an unknown topic or an invalid payload (to be logged).
pub fn parse_cmnd(suffix: &str, payload: &str) -> Option<OvenCommand> {
    match suffix {
        "start" => parse_start(payload),
        "stop" => Some(OvenCommand::Stop),
        "temp" => payload
            .trim()
            .parse::<f64>()
            .ok()
            .map(|temp_c| OvenCommand::TempSet { temp_c }),
        "raw" => Some(OvenCommand::Raw(payload.trim().to_string())),
        _ => None,
    }
}

fn number_field(value: &serde_json::Value, key: &str) -> Option<u32> {
    let field = value.get(key)?;
    field
        .as_u64()
        .map(|n| n as u32)
        .or_else(|| field.as_str().and_then(|s| s.trim().parse().ok()))
}

fn float_field(value: &serde_json::Value, key: &str) -> Option<f64> {
    let field = value.get(key)?;
    field
        .as_f64()
        .or_else(|| field.as_str().and_then(|s| s.trim().parse().ok()))
}

/// `cmnd/start`: JSON payload {selettore, program, temp_c, time_s, delay_min}
/// (numbers or numeric strings ; temp_c <= 0 or absent = no setpoint).
fn parse_start(payload: &str) -> Option<OvenCommand> {
    let value: serde_json::Value = serde_json::from_str(payload).ok()?;
    if !value.is_object() {
        return None;
    }
    Some(OvenCommand::Start {
        selettore: number_field(&value, "selettore").unwrap_or(0),
        program: number_field(&value, "program").unwrap_or(1),
        temp_c: float_field(&value, "temp_c").filter(|t| *t > 0.0),
        time_s: number_field(&value, "time_s").unwrap_or(0),
        delay_min: number_field(&value, "delay_min").unwrap_or(0),
    })
}

/// MQTT event listener thread: subscribes to `cmnd/#` on ConnAck, then
/// forwards each Publish to the command channel. Invalid payloads
/// are logged (warn) and ignored.
pub fn spawn_command_listener(
    mut connection: Connection,
    client: Client,
    topics: MqttTopics,
    tx: Sender<OvenCommand>,
) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("mqtt-events".to_string())
        .spawn(move || {
            // rumqttc re-emits the connection error in a loop while the broker
            // is unreachable: first occurrence as warn, later ones as debug
            // (otherwise 10 logs/s and idle CPU burn) ; reset on every (re)connection.
            let mut conn_errors: u32 = 0;
            for event in connection.iter() {
                match event {
                    Ok(Event::Incoming(Packet::ConnAck(_))) => {
                        conn_errors = 0;
                        if let Err(e) =
                            client.subscribe(format!("{}#", topics.cmnd_prefix), QoS::AtLeastOnce)
                        {
                            log::error!("mqtt: could not subscribe to cmnd: {e}");
                        }
                    }
                    Ok(Event::Incoming(Packet::Publish(p))) => {
                        let payload = String::from_utf8_lossy(&p.payload);
                        if let Some(suffix) = p.topic.strip_prefix(&topics.cmnd_prefix) {
                            match parse_cmnd(suffix, &payload) {
                                Some(cmd) => {
                                    let _ = tx.send(cmd);
                                }
                                None => {
                                    log::warn!(
                                        "mqtt: invalid cmnd/{suffix} payload, ignored: {payload}"
                                    );
                                }
                            }
                        }
                    }
                    Ok(_) => {}
                    Err(e) => {
                        if conn_errors == 0 {
                            log::warn!("mqtt: could not connect to the broker: {e}");
                        } else {
                            log::debug!("mqtt : {e}");
                        }
                        conn_errors = conn_errors.saturating_add(1);
                        std::thread::sleep(std::time::Duration::from_millis(500));
                    }
                }
            }
        })
        .expect("failed to start the mqtt-events thread")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topics_derived_from_base_and_id() {
        let t = MqttTopics::new("four", "oven");
        assert_eq!(t.status, "four/oven/status");
        assert_eq!(t.avail, "four/oven/avail");
        assert_eq!(t.write_result, "four/oven/write_result");
        assert_eq!(t.cmnd_prefix, "four/oven/cmnd/");
    }

    #[test]
    fn mqtt_options_match_spec() {
        let topics = MqttTopics::new("four", "oven");
        let opts = build_mqtt_options(
            "127.0.0.1",
            1883,
            "oven",
            Some("user"),
            Some("secret"),
            &topics,
        );
        assert_eq!(opts.client_id(), "crust-oven");
        assert_eq!(opts.broker_address(), ("127.0.0.1".to_string(), 1883));
        assert_eq!(opts.keep_alive(), Duration::from_secs(30));
        let will = opts.last_will().expect("LWT configured");
        assert_eq!(will.topic, "four/oven/avail");
        assert_eq!(&will.message[..], b"offline");
        assert!(will.retain);
    }

    #[test]
    fn mqtt_options_without_credentials() {
        let topics = MqttTopics::new("four", "oven");
        let opts = build_mqtt_options("h", 1883, "oven", None, None, &topics);
        assert_eq!(opts.last_will().unwrap().topic, "four/oven/avail");
    }

    #[test]
    fn parse_start_full_json() {
        let cmd = parse_cmnd(
            "start",
            r#"{"selettore":7,"program":8,"temp_c":180,"time_s":3600,"delay_min":15}"#,
        )
        .expect("valid payload");
        assert_eq!(
            cmd,
            OvenCommand::Start {
                selettore: 7,
                program: 8,
                temp_c: Some(180.0),
                time_s: 3600,
                delay_min: 15
            }
        );
    }

    #[test]
    fn parse_start_string_fields_and_defaults() {
        let cmd = parse_cmnd("start", r#"{"selettore":"7","program":"8","time_s":"60"}"#)
            .expect("valid payload");
        assert_eq!(
            cmd,
            OvenCommand::Start {
                selettore: 7,
                program: 8,
                temp_c: None,
                time_s: 60,
                delay_min: 0
            }
        );
    }

    #[test]
    fn parse_start_zero_temp_means_no_setpoint() {
        let cmd = parse_cmnd(
            "start",
            r#"{"selettore":3,"program":23,"temp_c":0,"time_s":60}"#,
        )
        .unwrap();
        assert_eq!(
            cmd,
            OvenCommand::Start {
                selettore: 3,
                program: 23,
                temp_c: None,
                time_s: 60,
                delay_min: 0
            }
        );
    }

    #[test]
    fn parse_start_invalid_json_is_rejected() {
        assert_eq!(parse_cmnd("start", "not json"), None);
        assert_eq!(parse_cmnd("start", "[1,2,3]"), None);
    }

    #[test]
    fn parse_stop_ignores_payload() {
        assert_eq!(parse_cmnd("stop", "1"), Some(OvenCommand::Stop));
        assert_eq!(parse_cmnd("stop", ""), Some(OvenCommand::Stop));
    }

    #[test]
    fn parse_temp_celsius() {
        assert_eq!(
            parse_cmnd("temp", " 200.5 "),
            Some(OvenCommand::TempSet { temp_c: 200.5 })
        );
        assert_eq!(parse_cmnd("temp", "hot"), None);
    }

    #[test]
    fn parse_raw_is_trimmed_passthrough() {
        assert_eq!(
            parse_cmnd("raw", " Selettore=7&StartStop=1 "),
            Some(OvenCommand::Raw("Selettore=7&StartStop=1".to_string()))
        );
    }

    #[test]
    fn unknown_cmnd_suffix_is_rejected() {
        assert_eq!(parse_cmnd("light", "1"), None);
        assert_eq!(parse_cmnd("", "1"), None);
    }
}
