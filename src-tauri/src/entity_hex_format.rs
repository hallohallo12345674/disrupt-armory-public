//! Hex-/Byte-Format-Helfer für EntityLibrary-Attribute (UID, Link-Hashes, disEntityId).
//!
//! Regeln:
//! - Keine Endian-Umkehr — Byte-Reihenfolge bleibt unverändert.
//! - Lowercase-Eingabe wird akzeptiert; Ausgabe ist immer uppercase.
//! - Keine stillen Korrekturen bei ungültigen Werten.
//! - `disEntityId` wird nur als spaced u16 (`AA BB`) validiert, nicht aus UID abgeleitet.

/// Converts an 8-character SPK id (e.g. `003A9714`) to EntityLibrary sound-byte order
/// with reversed byte groups (e.g. `14 97 3A 00`).
pub fn format_spk_id_to_entity_sound_bytes(value: &str) -> Result<String, &'static str> {
    let trimmed = value.trim();
    if !is_valid_compact_u32_hex(trimmed) {
        return Err("invalid compact u32 hex");
    }
    let upper = trimmed.to_ascii_uppercase();
    Ok(format!(
        "{} {} {} {}",
        &upper[6..8],
        &upper[4..6],
        &upper[2..4],
        &upper[0..2]
    ))
}

pub fn format_compact_hex_to_spaced_bytes(value: &str) -> Result<String, &'static str> {
    let trimmed = value.trim();
    if !is_valid_compact_u32_hex(trimmed) {
        return Err("invalid compact u32 hex");
    }
    let upper = trimmed.to_ascii_uppercase();
    Ok(format!(
        "{} {} {} {}",
        &upper[0..2],
        &upper[2..4],
        &upper[4..6],
        &upper[6..8]
    ))
}

pub fn format_spaced_bytes_to_compact_hex(value: &str) -> Result<String, &'static str> {
    if !is_valid_spaced_u32_hex(value) {
        return Err("invalid spaced u32 hex");
    }
    Ok(value
        .split_whitespace()
        .map(|part| part.to_ascii_uppercase())
        .collect::<String>())
}

pub fn is_valid_compact_u32_hex(value: &str) -> bool {
    let trimmed = value.trim();
    trimmed.len() == 8 && trimmed.chars().all(|ch| ch.is_ascii_hexdigit())
}

pub fn is_valid_spaced_u32_hex(value: &str) -> bool {
    is_valid_spaced_hex_groups(value, 4)
}

pub fn is_valid_spaced_u16_hex(value: &str) -> bool {
    is_valid_spaced_hex_groups(value, 2)
}

