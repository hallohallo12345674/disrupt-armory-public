//! Source-preservation policy for non-fully-represented SPK binary data (Roundtrip Step 6).

use crate::spk_source_match::SpkObjectChangeState;
use crate::spk_xml_import::{SpkExportabilityStatus, SpkImportedObject};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpkPreservationClass {
    /// Object can be re-encoded from decoded XML when changed.
    ReEncodable,
    /// Object must preserve source bytes when unchanged; changes block export.
    SourceByteExact,
    /// Object cannot be exported safely in the current representation.
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpkPreservationDecision {
    pub class: SpkPreservationClass,
    pub reason: Option<String>,
}

pub fn classify_imported_object(obj: &SpkImportedObject) -> SpkPreservationDecision {
    if obj.recognized_type == "SndData" {
        return SpkPreservationDecision {
            class: SpkPreservationClass::SourceByteExact,
            reason: Some("SndData audio payload is not represented in XML and must be source-preserved".to_string()),
        };
    }
    if obj.recognized_type == "Unknown" || obj.raw_payload_hex.is_some() {
        return SpkPreservationDecision {
            class: SpkPreservationClass::SourceByteExact,
            reason: Some("unknown top-level object must be source-preserved".to_string()),
        };
    }
    if obj.nested_resource_type.as_deref() == Some("UnknownResourceDescriptor") {
        return SpkPreservationDecision {
            class: SpkPreservationClass::SourceByteExact,
            reason: Some("unknown nested resource must be source-preserved".to_string()),
        };
    }
    if obj.decode_remainder_hex.is_some() {
        return SpkPreservationDecision {
            class: SpkPreservationClass::SourceByteExact,
            reason: Some("decode remainder requires source-backed preservation".to_string()),
        };
    }
    if !matches!(
        obj.exportability.status,
        SpkExportabilityStatus::Exportable
    ) {
        return SpkPreservationDecision {
            class: SpkPreservationClass::Blocked,
            reason: Some(format!(
                "exportability {:?} does not allow safe export",
                obj.exportability.status
            )),
        };
    }
    SpkPreservationDecision {
        class: SpkPreservationClass::ReEncodable,
        reason: None,
    }
}

pub fn preservation_block_reason_for_change(
    obj: &SpkImportedObject,
    change_state: SpkObjectChangeState,
) -> Option<String> {
    if change_state != SpkObjectChangeState::Changed {
        return None;
    }
    let decision = classify_imported_object(obj);
    match decision.class {
        SpkPreservationClass::SourceByteExact => decision.reason,
        SpkPreservationClass::Blocked => decision.reason,
        SpkPreservationClass::ReEncodable => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spk_source_match::SpkObjectChangeState;
    use crate::spk_xml::convert_spk_bytes_to_xml;
    use crate::spk_xml_import::import_spk_xml;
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

    #[test]
    fn snd_data_classified_as_source_byte_exact() {
        let data = load_reference_spk("0000462b.spk");
        let xml = convert_spk_bytes_to_xml(&data).expect("convert");
        let report = import_spk_xml(&xml);
        let snd = report
            .objects
            .iter()
            .find(|obj| obj.recognized_type == "SndData")
            .expect("snd data");
        assert_eq!(
            classify_imported_object(snd).class,
            SpkPreservationClass::SourceByteExact
        );
    }

    #[test]
    fn play_event_classified_as_reencodable() {
        let data = load_reference_spk("0000462b.spk");
        let xml = convert_spk_bytes_to_xml(&data).expect("convert");
        let report = import_spk_xml(&xml);
        let play = report
            .objects
            .iter()
            .find(|obj| obj.recognized_type == "PlayEventDescriptor")
            .expect("play event");
        assert_eq!(
            classify_imported_object(play).class,
            SpkPreservationClass::ReEncodable
        );
    }

    #[test]
    fn changed_snd_data_blocks_via_preservation_policy() {
        let data = load_reference_spk("0000462b.spk");
        let xml = convert_spk_bytes_to_xml(&data).expect("convert");
        let import = import_spk_xml(&xml);
        let snd_index = import
            .objects
            .iter()
            .position(|obj| obj.recognized_type == "SndData")
            .expect("snd data index");
        let reason = preservation_block_reason_for_change(
            &import.objects[snd_index],
            SpkObjectChangeState::Changed,
        );
        assert!(reason.is_some(), "changed SndData must block");
    }
}
