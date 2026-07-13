//! SPK XML workspace indexing for the SPK Inspector (Step 1).
//!
//! Builds a read-only object summary from SPK converter XML using the existing import pipeline.

use std::path::Path;

use crate::models::{SpkXmlIndex, SpkXmlObjectSummary, ValidationMessage, ValidationSeverity};
use crate::spk_preservation::{classify_imported_object, SpkPreservationClass};
use crate::spk_xml::validate_spk_xml_well_formed;
use crate::spk_xml_field_index::index_spk_xml_fields;
use crate::spk_xml_import::{import_spk_xml, SpkExportabilityStatus, SpkImportedObject};

pub fn is_spk_xml_file(path: &Path, source: &str) -> bool {
    let name = path
        .file_name()
        .and_then(|item| item.to_str())
        .unwrap_or_default();
    if !name.to_ascii_lowercase().ends_with(".spk.xml") {
        return false;
    }
    validate_spk_xml_well_formed(source).is_ok()
}

fn exportability_label(status: &SpkExportabilityStatus) -> &'static str {
    match status {
        SpkExportabilityStatus::Exportable => "Exportable",
        SpkExportabilityStatus::ExportableWithPreservedSourceData => {
            "ExportableWithPreservedSourceData"
        }
        SpkExportabilityStatus::BlockedUnsupportedObjectType => "BlockedUnsupportedObjectType",
        SpkExportabilityStatus::BlockedUnsupportedNestedResource => {
            "BlockedUnsupportedNestedResource"
        }
        SpkExportabilityStatus::BlockedUnresolvedIdMapping => "BlockedUnresolvedIdMapping",
        SpkExportabilityStatus::BlockedMissingSourceBinaryData => "BlockedMissingSourceBinaryData",
        SpkExportabilityStatus::BlockedMalformedXml => "BlockedMalformedXml",
        SpkExportabilityStatus::BlockedInvalidFieldValue => "BlockedInvalidFieldValue",
        SpkExportabilityStatus::BlockedAmbiguousStructure => "BlockedAmbiguousStructure",
    }
}

fn preservation_label(class: &SpkPreservationClass) -> &'static str {
    match class {
        SpkPreservationClass::ReEncodable => "ReEncodable",
        SpkPreservationClass::SourceByteExact => "SourceByteExact",
        SpkPreservationClass::Blocked => "Blocked",
    }
}

fn read_only_status(obj: &SpkImportedObject) -> String {
    let preservation = classify_imported_object(obj);
    match preservation.class {
        SpkPreservationClass::SourceByteExact => "source-preserved".to_string(),
        SpkPreservationClass::Blocked => "read-only (blocked)".to_string(),
        SpkPreservationClass::ReEncodable => "read-only".to_string(),
    }
}

fn object_summary(obj: &SpkImportedObject) -> SpkXmlObjectSummary {
    let preservation = classify_imported_object(obj);
    let is_source_preserved = matches!(
        preservation.class,
        SpkPreservationClass::SourceByteExact
    ) || matches!(
        obj.exportability.status,
        SpkExportabilityStatus::ExportableWithPreservedSourceData
    );

    SpkXmlObjectSummary {
        index: obj.index,
        recognized_type: obj.recognized_type.clone(),
        object_id: format!("{:08x}", obj.common_header.container_object_id),
        nested_resource_type: obj.nested_resource_type.clone(),
        exportability_status: exportability_label(&obj.exportability.status).to_string(),
        preservation_class: preservation_label(&preservation.class).to_string(),
        is_source_preserved,
        read_only_status: read_only_status(obj),
    }
}

pub fn index_spk_xml(source: &str) -> SpkXmlIndex {
    let import = import_spk_xml(source);
    let objects: Vec<SpkXmlObjectSummary> = import.objects.iter().map(object_summary).collect();
    let field_index = if import.parse_error.is_none() {
        index_spk_xml_fields(source).ok()
    } else {
        None
    };

    SpkXmlIndex {
        overall_status: import.overall_status,
        object_count: import.object_count,
        fully_writable_count: import.fully_writable_count,
        source_preservation_required_count: import.source_preservation_required_count,
        blocked_count: import.blocked_count,
        parse_error: import.parse_error,
        objects,
        field_index,
    }
}

