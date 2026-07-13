//! ID and reference hardening for SPK roundtrip export (Roundtrip Step 7).

use crate::spk_object::{read_common_header, SpkCommonHeader};
use crate::spk_source_match::{SpkAssociationOverallStatus, SpkObjectAssociationResult};

pub fn association_status_allows_id_safe_export(status: &SpkAssociationOverallStatus) -> bool {
    matches!(
        status,
        SpkAssociationOverallStatus::Matched | SpkAssociationOverallStatus::MatchedWithWarnings
    )
}

pub fn association_status_is_unresolved_id_mapping(status: &SpkAssociationOverallStatus) -> bool {
    matches!(
        status,
        SpkAssociationOverallStatus::BlockedUnresolvedIdMapping
    )
}

pub fn reencoded_payload_preserves_common_header_ids(
    source_payload: &[u8],
    encoded_payload: &[u8],
) -> Result<bool, String> {
    let source = read_common_header(source_payload).map_err(|err| err.to_string())?;
    let encoded = read_common_header(encoded_payload).map_err(|err| err.to_string())?;
    Ok(common_header_ids_match_for_export(&source, &encoded))
}

pub fn common_header_ids_match_for_export(
    source: &SpkCommonHeader,
    encoded: &SpkCommonHeader,
) -> bool {
    source == encoded
}

pub fn object_association_has_unresolved_id_block(entry: &SpkObjectAssociationResult) -> bool {
    entry
        .block_reason
        .as_deref()
        .is_some_and(|reason| reason.contains("unresolved ID mapping"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spk_source_match::associate_spk_xml_with_source;
    use crate::spk_write::export_source_backed_spk;
    use crate::spk_xml::convert_spk_bytes_to_xml;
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

    fn load_reference_xml(name: &str) -> String {
        fs::read_to_string(references_dir().join(name))
            .unwrap_or_else(|err| panic!("read {name}: {err}"))
    }

    #[test]
    fn reference_326931fb_reference_xml_blocks_unresolved_id_mapping() {
        let source = load_reference_spk("326931fb.spk");
        let xml = load_reference_xml("326931fb.spk.xml");
        let association = associate_spk_xml_with_source(&xml, &source);
        assert!(association_status_is_unresolved_id_mapping(
            &association.overall_status
        ));
        let export = export_source_backed_spk(&xml, &source, false);
        assert_eq!(
            export.overall_status,
            crate::spk_write::SpkExportOverallStatus::BlockedAssociationFailed
        );
    }

    #[test]
    fn reference_326931fb_generated_xml_exports_with_preserved_ids() {
        let source = load_reference_spk("326931fb.spk");
        let xml = convert_spk_bytes_to_xml(&source).expect("convert");
        let export = export_source_backed_spk(&xml, &source, false);
        assert_eq!(
            export.overall_status,
            crate::spk_write::SpkExportOverallStatus::Success
        );
    }

    #[test]
    fn changed_play_event_reencode_preserves_common_header_ids() {
        let source = load_reference_spk("0000462b.spk");
        let mut xml = convert_spk_bytes_to_xml(&source).expect("convert");
        xml = xml.replace(
            "<fValPitchStat>1</fValPitchStat>",
            "<fValPitchStat>0.8</fValPitchStat>",
        );
        let export = export_source_backed_spk(&xml, &source, false);
        assert_eq!(
            export.overall_status,
            crate::spk_write::SpkExportOverallStatus::Success
        );
        let reencoded = export
            .objects
            .iter()
            .find(|obj| obj.encoded_payload.is_some())
            .expect("re-encoded object");
        let source_container = crate::spk_container::parse_spk_container(&source).expect("parse");
        let source_entry = source_container
            .objects
            .iter()
            .find(|entry| entry.index == reencoded.source_index)
            .expect("source entry");
        let source_payload = source_entry.payload(&source);
        let encoded_payload = reencoded.encoded_payload.as_ref().expect("payload");
        assert!(reencoded_payload_preserves_common_header_ids(source_payload, encoded_payload)
            .expect("compare"));
    }
}
