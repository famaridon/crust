//! Commandes du four et construction des queries HTTP (pur).

#[derive(Debug, Clone, PartialEq)]
pub enum OvenCommand {
    Start {
        selettore: u32,
        program: u32,
        temp_c: Option<f64>,
        time_s: u32,
        delay_min: u32,
    },
    Stop,
    TempSet {
        temp_c: f64,
    },
    Raw(String),
}

/// Construit la query claire à envoyer au four (sera chiffrée par le codec côté infra).
pub fn build_query(cmd: &OvenCommand) -> String {
    match cmd {
        OvenCommand::Start {
            selettore,
            program,
            temp_c,
            time_s,
            delay_min,
        } => {
            // TempSet en dixièmes de °C ; None/0 -> 0 (le four choisira son défaut).
            let tenths = temp_c.map(|t| (t * 10.0).round() as i64).unwrap_or(0);
            format!(
                "Write=1&Selettore={selettore}&Program={program}&TempSet={tenths}&TimeProgr={time_s}&DelayStart={delay_min}&RecipeId=NULL&RecipeStep=0&StartStop=1"
            )
        }
        OvenCommand::Stop => "Write=1&StartStop=0".to_string(),
        OvenCommand::TempSet { temp_c } => {
            let tenths = (temp_c * 10.0).round();
            format!("Write=1&TempSet={tenths}")
        }
        OvenCommand::Raw(query) => query.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_without_temp() {
        let q = build_query(&OvenCommand::Start {
            selettore: 7,
            program: 8,
            temp_c: None,
            time_s: 3600,
            delay_min: 0,
        });
        assert_eq!(
            q,
            "Write=1&Selettore=7&Program=8&TempSet=0&TimeProgr=3600&DelayStart=0&RecipeId=NULL&RecipeStep=0&StartStop=1"
        );
    }

    #[test]
    fn start_with_temp_in_tenths() {
        let q = build_query(&OvenCommand::Start {
            selettore: 3,
            program: 23,
            temp_c: Some(180.0),
            time_s: 60,
            delay_min: 15,
        });
        assert_eq!(
            q,
            "Write=1&Selettore=3&Program=23&TempSet=1800&TimeProgr=60&DelayStart=15&RecipeId=NULL&RecipeStep=0&StartStop=1"
        );
    }

    #[test]
    fn temp_rounds_to_tenth() {
        // 180.55 °C -> 1855 dixièmes (arrondi au dixième le plus proche).
        let q = build_query(&OvenCommand::TempSet { temp_c: 180.55 });
        assert_eq!(q, "Write=1&TempSet=1806");
        // 0 -> 0
        assert_eq!(
            build_query(&OvenCommand::TempSet { temp_c: 0.0 }),
            "Write=1&TempSet=0"
        );
    }

    #[test]
    fn stop_query() {
        assert_eq!(build_query(&OvenCommand::Stop), "Write=1&StartStop=0");
    }

    #[test]
    fn raw_passthrough() {
        let q = build_query(&OvenCommand::Raw("Selettore=7&StartStop=1".into()));
        assert_eq!(q, "Selettore=7&StartStop=1");
    }
}
