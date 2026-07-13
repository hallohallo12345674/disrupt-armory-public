//! CRC32 validation for re-encoded SPK descriptors (Roundtrip Step 5).
//!
//! Confirms that descriptor CRC trailers match the reader's CRC region semantics.

use crate::hash;
use crate::spk_object::{SpkObjectKind, SPK_TYPE_DISCRIMINATOR_OFFSET};

pub const DESCRIPTOR_CRC_TRAILER_SIZE: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpkCrcValidation {
    pub valid: bool,
    pub stored_crc: u32,
    pub calculated_crc: u32,
    pub crc_offset: usize,
}

pub fn descriptor_kind_has_crc_trailer(kind: &SpkObjectKind) -> bool {
    matches!(
        kind,
        SpkObjectKind::PlayEventDescriptor
            | SpkObjectKind::SwitchEventDescriptor
            | SpkObjectKind::StopEventDescriptor
    )
}

pub fn validate_reencoded_descriptor_crc(payload: &[u8]) -> Result<SpkCrcValidation, String> {
    if payload.len() < SPK_TYPE_DISCRIMINATOR_OFFSET + DESCRIPTOR_CRC_TRAILER_SIZE {
        return Err("payload too small for descriptor CRC validation".to_string());
    }
    let crc_offset = payload.len() - DESCRIPTOR_CRC_TRAILER_SIZE;
    validate_descriptor_crc_at_offset(payload, crc_offset)
}

pub fn validate_descriptor_crc_at_offset(
    payload: &[u8],
    crc_offset: usize,
) -> Result<SpkCrcValidation, String> {
    if crc_offset + DESCRIPTOR_CRC_TRAILER_SIZE > payload.len() {
        return Err(format!("CRC offset {crc_offset} out of bounds for payload"));
    }
    let stored_crc = read_u32_le(payload, crc_offset)?;
    let calculated_crc = hash::crc32_bytes(&payload[SPK_TYPE_DISCRIMINATOR_OFFSET..crc_offset]);
    Ok(SpkCrcValidation {
        valid: stored_crc == calculated_crc,
        stored_crc,
        calculated_crc,
        crc_offset,
    })
}

pub fn calculated_descriptor_crc_before_offset(payload: &[u8], crc_offset: usize) -> Result<u32, String> {
    if crc_offset < SPK_TYPE_DISCRIMINATOR_OFFSET {
        return Err("CRC offset precedes type discriminator".to_string());
    }
    Ok(hash::crc32_bytes(
        &payload[SPK_TYPE_DISCRIMINATOR_OFFSET..crc_offset],
    ))
}

