//! Adaptateur MQTT via rumqttc : `EventSink` pour publier l'état, et un thread
//! d'écoute qui transforme les messages `cmnd/#` en `OvenCommand` (canal mpsc,
//! consommé et séquencé par l'orchestrateur — jamais de HTTP directement ici).

use crate::application::ports::{EventSink, WriteResult};
use crate::domain::commands::OvenCommand;
use crate::domain::status::OvenStatus;
use rumqttc::{Client, Connection, Event, LastWill, MqttOptions, Packet, QoS};
use serde_json::json;
use std::sync::mpsc::Sender;
use std::time::Duration;

/// Topics dérivés de la base MQTT et de l'identifiant du four.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MqttTopics {
    pub status: String,
    pub avail: String,
    pub write_result: String,
    /// Préfixe des commandes, avec le `/` final : `<base>/<id>/cmnd/`.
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

/// MqttOptions selon la spec : client-id `four-bridge-<device_id>`, keepalive 30 s,
/// LWT sur `<base>/<id>/avail` (offline, retain), identifiants si fournis.
pub fn build_mqtt_options(
    host: &str,
    port: u16,
    device_id: &str,
    username: Option<&str>,
    password: Option<&str>,
    topics: &MqttTopics,
) -> MqttOptions {
    let mut opts = MqttOptions::new(format!("four-bridge-{device_id}"), host, port);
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

/// Publication MQTT + topics de la spec, implémentation de `application::ports::EventSink`.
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
            log::warn!("mqtt : publication sur {topic} impossible : {e}");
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
                    "four : write OK : query={} réponse={}",
                    result.query,
                    response
                );
                json!({ "query": result.query, "response": response })
            }
            None => {
                log::warn!(
                    "four : write KO : query={} erreur={}",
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

/// Convertit un message MQTT `cmnd/...` en commande du domaine (pur, testé).
/// `suffix` est la partie du topic après `<base>/<id>/cmnd/`.
/// Retourne None pour un topic inconnu ou un payload invalide (à logger).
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

/// `cmnd/start` : payload JSON {selettore, program, temp_c, time_s, delay_min}
/// (nombres ou chaînes numériques ; temp_c <= 0 ou absent = pas de consigne).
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

/// Thread d'écoute des événements MQTT : abonnement `cmnd/#` au ConnAck, puis
/// transmission de chaque Publish vers le canal de commandes. Les payloads
/// invalides sont loggés (warn) et ignorés.
pub fn spawn_command_listener(
    mut connection: Connection,
    client: Client,
    topics: MqttTopics,
    tx: Sender<OvenCommand>,
) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("mqtt-events".to_string())
        .spawn(move || {
            // rumqttc réémet l'erreur de connexion en boucle tant que le broker
            // est injoignable : première occurrence en warn, suivantes en debug
            // (sinon 10 logs/s et CPU à vide) ; remise à zéro à chaque (re)connexion.
            let mut conn_errors: u32 = 0;
            for event in connection.iter() {
                match event {
                    Ok(Event::Incoming(Packet::ConnAck(_))) => {
                        conn_errors = 0;
                        if let Err(e) =
                            client.subscribe(format!("{}#", topics.cmnd_prefix), QoS::AtLeastOnce)
                        {
                            log::error!("mqtt : abonnement cmnd impossible : {e}");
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
                                        "mqtt : payload cmnd/{suffix} invalide, ignoré : {payload}"
                                    );
                                }
                            }
                        }
                    }
                    Ok(_) => {}
                    Err(e) => {
                        if conn_errors == 0 {
                            log::warn!("mqtt : connexion au broker impossible : {e}");
                        } else {
                            log::debug!("mqtt : {e}");
                        }
                        conn_errors = conn_errors.saturating_add(1);
                        std::thread::sleep(std::time::Duration::from_millis(500));
                    }
                }
            }
        })
        .expect("démarrage du thread mqtt-events")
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
        assert_eq!(opts.client_id(), "four-bridge-oven");
        assert_eq!(opts.broker_address(), ("127.0.0.1".to_string(), 1883));
        assert_eq!(opts.keep_alive(), Duration::from_secs(30));
        let will = opts.last_will().expect("LWT configuré");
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
        .expect("payload valide");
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
            .expect("payload valide");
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
    fn parse_start_zero_temp_means_no_consigne() {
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
        assert_eq!(parse_cmnd("start", "pas du json"), None);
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
        assert_eq!(parse_cmnd("temp", "chaud"), None);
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
