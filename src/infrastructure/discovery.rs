//! Home Assistant MQTT discovery announcements (published with retain).
//!
//! All entities read a single state topic (`<base>/<id>/status`, full
//! JSON of the oven) through `value_template`s, and share the
//! availability topic `<base>/<id>/avail`.

use rumqttc::{Client, QoS};
use serde_json::{json, Value};

pub struct Discovery {
    pub prefix: String,
    pub base: String,
    pub device_id: String,
}

impl Discovery {
    pub fn new(prefix: &str, base: &str, device_id: &str) -> Self {
        Discovery {
            prefix: prefix.to_string(),
            base: base.to_string(),
            device_id: device_id.to_string(),
        }
    }

    /// "device" block shared by all entities (pure, tested).
    ///
    /// Entity and device names below are kept in French on purpose: they are
    /// Home Assistant display labels, and the panel labels of this appliance are
    /// French (see the PROGRAM_NAMES doc comment in src/domain/programs.rs).
    pub fn device(&self) -> Value {
        json!({
            "identifiers": [format!("four_{}", self.device_id)],
            "name": "Four Rosières RFZ7970IN-E",
            "manufacturer": "Rosières (Candy/Haier)",
            "model": "RFZ7970IN-E",
        })
    }

    /// HA config topic for a component ("sensor", "button"...) and an entity.
    pub fn config_topic(&self, component: &str, entity: &str) -> String {
        format!(
            "{}/{}/four_{}/{}/config",
            self.prefix, component, self.device_id, entity
        )
    }

    /// Sensor config payload (pure, tested): state_topic on the status
    /// JSON, value_template, availability_topic, unique_id, device.
    pub fn sensor_payload(&self, entity: &str, name: &str, template: &str, extra: Value) -> Value {
        let mut payload = json!({
            "name": name,
            "state_topic": format!("{}/{}/status", self.base, self.device_id),
            "value_template": template,
            "availability_topic": format!("{}/{}/avail", self.base, self.device_id),
            "unique_id": format!("four_{}_{}", self.device_id, entity),
            "device": self.device(),
        });
        if let (Some(obj), Some(ex)) = (payload.as_object_mut(), extra.as_object()) {
            for (k, v) in ex {
                obj.insert(k.clone(), v.clone());
            }
        }
        payload
    }

    /// Stop button payload (pure, tested).
    pub fn stop_button_payload(&self) -> Value {
        json!({
            "name": "Stop",
            "command_topic": format!("{}/{}/cmnd/stop", self.base, self.device_id),
            "payload_press": "1",
            "availability_topic": format!("{}/{}/avail", self.base, self.device_id),
            "unique_id": format!("four_{}_stop", self.device_id),
            "device": self.device(),
        })
    }

    /// All discovery messages: (config topic, JSON payload).
    /// Pure and tested; publishing with retain lives in `publish_all`.
    pub fn payloads(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        let mut sensor = |entity: &str, name: &str, template: &str, extra: Value| {
            out.push((
                self.config_topic("sensor", entity),
                self.sensor_payload(entity, name, template, extra)
                    .to_string(),
            ));
        };

        sensor(
            "temp_read",
            "Température",
            "{{ (value_json.TempRead | default(0) | float / 10) | round(1) }}",
            json!({"unit_of_measurement": "°C", "device_class": "temperature", "state_class": "measurement"}),
        );
        sensor(
            "temp_set",
            "Consigne",
            "{{ (value_json.TempSet | default(0) | float / 10) | round(1) }}",
            json!({"unit_of_measurement": "°C", "device_class": "temperature", "state_class": "measurement"}),
        );
        sensor(
            "remaining_time",
            "Temps restant",
            "{{ value_json.RemainingTimeProgr | default(0) }}",
            json!({"unit_of_measurement": "s", "device_class": "duration", "state_class": "measurement"}),
        );
        sensor(
            "delay_start",
            "Départ différé",
            "{{ value_json.DelayStart | default(0) }}",
            json!({"unit_of_measurement": "min", "state_class": "measurement"}),
        );
        sensor(
            "program",
            "Programme",
            "{{ value_json.Program | default(0) }}",
            json!({}),
        );
        sensor(
            "program_name",
            "Mode",
            "{{ value_json.ProgramName | default('inconnu') }}",
            json!({}),
        );
        sensor(
            "selettore",
            "Sélecteur",
            "{{ value_json.Selettore | default(0) }}",
            json!({}),
        );
        sensor(
            "start_stop",
            "En fonctionnement",
            "{{ 'on' if value_json.StartStop | default(0) == 1 else 'off' }}",
            json!({}),
        );
        sensor(
            "door_lock",
            "Porte verrouillée",
            "{{ 'on' if value_json.DoorLock | default(0) == 1 else 'off' }}",
            json!({}),
        );
        sensor(
            "wifi_state",
            "État Wi-Fi",
            "{{ value_json.StatoWiFi | default(0) }}",
            json!({}),
        );

        out.push((
            self.config_topic("button", "stop"),
            self.stop_button_payload().to_string(),
        ));
        out
    }