fn read_u32_le(payload: &[u8], offset: usize) -> Result<u32, String> {
    if offset + 4 > payload.len() {
        return Err(format!("cannot read u32 at offset {offset}"));
    }
    Ok(u32::from_le_bytes([
        payload[offset],
        payload[offset + 1],
        payload[offset + 2],
        payload[offset + 3],
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spk_decode::{decode_object_payload, SpkDecodedBody};
    use crate::spk_encode::{encode_object_from_source_payload, encode_object_payload, SpkEncodeObjectInput};
    use crate::spk_object::{analyze_spk_objects, read_common_header, SpkObjectKind};
    use std::fs;
    use std::path::PathBuf;

    fn references_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("docs")
            .join("SPK-XML_Tool")
            .join("references")
    }

    fn load_reference_spk(name: &str) -> Vec<u8> {
        fs::read(references_dir().join(name)).unwrap_or_else(|err| panic!("read {name}: {err}"))
    }

    fn analyze_reference(name: &str) -> crate::spk_object::SpkObjectAnalysisReport {
        let data = load_reference_spk(name);
        analyze_spk_objects(&data).unwrap_or_else(|err| panic!("analyze {name}: {err}"))
    }

    #[test]
    fn reference_crc_descriptors_validate_without_mismatch() {
        let play_cases = [
            ("0001a4a2.spk", 0xA38B_C2D5_u32),
            ("000226ab.spk", 0x8FF1_6D59),
            ("0004d660.spk", 0xEA5B_F342),
        ];
        for (name, expected_crc) in play_cases {
            let data = load_reference_spk(name);
            let report = analyze_reference(name);
            let object = report
                .objects
                .iter()
                .find(|entry| matches!(entry.kind, SpkObjectKind::PlayEventDescriptor))
                .unwrap_or_else(|| panic!("play event in {name}"));
            let payload = &data[object.payload_offset
                ..object.payload_offset + object.object_size as usize];
            let (_, meta) =
                decode_object_payload(&object.kind, payload, object.object_size);
            assert!(
                meta.warnings.iter().all(|w| !w.contains("crc32_mismatch")),
                "{name} warnings: {:?}",
                meta.warnings
            );
            let crc_offset = meta.consumed_bytes - DESCRIPTOR_CRC_TRAILER_SIZE;
            let validation =
                validate_descriptor_crc_at_offset(payload, crc_offset).expect("crc validation");
            assert!(validation.valid, "{name} CRC invalid");
            assert_eq!(validation.stored_crc, expected_crc, "{name} stored CRC");
            assert_eq!(validation.calculated_crc, expected_crc, "{name} calculated CRC");
        }
    }

    #[test]
    fn unchanged_reencode_preserves_descriptor_crc() {
        let name = "0001a4a2.spk";
        let data = load_reference_spk(name);
        let report = analyze_reference(name);
        let object = report
            .objects
            .iter()
            .find(|entry| matches!(entry.kind, SpkObjectKind::PlayEventDescriptor))
            .expect("play event");
        let body = object.decoded.as_ref().unwrap();
        let source_payload =
            &data[object.payload_offset..object.payload_offset + object.object_size as usize];
        let encoded =
            encode_object_from_source_payload(&object.kind, source_payload, body).expect("encode");
        let source_crc = {
            let (_, meta) =
                decode_object_payload(&object.kind, source_payload, object.object_size);
            let crc_offset = meta.consumed_bytes - DESCRIPTOR_CRC_TRAILER_SIZE;
            validate_descriptor_crc_at_offset(source_payload, crc_offset).expect("source crc")
        };
        let encoded_crc = validate_reencoded_descriptor_crc(&encoded).expect("encoded crc");
        assert!(source_crc.valid);
        assert!(encoded_crc.valid);
        assert_eq!(source_crc.stored_crc, encoded_crc.stored_crc);
    }

    #[test]
    fn changed_play_event_produces_new_valid_crc() {
        let name = "0000462b.spk";
        let data = load_reference_spk(name);
        let report = analyze_reference(name);
        let object = report
            .objects
            .iter()
            .find(|entry| matches!(entry.kind, SpkObjectKind::PlayEventDescriptor))
            .expect("play event");
        let SpkDecodedBody::PlayEvent(mut play) = object.decoded.clone().unwrap() else {
            panic!("expected play event");
        };
        play.f_val_pitch_stat = 0.8;
        let source_payload =
            &data[object.payload_offset..object.payload_offset + object.object_size as usize];
        let common = read_common_header(source_payload).expect("common header");
        let encoded = encode_object_payload(&SpkEncodeObjectInput {
            kind: object.kind.clone(),
            common,
            body: SpkDecodedBody::PlayEvent(play),
            resource_limiter_layout_b: None,
        })
        .expect("encode changed");
        let encoded_crc = validate_reencoded_descriptor_crc(&encoded).expect("encoded crc");
        let source_crc = {
            let (_, meta) =
                decode_object_payload(&object.kind, source_payload, object.object_size);
            let crc_offset = meta.consumed_bytes - DESCRIPTOR_CRC_TRAILER_SIZE;
            validate_descriptor_crc_at_offset(source_payload, crc_offset).expect("source crc")
        };
        assert!(encoded_crc.valid);
        assert_ne!(source_crc.stored_crc, encoded_crc.stored_crc);
        let (_, meta) = decode_object_payload(&object.kind, &encoded, encoded.len() as u32);
        assert!(
            meta.warnings
                .iter()
                .all(|warning| !warning.contains("crc32_mismatch")),
            "decoded changed payload should not warn about CRC: {:?}",
            meta.warnings
        );
    }

    #[test]
    fn multi_event_has_no_crc_trailer_requirement() {
        assert!(!descriptor_kind_has_crc_trailer(&SpkObjectKind::MultiEventDescriptor));
    }
}
