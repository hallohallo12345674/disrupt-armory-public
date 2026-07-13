//! SPK container writer and source-backed roundtrip export (Roundtrip Steps 3–8).
//!
//! Rebuilds a valid SPK container from imported XML plus a source SPK.
//! Unchanged objects are preserved byte-for-byte; changed writer-supported objects
//! are re-encoded via [`crate::spk_encode`].

use crate::spk_crc::{descriptor_kind_has_crc_trailer, validate_reencoded_descriptor_crc};
use crate::spk_preservation::preservation_block_reason_for_change;
use crate::spk_container::{parse_spk_container, SpkContainer, SpkObjectEntry, SPK_MAGIC};
use crate::spk_decode::SpkDecodedBody;
use crate::spk_encode::{detect_resource_limiter_layout_b, encode_object_payload, SpkEncodeObjectInput};
use crate::spk_object::{analyze_spk_objects, SpkObjectKind, SpkParsedObject};
use crate::spk_source_match::{
    associate_spk_xml_with_source, SpkAssociationOverallStatus, SpkObjectAssociationResult,
    SpkObjectChangeState, SpkObjectMatchStatus,
};
use crate::spk_xml_import::{import_spk_xml, SpkExportabilityStatus, SpkImportedObject, SpkXmlImportReport};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpkExportOverallStatus {
    Success,
    BlockedAssociationFailed,
    BlockedObjectChanged,
    BlockedObjectIssue,
    BlockedReEncodeFailed,
    BlockedValidationFailed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpkObjectWriteStrategy {
    SourcePreserved,
    ReEncoded,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpkExportObjectResult {
    pub xml_index: usize,
    pub source_index: u32,
    pub write_strategy: SpkObjectWriteStrategy,
    pub object_id: u32,
    pub object_size: u32,
    #[serde(skip_serializing)]
    pub encoded_payload: Option<Vec<u8>>,
    pub crc_rebuilt: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpkContainerValidation {
    pub passed: bool,
    pub magic_ok: bool,
    pub object_count_ok: bool,
    pub id_table_ok: bool,
    pub alignment_ok: bool,
    pub parse_ok: bool,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpkObjectValidation {
    pub passed: bool,
    pub object_count_ok: bool,
    pub object_ids_ok: bool,
    pub types_ok: bool,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpkExportReport {
    pub overall_status: SpkExportOverallStatus,
    #[serde(skip_serializing)]
    pub output: Option<Vec<u8>>,
    pub association_status: SpkAssociationOverallStatus,
    pub source_preserved_count: usize,
    pub re_encoded_count: usize,
    pub crc_rebuilt_count: usize,
    pub blocked_reason: Option<String>,
    pub objects: Vec<SpkExportObjectResult>,
    pub container_validation: Option<SpkContainerValidation>,
    pub object_validation: Option<SpkObjectValidation>,
    pub binary_identical_to_source: bool,
    pub diagnostics: Vec<String>,
}

pub fn export_unchanged_source_backed_spk(
    xml: &str,
    source_spk: &[u8],
) -> SpkExportReport {
    export_source_backed_spk(xml, source_spk, true)
}

pub fn export_source_backed_spk(
    xml: &str,
    source_spk: &[u8],
    unchanged_only: bool,
) -> SpkExportReport {
    let association = associate_spk_xml_with_source(xml, source_spk);
    let xml_report = import_spk_xml(xml);
    let mut diagnostics = association.diagnostics.clone();

    if xml_report.parse_error.is_some() || xml_report.overall_status == "invalid" {
        return blocked_report(
            SpkExportOverallStatus::BlockedAssociationFailed,
            association.overall_status,
            format!(
                "XML import failed: {}",
                xml_report
                    .parse_error
                    .as_deref()
                    .unwrap_or("invalid SPK XML")
            ),
            diagnostics,
        );
    }

    if !association_allows_export(&association.overall_status) {
        let status = association.overall_status.clone();
        return blocked_report(
            SpkExportOverallStatus::BlockedAssociationFailed,
            status.clone(),
            format!("source association blocked export: {:?}", status),
            diagnostics,
        );
    }

    let source_container = match parse_spk_container(source_spk) {
        Ok(container) => container,
        Err(err) => {
            diagnostics.push(format!("source SPK container parse failed: {err}"));
            return blocked_report(
                SpkExportOverallStatus::BlockedAssociationFailed,
                association.overall_status,
                format!("source SPK container parse failed: {err}"),
                diagnostics,
            );
        }
    };

    let source_analysis = match analyze_spk_objects(source_spk) {
        Ok(report) => report,
        Err(err) => {
            diagnostics.push(format!("source SPK object analysis failed: {err}"));
            return blocked_report(
                SpkExportOverallStatus::BlockedAssociationFailed,
                association.overall_status,
                format!("source SPK object analysis failed: {err}"),
                diagnostics,
            );
        }
    };

    let xml_objects: Vec<&SpkObjectAssociationResult> = association
        .objects
        .iter()
        .filter(|entry| entry.xml_index != usize::MAX)
        .collect();

    if xml_objects.len() != association.xml_object_count {
        diagnostics.push("association report missing XML object entries".to_string());
        return blocked_report(
            SpkExportOverallStatus::BlockedAssociationFailed,
            association.overall_status,
            "association report missing XML object entries".to_string(),
            diagnostics,
        );
    }

    let mut write_objects = Vec::with_capacity(xml_objects.len());
    let mut source_preserved_count = 0usize;
    let mut re_encoded_count = 0usize;
    let mut crc_rebuilt_count = 0usize;

    for entry in &xml_objects {
        if let Some(reason) = &entry.block_reason {
            diagnostics.push(format!("object {}: {reason}", entry.xml_index));
            return blocked_report(
                SpkExportOverallStatus::BlockedObjectIssue,
                association.overall_status,
                format!("object {} blocked: {reason}", entry.xml_index),
                diagnostics,
            );
        }

        if !object_match_allows_export(entry) {
            return blocked_report(
                SpkExportOverallStatus::BlockedObjectIssue,
                association.overall_status,
                format!(
                    "object {} has unsupported match status {:?}",
                    entry.xml_index, entry.match_status
                ),
                diagnostics,
            );
        }

        let xml_obj = xml_report
            .objects
            .get(entry.xml_index)
            .unwrap_or_else(|| panic!("missing xml import object {}", entry.xml_index));
        let source_index = entry.source_index.expect("matched object has source index");
        let source_entry = source_container
            .objects
            .iter()
            .find(|object| object.index == source_index)
            .expect("source container entry exists");
        let source_obj = source_analysis
            .objects
            .iter()
            .find(|object| object.index == source_index)
            .expect("source analyzed object exists");

        match entry.change_state {
            SpkObjectChangeState::Unchanged => {
                if !entry.source_payload_available {
                    return blocked_report(
                        SpkExportOverallStatus::BlockedObjectIssue,
                        association.overall_status,
                        format!(
                            "object {} requires source payload but none is available",
                            entry.xml_index
                        ),
                        diagnostics,
                    );
                }
                write_objects.push(SpkExportObjectResult {
                    xml_index: entry.xml_index,
                    source_index,
                    write_strategy: SpkObjectWriteStrategy::SourcePreserved,
                    object_id: export_object_id_for_entry(xml_obj, entry, source_entry),
                    object_size: source_entry.object_size,
                    encoded_payload: None,
                    crc_rebuilt: None,
                });
                source_preserved_count += 1;
            }
            SpkObjectChangeState::Changed => {
                if unchanged_only {
                    return blocked_report(
                        SpkExportOverallStatus::BlockedObjectChanged,
                        association.overall_status,
                        format!(
                            "object {} changed and requires re-encoding (unchanged-only export)",
                            entry.xml_index
                        ),
                        diagnostics,
                    );
                }
                if id_remap_only_change(&entry.changed_fields) {
                    if !entry.source_payload_available {
                        return blocked_report(
                            SpkExportOverallStatus::BlockedObjectIssue,
                            association.overall_status,
                            format!(
                                "object {} requires source payload for id remap but none is available",
                                entry.xml_index
                            ),
                            diagnostics,
                        );
                    }
                    write_objects.push(SpkExportObjectResult {
                        xml_index: entry.xml_index,
                        source_index,
                        write_strategy: SpkObjectWriteStrategy::SourcePreserved,
                        object_id: export_object_id_for_entry(xml_obj, entry, source_entry),
                        object_size: source_entry.object_size,
                        encoded_payload: None,
                        crc_rebuilt: None,
                    });
                    source_preserved_count += 1;
                    continue;
                }
                if let Some(reason) =
                    preservation_block_reason_for_change(xml_obj, entry.change_state)
                {
                    diagnostics.push(format!("object {}: {reason}", entry.xml_index));
                    return blocked_report(
                        SpkExportOverallStatus::BlockedReEncodeFailed,
                        association.overall_status,
                        format!("object {} preservation policy blocks change: {reason}", entry.xml_index),
                        diagnostics,
                    );
                }
                let encoded_payload = match prepare_reencoded_payload(
                    xml_obj,
                    source_obj,
                    source_spk,
                    source_entry,
                ) {
                    Ok(payload) => payload,
                    Err(reason) => {
                        diagnostics.push(format!("object {}: {reason}", entry.xml_index));
                        return blocked_report(
                            SpkExportOverallStatus::BlockedReEncodeFailed,
                            association.overall_status,
                            format!("object {} re-encode failed: {reason}", entry.xml_index),
                            diagnostics,
                        );
                    }
                };
                let kind = recognized_type_to_kind(&xml_obj.recognized_type)
                    .expect("re-encoded object has supported kind");
                let crc_rebuilt = if descriptor_kind_has_crc_trailer(&kind) {
                    match validate_reencoded_descriptor_crc(&encoded_payload) {
                        Ok(validation) if validation.valid => {
                            crc_rebuilt_count += 1;
                            Some(true)
                        }
                        Ok(validation) => {
                            diagnostics.push(format!(
                                "object {} CRC validation failed: stored=0x{:08X} calculated=0x{:08X}",
                                entry.xml_index, validation.stored_crc, validation.calculated_crc
                            ));
                            return blocked_report(
                                SpkExportOverallStatus::BlockedReEncodeFailed,
                                association.overall_status,
                                format!(
                                    "object {} re-encoded payload has invalid CRC trailer",
                                    entry.xml_index
                                ),
                                diagnostics,
                            );
                        }
                        Err(reason) => {
                            diagnostics.push(format!("object {}: {reason}", entry.xml_index));
                            return blocked_report(
                                SpkExportOverallStatus::BlockedReEncodeFailed,
                                association.overall_status,
                                format!(
                                    "object {} CRC validation failed: {reason}",
                                    entry.xml_index
                                ),
                                diagnostics,
                            );
                        }
                    }
                } else {
                    None
                };
                write_objects.push(SpkExportObjectResult {
                    xml_index: entry.xml_index,
                    source_index,
                    write_strategy: SpkObjectWriteStrategy::ReEncoded,
                    object_id: export_object_id_for_entry(xml_obj, entry, source_entry),
                    object_size: encoded_payload.len() as u32,
                    encoded_payload: Some(encoded_payload),
                    crc_rebuilt,
                });
                re_encoded_count += 1;
            }
            SpkObjectChangeState::UnknownNotSafelyComparable => {
                return blocked_report(
                    SpkExportOverallStatus::BlockedObjectIssue,
                    association.overall_status,
                    format!(
                        "object {} is not safely comparable ({:?})",
                        entry.xml_index, entry.change_state
                    ),
                    diagnostics,
                );
            }
        }
    }

    let output = write_spk_container(source_spk, &source_container, &write_objects);
    let container_validation = validate_container_level(&output, write_objects.len() as u32);
    if !container_validation.passed {
        diagnostics.extend(container_validation.diagnostics.clone());
        return SpkExportReport {
            overall_status: SpkExportOverallStatus::BlockedValidationFailed,
            output: Some(output),
            association_status: association.overall_status,
            source_preserved_count,
            re_encoded_count,
            crc_rebuilt_count,
            blocked_reason: Some("container validation failed after export".to_string()),
            objects: write_objects,
            container_validation: Some(container_validation),
            object_validation: None,
            binary_identical_to_source: false,
            diagnostics,
        };
    }

    let object_validation = validate_object_level(
        &output,
        source_spk,
        &write_objects,
        &source_container,
        &xml_report,
    );
    if !object_validation.passed {
        diagnostics.extend(object_validation.diagnostics.clone());
        return SpkExportReport {
            overall_status: SpkExportOverallStatus::BlockedValidationFailed,
            output: Some(output),
            association_status: association.overall_status,
            source_preserved_count,
            re_encoded_count,
            crc_rebuilt_count,
            blocked_reason: Some("object validation failed after export".to_string()),
            objects: write_objects,
            container_validation: Some(container_validation),
            object_validation: Some(object_validation),
            binary_identical_to_source: false,
            diagnostics,
        };
    }

    let binary_identical_to_source = re_encoded_count == 0 && output == source_spk;

    SpkExportReport {
        overall_status: SpkExportOverallStatus::Success,
        output: Some(output),
        association_status: association.overall_status,
        source_preserved_count,
        re_encoded_count,
        crc_rebuilt_count,
        blocked_reason: None,
        objects: write_objects,
        container_validation: Some(container_validation),
        object_validation: Some(object_validation),
        binary_identical_to_source,
        diagnostics,
    }
}

fn prepare_reencoded_payload(
    xml_obj: &SpkImportedObject,
    source_obj: &SpkParsedObject,
    source_spk: &[u8],
    source_entry: &SpkObjectEntry,
) -> Result<Vec<u8>, String> {
    if xml_obj.recognized_type == "SndData" {
        return Err("SndData changes require source preservation and cannot be re-encoded".to_string());
    }
    if xml_obj.recognized_type == "Unknown" || xml_obj.raw_payload_hex.is_some() {
        return Err("unsupported top-level object type cannot be re-encoded".to_string());
    }
    if xml_obj.nested_resource_type.as_deref() == Some("UnknownResourceDescriptor") {
        return Err("unsupported nested resource type cannot be re-encoded".to_string());
    }
    if xml_obj.decode_remainder_hex.is_some() {
        return Err("decode remainder requires source-backed preservation".to_string());
    }
    if !matches!(
        xml_obj.exportability.status,
        SpkExportabilityStatus::Exportable
    ) {
        return Err(format!(
            "object exportability {:?} does not allow re-encoding",
            xml_obj.exportability.status
        ));
    }
    let Some(body) = xml_obj.decoded.clone() else {
        return Err("changed object has no decoded body".to_string());
    };
    let kind = recognized_type_to_kind(&xml_obj.recognized_type)
        .ok_or_else(|| format!("unsupported recognized type {}", xml_obj.recognized_type))?;
    if !body_matches_kind(&body, &kind) {
        return Err("decoded body does not match recognized type".to_string());
    }

    let source_payload = source_entry.payload(source_spk);
    let resource_limiter_layout_b = if matches!(kind, SpkObjectKind::ResourceDescriptor) {
        Some(detect_resource_limiter_layout_b(source_payload))
    } else {
        None
    };

    encode_object_payload(&SpkEncodeObjectInput {
        kind: kind.clone(),
        common: source_obj.common.clone(),
        body,
        resource_limiter_layout_b,
    })
    .map_err(|err| err.to_string())
}

fn recognized_type_to_kind(recognized_type: &str) -> Option<SpkObjectKind> {
    match recognized_type {
        "PlayEventDescriptor" => Some(SpkObjectKind::PlayEventDescriptor),
        "SwitchEventDescriptor" => Some(SpkObjectKind::SwitchEventDescriptor),
        "MultiEventDescriptor" => Some(SpkObjectKind::MultiEventDescriptor),
        "StopEventDescriptor" => Some(SpkObjectKind::StopEventDescriptor),
        "ResourceDescriptor" => Some(SpkObjectKind::ResourceDescriptor),
        _ => None,
    }
}

fn body_matches_kind(body: &SpkDecodedBody, kind: &SpkObjectKind) -> bool {
    matches!(
        (kind, body),
        (SpkObjectKind::PlayEventDescriptor, SpkDecodedBody::PlayEvent(_))
            | (SpkObjectKind::SwitchEventDescriptor, SpkDecodedBody::SwitchEvent(_))
            | (SpkObjectKind::MultiEventDescriptor, SpkDecodedBody::MultiEvent(_))
            | (SpkObjectKind::StopEventDescriptor, SpkDecodedBody::StopEvent(_))
            | (SpkObjectKind::ResourceDescriptor, SpkDecodedBody::Resource(_))
    )
}

fn object_has_id_remap(changed_fields: &[String]) -> bool {
    changed_fields
        .iter()
        .any(|field| field == "Id.container_object" || field == "Id.descriptor")
}

fn id_remap_only_change(changed_fields: &[String]) -> bool {
    !changed_fields.is_empty()
        && changed_fields
            .iter()
            .all(|field| field == "Id.container_object" || field == "Id.descriptor")
}

fn export_object_id_for_entry(
    xml_obj: &SpkImportedObject,
    entry: &SpkObjectAssociationResult,
    source_entry: &SpkObjectEntry,
) -> u32 {
    if object_has_id_remap(&entry.changed_fields) {
        xml_obj.common_header.container_object_id
    } else {
        source_entry.object_id
    }
}

fn association_allows_export(status: &SpkAssociationOverallStatus) -> bool {
    matches!(
        status,
        SpkAssociationOverallStatus::Matched | SpkAssociationOverallStatus::MatchedWithWarnings
    )
}

fn object_match_allows_export(entry: &SpkObjectAssociationResult) -> bool {
    matches!(
        entry.match_status,
        SpkObjectMatchStatus::Exact | SpkObjectMatchStatus::AcceptedWithWarning
    )
}

fn blocked_report(
    overall_status: SpkExportOverallStatus,
    association_status: SpkAssociationOverallStatus,
    blocked_reason: String,
    diagnostics: Vec<String>,
) -> SpkExportReport {
    SpkExportReport {
        overall_status,
        output: None,
        association_status,
        source_preserved_count: 0,
        re_encoded_count: 0,
        crc_rebuilt_count: 0,
        blocked_reason: Some(blocked_reason),
        objects: Vec::new(),
        container_validation: None,
        object_validation: None,
        binary_identical_to_source: false,
        diagnostics,
    }
}

fn write_spk_container(
    source_spk: &[u8],
    source_container: &SpkContainer,
    write_objects: &[SpkExportObjectResult],
) -> Vec<u8> {
    let mut output = Vec::new();
    output.extend_from_slice(&SPK_MAGIC.to_le_bytes());
    output.extend_from_slice(&(write_objects.len() as u32).to_le_bytes());

    for write_object in write_objects {
        output.extend_from_slice(&write_object.object_id.to_le_bytes());
    }

    for write_object in write_objects {
        match (&write_object.write_strategy, &write_object.encoded_payload) {
            (SpkObjectWriteStrategy::ReEncoded, Some(payload)) => {
                output.extend_from_slice(&build_object_section_from_payload(payload));
            }
            (SpkObjectWriteStrategy::SourcePreserved, _) => {
                let source_entry = source_container
                    .objects
                    .iter()
                    .find(|entry| entry.index == write_object.source_index)
                    .expect("source entry exists");
                output.extend_from_slice(&copy_object_section_from_source(source_spk, source_entry));
            }
            _ => panic!("re-encoded object missing payload"),
        }
    }

    output
}

fn build_object_section_from_payload(payload: &[u8]) -> Vec<u8> {
    let mut section = Vec::with_capacity(4 + payload.len() + 3);
    section.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    section.extend_from_slice(payload);
    let aligned_end = align_up_4(section.len());
    if aligned_end > section.len() {
        section.resize(aligned_end, 0);
    }
    section
}

fn copy_object_section_from_source(source_spk: &[u8], entry: &SpkObjectEntry) -> Vec<u8> {
    let mut section = Vec::with_capacity(entry.aligned_end - entry.size_offset);
    section.extend_from_slice(&source_spk[entry.size_offset..entry.size_offset + 4]);
    section.extend_from_slice(entry.payload(source_spk));
    if entry.aligned_end > entry.payload_end {
        section.extend_from_slice(&source_spk[entry.payload_end..entry.aligned_end]);
    }
    section
}

fn validate_container_level(output: &[u8], expected_object_count: u32) -> SpkContainerValidation {
    let mut diagnostics = Vec::new();
    let magic_ok = output.len() >= 4 && {
        let magic = u32::from_le_bytes([output[0], output[1], output[2], output[3]]);
        magic == SPK_MAGIC
    };
    if !magic_ok {
        diagnostics.push("exported SPK has invalid magic".to_string());
    }

    let parsed = parse_spk_container(output);
    let parse_ok = parsed.is_ok();
    if !parse_ok {
        diagnostics.push(format!(
            "exported SPK failed container parse: {}",
            parsed
                .as_ref()
                .err()
                .map(|err| err.to_string())
                .unwrap_or_default()
        ));
    }

    let object_count_ok = parsed
        .as_ref()
        .map(|container| container.object_count == expected_object_count)
        .unwrap_or(false);
    if !object_count_ok {
        diagnostics.push(format!(
            "exported object count mismatch (expected {expected_object_count})"
        ));
    }

    let id_table_ok = parsed.is_ok();
    let alignment_ok = parsed
        .as_ref()
        .map(|container| {
            container.objects.iter().all(|entry| {
                entry.aligned_end == align_up_4(entry.payload_end)
                    && entry.aligned_end <= output.len()
            }) && container
                .objects
                .last()
                .map(|entry| entry.aligned_end == output.len())
                .unwrap_or(true)
        })
        .unwrap_or(false);
    if !alignment_ok {
        diagnostics.push("exported SPK alignment validation failed".to_string());
    }

    let passed = magic_ok && parse_ok && object_count_ok && id_table_ok && alignment_ok;
    SpkContainerValidation {
        passed,
        magic_ok,
        object_count_ok,
        id_table_ok,
        alignment_ok,
        parse_ok,
        diagnostics,
    }
}

fn validate_object_level(
    output: &[u8],
    source_spk: &[u8],
    write_objects: &[SpkExportObjectResult],
    source_container: &SpkContainer,
    xml_report: &SpkXmlImportReport,
) -> SpkObjectValidation {
    let mut diagnostics = Vec::new();

    let exported = match analyze_spk_objects(output) {
        Ok(report) => report,
        Err(err) => {
            diagnostics.push(format!("exported SPK object analysis failed: {err}"));
            return SpkObjectValidation {
                passed: false,
                object_count_ok: false,
                object_ids_ok: false,
                types_ok: false,
                diagnostics,
            };
        }
    };

    let source = match analyze_spk_objects(source_spk) {
        Ok(report) => report,
        Err(err) => {
            diagnostics.push(format!("source SPK object analysis failed: {err}"));
            return SpkObjectValidation {
                passed: false,
                object_count_ok: false,
                object_ids_ok: false,
                types_ok: false,
                diagnostics,
            };
        }
    };

    let object_count_ok = exported.objects.len() == write_objects.len()
        && exported.objects.len() == source.objects.len();
    if !object_count_ok {
        diagnostics.push(format!(
            "object count after export: exported={}, expected={}",
            exported.objects.len(),
            write_objects.len()
        ));
    }

    let expected_ids: Vec<u32> = write_objects.iter().map(|entry| entry.object_id).collect();
    let exported_ids: Vec<u32> = exported.objects.iter().map(|entry| entry.object_id).collect();
    let object_ids_ok = exported_ids == expected_ids;
    if !object_ids_ok {
        diagnostics.push("exported object ID sequence mismatch".to_string());
    }

    let types_ok = write_objects.iter().all(|write_object| {
        let Some(exported_obj) = exported.objects.get(write_object.xml_index) else {
            diagnostics.push(format!(
                "exported object missing for xml index {}",
                write_object.xml_index
            ));
            return false;
        };
        let Some(source_entry) = source_container
            .objects
            .iter()
            .find(|entry| entry.index == write_object.source_index)
        else {
            diagnostics.push(format!(
                "source entry missing for xml index {}",
                write_object.xml_index
            ));
            return false;
        };
        let Some(source_obj) = source
            .objects
            .iter()
            .find(|entry| entry.index == write_object.source_index)
        else {
            diagnostics.push(format!(
                "source analyzed object missing for xml index {}",
                write_object.xml_index
            ));
            return false;
        };

        if exported_obj.kind != source_obj.kind {
            diagnostics.push(format!(
                "type mismatch for object {} (xml index {})",
                write_object.source_index, write_object.xml_index
            ));
            return false;
        }

        match write_object.write_strategy {
            SpkObjectWriteStrategy::SourcePreserved => {
                let payload_matches = exported_obj.object_size == source_entry.object_size
                    && object_payload_equal(output, exported_obj, source_spk, source_obj);
                if !payload_matches {
                    diagnostics.push(format!(
                        "payload mismatch for preserved object {} (xml index {})",
                        write_object.source_index, write_object.xml_index
                    ));
                }
                payload_matches
            }
            SpkObjectWriteStrategy::ReEncoded => {
                if !exported_obj.decode_meta.remainder.is_empty() {
                    diagnostics.push(format!(
                        "re-encoded object {} has decode remainder",
                        write_object.xml_index
                    ));
                    return false;
                }
                let Some(expected_body) = xml_report
                    .objects
                    .get(write_object.xml_index)
                    .and_then(|entry| entry.decoded.clone())
                else {
                    diagnostics.push(format!(
                        "missing expected decoded body for re-encoded object {}",
                        write_object.xml_index
                    ));
                    return false;
                };
                exported_obj.decoded.as_ref() == Some(&expected_body)
            }
        }
    });

    let passed = object_count_ok && object_ids_ok && types_ok;
    SpkObjectValidation {
        passed,
        object_count_ok,
        object_ids_ok,
        types_ok,
        diagnostics,
    }
}

fn object_payload_equal(
    exported_spk: &[u8],
    exported_obj: &SpkParsedObject,
    source_spk: &[u8],
    source_obj: &SpkParsedObject,
) -> bool {
    let exported_payload = object_payload_slice(exported_spk, exported_obj);
    let source_payload = object_payload_slice(source_spk, source_obj);
    exported_payload == source_payload
}

fn object_payload_slice<'a>(data: &'a [u8], object: &SpkParsedObject) -> &'a [u8] {
    let start = object.payload_offset;
    let end = start
        .saturating_add(object.object_size as usize)
        .min(data.len());
    if start >= data.len() || start >= end {
        &[]
    } else {
        &data[start..end]
    }
}

fn align_up_4(offset: usize) -> usize {
    (offset + 3) & !3
}

fn kind_name(kind: &SpkObjectKind) -> &'static str {
    match kind {
        SpkObjectKind::SndData => "SndData",
        SpkObjectKind::PlayEventDescriptor => "PlayEventDescriptor",
        SpkObjectKind::SwitchEventDescriptor => "SwitchEventDescriptor",
        SpkObjectKind::MultiEventDescriptor => "MultiEventDescriptor",
        SpkObjectKind::StopEventDescriptor => "StopEventDescriptor",
        SpkObjectKind::ResourceDescriptor => "ResourceDescriptor",
        SpkObjectKind::Unknown { .. } => "Unknown",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpkSemanticValidation {
    pub passed: bool,
    pub association_status: String,
    pub unchanged_object_count: usize,
    pub changed_object_count: usize,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpkExportFlowReport {
    pub export: SpkExportReport,
    pub semantic_validation: Option<SpkSemanticValidation>,
}

pub fn validate_export_semantic_roundtrip(
    input_xml: &str,
    output_spk: &[u8],
) -> SpkSemanticValidation {
    let association = associate_spk_xml_with_source(input_xml, output_spk);
    let mut diagnostics = association.diagnostics.clone();
    let passed = matches!(
        association.overall_status,
        SpkAssociationOverallStatus::Matched | SpkAssociationOverallStatus::MatchedWithWarnings
    ) && association
        .objects
        .iter()
        .all(|entry| entry.block_reason.is_none());
    if !passed {
        diagnostics.push(format!(
            "post-export semantic association status: {:?}",
            association.overall_status
        ));
    }
    let unchanged_object_count = association
        .objects
        .iter()
        .filter(|entry| entry.change_state == SpkObjectChangeState::Unchanged)
        .count();
    let changed_object_count = association
        .objects
        .iter()
        .filter(|entry| entry.change_state == SpkObjectChangeState::Changed)
        .count();
    SpkSemanticValidation {
        passed,
        association_status: format!("{:?}", association.overall_status),
        unchanged_object_count,
        changed_object_count,
        diagnostics,
    }
}

pub fn export_source_backed_spk_with_validation(
    xml: &str,
    source_spk: &[u8],
    unchanged_only: bool,
) -> SpkExportFlowReport {
    let export = export_source_backed_spk(xml, source_spk, unchanged_only);
    let semantic_validation = export
        .output
        .as_ref()
        .filter(|_| export.overall_status == SpkExportOverallStatus::Success)
        .map(|output| validate_export_semantic_roundtrip(xml, output));
    SpkExportFlowReport {
        export,
        semantic_validation,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spk_source_match::SpkAssociationOverallStatus;
    use crate::spk_xml::convert_spk_bytes_to_xml;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn spk_reference_path(name: &str) -> PathBuf {
        Path::new("..")
            .join("docs")
            .join("SPK-XML_Tool")
            .join("references")
            .join(name)
    }

    fn load_reference_spk(name: &str) -> Vec<u8> {
        fs::read(spk_reference_path(name))
            .unwrap_or_else(|err| panic!("failed to read SPK fixture {name}: {err}"))
    }

    fn export_generated_xml_roundtrip(spk_name: &str) -> SpkExportReport {
        let source_spk = load_reference_spk(spk_name);
        let xml = convert_spk_bytes_to_xml(&source_spk).expect("convert SPK to XML");
        export_unchanged_source_backed_spk(&xml, &source_spk)
    }

    fn assert_successful_binary_roundtrip(spk_name: &str) {
        let source_spk = load_reference_spk(spk_name);
        let report = export_generated_xml_roundtrip(spk_name);
        assert_eq!(
            report.overall_status,
            SpkExportOverallStatus::Success,
            "export failed for {spk_name}: {:?}",
            report.blocked_reason
        );
        assert!(report.binary_identical_to_source, "{spk_name} not binary identical");
        assert_eq!(report.source_preserved_count, report.objects.len());
        assert_eq!(report.re_encoded_count, 0);
        assert!(report
            .container_validation
            .as_ref()
            .is_some_and(|validation| validation.passed));
        assert!(report
            .object_validation
            .as_ref()
            .is_some_and(|validation| validation.passed));
        let output = report.output.expect("output bytes");
        assert_eq!(output, source_spk);
        let reparsed = parse_spk_container(&output).expect("reparse exported SPK");
        assert_eq!(reparsed.object_count as usize, report.objects.len());
    }

    #[test]
    fn reference_0000462b_unchanged_roundtrip_is_binary_identical() {
        assert_successful_binary_roundtrip("0000462b.spk");
    }

    #[test]
    fn reference_0004ea64_unchanged_roundtrip_is_binary_identical() {
        assert_successful_binary_roundtrip("0004ea64.spk");
    }

    #[test]
    fn reference_51a918b9_unchanged_roundtrip_is_binary_identical() {
        assert_successful_binary_roundtrip("51a918b9.spk");
    }

    #[test]
    fn reference_326931fb_generated_xml_unchanged_roundtrip_succeeds() {
        assert_successful_binary_roundtrip("326931fb.spk");
    }

    #[test]
    fn reference_multi_and_stop_event_unchanged_roundtrip_succeeds() {
        for name in ["00001655.spk", "0000418b.spk"] {
            assert_successful_binary_roundtrip(name);
        }
    }

    #[test]
    fn changed_xml_blocks_unchanged_only_export() {
        let source_spk = load_reference_spk("0000462b.spk");
        let mut xml = convert_spk_bytes_to_xml(&source_spk).expect("convert");
        xml = xml.replace(
            "<fValPitchStat>1</fValPitchStat>",
            "<fValPitchStat>0.8</fValPitchStat>",
        );
        let report = export_unchanged_source_backed_spk(&xml, &source_spk);
        assert_eq!(
            report.overall_status,
            SpkExportOverallStatus::BlockedObjectChanged
        );
        assert!(report.output.is_none());
    }

    #[test]
    fn semantic_roundtrip_passes_for_unchanged_reference_export() {
        let report = export_generated_xml_roundtrip("0000462b.spk");
        let output = report.output.expect("output");
        let semantic = validate_export_semantic_roundtrip(
            &convert_spk_bytes_to_xml(&load_reference_spk("0000462b.spk")).expect("xml"),
            &output,
        );
        assert!(semantic.passed, "semantic validation failed: {:?}", semantic.diagnostics);
    }

    #[test]
    fn export_flow_includes_semantic_validation_on_success() {
        let source = load_reference_spk("0000462b.spk");
        let xml = convert_spk_bytes_to_xml(&source).expect("convert");
        let flow = export_source_backed_spk_with_validation(&xml, &source, false);
        assert_eq!(flow.export.overall_status, SpkExportOverallStatus::Success);
        let semantic = flow.semantic_validation.expect("semantic validation");
        assert!(semantic.passed);
    }

    #[test]
    fn changed_play_event_float_exports_with_reencode() {
        let source_spk = load_reference_spk("0000462b.spk");
        let mut xml = convert_spk_bytes_to_xml(&source_spk).expect("convert");
        xml = xml.replace(
            "<fValPitchStat>1</fValPitchStat>",
            "<fValPitchStat>0.8</fValPitchStat>",
        );
        let report = export_source_backed_spk(&xml, &source_spk, false);
        assert_eq!(
            report.overall_status,
            SpkExportOverallStatus::Success,
            "export failed: {:?}",
            report.blocked_reason
        );
        assert_eq!(report.re_encoded_count, 1);
        assert_eq!(report.crc_rebuilt_count, 1);
        assert_eq!(report.source_preserved_count, 2);
        assert!(!report.binary_identical_to_source);
        let output = report.output.expect("output");
        let exported = analyze_spk_objects(&output).expect("analyze exported");
        let play = exported
            .objects
            .iter()
            .find(|entry| matches!(entry.kind, SpkObjectKind::PlayEventDescriptor))
            .expect("play event");
        let SpkDecodedBody::PlayEvent(body) = play.decoded.as_ref().expect("decoded") else {
            panic!("expected play event body");
        };
        assert_eq!(body.f_val_pitch_stat, 0.8);
    }

    #[test]
    fn wrong_source_spk_blocks_export() {
        let source_spk = load_reference_spk("0000462b.spk");
        let xml = convert_spk_bytes_to_xml(&source_spk).expect("convert");
        let wrong_source = load_reference_spk("0004ea64.spk");
        let report = export_unchanged_source_backed_spk(&xml, &wrong_source);
        assert_eq!(
            report.overall_status,
            SpkExportOverallStatus::BlockedAssociationFailed
        );
        assert!(matches!(
            report.association_status,
            SpkAssociationOverallStatus::BlockedSourceXmlMismatch
        ));
    }

    #[test]
    fn container_writer_preserves_object_sizes_and_alignment() {
        let source_spk = load_reference_spk("0000462b.spk");
        let report = export_generated_xml_roundtrip("0000462b.spk");
        let output = report.output.expect("output");
        let container = parse_spk_container(&output).expect("parse output");
        let source_container = parse_spk_container(&source_spk).expect("parse source");

        assert_eq!(container.object_count, source_container.object_count);
        for (exported, source) in container.objects.iter().zip(source_container.objects.iter()) {
            assert_eq!(exported.object_id, source.object_id);
            assert_eq!(exported.object_size, source.object_size);
            assert_eq!(
                exported.aligned_end - exported.payload_end,
                source.aligned_end - source.payload_end
            );
            assert_eq!(
                exported.payload(&output),
                source.payload(&source_spk),
                "payload mismatch for object {}",
                exported.index
            );
        }
    }

    #[test]
    fn reference_0004ea64_switch_event_id_clone_exports_with_new_container_id() {
        let source_spk = load_reference_spk("0004ea64.spk");
        let mut xml = convert_spk_bytes_to_xml(&source_spk).expect("convert");
        xml = xml.replace("<Id>322148</Id>", "<Id>3839764</Id>");
        xml = xml.replace("<Id>0004ea64</Id>", "<Id>003a9714</Id>");

        let flow = export_source_backed_spk_with_validation(&xml, &source_spk, false);
        assert_eq!(
            flow.export.overall_status,
            SpkExportOverallStatus::Success,
            "export failed: {:?}",
            flow.export.blocked_reason
        );
        assert_eq!(flow.export.re_encoded_count, 0);
        assert_eq!(flow.export.source_preserved_count, 13);

        let output = flow.export.output.expect("output");
        let exported = analyze_spk_objects(&output).expect("analyze exported");
        let switch = exported.objects.first().expect("switch event");
        assert_eq!(switch.object_id, 0x003a_9714);

        let reconverted = convert_spk_bytes_to_xml(&output).expect("reconvert");
        assert!(reconverted.contains("<Id>3839764</Id>"));
        assert!(reconverted.contains("<Id>003a9714</Id>"));
    }

    #[test]
    fn reference_0004ea64_switch_event_ref_change_exports_with_reencode() {
        let source_spk = load_reference_spk("0004ea64.spk");
        let mut xml = convert_spk_bytes_to_xml(&source_spk).expect("convert");
        xml = xml.replace("<defaultEvent>0004eaa6</defaultEvent>", "<defaultEvent>427986ed</defaultEvent>");
        xml = xml.replace("<eventRef>00110bc7</eventRef>", "<eventRef>427986ed</eventRef>");
        xml = xml.replace("<eventRef>0004eaa6</eventRef>", "<eventRef>427986ed</eventRef>");

        let flow = export_source_backed_spk_with_validation(&xml, &source_spk, false);
        assert_eq!(
            flow.export.overall_status,
            SpkExportOverallStatus::Success,
            "export failed: {:?}",
            flow.export.blocked_reason
        );
        assert_eq!(flow.export.re_encoded_count, 1);
        assert_eq!(flow.export.crc_rebuilt_count, 1);
        assert_eq!(flow.export.source_preserved_count, 12);

        let semantic = flow.semantic_validation.expect("semantic validation");
        assert!(semantic.passed, "semantic validation failed: {:?}", semantic.diagnostics);

        let output = flow.export.output.expect("output");
        let exported = analyze_spk_objects(&output).expect("analyze exported");
        let switch = exported.objects.first().expect("switch event");
        let SpkDecodedBody::SwitchEvent(body) = switch.decoded.as_ref().expect("decoded") else {
            panic!("expected switch event body");
        };
        assert_eq!(body.default_event, 0x4279_86ed);
        assert!(body
            .m_elements
            .iter()
            .all(|element| element.event_ref == 0x4279_86ed));

        let reconverted = convert_spk_bytes_to_xml(&output).expect("reconvert");
        assert!(reconverted.contains("<defaultEvent>427986ed</defaultEvent>"));
        assert!(reconverted.contains("<eventRef>427986ed</eventRef>"));
    }

    #[test]
    fn reparse_object_types_match_source() {
        let source_spk = load_reference_spk("0004ea64.spk");
        let report = export_generated_xml_roundtrip("0004ea64.spk");
        let output = report.output.expect("output");
        let exported = analyze_spk_objects(&output).expect("analyze exported");
        let source = analyze_spk_objects(&source_spk).expect("analyze source");
        assert_eq!(exported.objects.len(), source.objects.len());
        for (exported_obj, source_obj) in exported.objects.iter().zip(source.objects.iter()) {
            assert_eq!(exported_obj.kind, source_obj.kind);
            assert_eq!(kind_name(&exported_obj.kind), kind_name(&source_obj.kind));
            assert_eq!(exported_obj.object_id, source_obj.object_id);
        }
    }
}
