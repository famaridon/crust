//! Mapping Programme -> nom lisible (validé sur RFZ7970IN-E, cf. protocol.md).

pub const PROGRAM_NAMES: &[(u32, &str)] = &[
    (1, "Dernier programme"),
    (2, "Éclairage"),
    (7, "Viandes rouges gibiers"),
    (9, "Viandes blanches poissons"),
    (24, "Pâtisserie légumes"),
    (5, "Tartes quiches"),
    (16, "Grill"),
    (18, "Pièces grillées épaisses"),
    (19, "Pièces à la broche"),
    (20, "Pièces volumineuses"),
    (23, "Pyrolyse"),
    (11, "Décongélation"),
];

pub fn program_name(program: u32) -> Option<&'static str> {
    PROGRAM_NAMES
        .iter()
        .find(|(p, _)| *p == program)
        .map(|(_, n)| *n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_programs() {
        assert_eq!(program_name(23), Some("Pyrolyse"));
        assert_eq!(program_name(7), Some("Viandes rouges gibiers"));
        assert_eq!(program_name(1), Some("Dernier programme"));
        assert_eq!(program_name(11), Some("Décongélation"));
    }

    #[test]
    fn unknown_programs() {
        assert_eq!(program_name(0), None);
        assert_eq!(program_name(99), None);
    }

    #[test]
    fn table_has_no_duplicates() {
        let mut ids: Vec<u32> = PROGRAM_NAMES.iter().map(|(p, _)| *p).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), PROGRAM_NAMES.len());
    }
}