/// Save-time validation: well-formed XML, semantic import, and exportability re-check.
pub fn validate_spk_xml_for_save(source: &str, file_path: &str) -> Vec<ValidationMessage> {
    let mut validations = Vec::new();

    if let Err(err) = validate_spk_xml_well_formed(source) {
        validations.push(ValidationMessage {
            file_path: file_path.to_string(),
            severity: ValidationSeverity::Error,
            message: format!("SPK XML well-formedness check failed: {err}"),
        });
        return validations;
    }

    let import = import_spk_xml(source);
    if let Some(parse_error) = &import.parse_error {
        validations.push(ValidationMessage {
            file_path: file_path.to_string(),
            severity: ValidationSeverity::Error,
            message: parse_error.clone(),
        });
        return validations;
    }

    for diagnostic in &import.diagnostics {
        if diagnostic.code == "malformed_xml" {
            validations.push(ValidationMessage {
                file_path: file_path.to_string(),
                severity: ValidationSeverity::Error,
                message: format!("[{}] {}", diagnostic.code, diagnostic.message),
            });
        }
    }

    for object in &import.objects {
        if matches!(
            object.exportability.status,
            SpkExportabilityStatus::BlockedInvalidFieldValue
                | SpkExportabilityStatus::BlockedMalformedXml
                | SpkExportabilityStatus::BlockedAmbiguousStructure
        ) {
            let reasons = object.exportability.reasons.join("; ");
            validations.push(ValidationMessage {
                file_path: file_path.to_string(),
                severity: ValidationSeverity::Error,
                message: format!(
                    "object {} ({}) exportability {:?}: {}",
                    object.index, object.recognized_type, object.exportability.status, reasons
                ),
            });
        }
    }

    if validations
        .iter()
        .any(|message| matches!(message.severity, ValidationSeverity::Error))
    {
        return validations;
    }

    validations.push(ValidationMessage {
        file_path: file_path.to_string(),
        severity: ValidationSeverity::Ok,
        message: format!(
            "SPK XML save validation OK ({} objects, {} exportable, {} source-preservation, {} blocked)",
            import.object_count,
            import.fully_writable_count,
            import.source_preservation_required_count,
            import.blocked_count
        ),
    });
    validations
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn load_reference_xml(name: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/SPK-XML_Tool/references")
            .join(name);
        std::fs::read_to_string(&path).unwrap_or_else(|err| {
            panic!("failed to read reference SPK XML {}: {err}", path.display())
        })
    }

    #[test]
    fn is_spk_xml_file_accepts_reference_spk_xml() {
        let path = Path::new("0004ea64.spk.xml");
        let source = load_reference_xml("0004ea64.spk.xml");
        assert!(is_spk_xml_file(path, &source));
    }

    #[test]
    fn is_spk_xml_file_rejects_weapon_xml() {
        let path = Path::new("Weapon.Pistols.Test.xml");
        let source = r#"<?xml version="1.0"?><object name="libobj"></object>"#;
        assert!(!is_spk_xml_file(path, &source));
    }

    #[test]
    fn is_spk_xml_file_rejects_non_root_xml_even_with_spk_extension() {
        let path = Path::new("broken.spk.xml");
        let source = r#"<?xml version="1.0"?><object name="libobj"></object>"#;
        assert!(!is_spk_xml_file(path, &source));
    }

    #[test]
    fn index_spk_xml_reference_has_object_summaries() {
        let source = load_reference_xml("0004ea64.spk.xml");
        let index = index_spk_xml(&source);
        assert!(index.object_count > 0);
        assert_eq!(index.objects.len(), index.object_count);
        assert!(index.objects.iter().all(|obj| !obj.recognized_type.is_empty()));
        assert!(index.objects.iter().all(|obj| obj.object_id.len() == 8));
        assert!(index
            .objects
            .iter()
            .any(|obj| obj.recognized_type.contains("Event") || obj.recognized_type.contains("Resource")));
    }

    #[test]
    fn validate_spk_xml_for_save_accepts_reference() {
        let source = load_reference_xml("0004ea64.spk.xml");
        let validations = validate_spk_xml_for_save(&source, "0004ea64.spk.xml");
        assert!(validations.iter().any(|message| {
            matches!(message.severity, ValidationSeverity::Ok)
                && message.message.contains("SPK XML save validation OK")
        }));
    }

    #[test]
    fn validate_spk_xml_for_save_rejects_malformed_xml() {
        let validations = validate_spk_xml_for_save("<Root><Elem></Root>", "broken.spk.xml");
        assert!(validations.iter().any(|message| {
            matches!(message.severity, ValidationSeverity::Error)
        }));
    }

    #[test]
    fn validate_spk_xml_for_save_rejects_invalid_field_value() {
        let source = load_reference_xml("0004ea64.spk.xml").replace("0004eaa6", "0004eaZZ");
        let validations = validate_spk_xml_for_save(&source, "0004ea64.spk.xml");
        assert!(validations.iter().any(|message| {
            matches!(message.severity, ValidationSeverity::Error)
        }));
    }

    #[test]
    fn index_spk_xml_marks_snd_data_source_preserved() {
        use crate::spk_xml::convert_spk_bytes_to_xml;

        let data = fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../docs/SPK-XML_Tool/references/0000462b.spk"),
        )
        .expect("reference SPK");
        let xml = convert_spk_bytes_to_xml(&data).expect("convert reference SPK");
        let index = index_spk_xml(&xml);
        let snd = index
            .objects
            .iter()
            .find(|obj| obj.recognized_type == "SndData")
            .expect("converted reference should contain SndData");
        assert!(snd.is_source_preserved);
        assert_eq!(snd.preservation_class, "SourceByteExact");
        assert_eq!(snd.read_only_status, "source-preserved");
    }

    #[test]
    fn saved_workspace_xml_export_roundtrip_is_reconvertible() {
        use crate::spk_container::parse_spk_container;
        use crate::spk_object::analyze_spk_objects;
        use crate::spk_write::{export_source_backed_spk_with_validation, SpkExportOverallStatus};
        use crate::spk_xml::convert_spk_bytes_to_xml;

        let source_spk = fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../docs/SPK-XML_Tool/references/0004ea64.spk"),
        )
        .expect("read reference SPK");
        let xml = convert_spk_bytes_to_xml(&source_spk).expect("convert reference SPK to XML");

        let dir = std::env::temp_dir().join(format!(
            "lib-analyse-tool-spk-export-roundtrip-{}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        let xml_path = dir.join("0004ea64.spk.xml");
        fs::write(&xml_path, &xml).expect("write saved workspace SPK XML");
        let saved_xml = fs::read_to_string(&xml_path).expect("read saved workspace SPK XML");

        let flow = export_source_backed_spk_with_validation(&saved_xml, &source_spk, false);
        assert_eq!(
            flow.export.overall_status,
            SpkExportOverallStatus::Success,
            "workspace export failed: {:?}",
            flow.export.blocked_reason
        );
        let exported = flow
            .export
            .output
            .expect("exported SPK bytes from saved workspace XML");
        assert!(flow
            .semantic_validation
            .as_ref()
            .is_some_and(|validation| validation.passed));

        let reconverted = convert_spk_bytes_to_xml(&exported).expect("re-convert exported SPK");
        assert!(validate_spk_xml_well_formed(&reconverted).is_ok());
        let reparsed = parse_spk_container(&exported).expect("reparse exported SPK container");
        let analyzed = analyze_spk_objects(&exported).expect("reanalyze exported SPK objects");
        assert_eq!(reparsed.object_count as usize, analyzed.objects.len());
        assert_eq!(reparsed.object_count as usize, flow.export.objects.len());

        let _ = fs::remove_dir_all(dir);
    }
}
