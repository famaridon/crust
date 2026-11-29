//! État du four : JSON brut du module enrichi du nom de programme (pur).

use crate::domain::programs::program_name;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct OvenStatus {
    pub value: Value,
    pub program_name: Option<&'static str>,
}

/// Enrichit le JSON brut : ajoute "ProgramName" si "Program" est parsable en u32
/// et correspond à un programme connu (le champ peut être un nombre ou une chaîne "7").
pub fn enrich(value: Value) -> OvenStatus {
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
        assert_eq!(status.program_name, Some("Viandes rouges gibiers"));
        assert_eq!(status.value["ProgramName"], "Viandes rouges gibiers");
        assert_eq!(status.value["TempRead"], 21);
    }

    #[test]
    fn enriches_string_program() {
        let status = enrich(json!({"Program": "23"}));
        assert_eq!(status.program_name, Some("Pyrolyse"));
        assert_eq!(status.value["ProgramName"], "Pyrolyse");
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
}
