//! Program -> human-readable name mapping (validated on RFZ7970IN-E, see docs/models/RFZ7970IN-E.md).
//!
//! These strings are Home Assistant display labels. The original labels printed on the
//! oven's control panel are French: 1=Dernier programme, 2=Éclairage, 7=Viandes rouges gibiers,
//! 9=Viandes blanches poissons, 24=Pâtisserie légumes, 5=Tartes quiches, 16=Grill,
//! 18=Pièces grillées épaisses, 19=Pièces à la broche, 20=Pièces volumineuses, 23=Pyrolyse,
//! 11=Décongélation.

pub const PROGRAM_NAMES: &[(u32, &str)] = &[
    (1, "Last program"),
    (2, "Lighting"),
    (7, "Red meats & game"),
    (9, "White meats & fish"),
    (24, "Baking & vegetables"),
    (5, "Tarts & quiches"),
    (16, "Grill"),
    (18, "Thick grilled cuts"),
    (19, "Rotisserie items"),
    (20, "Large items"),
    (23, "Pyrolysis"),
    (11, "Defrost"),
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
        assert_eq!(program_name(23), Some("Pyrolysis"));
        assert_eq!(program_name(7), Some("Red meats & game"));
        assert_eq!(program_name(1), Some("Last program"));
        assert_eq!(program_name(11), Some("Defrost"));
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
