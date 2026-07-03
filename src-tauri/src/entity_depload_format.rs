//! Byte-Reversal-Helfer für Entity-UID ↔ Depload-Container-ID.
//!
//! EntityLibrary-Attribute: `9F BD 06 81` (spaced, big-endian Anzeige)
//! Depload-Container:       `8106BD9F` in `__Unknown\8106BD9F`

pub fn normalize_spaced_hex_bytes(value: &str) -> Option<Vec<u8>> {
    let parts: Vec<&str> = value.split_whitespace().collect();
    if parts.is_empty() {
        return None;
    }
    let mut bytes = Vec::with_capacity(parts.len());
    for part in parts {
        if part.len() != 2 {
            return None;
        }
        let byte = u8::from_str_radix(part, 16).ok()?;
        bytes.push(byte);
    }
    Some(bytes)
}

pub fn spaced_bytes_to_depload_id(value: &str) -> Option<String> {
    let bytes = normalize_spaced_hex_bytes(value)?;
    if bytes.len() != 4 {
        return None;
    }
    Some(
        bytes
            .iter()
            .rev()
            .map(|b| format!("{b:02X}"))
            .collect::<String>(),
    )
}

pub fn spaced_uid_to_depload_id(value: &str) -> Option<String> {
    spaced_bytes_to_depload_id(value)
}

pub fn depload_id_to_spaced_uid(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.len() != 8 || !trimmed.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    let bytes = (0..4)
        .map(|index| {
            let start = index * 2;
            u8::from_str_radix(&trimmed[start..start + 2], 16).ok()
        })
        .collect::<Option<Vec<_>>>()?;
    Some(
        bytes
            .iter()
            .rev()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(" "),
    )
}

pub fn format_depload_unknown_id(hex8: &str) -> String {
    format!("__Unknown\\{}", hex8.to_uppercase())
}

pub fn parse_depload_unknown_id(value: &str) -> Option<String> {
    let trimmed = value.trim();
    let prefix = "__Unknown\\";
    if !trimmed.starts_with(prefix) {
        return None;
    }
    let hex = trimmed[prefix.len()..].trim();
    if hex.len() != 8 || !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    Some(hex.to_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spaced_uid_to_depload_id_p9mm() {
        assert_eq!(
            spaced_uid_to_depload_id("9F BD 06 81").as_deref(),
            Some("8106BD9F")
        );
    }

    #[test]
    fn depload_id_to_spaced_uid_p9mm() {
        assert_eq!(
            depload_id_to_spaced_uid("8106BD9F").as_deref(),
            Some("9F BD 06 81")
        );
    }

    #[test]
    fn resource_id_reversal_file_skeleton() {
        assert_eq!(
            spaced_bytes_to_depload_id("00 85 50 EA").as_deref(),
            Some("EA508500")
        );
    }

    #[test]
    fn roundtrip_uid() {
        let spaced = "9F BD 06 81";
        let compact = spaced_uid_to_depload_id(spaced).expect("to depload");
        assert_eq!(depload_id_to_spaced_uid(&compact).as_deref(), Some(spaced));
    }
}