pub fn normalize_spaced_hex(value: &str) -> String {
    value
        .split_whitespace()
        .map(|part| part.to_ascii_uppercase())
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn format_spaced_u16(high: u8, low: u8) -> String {
    format!("{:02X} {:02X}", high, low)
}

/// Finds the next free `disEntityId` in range `00 01`..=`FF FE`, excluding `FF FF`.
/// `used` must contain normalized spaced hex values (`normalize_spaced_hex`).
pub fn find_next_free_dis_entity_id(used: &std::collections::HashSet<String>) -> Option<String> {
    for value in 1u32..=0xFFFE {
        let high = (value >> 8) as u8;
        let low = (value & 0xFF) as u8;
        let candidate = format_spaced_u16(high, low);
        if !used.contains(&candidate) {
            return Some(candidate);
        }
    }
    None
}

fn is_valid_spaced_hex_groups(value: &str, expected_groups: usize) -> bool {
    let parts: Vec<&str> = value.split_whitespace().collect();
    if parts.len() != expected_groups {
        return false;
    }
    parts
        .iter()
        .all(|part| part.len() == 2 && part.chars().all(|ch| ch.is_ascii_hexdigit()))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{
        find_next_free_dis_entity_id, format_compact_hex_to_spaced_bytes,
        format_spaced_bytes_to_compact_hex, format_spk_id_to_entity_sound_bytes,
        format_spaced_u16, is_valid_compact_u32_hex, is_valid_spaced_u16_hex,
        is_valid_spaced_u32_hex, normalize_spaced_hex,
    };

    #[test]
    fn compact_u32_hex_converts_to_spaced_bytes() {
        assert_eq!(
            format_compact_hex_to_spaced_bytes("9FBD0681").unwrap(),
            "9F BD 06 81"
        );
    }

    #[test]
    fn spaced_u32_hex_converts_to_compact_hex() {
        assert_eq!(
            format_spaced_bytes_to_compact_hex("9F BD 06 81").unwrap(),
            "9FBD0681"
        );
    }

    #[test]
    fn p9mm_mapping_values_round_trip() {
        let pairs = [
            ("9FBD0681", "9F BD 06 81"),
            ("4EE04387", "4E E0 43 87"),
            ("830E19DB", "83 0E 19 DB"),
            ("EF692993", "EF 69 29 93"),
        ];
        for (compact, spaced) in pairs {
            assert_eq!(format_compact_hex_to_spaced_bytes(compact).unwrap(), spaced);
            assert_eq!(format_spaced_bytes_to_compact_hex(spaced).unwrap(), compact);
        }
    }

    #[test]
    fn accepts_valid_spaced_u32_values() {
        for value in ["9F BD 06 81", "4E E0 43 87", "83 0E 19 DB", "EF 69 29 93"] {
            assert!(is_valid_spaced_u32_hex(value), "expected valid: {value}");
        }
    }

    #[test]
    fn rejects_invalid_spaced_u32_values() {
        for value in ["9FBD0681", "9F BD 06", "9F BD 06 81 00", "9G BD 06 81"] {
            assert!(!is_valid_spaced_u32_hex(value), "expected invalid: {value}");
        }
    }

    #[test]
    fn accepts_valid_spaced_u16_values() {
        for value in ["E9 05", "B4 05", "7D E9"] {
            assert!(is_valid_spaced_u16_hex(value), "expected valid: {value}");
        }
    }

    #[test]
    fn rejects_invalid_spaced_u16_values() {
        for value in ["E905", "E9", "E9 05 00", "GG 05"] {
            assert!(!is_valid_spaced_u16_hex(value), "expected invalid: {value}");
        }
    }

    #[test]
    fn does_not_reverse_endianness() {
        let spaced = format_compact_hex_to_spaced_bytes("9FBD0681").unwrap();
        assert_eq!(spaced, "9F BD 06 81");
        assert_ne!(spaced, "81 06 BD 9F");
    }

    #[test]
    fn lowercase_compact_input_is_accepted_and_normalized() {
        assert_eq!(
            format_compact_hex_to_spaced_bytes("9fbd0681").unwrap(),
            "9F BD 06 81"
        );
        assert!(is_valid_compact_u32_hex("9fbd0681"));
    }

    #[test]
    fn rejects_invalid_compact_u32_values() {
        for value in ["9FBD068", "9FBD068100", "9F BD 06 81", "9GBD0681"] {
            assert!(
                !is_valid_compact_u32_hex(value),
                "expected invalid compact: {value}"
            );
            assert!(
                format_compact_hex_to_spaced_bytes(value).is_err(),
                "expected format error for: {value}"
            );
        }
    }

    #[test]
    fn format_spaced_to_compact_rejects_invalid_values() {
        for value in ["9FBD0681", "9F BD 06", "9G BD 06 81"] {
            assert!(
                format_spaced_bytes_to_compact_hex(value).is_err(),
                "expected format error for: {value}"
            );
        }
    }

    #[test]
    fn spaced_hex_group_helpers_accept_valid_values() {
        assert!(is_valid_spaced_u32_hex("9F BD 06 81"));
        assert!(is_valid_spaced_u16_hex("E9 05"));
        assert!(!is_valid_spaced_u32_hex("9FBD0681"));
        assert!(!is_valid_spaced_u16_hex("E905"));
    }

    #[test]
    fn format_spaced_u16_formats_bytes() {
        assert_eq!(format_spaced_u16(0x00, 0x01), "00 01");
        assert_eq!(format_spaced_u16(0xE9, 0x05), "E9 05");
        assert_eq!(format_spaced_u16(0xFF, 0xFE), "FF FE");
    }

    #[test]
    fn spk_id_converts_to_entity_sound_bytes_with_reversed_byte_order() {
        assert_eq!(
            format_spk_id_to_entity_sound_bytes("0004EA64").unwrap(),
            "64 EA 04 00"
        );
        assert_eq!(
            format_spk_id_to_entity_sound_bytes("003a9714").unwrap(),
            "14 97 3A 00"
        );
        assert_eq!(
            format_spk_id_to_entity_sound_bytes("ABCDEF12").unwrap(),
            "12 EF CD AB"
        );
    }

    #[test]
    fn spk_id_entity_sound_bytes_rejects_invalid_input() {
        for value in ["sound", "1234567", "123456789", "9G345678"] {
            assert!(
                format_spk_id_to_entity_sound_bytes(value).is_err(),
                "expected error for: {value}"
            );
        }
    }

    #[test]
    fn find_next_free_dis_entity_id_returns_first_free_value() {
        let used = HashSet::new();
        assert_eq!(
            find_next_free_dis_entity_id(&used).as_deref(),
            Some("00 01")
        );
    }

    #[test]
    fn find_next_free_dis_entity_id_skips_used_values() {
        let mut used = HashSet::new();
        used.insert(normalize_spaced_hex("00 01"));
        used.insert(normalize_spaced_hex("00 02"));
        assert_eq!(
            find_next_free_dis_entity_id(&used).as_deref(),
            Some("00 03")
        );
    }

    #[test]
    fn find_next_free_dis_entity_id_skips_ff_ff() {
        let mut used = HashSet::new();
        for value in 1u32..=0xFFFE {
            let high = (value >> 8) as u8;
            let low = (value & 0xFF) as u8;
            used.insert(format_spaced_u16(high, low));
        }
        assert!(find_next_free_dis_entity_id(&used).is_none());
    }
}
