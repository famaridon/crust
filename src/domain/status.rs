//! Oven state: raw module JSON flattened and enriched with the program name (pure).

use crate::domain::programs::program_name;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct OvenStatus {
    pub value: Value,
    pub program_name: Option<&'static str>,
}

/// Flattens the raw module payload: the oven nests everything under
/// `"statusForno"`, but the status topic (and the HA discovery templates)
/// exposes the fields at the JSON root, like any other device. Top-level
/// keys other than `"statusForno"` are preserved after the flattened fields.
fn flatten(value: Value) -> Value {
    let Value::Object(map) = value else {
        return value;
    };
    match map.get("statusForno") {
        Some(Value::Object(inner)) => {
            let mut flat = inner.clone();
            for (k, v) in &map {
                if k != "statusForno" {
                    flat.insert(k.clone(), v.clone());
                }
            }
            Value::Object(flat)
        }
        _ => Value::Object(map),
    }
}

/// Flattens, then adds "ProgramName" if "Program" parses as a u32 and matches
/// a known program (the field can be a number or a string like "7").
pub fn enrich(value: Value) -> OvenStatus {
    let value = flatten(value);
    let raw_program = value.get("Program");
    let parsed = match raw_program {
        Some(Value::Number(n)) => n.as_u64().map(|p| p as u32),
        Some(Value::String(s)) => s.trim().parse::<u32>().ok(),
        _ => None,
    };
    let name = parsed.and_then(program_name);
    let mut value = value;
    if let Some(name) = name {
        if let Value::Object(map) = &mut value {
            map.insert("ProgramName".to_string(), Value::String(name.to_string()));
        }
    }
    OvenStatus {
        value,
        program_name: name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn enriches_numeric_program() {
        let status = enrich(json!({"Program": 7, "TempRead": 21}));
        assert_eq!(status.program_name, Some("Red meats & game"));
        assert_eq!(status.value["ProgramName"], "Red meats & game");
        assert_eq!(status.value["TempRead"], 21);
    }

    #[test]
    fn enriches_string_program() {
        let status = enrich(json!({"Program": "23"}));
        assert_eq!(status.program_name, Some("Pyrolysis"));
        assert_eq!(status.value["ProgramName"], "Pyrolysis");
    }

    #[test]
    fn unknown_program_left_untouched() {
        let status = enrich(json!({"Program": 99}));
        assert_eq!(status.program_name, None);
        assert!(status.value.get("ProgramName").is_none());
    }

    #[test]
    fn missing_or_invalid_program() {
        let status = enrich(json!({"TempRead": 21}));
        assert_eq!(status.program_name, None);
        assert!(status.value.get("ProgramName").is_none());

        let status = enrich(json!({"Program": "abc"}));
        assert_eq!(status.program_name, None);
        assert!(status.value.get("ProgramName").is_none());
    }

    #[test]
    fn non_object_value_is_kept() {
        let status = enrich(json!([1, 2, 3]));
        assert_eq!(status.value, json!([1, 2, 3]));
        assert_eq!(status.program_name, None);
    }

    #[test]
    fn status_forno_is_flattened_to_root() {
        // Real module shape: everything nested under "statusForno".
        let status = enrich(json!({"statusForno": {"TempRead": "240", "Program": "7"}}));
        assert_eq!(status.value["TempRead"], "240");
        assert_eq!(status.value["ProgramName"], "Red meats & game");
        assert_eq!(status.value.get("statusForno"), None);
        assert_eq!(status.program_name, Some("Red meats & game"));
    }

    #[test]
    fn top_level_extras_are_preserved_after_flattening() {
        let status = enrich(json!({"statusForno": {"TempRead": "240"}, "statusDesc": "ok"}));
        assert_eq!(status.value["TempRead"], "240");
        assert_eq!(status.value["statusDesc"], "ok");
    }

    #[test]
    fn already_flat_payload_is_untouched() {
        let status = enrich(json!({"TempRead": 210}));
        assert_eq!(status.value["TempRead"], 210);
    }
}