    /// Publishes all entities with retain.
    pub fn publish_all(&self, client: &Client) {
        for (topic, payload) in self.payloads() {
            if let Err(e) = client.publish(&topic, QoS::AtLeastOnce, true, payload) {
                log::warn!("discovery: could not publish to {topic}: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn discovery() -> Discovery {
        Discovery::new("homeassistant", "four", "oven")
    }

    #[test]
    fn device_block_matches_spec() {
        assert_eq!(
            discovery().device(),
            json!({
                "identifiers": ["four_oven"],
                "name": "Four Rosières RFZ7970IN-E",
                "manufacturer": "Rosières (Candy/Haier)",
                "model": "RFZ7970IN-E",
            })
        );
    }

    #[test]
    fn declares_all_entities_from_spec() {
        let payloads = discovery().payloads();
        // 10 sensors + Stop button.
        assert_eq!(payloads.len(), 11);
        let sensors: Vec<&str> = payloads[..10]
            .iter()
            .map(|(t, _)| t.split('/').nth(3).unwrap())
            .collect();
        assert_eq!(
            sensors,
            vec![
                "temp_read",
                "temp_set",
                "remaining_time",
                "delay_start",
                "program",
                "program_name",
                "selettore",
                "start_stop",
                "door_lock",
                "wifi_state"
            ]
        );
        // Button: "button" component.
        assert_eq!(payloads[10].0, "homeassistant/button/four_oven/stop/config");
    }

    #[test]
    fn temp_read_payload_structure() {
        let d = discovery();
        let payload = d.sensor_payload(
            "temp_read",
            "Température",
            "{{ (value_json.TempRead | default(0) | float / 10) | round(1) }}",
            json!({"unit_of_measurement": "°C", "device_class": "temperature", "state_class": "measurement"}),
        );
        assert_eq!(payload["name"], "Température");
        assert_eq!(payload["state_topic"], "four/oven/status");
        assert_eq!(
            payload["value_template"],
            "{{ (value_json.TempRead | default(0) | float / 10) | round(1) }}"
        );
        assert_eq!(payload["availability_topic"], "four/oven/avail");
        assert_eq!(payload["unique_id"], "four_oven_temp_read");
        assert_eq!(payload["unit_of_measurement"], "°C");
        assert_eq!(payload["device_class"], "temperature");
        assert_eq!(payload["device"]["identifiers"][0], "four_oven");
        assert_eq!(payload["device"]["model"], "RFZ7970IN-E");
    }

    #[test]
    fn remaining_time_is_seconds_duration() {
        let d = discovery();
        let (_, payload) = d
            .payloads()
            .into_iter()
            .find(|(t, _)| t.ends_with("/sensor/four_oven/remaining_time/config"))
            .expect("remaining_time sensor");
        let v: Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(v["unit_of_measurement"], "s");
        assert_eq!(v["device_class"], "duration");
        assert_eq!(
            v["value_template"],
            "{{ value_json.RemainingTimeProgr | default(0) }}"
        );
    }

    #[test]
    fn delay_start_is_minutes() {
        let d = discovery();
        let (_, payload) = d
            .payloads()
            .into_iter()
            .find(|(t, _)| t.ends_with("/sensor/four_oven/delay_start/config"))
            .expect("delay_start sensor");
        let v: Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(v["unit_of_measurement"], "min");
    }

    #[test]
    fn boolean_sensors_use_on_off_templates() {
        let d = discovery();
        for entity in ["start_stop", "door_lock"] {
            let (_, payload) = d
                .payloads()
                .into_iter()
                .find(|(t, _)| t.ends_with(&format!("/sensor/four_oven/{entity}/config")))
                .expect(entity);
            let v: Value = serde_json::from_str(&payload).unwrap();
            let template = v["value_template"].as_str().unwrap();
            assert!(
                template.contains("'on'") && template.contains("'off'"),
                "{entity}"
            );
        }
    }

    #[test]
    fn stop_button_payload() {
        let v = discovery().stop_button_payload();
        assert_eq!(v["name"], "Stop");
        assert_eq!(v["command_topic"], "four/oven/cmnd/stop");
        assert_eq!(v["payload_press"], "1");
        assert_eq!(v["availability_topic"], "four/oven/avail");
        assert_eq!(v["unique_id"], "four_oven_stop");
        assert_eq!(v["device"]["identifiers"][0], "four_oven");
    }

    #[test]
    fn all_payloads_are_valid_json_and_share_device() {
        let d = discovery();
        for (topic, payload) in d.payloads() {
            let v: Value =
                serde_json::from_str(&payload).unwrap_or_else(|e| panic!("{topic}: {e}"));
            assert_eq!(v["device"]["identifiers"][0], "four_oven", "{topic}");
            assert!(v["unique_id"].as_str().unwrap().starts_with("four_oven_"));
            assert_eq!(v["availability_topic"], "four/oven/avail");
        }
    }
}
