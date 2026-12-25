//! Forte set-class (pitch-class set) reference tables
//!
//! Covers the sets of 3 to 9 notes, which are the ones that Forte numbered.
//! The tests check the tables against all 4096 pitch-class sets: every set
//! class is there once, complements have the same number, and exactly the
//! Z-related classes have the same interval vector.
//!
//! The prime forms are the ones that are packed to the left from the right
//! end (Rahn). For 6 classes these differ from Forte's own (5-20, 6-Z29,
//! 6-31, 7-20, 8-26 and 7-Z18); the numbers are the same.

/// (prime form pitch classes, Forte number, Z-relation partner if any)
type ForteEntry = (&'static [u8], &'static str, Option<&'static str>);

const TRICHORDS: [ForteEntry; 12] = [
    (&[0, 1, 2], "3-1", None),
    (&[0, 1, 3], "3-2", None),
    (&[0, 1, 4], "3-3", None),
    (&[0, 1, 5], "3-4", None),
    (&[0, 1, 6], "3-5", None),
    (&[0, 2, 4], "3-6", None),
    (&[0, 2, 5], "3-7", None),
    (&[0, 2, 6], "3-8", None),
    (&[0, 2, 7], "3-9", None),
    (&[0, 3, 6], "3-10", None),
    (&[0, 3, 7], "3-11", None),
    (&[0, 4, 8], "3-12", None),
];

const TETRACHORDS: [ForteEntry; 29] = [
    (&[0, 1, 2, 3], "4-1", None),
    (&[0, 1, 2, 4], "4-2", None),
    (&[0, 1, 3, 4], "4-3", None),
    (&[0, 1, 2, 5], "4-4", None),
    (&[0, 1, 2, 6], "4-5", None),
    (&[0, 1, 2, 7], "4-6", None),
    (&[0, 1, 4, 5], "4-7", None),
    (&[0, 1, 5, 6], "4-8", None),
    (&[0, 1, 6, 7], "4-9", None),
    (&[0, 2, 3, 5], "4-10", None),
    (&[0, 1, 3, 5], "4-11", None),
    (&[0, 2, 3, 6], "4-12", None),
    (&[0, 1, 3, 6], "4-13", None),
    (&[0, 2, 3, 7], "4-14", None),
    (&[0, 1, 4, 6], "4-Z15", Some("4-Z29")),
    (&[0, 1, 5, 7], "4-16", None),
    (&[0, 3, 4, 7], "4-17", None),
    (&[0, 1, 4, 7], "4-18", None),
    (&[0, 1, 4, 8], "4-19", None),
    (&[0, 1, 5, 8], "4-20", None),
    (&[0, 2, 4, 6], "4-21", None),
    (&[0, 2, 4, 7], "4-22", None),
    (&[0, 2, 5, 7], "4-23", None),
    (&[0, 2, 4, 8], "4-24", None),
    (&[0, 2, 6, 8], "4-25", None),
    (&[0, 3, 5, 8], "4-26", None),
    (&[0, 2, 5, 8], "4-27", None),
    (&[0, 3, 6, 9], "4-28", None),
    (&[0, 1, 3, 7], "4-Z29", Some("4-Z15")),
];

const PENTACHORDS: [ForteEntry; 38] = [
    (&[0, 1, 2, 3, 4], "5-1", None),
    (&[0, 1, 2, 3, 5], "5-2", None),
    (&[0, 1, 2, 4, 5], "5-3", None),
    (&[0, 1, 2, 3, 6], "5-4", None),
    (&[0, 1, 2, 3, 7], "5-5", None),
    (&[0, 1, 2, 5, 6], "5-6", None),
    (&[0, 1, 2, 6, 7], "5-7", None),
    (&[0, 2, 3, 4, 6], "5-8", None),
    (&[0, 1, 2, 4, 6], "5-9", None),
    (&[0, 1, 3, 4, 6], "5-10", None),
    (&[0, 2, 3, 4, 7], "5-11", None),
    (&[0, 1, 3, 5, 6], "5-Z12", Some("5-Z36")),
    (&[0, 1, 2, 4, 8], "5-13", None),
    (&[0, 1, 2, 5, 7], "5-14", None),
    (&[0, 1, 2, 6, 8], "5-15", None),
    (&[0, 1, 3, 4, 7], "5-16", None),
    (&[0, 1, 3, 4, 8], "5-Z17", Some("5-Z37")),
    (&[0, 1, 4, 5, 7], "5-Z18", Some("5-Z38")),
    (&[0, 1, 3, 6, 7], "5-19", None),
    (&[0, 1, 5, 6, 8], "5-20", None),
    (&[0, 1, 4, 5, 8], "5-21", None),
    (&[0, 1, 4, 7, 8], "5-22", None),
    (&[0, 2, 3, 5, 7], "5-23", None),
    (&[0, 1, 3, 5, 7], "5-24", None),
    (&[0, 2, 3, 5, 8], "5-25", None),
    (&[0, 2, 4, 5, 8], "5-26", None),
    (&[0, 1, 3, 5, 8], "5-27", None),
    (&[0, 2, 3, 6, 8], "5-28", None),
    (&[0, 1, 3, 6, 8], "5-29", None),
    (&[0, 1, 4, 6, 8], "5-30", None),
    (&[0, 1, 3, 6, 9], "5-31", None),
    (&[0, 1, 4, 6, 9], "5-32", None),
    (&[0, 2, 4, 6, 8], "5-33", None),
    (&[0, 2, 4, 6, 9], "5-34", None),
    (&[0, 2, 4, 7, 9], "5-35", None),
    (&[0, 1, 2, 4, 7], "5-Z36", Some("5-Z12")),
    (&[0, 3, 4, 5, 8], "5-Z37", Some("5-Z17")),
    (&[0, 1, 2, 5, 8], "5-Z38", Some("5-Z18")),
];

const HEXACHORDS: [ForteEntry; 50] = [
    (&[0, 1, 2, 3, 4, 5], "6-1", None),
    (&[0, 1, 2, 3, 4, 6], "6-2", None),
    (&[0, 1, 2, 3, 5, 6], "6-Z3", Some("6-Z36")),
    (&[0, 1, 2, 4, 5, 6], "6-Z4", Some("6-Z37")),
    (&[0, 1, 2, 3, 6, 7], "6-5", None),
    (&[0, 1, 2, 5, 6, 7], "6-Z6", Some("6-Z38")),
    (&[0, 1, 2, 6, 7, 8], "6-7", None),
    (&[0, 2, 3, 4, 5, 7], "6-8", None),
    (&[0, 1, 2, 3, 5, 7], "6-9", None),
    (&[0, 1, 3, 4, 5, 7], "6-Z10", Some("6-Z39")),
    (&[0, 1, 2, 4, 5, 7], "6-Z11", Some("6-Z40")),
    (&[0, 1, 2, 4, 6, 7], "6-Z12", Some("6-Z41")),
    (&[0, 1, 3, 4, 6, 7], "6-Z13", Some("6-Z42")),
    (&[0, 1, 3, 4, 5, 8], "6-14", None),
    (&[0, 1, 2, 4, 5, 8], "6-15", None),
    (&[0, 1, 4, 5, 6, 8], "6-16", None),
    (&[0, 1, 2, 4, 7, 8], "6-Z17", Some("6-Z43")),
    (&[0, 1, 2, 5, 7, 8], "6-18", None),
    (&[0, 1, 3, 4, 7, 8], "6-Z19", Some("6-Z44")),
    (&[0, 1, 4, 5, 8, 9], "6-20", None),
    (&[0, 2, 3, 4, 6, 8], "6-21", None),
    (&[0, 1, 2, 4, 6, 8], "6-22", None),
    (&[0, 2, 3, 5, 6, 8], "6-Z23", Some("6-Z45")),
    (&[0, 1, 3, 4, 6, 8], "6-Z24", Some("6-Z46")),
    (&[0, 1, 3, 5, 6, 8], "6-Z25", Some("6-Z47")),
    (&[0, 1, 3, 5, 7, 8], "6-Z26", Some("6-Z48")),
    (&[0, 1, 3, 4, 6, 9], "6-27", None),
    (&[0, 1, 3, 5, 6, 9], "6-Z28", Some("6-Z49")),
    (&[0, 2, 3, 6, 7, 9], "6-Z29", Some("6-Z50")),
    (&[0, 1, 3, 6, 7, 9], "6-30", None),
    (&[0, 1, 4, 5, 7, 9], "6-31", None),
    (&[0, 2, 4, 5, 7, 9], "6-32", None),
    (&[0, 2, 3, 5, 7, 9], "6-33", None),
    (&[0, 1, 3, 5, 7, 9], "6-34", None),
    (&[0, 2, 4, 6, 8, 10], "6-35", None),
    (&[0, 1, 2, 3, 4, 7], "6-Z36", Some("6-Z3")),
    (&[0, 1, 2, 3, 4, 8], "6-Z37", Some("6-Z4")),
    (&[0, 1, 2, 3, 7, 8], "6-Z38", Some("6-Z6")),
    (&[0, 2, 3, 4, 5, 8], "6-Z39", Some("6-Z10")),
    (&[0, 1, 2, 3, 5, 8], "6-Z40", Some("6-Z11")),
    (&[0, 1, 2, 3, 6, 8], "6-Z41", Some("6-Z12")),
    (&[0, 1, 2, 3, 6, 9], "6-Z42", Some("6-Z13")),
    (&[0, 1, 2, 5, 6, 8], "6-Z43", Some("6-Z17")),
    (&[0, 1, 2, 5, 6, 9], "6-Z44", Some("6-Z19")),
    (&[0, 2, 3, 4, 6, 9], "6-Z45", Some("6-Z23")),
    (&[0, 1, 2, 4, 6, 9], "6-Z46", Some("6-Z24")),
    (&[0, 1, 2, 4, 7, 9], "6-Z47", Some("6-Z25")),
    (&[0, 1, 2, 5, 7, 9], "6-Z48", Some("6-Z26")),
    (&[0, 1, 3, 4, 7, 9], "6-Z49", Some("6-Z28")),
    (&[0, 1, 4, 6, 7, 9], "6-Z50", Some("6-Z29")),
];

const HEPTACHORDS: [ForteEntry; 38] = [
    (&[0, 1, 2, 3, 4, 5, 6], "7-1", None),
    (&[0, 1, 2, 3, 4, 5, 7], "7-2", None),
    (&[0, 1, 2, 3, 4, 5, 8], "7-3", None),
    (&[0, 1, 2, 3, 4, 6, 7], "7-4", None),
    (&[0, 1, 2, 3, 5, 6, 7], "7-5", None),
    (&[0, 1, 2, 3, 4, 7, 8], "7-6", None),
    (&[0, 1, 2, 3, 6, 7, 8], "7-7", None),
    (&[0, 2, 3, 4, 5, 6, 8], "7-8", None),
    (&[0, 1, 2, 3, 4, 6, 8], "7-9", None),
    (&[0, 1, 2, 3, 4, 6, 9], "7-10", None),
    (&[0, 1, 3, 4, 5, 6, 8], "7-11", None),
    (&[0, 1, 2, 3, 4, 7, 9], "7-Z12", Some("7-Z36")),
    (&[0, 1, 2, 4, 5, 6, 8], "7-13", None),
    (&[0, 1, 2, 3, 5, 7, 8], "7-14", None),
    (&[0, 1, 2, 4, 6, 7, 8], "7-15", None),
    (&[0, 1, 2, 3, 5, 6, 9], "7-16", None),
    (&[0, 1, 2, 4, 5, 6, 9], "7-Z17", Some("7-Z37")),
    (&[0, 1, 4, 5, 6, 7, 9], "7-Z18", Some("7-Z38")),
    (&[0, 1, 2, 3, 6, 7, 9], "7-19", None),
    (&[0, 1, 2, 5, 6, 7, 9], "7-20", None),
    (&[0, 1, 2, 4, 5, 8, 9], "7-21", None),
    (&[0, 1, 2, 5, 6, 8, 9], "7-22", None),
    (&[0, 2, 3, 4, 5, 7, 9], "7-23", None),
    (&[0, 1, 2, 3, 5, 7, 9], "7-24", None),
    (&[0, 2, 3, 4, 6, 7, 9], "7-25", None),
    (&[0, 1, 3, 4, 5, 7, 9], "7-26", None),
    (&[0, 1, 2, 4, 5, 7, 9], "7-27", None),
    (&[0, 1, 3, 5, 6, 7, 9], "7-28", None),
    (&[0, 1, 2, 4, 6, 7, 9], "7-29", None),
    (&[0, 1, 2, 4, 6, 8, 9], "7-30", None),
    (&[0, 1, 3, 4, 6, 7, 9], "7-31", None),
    (&[0, 1, 3, 4, 6, 8, 9], "7-32", None),
    (&[0, 1, 2, 4, 6, 8, 10], "7-33", None),
    (&[0, 1, 3, 4, 6, 8, 10], "7-34", None),
    (&[0, 1, 3, 5, 6, 8, 10], "7-35", None),
    (&[0, 1, 2, 3, 5, 6, 8], "7-Z36", Some("7-Z12")),
    (&[0, 1, 3, 4, 5, 7, 8], "7-Z37", Some("7-Z17")),
    (&[0, 1, 2, 4, 5, 7, 8], "7-Z38", Some("7-Z18")),
];

const OCTACHORDS: [ForteEntry; 29] = [
    (&[0, 1, 2, 3, 4, 5, 6, 7], "8-1", None),
    (&[0, 1, 2, 3, 4, 5, 6, 8], "8-2", None),
    (&[0, 1, 2, 3, 4, 5, 6, 9], "8-3", None),
    (&[0, 1, 2, 3, 4, 5, 7, 8], "8-4", None),
    (&[0, 1, 2, 3, 4, 6, 7, 8], "8-5", None),
    (&[0, 1, 2, 3, 5, 6, 7, 8], "8-6", None),
    (&[0, 1, 2, 3, 4, 5, 8, 9], "8-7", None),
    (&[0, 1, 2, 3, 4, 7, 8, 9], "8-8", None),
    (&[0, 1, 2, 3, 6, 7, 8, 9], "8-9", None),
    (&[0, 2, 3, 4, 5, 6, 7, 9], "8-10", None),
    (&[0, 1, 2, 3, 4, 5, 7, 9], "8-11", None),
    (&[0, 1, 3, 4, 5, 6, 7, 9], "8-12", None),
    (&[0, 1, 2, 3, 4, 6, 7, 9], "8-13", None),
    (&[0, 1, 2, 4, 5, 6, 7, 9], "8-14", None),
    (&[0, 1, 2, 3, 4, 6, 8, 9], "8-Z15", Some("8-Z29")),
    (&[0, 1, 2, 3, 5, 7, 8, 9], "8-16", None),
    (&[0, 1, 3, 4, 5, 6, 8, 9], "8-17", None),
    (&[0, 1, 2, 3, 5, 6, 8, 9], "8-18", None),
    (&[0, 1, 2, 4, 5, 6, 8, 9], "8-19", None),
    (&[0, 1, 2, 4, 5, 7, 8, 9], "8-20", None),
    (&[0, 1, 2, 3, 4, 6, 8, 10], "8-21", None),
    (&[0, 1, 2, 3, 5, 6, 8, 10], "8-22", None),
    (&[0, 1, 2, 3, 5, 7, 8, 10], "8-23", None),
    (&[0, 1, 2, 4, 5, 6, 8, 10], "8-24", None),
    (&[0, 1, 2, 4, 6, 7, 8, 10], "8-25", None),
    (&[0, 1, 3, 4, 5, 7, 8, 10], "8-26", None),
    (&[0, 1, 2, 4, 5, 7, 8, 10], "8-27", None),
    (&[0, 1, 3, 4, 6, 7, 9, 10], "8-28", None),
    (&[0, 1, 2, 3, 5, 6, 7, 9], "8-Z29", Some("8-Z15")),
];

const NONACHORDS: [ForteEntry; 12] = [
    (&[0, 1, 2, 3, 4, 5, 6, 7, 8], "9-1", None),
    (&[0, 1, 2, 3, 4, 5, 6, 7, 9], "9-2", None),
    (&[0, 1, 2, 3, 4, 5, 6, 8, 9], "9-3", None),
    (&[0, 1, 2, 3, 4, 5, 7, 8, 9], "9-4", None),
    (&[0, 1, 2, 3, 4, 6, 7, 8, 9], "9-5", None),
    (&[0, 1, 2, 3, 4, 5, 6, 8, 10], "9-6", None),
    (&[0, 1, 2, 3, 4, 5, 7, 8, 10], "9-7", None),
    (&[0, 1, 2, 3, 4, 6, 7, 8, 10], "9-8", None),
    (&[0, 1, 2, 3, 5, 6, 7, 8, 10], "9-9", None),
    (&[0, 1, 2, 3, 4, 6, 7, 9, 10], "9-10", None),
    (&[0, 1, 2, 3, 5, 6, 7, 9, 10], "9-11", None),
    (&[0, 1, 2, 4, 5, 6, 8, 9, 10], "9-12", None),
];

/// Look up the Forte set-class number (and Z-relation partner, if any) for
/// a prime-form pitch-class set (see `Chord::prime_form`). Returns `None`
/// for sets of fewer than 3 or more than 9 notes, and for a set that is not
/// a prime form.
pub fn forte_class_for_prime_form(
    prime_form: &[u8],
) -> Option<(&'static str, Option<&'static str>)> {
    let table: &[ForteEntry] = match prime_form.len() {
        3 => &TRICHORDS,
        4 => &TETRACHORDS,
        5 => &PENTACHORDS,
        6 => &HEXACHORDS,
        7 => &HEPTACHORDS,
        8 => &OCTACHORDS,
        9 => &NONACHORDS,
        _ => return None,
    };
    table
        .iter()
        .find(|(pf, _, _)| *pf == prime_form)
        .map(|(_, name, z)| (*name, *z))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::analysis::ChordAnalyzer;

    #[test]
    fn test_major_triad_forte_class() {
        assert_eq!(forte_class_for_prime_form(&[0, 3, 7]), Some(("3-11", None)));
    }

    #[test]
    fn test_diminished_triad_forte_class() {
        assert_eq!(forte_class_for_prime_form(&[0, 3, 6]), Some(("3-10", None)));
    }

    #[test]
    fn test_z_related_tetrachords() {
        assert_eq!(
            forte_class_for_prime_form(&[0, 1, 4, 6]),
            Some(("4-Z15", Some("4-Z29")))
        );
        assert_eq!(
            forte_class_for_prime_form(&[0, 1, 3, 7]),
            Some(("4-Z29", Some("4-Z15")))
        );
    }

    #[test]
    fn test_sizes_without_forte_numbers() {
        assert_eq!(forte_class_for_prime_form(&[]), None);
        assert_eq!(forte_class_for_prime_form(&[0, 1]), None);
        assert_eq!(
            forte_class_for_prime_form(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]),
            None
        );
    }

    fn pitch_classes(set: u16) -> Vec<u8> {
        (0..12).filter(|pc| set >> pc & 1 != 0).collect()
    }

    #[test]
    fn test_tables_cover_every_set() {
        let mut classes = HashMap::new();
        for set in 0..4096u16 {
            let pcs = pitch_classes(set);
            if !(3..=9).contains(&pcs.len()) {
                continue;
            }
            let prime = ChordAnalyzer::prime_form(&pcs);
            let (name, z) = forte_class_for_prime_form(&prime).expect("every set has a class");
            let vector = ChordAnalyzer::interval_vector(&pcs);
            classes.insert(name, (prime, vector, z));

            // The complement has the same number, or for sets of 6 notes the
            // number of the Z-relation partner.
            let complement = ChordAnalyzer::prime_form(&pitch_classes(!set & 0xFFF));
            let (other, _) = forte_class_for_prime_form(&complement).unwrap();
            assert!(
                z == Some(other)
                    || name.split_once('-').unwrap().1 == other.split_once('-').unwrap().1,
                "{name} {other}"
            );
        }
        assert_eq!(classes.len(), 12 + 29 + 38 + 50 + 38 + 29 + 12);

        for (name, (prime, vector, z)) in &classes {
            let same_vector: Vec<&str> = classes
                .iter()
                .filter(|(other, (p, v, _))| {
                    *other != name && p.len() == prime.len() && v == vector
                })
                .map(|(other, _)| *other)
                .collect();
            assert_eq!(same_vector, z.iter().copied().collect::<Vec<_>>(), "{name}");
            assert_eq!(name.contains('Z'), z.is_some());
        }
    }
}
