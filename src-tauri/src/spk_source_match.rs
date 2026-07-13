//! SPK XML source association, object matching and change analysis (Issue #93, Roundtrip Step 2).
//!
//! Matches imported SPK XML objects against a source SPK using the existing parse/decode pipeline.
//! No SPK writer, no UI, no Tauri expose.

use crate::spk_decode::{
    SpkDecodedBody, SpkEventCommonFields, SpkMultiEventBody, SpkNestedResourceBody,
    SpkPlayEventBody, SpkResourceBody, SpkSampleResourceBody, SpkStopEventBody, SpkSwitchEventBody,
    SpkSwitchResourceBody, SpkToolSourceFormat,
};
use crate::spk_object::{
    analyze_spk_objects, SpkNestedResourceKind, SpkObjectKind, SpkParsedObject,
};
use crate::spk_xml_import::{import_spk_xml, SpkImportedObject, SpkXmlCommonHeader, SpkXmlImportReport};
use std::collections::HashSet;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpkAssociationOverallStatus {
    Matched,
    MatchedWithWarnings,
    BlockedMalformedXml,
    BlockedSourceXmlMismatch,
    BlockedAmbiguousObjectMapping,
    BlockedMissingSourceObject,
    BlockedUnexpectedSourceObject,
    BlockedUnresolvedIdMapping,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpkObjectMatchStatus {
    Exact,
    AcceptedWithWarning,
    NotMatched,
    Ambiguous,
    MissingSource,
    UnexpectedSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpkObjectChangeState {
    Unchanged,
    Changed,
    UnknownNotSafelyComparable,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpkObjectAssociationResult {
    pub xml_index: usize,
    pub source_index: Option<u32>,
    pub match_status: SpkObjectMatchStatus,
    pub match_evidence: Vec<String>,
    pub change_state: SpkObjectChangeState,
    pub changed_fields: Vec<String>,
    pub preservation_required: bool,
    pub source_payload_available: bool,
    pub block_reason: Option<String>,
    pub ambiguous_candidate_indices: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpkSourceAssociationReport {
    pub overall_status: SpkAssociationOverallStatus,
    pub xml_object_count: usize,
    pub source_object_count: usize,
    pub matched_count: usize,
    pub unchanged_count: usize,
    pub changed_count: usize,
    pub unknown_change_count: usize,
    pub blocked_object_count: usize,
    pub objects: Vec<SpkObjectAssociationResult>,
    pub diagnostics: Vec<String>,
}

pub fn associate_spk_xml_with_source(
    xml: &str,
    source_spk: &[u8],
) -> SpkSourceAssociationReport {
    let xml_report = import_spk_xml(xml);
    if xml_report.parse_error.is_some() || xml_report.overall_status == "invalid" {
        return blocked_report(
            SpkAssociationOverallStatus::BlockedMalformedXml,
            &xml_report,
            0,
            vec![format!(
                "XML import failed: {}",
                xml_report
                    .parse_error
                    .as_deref()
                    .unwrap_or("invalid SPK XML")
            )],
        );
    }

    let source_report = match analyze_spk_objects(source_spk) {
        Ok(report) => report,
        Err(err) => {
            return blocked_report(
                SpkAssociationOverallStatus::BlockedSourceXmlMismatch,
                &xml_report,
                0,
                vec![format!("source SPK analysis failed: {err}")],
            );
        }
    };

    let source_count = source_report.objects.len();
    if xml_report.object_count != source_count {
        return blocked_report(
            SpkAssociationOverallStatus::BlockedSourceXmlMismatch,
            &xml_report,
            source_count,
            vec![format!(
                "object count mismatch: XML has {}, source has {}",
                xml_report.object_count, source_count
            )],
        );
    }

    if type_sequence_mismatches(&xml_report, &source_report.objects) {
        return blocked_report(
            SpkAssociationOverallStatus::BlockedSourceXmlMismatch,
            &xml_report,
            source_count,
            vec!["top-level type sequence mismatch between XML and source".to_string()],
        );
    }

    let mut objects = Vec::new();
    let mut used_source_indices = HashSet::new();
    let mut diagnostics = Vec::new();
    let mut has_warning_match = false;
    let mut has_ambiguous = false;
    let mut has_not_matched = false;
    let mut has_unresolved = false;

    for xml_obj in &xml_report.objects {
        let candidates = find_match_candidates(xml_obj, &source_report.objects);
        let preferred_index = xml_obj.index as u32;
        let result = resolve_object_match(
            xml_obj,
            preferred_index,
            &candidates,
            &source_report.objects,
            source_spk,
            &xml_report.objects,
        );

        if matches!(
            result.match_status,
            SpkObjectMatchStatus::AcceptedWithWarning
        ) {
            has_warning_match = true;
        }
        if matches!(result.match_status, SpkObjectMatchStatus::Ambiguous) {
            has_ambiguous = true;
        }
        if matches!(
            result.match_status,
            SpkObjectMatchStatus::NotMatched | SpkObjectMatchStatus::MissingSource
        ) {
            has_not_matched = true;
        }
        if is_unresolved_id_mapping_block_reason(result.block_reason.as_deref()) {
            has_unresolved = true;
        }
        if let Some(source_index) = result.source_index {
            used_source_indices.insert(source_index);
        }
        if let Some(reason) = &result.block_reason {
            diagnostics.push(format!("object {}: {reason}", result.xml_index));
        }
        objects.push(result);
    }

    for source_obj in &source_report.objects {
        if !used_source_indices.contains(&source_obj.index) {
            has_not_matched = true;
            objects.push(SpkObjectAssociationResult {
                xml_index: usize::MAX,
                source_index: Some(source_obj.index),
                match_status: SpkObjectMatchStatus::UnexpectedSource,
                match_evidence: vec![format!(
                    "source object {} has no XML counterpart",
                    source_obj.index
                )],
                change_state: SpkObjectChangeState::UnknownNotSafelyComparable,
                changed_fields: Vec::new(),
                preservation_required: false,
                source_payload_available: source_payload_available(source_spk, source_obj),
                block_reason: Some("unexpected source object".to_string()),
                ambiguous_candidate_indices: Vec::new(),
            });
            diagnostics.push(format!(
                "source object {} has no XML counterpart",
                source_obj.index
            ));
        }
    }

    objects.sort_by_key(|entry| {
        if entry.xml_index == usize::MAX {
            (1, entry.source_index.unwrap_or(u32::MAX))
        } else {
            (0, entry.xml_index as u32)
        }
    });

    let matched_count = objects
        .iter()
        .filter(|entry| {
            matches!(
                entry.match_status,
                SpkObjectMatchStatus::Exact | SpkObjectMatchStatus::AcceptedWithWarning
            )
        })
        .count();
    let unchanged_count = objects
        .iter()
        .filter(|entry| entry.change_state == SpkObjectChangeState::Unchanged)
        .count();
    let changed_count = objects
        .iter()
        .filter(|entry| entry.change_state == SpkObjectChangeState::Changed)
        .count();
    let unknown_change_count = objects
        .iter()
        .filter(|entry| entry.change_state == SpkObjectChangeState::UnknownNotSafelyComparable)
        .count();
    let blocked_object_count = objects
        .iter()
        .filter(|entry| entry.block_reason.is_some())
        .count();

    let overall_status = if has_unresolved {
        SpkAssociationOverallStatus::BlockedUnresolvedIdMapping
    } else if has_ambiguous {
        SpkAssociationOverallStatus::BlockedAmbiguousObjectMapping
    } else if objects
        .iter()
        .any(|entry| entry.match_status == SpkObjectMatchStatus::MissingSource)
    {
        SpkAssociationOverallStatus::BlockedMissingSourceObject
    } else if objects
        .iter()
        .any(|entry| entry.match_status == SpkObjectMatchStatus::UnexpectedSource)
    {
        SpkAssociationOverallStatus::BlockedUnexpectedSourceObject
    } else if has_not_matched {
        SpkAssociationOverallStatus::BlockedSourceXmlMismatch
    } else if has_warning_match {
        SpkAssociationOverallStatus::MatchedWithWarnings
    } else {
        SpkAssociationOverallStatus::Matched
    };

    SpkSourceAssociationReport {
        overall_status,
        xml_object_count: xml_report.object_count,
        source_object_count: source_count,
        matched_count,
        unchanged_count,
        changed_count,
        unknown_change_count,
        blocked_object_count,
        objects,
        diagnostics,
    }
}

const UNRESOLVED_ID_MAPPING_REASON: &str = "unresolved ID mapping";

fn is_unresolved_id_mapping_block_reason(reason: Option<&str>) -> bool {
    reason.is_some_and(|reason| {
        reason.starts_with("BlockedUnresolvedIdMapping")
            || reason.contains(UNRESOLVED_ID_MAPPING_REASON)
    })
}

fn blocked_report(
    overall_status: SpkAssociationOverallStatus,
    xml_report: &SpkXmlImportReport,
    source_object_count: usize,
    diagnostics: Vec<String>,
) -> SpkSourceAssociationReport {
    SpkSourceAssociationReport {
        overall_status,
        xml_object_count: xml_report.object_count,
        source_object_count,
        matched_count: 0,
        unchanged_count: 0,
        changed_count: 0,
        unknown_change_count: 0,
        blocked_object_count: xml_report.object_count,
        objects: Vec::new(),
        diagnostics,
    }
}

fn type_sequence_mismatches(
    xml_report: &SpkXmlImportReport,
    source_objects: &[SpkParsedObject],
) -> bool {
    xml_report.objects.iter().zip(source_objects.iter()).any(
        |(xml_obj, source_obj)| kind_to_type_name(&source_obj.kind) != xml_obj.recognized_type,
    )
}

fn kind_to_type_name(kind: &SpkObjectKind) -> &str {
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

fn nested_type_from_source(source_obj: &SpkParsedObject) -> Option<String> {
    if let Some(SpkDecodedBody::Resource(resource)) = &source_obj.decoded {
        return Some(match &resource.nested {
            SpkNestedResourceBody::Sample(_) => "SampleResourceDescriptor".to_string(),
            SpkNestedResourceBody::Switch(_) => "SwitchResourceDescriptor".to_string(),
            SpkNestedResourceBody::Unknown { .. } => "UnknownResourceDescriptor".to_string(),
        });
    }

    source_obj.nested_resource.as_ref().map(|info| {
        match info.kind {
            SpkNestedResourceKind::SampleResourceDescriptor => {
                "SampleResourceDescriptor".to_string()
            }
            SpkNestedResourceKind::SwitchResourceDescriptor => {
                "SwitchResourceDescriptor".to_string()
            }
            SpkNestedResourceKind::Unknown { .. } => "UnknownResourceDescriptor".to_string(),
            SpkNestedResourceKind::NotFound => "UnknownResourceDescriptor".to_string(),
        }
    })
}

fn find_match_candidates(
    xml_obj: &SpkImportedObject,
    source_objects: &[SpkParsedObject],
) -> Vec<u32> {
    let hard = find_hard_match_candidates(xml_obj, source_objects);
    if !hard.is_empty() {
        return hard;
    }
    find_clone_match_candidates(xml_obj, source_objects)
}

fn find_clone_match_candidates(
    xml_obj: &SpkImportedObject,
    source_objects: &[SpkParsedObject],
) -> Vec<u32> {
    source_objects
        .iter()
        .filter(|source_obj| clone_match(xml_obj, source_obj))
        .map(|source_obj| source_obj.index)
        .collect()
}

fn clone_match(xml_obj: &SpkImportedObject, source_obj: &SpkParsedObject) -> bool {
    if xml_obj.recognized_type != "SwitchEventDescriptor" {
        return false;
    }
    if kind_to_type_name(&source_obj.kind) != xml_obj.recognized_type {
        return false;
    }
    if xml_obj.index != source_obj.index as usize {
        return false;
    }
    if !common_header_fields_match(&xml_obj.common_header, &source_obj.common) {
        return false;
    }
    xml_event_ids_are_consistent(xml_obj)
}

fn xml_event_ids_are_consistent(xml_obj: &SpkImportedObject) -> bool {
    let Some(ref_hex) = &xml_obj.event_descriptor_id_ref else {
        return false;
    };
    let Ok(parsed) = u32::from_str_radix(ref_hex, 16) else {
        return false;
    };
    parsed == xml_obj.common_header.container_object_id
}

fn find_hard_match_candidates(
    xml_obj: &SpkImportedObject,
    source_objects: &[SpkParsedObject],
) -> Vec<u32> {
    source_objects
        .iter()
        .filter(|source_obj| hard_match(xml_obj, source_obj))
        .map(|source_obj| source_obj.index)
        .collect()
}

fn hard_match(xml_obj: &SpkImportedObject, source_obj: &SpkParsedObject) -> bool {
    if kind_to_type_name(&source_obj.kind) != xml_obj.recognized_type {
        return false;
    }

    if xml_obj.common_header.container_object_id != source_obj.object_id {
        return false;
    }

    if !common_header_fields_match(&xml_obj.common_header, &source_obj.common) {
        return false;
    }

    match xml_obj.recognized_type.as_str() {
        "PlayEventDescriptor"
        | "SwitchEventDescriptor"
        | "MultiEventDescriptor"
        | "StopEventDescriptor" => {
            if let Some(event_id_ref) = &xml_obj.event_descriptor_id_ref {
                let expected = format!("{:08x}", source_obj.object_id);
                if !event_id_ref.eq_ignore_ascii_case(&expected) {
                    return false;
                }
            }
        }
        "ResourceDescriptor" => {
            let Some(xml_resource) = xml_resource_body(xml_obj) else {
                return false;
            };
            let Some(source_resource) = source_resource_body(source_obj) else {
                return false;
            };
            if xml_resource.descriptor_id != source_resource.descriptor_id {
                return false;
            }
            let xml_nested = xml_obj.nested_resource_type.as_deref();
            let source_nested = nested_type_from_source(source_obj);
            if xml_nested != source_nested.as_deref() {
                return false;
            }
        }
        "Unknown" | "SndData" => {}
        _ => return false,
    }

    true
}

fn resolve_object_match(
    xml_obj: &SpkImportedObject,
    preferred_index: u32,
    candidates: &[u32],
    source_objects: &[SpkParsedObject],
    source_spk: &[u8],
    all_xml_objects: &[SpkImportedObject],
) -> SpkObjectAssociationResult {
    let preservation_required = preservation_required_for_xml(xml_obj);
    let base = SpkObjectAssociationResult {
        xml_index: xml_obj.index,
        source_index: None,
        match_status: SpkObjectMatchStatus::NotMatched,
        match_evidence: Vec::new(),
        change_state: SpkObjectChangeState::UnknownNotSafelyComparable,
        changed_fields: Vec::new(),
        preservation_required,
        source_payload_available: false,
        block_reason: None,
        ambiguous_candidate_indices: Vec::new(),
    };

    if candidates.is_empty() {
        return SpkObjectAssociationResult {
            match_status: SpkObjectMatchStatus::MissingSource,
            block_reason: Some("no matching source object".to_string()),
            ..base
        };
    }

    if candidates.len() > 1 {
        return SpkObjectAssociationResult {
            match_status: SpkObjectMatchStatus::Ambiguous,
            ambiguous_candidate_indices: candidates.to_vec(),
            block_reason: Some("ambiguous object mapping".to_string()),
            ..base
        };
    }

    let source_index = candidates[0];
    let Some(source_obj) = source_objects
        .iter()
        .find(|entry| entry.index == source_index)
    else {
        return SpkObjectAssociationResult {
            match_status: SpkObjectMatchStatus::MissingSource,
            block_reason: Some("matched source index not found".to_string()),
            ..base
        };
    };

    let mut evidence = build_match_evidence(xml_obj, source_obj, preferred_index);
    let match_status = if source_index == preferred_index {
        SpkObjectMatchStatus::Exact
    } else {
        evidence.push(format!(
            "matched source index {source_index} differs from XML index {preferred_index}"
        ));
        SpkObjectMatchStatus::AcceptedWithWarning
    };

    let payload_available = source_payload_available(source_spk, source_obj);
    let (change_state, changed_fields, block_reason) =
        analyze_change_state(xml_obj, source_obj, source_spk, all_xml_objects);

    SpkObjectAssociationResult {
        source_index: Some(source_index),
        match_status,
        match_evidence: evidence,
        change_state,
        changed_fields,
        source_payload_available: payload_available,
        block_reason,
        ..base
    }
}

fn build_match_evidence(
    xml_obj: &SpkImportedObject,
    source_obj: &SpkParsedObject,
    preferred_index: u32,
) -> Vec<String> {
    let mut evidence = vec![
        "same top-level type".to_string(),
        format!("same container object id (0x{:08X})", source_obj.object_id),
    ];
    if source_obj.index == preferred_index {
        evidence.push("same object index".to_string());
    }
    if common_header_fields_match(&xml_obj.common_header, &source_obj.common) {
        evidence.push("same common header fields".to_string());
    }
    if xml_obj.event_descriptor_id_ref.is_some() {
        if xml_obj.common_header.container_object_id == source_obj.object_id {
            evidence.push("same event container id reference (hex)".to_string());
        } else {
            evidence.push("clone/id remap from source template".to_string());
        }
    }
    if let (Some(xml_resource), Some(source_resource)) =
        (xml_resource_body(xml_obj), source_resource_body(source_obj))
    {
        if xml_resource.descriptor_id == source_resource.descriptor_id {
            evidence.push("same resource descriptor id".to_string());
        }
    }
    if let Some(nested) = xml_obj.nested_resource_type.as_ref() {
        evidence.push(format!("same nested resource type ({nested})"));
    }
    evidence
}

fn common_header_fields_match(
    xml_header: &SpkXmlCommonHeader,
    source_common: &crate::spk_object::SpkCommonHeader,
) -> bool {
    xml_header.unk1 == source_common.unk1
        && xml_header.unk2 == source_common.unk2
        && xml_header.unk3 == source_common.unk3
        && xml_header.unk4 == source_common.unk4
        && xml_header.unk5 == source_common.unk5
}

fn xml_resource_body(xml_obj: &SpkImportedObject) -> Option<&SpkResourceBody> {
    match &xml_obj.decoded {
        Some(SpkDecodedBody::Resource(body)) => Some(body),
        _ => None,
    }
}

fn source_resource_body(source_obj: &SpkParsedObject) -> Option<&SpkResourceBody> {
    match &source_obj.decoded {
        Some(SpkDecodedBody::Resource(body)) => Some(body),
        _ => None,
    }
}

fn preservation_required_for_xml(xml_obj: &SpkImportedObject) -> bool {
    matches!(
        xml_obj.exportability.status,
        crate::spk_xml_import::SpkExportabilityStatus::ExportableWithPreservedSourceData
    ) || xml_obj.recognized_type == "SndData"
        || xml_obj.recognized_type == "Unknown"
        || xml_obj.nested_resource_type.as_deref() == Some("UnknownResourceDescriptor")
        || xml_obj.decode_remainder_hex.is_some()
        || xml_obj.raw_payload_hex.is_some()
}

fn source_payload_available(source_spk: &[u8], source_obj: &SpkParsedObject) -> bool {
    !object_payload_slice(source_spk, source_obj).is_empty()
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

fn collect_xml_object_id_diffs(
    xml_obj: &SpkImportedObject,
    source_obj: &SpkParsedObject,
) -> Vec<String> {
    let mut diffs = Vec::new();
    if xml_obj.common_header.container_object_id != source_obj.object_id {
        diffs.push("Id.container_object".to_string());
    }
    if let Some(ref_hex) = &xml_obj.event_descriptor_id_ref {
        let expected = format!("{:08x}", source_obj.object_id);
        if !ref_hex.eq_ignore_ascii_case(&expected) {
            diffs.push("Id.descriptor".to_string());
        }
    }
    diffs
}

fn analyze_change_state(
    xml_obj: &SpkImportedObject,
    source_obj: &SpkParsedObject,
    source_spk: &[u8],
    all_xml_objects: &[SpkImportedObject],
) -> (SpkObjectChangeState, Vec<String>, Option<String>) {
    let id_diffs = collect_xml_object_id_diffs(xml_obj, source_obj);
    if xml_obj.recognized_type == "Unknown" || xml_obj.raw_payload_hex.is_some() {
        return analyze_unknown_change(xml_obj, source_obj, source_spk);
    }

    if xml_obj.nested_resource_type.as_deref() == Some("UnknownResourceDescriptor") {
        return analyze_unknown_nested_change(xml_obj, source_obj);
    }

    if let Some(remainder_hex) = &xml_obj.decode_remainder_hex {
        let source_remainder = bytes_to_hex(&source_obj.decode_meta.remainder);
        if normalize_hex(remainder_hex) != normalize_hex(&source_remainder) {
            return (
                SpkObjectChangeState::UnknownNotSafelyComparable,
                vec!["decodeRemainder".to_string()],
                Some("decode remainder differs from source".to_string()),
            );
        }
    }

    match (&xml_obj.decoded, &source_obj.decoded) {
        (Some(xml_body), Some(source_body)) => {
            let (state, mut changed_fields, block_reason) = analyze_decoded_change(
                xml_body,
                source_body,
                xml_obj.index,
                xml_obj.recognized_type.as_str(),
                all_xml_objects,
            );
            if !id_diffs.is_empty() {
                for diff in &id_diffs {
                    if !changed_fields.contains(diff) {
                        changed_fields.push(diff.clone());
                    }
                }
                if state == SpkObjectChangeState::Unchanged {
                    return (SpkObjectChangeState::Changed, changed_fields, None);
                }
            }
            (state, changed_fields, block_reason)
        }
        (None, Some(_)) | (Some(_), None) => (
            SpkObjectChangeState::UnknownNotSafelyComparable,
            vec!["decoded".to_string()],
            Some("decoded body not safely comparable".to_string()),
        ),
        (None, None) => {
            if id_diffs.is_empty() {
                (SpkObjectChangeState::Unchanged, Vec::new(), None)
            } else {
                (SpkObjectChangeState::Changed, id_diffs, None)
            }
        }
    }
}

fn analyze_unknown_change(
    xml_obj: &SpkImportedObject,
    source_obj: &SpkParsedObject,
    source_spk: &[u8],
) -> (SpkObjectChangeState, Vec<String>, Option<String>) {
    let Some(raw_hex) = &xml_obj.raw_payload_hex else {
        return (
            SpkObjectChangeState::UnknownNotSafelyComparable,
            vec!["rawPayload".to_string()],
            Some("unknown object without raw payload".to_string()),
        );
    };
    let source_payload = bytes_to_hex(object_payload_slice(source_spk, source_obj));
    if normalize_hex(raw_hex) == normalize_hex(&source_payload) {
        (SpkObjectChangeState::Unchanged, Vec::new(), None)
    } else {
        (
            SpkObjectChangeState::UnknownNotSafelyComparable,
            vec!["rawPayload".to_string()],
            Some("unknown object raw payload differs".to_string()),
        )
    }
}

fn analyze_unknown_nested_change(
    xml_obj: &SpkImportedObject,
    source_obj: &SpkParsedObject,
) -> (SpkObjectChangeState, Vec<String>, Option<String>) {
    let (Some(xml_resource), Some(source_resource)) =
        (xml_resource_body(xml_obj), source_resource_body(source_obj))
    else {
        return (
            SpkObjectChangeState::UnknownNotSafelyComparable,
            vec!["pResourceDesc".to_string()],
            Some("unknown nested resource not safely comparable".to_string()),
        );
    };

    match (&xml_resource.nested, &source_resource.nested) {
        (
            SpkNestedResourceBody::Unknown { raw, .. },
            SpkNestedResourceBody::Unknown { raw: source_raw, .. },
        ) => {
            if raw == source_raw {
                let header_equal = xml_resource.res_volume == source_resource.res_volume
                    && xml_resource.b_localised == source_resource.b_localised
                    && xml_resource.global_limiter_info == source_resource.global_limiter_info
                    && xml_resource.per_sound_object_limiter_info
                        == source_resource.per_sound_object_limiter_info
                    && xml_resource.e_type == source_resource.e_type
                    && xml_resource.descriptor_id == source_resource.descriptor_id;
                if header_equal {
                    (SpkObjectChangeState::Unchanged, Vec::new(), None)
                } else {
                    (
                        SpkObjectChangeState::Changed,
                        vec!["ResourceDescriptor".to_string()],
                        None,
                    )
                }
            } else {
                (
                    SpkObjectChangeState::UnknownNotSafelyComparable,
                    vec!["pResourceDesc.rawPayload".to_string()],
                    Some("unknown nested resource raw payload differs".to_string()),
                )
            }
        }
        _ => (
            SpkObjectChangeState::UnknownNotSafelyComparable,
            vec!["pResourceDesc".to_string()],
            Some("unknown nested resource not safely comparable".to_string()),
        ),
    }
}

fn analyze_decoded_change(
    xml_body: &SpkDecodedBody,
    source_body: &SpkDecodedBody,
    xml_index: usize,
    recognized_type: &str,
    all_xml_objects: &[SpkImportedObject],
) -> (SpkObjectChangeState, Vec<String>, Option<String>) {
    if recognized_type == "SndData" {
        return analyze_snd_data_change(xml_body, source_body);
    }

    if bodies_semantically_equal(xml_body, source_body) {
        return (SpkObjectChangeState::Unchanged, Vec::new(), None);
    }

    let changed_fields = collect_field_diffs(xml_body, source_body);
    if changed_fields.is_empty() {
        return (SpkObjectChangeState::Unchanged, Vec::new(), None);
    }

    let only_mapping_sensitive = changed_fields
        .iter()
        .all(|field| is_mapping_sensitive_field(field));
    if only_mapping_sensitive {
        let all_direct_writable = changed_fields.iter().all(|field| {
            is_direct_writable_ref_field(field)
                && !field_requires_unresolved_id_mapping_transform(
                    field,
                    xml_body,
                    source_body,
                    all_xml_objects,
                )
        });
        if all_direct_writable {
            return (SpkObjectChangeState::Changed, changed_fields, None);
        }
        return (
            SpkObjectChangeState::UnknownNotSafelyComparable,
            changed_fields.clone(),
            Some(build_unresolved_id_mapping_block_reason(
                xml_index,
                recognized_type,
                &changed_fields,
                xml_body,
                source_body,
            )),
        );
    }

    (SpkObjectChangeState::Changed, changed_fields, None)
}

fn analyze_snd_data_change(
    xml_body: &SpkDecodedBody,
    source_body: &SpkDecodedBody,
) -> (SpkObjectChangeState, Vec<String>, Option<String>) {
    match (xml_body, source_body) {
        (SpkDecodedBody::SndData(xml_snd), SpkDecodedBody::SndData(source_snd)) => {
            if snd_data_header_matches_for_association(&xml_snd.header, &source_snd.header) {
                (SpkObjectChangeState::Unchanged, Vec::new(), None)
            } else {
                (
                    SpkObjectChangeState::Changed,
                    vec!["SndData.header".to_string()],
                    None,
                )
            }
        }
        _ => (
            SpkObjectChangeState::UnknownNotSafelyComparable,
            vec!["SndData".to_string()],
            Some("SndData body not safely comparable".to_string()),
        ),
    }
}

fn snd_data_header_matches_for_association(
    xml_header: &crate::spk_decode::SpkSndDataHeader,
    source_header: &crate::spk_decode::SpkSndDataHeader,
) -> bool {
    xml_header.unk1 == source_header.unk1
        && xml_header.unk2 == source_header.unk2
        && xml_header.unk3 == source_header.unk3
        && xml_header.unk4 == source_header.unk4
        && xml_header.unk5 == source_header.unk5
}

fn bodies_semantically_equal(xml_body: &SpkDecodedBody, source_body: &SpkDecodedBody) -> bool {
    match (xml_body, source_body) {
        (SpkDecodedBody::SndData(xml_snd), SpkDecodedBody::SndData(source_snd)) => {
            snd_data_header_matches_for_association(&xml_snd.header, &source_snd.header)
        }
        (SpkDecodedBody::Resource(xml_resource), SpkDecodedBody::Resource(source_resource)) => {
            association_resource_equal(xml_resource, source_resource)
        }
        _ => xml_body == source_body,
    }
}

fn association_resource_equal(xml: &SpkResourceBody, source: &SpkResourceBody) -> bool {
    xml.descriptor_id == source.descriptor_id
        && xml.res_volume == source.res_volume
        && xml.b_localised == source.b_localised
        && xml.global_limiter_info == source.global_limiter_info
        && xml.per_sound_object_limiter_info == source.per_sound_object_limiter_info
        && xml.e_type == source.e_type
        && association_nested_equal(&xml.nested, &source.nested)
}

fn association_nested_equal(xml: &SpkNestedResourceBody, source: &SpkNestedResourceBody) -> bool {
    match (xml, source) {
        (
            SpkNestedResourceBody::Sample(xml_sample),
            SpkNestedResourceBody::Sample(source_sample),
        ) => association_sample_equal(xml_sample, source_sample),
        (
            SpkNestedResourceBody::Switch(xml_switch),
            SpkNestedResourceBody::Switch(source_switch),
        ) => xml_switch == source_switch,
        (
            SpkNestedResourceBody::Unknown { raw, discriminator },
            SpkNestedResourceBody::Unknown {
                raw: source_raw,
                discriminator: source_discriminator,
            },
        ) => raw == source_raw && discriminator == source_discriminator,
        _ => false,
    }
}

fn association_sample_equal(
    xml: &SpkSampleResourceBody,
    source: &SpkSampleResourceBody,
) -> bool {
    xml.emitter_specs == source.emitter_specs
        && xml.b_looping == source.b_looping
        && xml.b_tool == source.b_tool
        && xml.b_is_notifying == source.b_is_notifying
        && xml.ul_loop_byte == source.ul_loop_byte
        && xml.ul_loop_sample == source.ul_loop_sample
        && xml.ul_bit_rate == source.ul_bit_rate
        && xml.ul_res_notification_user_data == source.ul_res_notification_user_data
        && xml.compression_format == source.compression_format
        && xml.ul_nb_channels == source.ul_nb_channels
        && xml.ul_freq == source.ul_freq
        && xml.st_tool_source_format == source.st_tool_source_format
        && xml.st_wave_marker_list == source.st_wave_marker_list
        && xml.auto_ducking_set_preset_event_id == source.auto_ducking_set_preset_event_id
        && xml.bus_id == source.bus_id
        && association_platform_props_equal(
            &xml.platform_specific_properties,
            &source.platform_specific_properties,
        )
        && xml.ul_attack_length_sample == source.ul_attack_length_sample
        && xml.ul_attack_length_byte == source.ul_attack_length_byte
        && xml.ul_loop_length_sample == source.ul_loop_length_sample
        && xml.ul_loop_length_byte == source.ul_loop_length_byte
}

fn association_platform_props_equal(
    xml: &crate::spk_decode::SpkPlatformSpecificProperties,
    source: &crate::spk_decode::SpkPlatformSpecificProperties,
) -> bool {
    xml.size == source.size
        && xml.is_blob == source.is_blob
        && xml.unk1 == source.unk1
        && (xml.raw_size == source.raw_size || xml.raw_size.is_none())
}

fn collect_field_diffs(xml_body: &SpkDecodedBody, source_body: &SpkDecodedBody) -> Vec<String> {
    match (xml_body, source_body) {
        (SpkDecodedBody::PlayEvent(xml_play), SpkDecodedBody::PlayEvent(source_play)) => {
            diff_play_event(xml_play, source_play)
        }
        (
            SpkDecodedBody::SwitchEvent(xml_switch),
            SpkDecodedBody::SwitchEvent(source_switch),
        ) => diff_switch_event(xml_switch, source_switch),
        (SpkDecodedBody::MultiEvent(xml_multi), SpkDecodedBody::MultiEvent(source_multi)) => {
            diff_multi_event(xml_multi, source_multi)
        }
        (SpkDecodedBody::StopEvent(xml_stop), SpkDecodedBody::StopEvent(source_stop)) => {
            diff_stop_event(xml_stop, source_stop)
        }
        (SpkDecodedBody::Resource(xml_resource), SpkDecodedBody::Resource(source_resource)) => {
            diff_resource(xml_resource, source_resource)
        }
        (SpkDecodedBody::SndData(xml_snd), SpkDecodedBody::SndData(source_snd)) => {
            if xml_snd.header == source_snd.header {
                Vec::new()
            } else {
                vec!["SndData.header".to_string()]
            }
        }
        _ => vec!["type".to_string()],
    }
}

fn diff_event_common(
    prefix: &str,
    xml: &SpkEventCommonFields,
    source: &SpkEventCommonFields,
) -> Vec<String> {
    let mut diffs = Vec::new();
    if xml.e_type != source.e_type {
        diffs.push(format!("{prefix}.eType"));
    }
    if xml.global_limiter_info != source.global_limiter_info {
        diffs.push(format!("{prefix}.globalLimiterInfo"));
    }
    if xml.per_sound_object_limiter_info != source.per_sound_object_limiter_info {
        diffs.push(format!("{prefix}.perSoundObjectLimiterInfo"));
    }
    if xml.b_dynamic != source.b_dynamic {
        diffs.push(format!("{prefix}.bDynamic"));
    }
    if xml.b_linkable != source.b_linkable {
        diffs.push(format!("{prefix}.bLinkable"));
    }
    if xml.b_synthable != source.b_synthable {
        diffs.push(format!("{prefix}.bSynthable"));
    }
    if xml.apply_virt_behavior_when_inaudible != source.apply_virt_behavior_when_inaudible {
        diffs.push(format!("{prefix}.applyVirtBehaviorWhenInaudible"));
    }
    if xml.virtualization_logic != source.virtualization_logic {
        diffs.push(format!("{prefix}.virtualizationLogic"));
    }
    if xml.l_prio != source.l_prio {
        diffs.push(format!("{prefix}.lPrio"));
    }
    if xml.delay != source.delay {
        diffs.push(format!("{prefix}.delay"));
    }
    if xml.rtpc_id != source.rtpc_id {
        diffs.push(format!("{prefix}.rtpcId"));
    }
    if xml.is_looping_child_resource != source.is_looping_child_resource {
        diffs.push(format!("{prefix}.isLoopingChildResource"));
    }
    if xml.tempo_bpm != source.tempo_bpm {
        diffs.push(format!("{prefix}.tempoBPM"));
    }
    if xml.tempo_time_signature != source.tempo_time_signature {
        diffs.push(format!("{prefix}.tempoTimeSignature"));
    }
    if xml.play_on_cue != source.play_on_cue {
        diffs.push(format!("{prefix}.playOnCue"));
    }
    diffs
}

fn diff_play_event(xml: &SpkPlayEventBody, source: &SpkPlayEventBody) -> Vec<String> {
    let mut diffs = diff_event_common("PlayEventDescriptor", &xml.common, &source.common);
    if xml.resource_ref != source.resource_ref {
        diffs.push("resourceRef".to_string());
    }
    if xml.f_de_tune_delta != source.f_de_tune_delta {
        diffs.push("fDeTuneDelta".to_string());
    }
    if xml.f_val_pitch_stat != source.f_val_pitch_stat {
        diffs.push("fValPitchStat".to_string());
    }
    if xml.f_fade_duration != source.f_fade_duration {
        diffs.push("fFadeDuration".to_string());
    }
    if xml.e_fade_type != source.e_fade_type {
        diffs.push("eFadeType".to_string());
    }
    diffs
}

fn diff_switch_event(xml: &SpkSwitchEventBody, source: &SpkSwitchEventBody) -> Vec<String> {
    let mut diffs = diff_event_common("SwitchEventDescriptor", &xml.common, &source.common);
    if xml.switch_type_id != source.switch_type_id {
        diffs.push("switchTypeId".to_string());
    }
    if xml.default_event != source.default_event {
        diffs.push("defaultEvent".to_string());
    }
    if xml.m_elements.len() != source.m_elements.len() {
        diffs.push("m_elements".to_string());
    } else {
        for (index, (xml_element, source_element)) in
            xml.m_elements.iter().zip(source.m_elements.iter()).enumerate()
        {
            if xml_element.switch_value_id != source_element.switch_value_id {
                diffs.push(format!("m_elements[{index}].switchValueId"));
            }
            if xml_element.event_ref != source_element.event_ref {
                diffs.push(format!("m_elements[{index}].eventRef"));
            }
        }
    }
    diffs
}

fn diff_multi_event(xml: &SpkMultiEventBody, source: &SpkMultiEventBody) -> Vec<String> {
    let mut diffs = diff_event_common("MultiEventDescriptor", &xml.common, &source.common);
    if xml.m_events.len() != source.m_events.len() {
        diffs.push("m_events".to_string());
    } else {
        for (index, (xml_ref, source_ref)) in
            xml.m_events.iter().zip(source.m_events.iter()).enumerate()
        {
            if xml_ref != source_ref {
                diffs.push(format!("m_events[{index}]"));
            }
        }
    }
    diffs
}

fn diff_stop_event(xml: &SpkStopEventBody, source: &SpkStopEventBody) -> Vec<String> {
    let mut diffs = diff_event_common("StopEventDescriptor", &xml.common, &source.common);
    if xml.u_evt != source.u_evt {
        diffs.push("uEvt".to_string());
    }
    if xml.f_fade_duration != source.f_fade_duration {
        diffs.push("fFadeDuration".to_string());
    }
    if xml.e_fade_type != source.e_fade_type {
        diffs.push("eFadeType".to_string());
    }
    diffs
}

fn diff_resource(xml: &SpkResourceBody, source: &SpkResourceBody) -> Vec<String> {
    let mut diffs = Vec::new();
    if xml.descriptor_id != source.descriptor_id {
        diffs.push("Id.descriptor".to_string());
    }
    if xml.res_volume != source.res_volume {
        diffs.push("resVolume".to_string());
    }
    if xml.b_localised != source.b_localised {
        diffs.push("bLocalised".to_string());
    }
    if xml.global_limiter_info != source.global_limiter_info {
        diffs.push("globalLimiterInfo".to_string());
    }
    if xml.per_sound_object_limiter_info != source.per_sound_object_limiter_info {
        diffs.push("perSoundObjectLimiterInfo".to_string());
    }
    if xml.e_type != source.e_type {
        diffs.push("eType".to_string());
    }
    diffs.extend(diff_nested_resource(&xml.nested, &source.nested));
    diffs
}

fn diff_nested_resource(
    xml: &SpkNestedResourceBody,
    source: &SpkNestedResourceBody,
) -> Vec<String> {
    match (xml, source) {
        (
            SpkNestedResourceBody::Sample(xml_sample),
            SpkNestedResourceBody::Sample(source_sample),
        ) => diff_sample_resource(xml_sample, source_sample),
        (
            SpkNestedResourceBody::Switch(xml_switch),
            SpkNestedResourceBody::Switch(source_switch),
        ) => diff_switch_resource(xml_switch, source_switch),
        (
            SpkNestedResourceBody::Unknown { raw, .. },
            SpkNestedResourceBody::Unknown {
                raw: source_raw, ..
            },
        ) => {
            if raw == source_raw {
                Vec::new()
            } else {
                vec!["pResourceDesc.rawPayload".to_string()]
            }
        }
        _ => vec!["pResourceDesc.type".to_string()],
    }
}

fn diff_sample_resource(
    xml: &SpkSampleResourceBody,
    source: &SpkSampleResourceBody,
) -> Vec<String> {
    let mut diffs = Vec::new();
    if xml.emitter_specs != source.emitter_specs {
        diffs.push("emitterSpecs".to_string());
    }
    if xml.b_looping != source.b_looping {
        diffs.push("bLooping".to_string());
    }
    if xml.b_tool != source.b_tool {
        diffs.push("bTool".to_string());
    }
    if xml.b_is_notifying != source.b_is_notifying {
        diffs.push("bIsNotifying".to_string());
    }
    if xml.ul_loop_byte != source.ul_loop_byte {
        diffs.push("ulLoopByte".to_string());
    }
    if xml.ul_loop_sample != source.ul_loop_sample {
        diffs.push("ulLoopSample".to_string());
    }
    if xml.ul_bit_rate != source.ul_bit_rate {
        diffs.push("ulBitRate".to_string());
    }
    if xml.ul_res_notification_user_data != source.ul_res_notification_user_data {
        diffs.push("ulResNotificationUserData".to_string());
    }
    if xml.compression_format != source.compression_format {
        diffs.push("CompressionFormat".to_string());
    }
    if xml.ul_nb_channels != source.ul_nb_channels {
        diffs.push("ulNbChannels".to_string());
    }
    if xml.ul_freq != source.ul_freq {
        diffs.push("ulFreq".to_string());
    }
    diffs.extend(diff_tool_source_format(
        &xml.st_tool_source_format,
        &source.st_tool_source_format,
    ));
    if xml.st_wave_marker_list != source.st_wave_marker_list {
        diffs.push("stWaveMarkerList".to_string());
    }
    if xml.auto_ducking_set_preset_event_id != source.auto_ducking_set_preset_event_id {
        diffs.push("autoDuckingSetPresetEventId".to_string());
    }
    if xml.bus_id != source.bus_id {
        diffs.push("busId".to_string());
    }
    if xml.platform_specific_properties.size != source.platform_specific_properties.size {
        diffs.push("platformSpecificProperties.size".to_string());
    }
    if xml.platform_specific_properties.is_blob != source.platform_specific_properties.is_blob {
        diffs.push("platformSpecificProperties.isBlob".to_string());
    }
    if xml.platform_specific_properties.unk1 != source.platform_specific_properties.unk1 {
        diffs.push("platformSpecificProperties.unk1".to_string());
    }
    if xml.platform_specific_properties.raw_size != source.platform_specific_properties.raw_size
        && xml.platform_specific_properties.raw_size.is_some()
    {
        diffs.push("platformSpecificProperties.rawSize".to_string());
    }
    if xml.ul_attack_length_sample != source.ul_attack_length_sample {
        diffs.push("ulAttackLengthSample".to_string());
    }
    if xml.ul_attack_length_byte != source.ul_attack_length_byte {
        diffs.push("ulAttackLengthByte".to_string());
    }
    if xml.ul_loop_length_sample != source.ul_loop_length_sample {
        diffs.push("ulLoopLengthSample".to_string());
    }
    if xml.ul_loop_length_byte != source.ul_loop_length_byte {
        diffs.push("ulLoopLengthByte".to_string());
    }
    diffs
}

fn diff_switch_resource(
    xml: &SpkSwitchResourceBody,
    source: &SpkSwitchResourceBody,
) -> Vec<String> {
    let mut diffs = Vec::new();
    if xml.emitter_specs != source.emitter_specs {
        diffs.push("emitterSpecs".to_string());
    }
    if xml.m_elements != source.m_elements {
        diffs.push("m_elements".to_string());
    }
    if xml.switch_type_id != source.switch_type_id {
        diffs.push("switchTypeId".to_string());
    }
    if xml.default_switch_value_id != source.default_switch_value_id {
        diffs.push("defaultSwitchValueId".to_string());
    }
    if xml.b_dynamic != source.b_dynamic {
        diffs.push("bDynamic".to_string());
    }
    diffs
}

fn diff_tool_source_format(xml: &SpkToolSourceFormat, source: &SpkToolSourceFormat) -> Vec<String> {
    let mut diffs = Vec::new();
    if xml.l_transfer_rate != source.l_transfer_rate {
        diffs.push("stToolSourceFormat.lTransferRate".to_string());
    }
    if xml.ul_nb_bytes != source.ul_nb_bytes {
        diffs.push("stToolSourceFormat.ulNbBytes".to_string());
    }
    if xml.ul_nb_samples != source.ul_nb_samples {
        diffs.push("stToolSourceFormat.ulNbSamples".to_string());
    }
    if xml.is_mtt_interlaced != source.is_mtt_interlaced {
        diffs.push("stToolSourceFormat.isMttInterlaced".to_string());
    }
    if xml.b_stream != source.b_stream {
        diffs.push("stToolSourceFormat.bStream".to_string());
    }
    if xml.data_ref != source.data_ref {
        diffs.push("dataRef".to_string());
    }
    if xml.streaming != source.streaming {
        diffs.push("stToolSourceFormat.streaming".to_string());
    }
    diffs
}

fn is_mapping_sensitive_field(field: &str) -> bool {
    is_direct_writable_ref_field(field) || is_transform_required_ref_field(field)
}

fn is_direct_writable_ref_field(field: &str) -> bool {
    matches!(field, "resourceRef" | "defaultEvent" | "uEvt")
        || field.starts_with("m_events[")
        || field.ends_with(".eventRef")
}

fn is_transform_required_ref_field(field: &str) -> bool {
    matches!(
        field,
        "dataRef" | "stToolSourceFormat.streaming" | "Id.descriptor"
    ) || field.contains("resource_id")
        || field.contains("streamRef")
        || field.contains("dataId")
}

fn field_requires_unresolved_id_mapping_transform(
    field: &str,
    xml_body: &SpkDecodedBody,
    source_body: &SpkDecodedBody,
    all_xml_objects: &[SpkImportedObject],
) -> bool {
    if field != "resourceRef" {
        return false;
    }
    let (SpkDecodedBody::PlayEvent(xml_play), SpkDecodedBody::PlayEvent(source_play)) =
        (xml_body, source_body)
    else {
        return false;
    };
    if xml_play.resource_ref == source_play.resource_ref {
        return false;
    }
    all_xml_objects.iter().any(|obj| {
        matches!(
            &obj.decoded,
            Some(SpkDecodedBody::Resource(resource))
                if resource.descriptor_id == xml_play.resource_ref
        )
    })
}

fn format_u32_hex_ref(value: u32) -> String {
    format!("{value:08x}")
}

fn field_ref_values(
    field: &str,
    xml_body: &SpkDecodedBody,
    source_body: &SpkDecodedBody,
) -> (Option<String>, Option<String>) {
    let xml_value = ref_field_u32_value(field, xml_body).map(format_u32_hex_ref);
    let source_value = ref_field_u32_value(field, source_body).map(format_u32_hex_ref);
    (source_value, xml_value)
}

fn ref_field_u32_value(field: &str, body: &SpkDecodedBody) -> Option<u32> {
    match body {
        SpkDecodedBody::PlayEvent(play) if field == "resourceRef" => Some(play.resource_ref),
        SpkDecodedBody::SwitchEvent(switch) => match field {
            "defaultEvent" => Some(switch.default_event),
            other if other.ends_with(".eventRef") => {
                let index = parse_indexed_field(other, "m_elements[", "].eventRef")?;
                switch.m_elements.get(index).map(|element| element.event_ref)
            }
            _ => None,
        },
        SpkDecodedBody::MultiEvent(multi) if field.starts_with("m_events[") => {
            let index = parse_indexed_field(field, "m_events[", "]")?;
            multi.m_events.get(index).copied()
        }
        SpkDecodedBody::StopEvent(stop) if field == "uEvt" => Some(stop.u_evt),
        SpkDecodedBody::Resource(resource) => match field {
            "Id.descriptor" => Some(resource.descriptor_id),
            "dataRef" => match &resource.nested {
                SpkNestedResourceBody::Sample(sample) => sample.st_tool_source_format.data_ref,
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

fn parse_indexed_field(field: &str, prefix: &str, suffix: &str) -> Option<usize> {
    field
        .strip_prefix(prefix)?
        .strip_suffix(suffix)?
        .parse()
        .ok()
}

fn build_unresolved_id_mapping_block_reason(
    xml_index: usize,
    recognized_type: &str,
    changed_fields: &[String],
    xml_body: &SpkDecodedBody,
    source_body: &SpkDecodedBody,
) -> String {
    let field = changed_fields
        .iter()
        .find(|field| is_transform_required_ref_field(field))
        .or_else(|| changed_fields.first())
        .map(String::as_str)
        .unwrap_or("unknown");
    let (source_value, xml_value) = field_ref_values(field, xml_body, source_body);
    let mut reason = format!(
        "BlockedUnresolvedIdMapping\n\nObject:\n{xml_index} {recognized_type}\n\nField:\n{field}"
    );
    if let Some(source_value) = source_value {
        reason.push_str(&format!("\n\nSource value:\n{source_value}"));
    }
    if let Some(xml_value) = xml_value {
        reason.push_str(&format!("\n\nXML value:\n{xml_value}"));
    }
    reason.push_str("\n\nReason:\nChanged reference requires unresolved ID mapping.");
    reason
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn normalize_hex(value: &str) -> String {
    value
        .chars()
        .filter(|ch| ch.is_ascii_hexdigit())
        .map(|ch| ch.to_ascii_uppercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spk_container::SPK_MAGIC;
    use crate::spk_object::{analyze_spk_container_objects, SpkObjectKind};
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

    fn load_reference_xml(name: &str) -> String {
        fs::read_to_string(spk_reference_path(name))
            .unwrap_or_else(|err| panic!("failed to read XML fixture {name}: {err}"))
    }

    fn load_reference_spk(name: &str) -> Vec<u8> {
        fs::read(spk_reference_path(name))
            .unwrap_or_else(|err| panic!("failed to read SPK fixture {name}: {err}"))
    }

    fn associate_reference_xml_with_spk(
        xml_name: &str,
        spk_name: &str,
    ) -> SpkSourceAssociationReport {
        associate_spk_xml_with_source(&load_reference_xml(xml_name), &load_reference_spk(spk_name))
    }

    fn associate_generated_xml_with_source(spk_name: &str) -> SpkSourceAssociationReport {
        let spk = load_reference_spk(spk_name);
        let xml = convert_spk_bytes_to_xml(&spk).expect("convert");
        associate_spk_xml_with_source(&xml, &spk)
    }

    #[test]
    fn reference_0000462b_generated_xml_matches_source_unchanged() {
        let report = associate_generated_xml_with_source("0000462b.spk");
        assert_eq!(report.overall_status, SpkAssociationOverallStatus::Matched);
        assert_eq!(report.xml_object_count, 3);
        assert_eq!(report.matched_count, 3);
        assert_eq!(report.unchanged_count, 3);
        assert_eq!(report.changed_count, 0);
        assert!(report
            .objects
            .iter()
            .all(|entry| entry.match_status == SpkObjectMatchStatus::Exact));
    }

    #[test]
    fn reference_0004ea64_generated_xml_matches_source_unchanged() {
        let report = associate_generated_xml_with_source("0004ea64.spk");
        assert_eq!(report.overall_status, SpkAssociationOverallStatus::Matched);
        assert_eq!(report.unchanged_count, report.xml_object_count);
    }

    #[test]
    fn reference_51a918b9_generated_xml_matches_source_unchanged() {
        let report = associate_generated_xml_with_source("51a918b9.spk");
        assert_eq!(report.overall_status, SpkAssociationOverallStatus::Matched);
        assert_eq!(report.unchanged_count, report.xml_object_count);
    }

    #[test]
    fn reference_multi_and_stop_event_generated_xml_unchanged() {
        for name in ["00001655.spk", "0000418b.spk"] {
            let report = associate_generated_xml_with_source(name);
            assert_eq!(report.overall_status, SpkAssociationOverallStatus::Matched);
            assert_eq!(report.unchanged_count, report.xml_object_count);
        }
    }

    #[test]
    fn reference_326931fb_generated_xml_matches_without_unresolved_mapping() {
        let report = associate_generated_xml_with_source("326931fb.spk");
        assert_eq!(report.overall_status, SpkAssociationOverallStatus::Matched);
        assert_eq!(report.unchanged_count, report.xml_object_count);
        assert!(!report.objects.iter().any(|entry| {
            is_unresolved_id_mapping_block_reason(entry.block_reason.as_deref())
        }));
    }

    #[test]
    fn reference_326931fb_reference_xml_reports_unresolved_id_mapping() {
        let report = associate_reference_xml_with_spk("326931fb.spk.xml", "326931fb.spk");
        assert_eq!(
            report.overall_status,
            SpkAssociationOverallStatus::BlockedUnresolvedIdMapping
        );
        assert!(report.objects.iter().any(|entry| {
            is_unresolved_id_mapping_block_reason(entry.block_reason.as_deref())
        }));
        let blocked = report
            .objects
            .iter()
            .find(|entry| is_unresolved_id_mapping_block_reason(entry.block_reason.as_deref()))
            .expect("blocked object");
        let reason = blocked.block_reason.as_deref().expect("block reason");
        assert!(reason.contains("Object:"));
        assert!(reason.contains("Field:"));
        assert!(reason.contains("Source value:"));
        assert!(reason.contains("XML value:"));
    }

    #[test]
    fn reference_0004ea64_switch_event_ref_change_is_changed_not_blocked() {
        let spk = load_reference_spk("0004ea64.spk");
        let mut xml = convert_spk_bytes_to_xml(&spk).expect("convert");
        xml = xml.replace("<defaultEvent>0004eaa6</defaultEvent>", "<defaultEvent>427986ed</defaultEvent>");
        xml = xml.replace("<eventRef>0004eaa6</eventRef>", "<eventRef>427986ed</eventRef>");
        let report = associate_spk_xml_with_source(&xml, &spk);
        assert_eq!(report.overall_status, SpkAssociationOverallStatus::Matched);
        let switch = report.objects.first().expect("switch event");
        assert_eq!(switch.change_state, SpkObjectChangeState::Changed);
        assert!(switch
            .changed_fields
            .iter()
            .any(|field| field == "defaultEvent"));
        assert!(switch
            .changed_fields
            .iter()
            .any(|field| field.ends_with(".eventRef")));
        assert!(switch.block_reason.is_none());
    }

    #[test]
    fn wrong_source_spk_object_count_blocks() {
        let xml = convert_spk_bytes_to_xml(&load_reference_spk("0000462b.spk")).expect("convert");
        let report = associate_spk_xml_with_source(&xml, &load_reference_spk("0004ea64.spk"));
        assert_eq!(
            report.overall_status,
            SpkAssociationOverallStatus::BlockedSourceXmlMismatch
        );
    }

    #[test]
    fn changed_float_is_detected() {
        let spk = load_reference_spk("0000462b.spk");
        let mut xml = convert_spk_bytes_to_xml(&spk).expect("convert");
        xml = xml.replace(
            "<fValPitchStat>1</fValPitchStat>",
            "<fValPitchStat>0.8</fValPitchStat>",
        );
        let report = associate_spk_xml_with_source(&xml, &spk);
        assert_eq!(report.overall_status, SpkAssociationOverallStatus::Matched);
        let play = report
            .objects
            .iter()
            .find(|entry| entry.xml_index == 2)
            .expect("play event");
        assert_eq!(play.change_state, SpkObjectChangeState::Changed);
        assert!(play
            .changed_fields
            .iter()
            .any(|field| field == "fValPitchStat"));
    }

    #[test]
    fn equivalent_float_text_is_unchanged() {
        let spk = load_reference_spk("0000462b.spk");
        let mut xml = convert_spk_bytes_to_xml(&spk).expect("convert");
        xml = xml.replace(
            "<fValPitchStat>1</fValPitchStat>",
            "<fValPitchStat>1.000000</fValPitchStat>",
        );
        let report = associate_spk_xml_with_source(&xml, &spk);
        assert_eq!(report.overall_status, SpkAssociationOverallStatus::Matched);
        let play = report
            .objects
            .iter()
            .find(|entry| entry.xml_index == 2)
            .expect("play event");
        assert_eq!(play.change_state, SpkObjectChangeState::Unchanged);
    }

    #[test]
    fn changed_event_list_count_is_detected() {
        let spk = load_reference_spk("0004ea64.spk");
        let mut xml = convert_spk_bytes_to_xml(&spk).expect("convert");
        xml = xml.replace(
            "</m_elements>",
            "        <Elem>\n            <eventRef>00000001</eventRef>\n            <switchValueId>1</switchValueId>\n        </Elem>\n    </m_elements>",
        );
        let report = associate_spk_xml_with_source(&xml, &spk);
        let switch = report.objects.first().expect("switch");
        assert_eq!(switch.change_state, SpkObjectChangeState::Changed);
        assert!(switch.changed_fields.iter().any(|field| field == "m_elements"));
    }

    #[test]
    fn snd_data_preservation_required_and_payload_available() {
        let report = associate_generated_xml_with_source("0000462b.spk");
        let snd = report.objects.first().expect("snd");
        assert!(snd.preservation_required);
        assert!(snd.source_payload_available);
        assert_eq!(snd.change_state, SpkObjectChangeState::Unchanged);
    }

    #[test]
    fn ambiguous_mapping_blocks_when_two_source_objects_match() {
        let spk = build_ambiguous_switch_event_spk();
        let xml = convert_spk_bytes_to_xml(&spk).expect("convert");
        let report = associate_spk_xml_with_source(&xml, &spk);
        assert_eq!(
            report.overall_status,
            SpkAssociationOverallStatus::BlockedAmbiguousObjectMapping
        );
        assert!(report
            .objects
            .iter()
            .any(|entry| entry.match_status == SpkObjectMatchStatus::Ambiguous));
    }

    #[test]
    fn type_mismatch_at_same_index_blocks_before_object_matching() {
        let spk = load_reference_spk("0000462b.spk");
        let xml = convert_spk_bytes_to_xml(&spk).expect("convert");
        let broken_xml = xml.replace(
            "<type>PlayEventDescriptor</type>",
            "<type>ResourceDescriptor</type>",
        );
        let report = associate_spk_xml_with_source(&broken_xml, &spk);
        assert_eq!(
            report.overall_status,
            SpkAssociationOverallStatus::BlockedSourceXmlMismatch
        );
    }

    #[test]
    fn container_and_descriptor_ids_are_not_conflated_in_evidence() {
        let report = associate_generated_xml_with_source("0000462b.spk");
        let resource = report.objects.get(1).expect("resource");
        assert!(resource
            .match_evidence
            .iter()
            .any(|entry| entry.contains("container object id")));
        assert!(resource
            .match_evidence
            .iter()
            .any(|entry| entry.contains("resource descriptor id")));
        assert!(!resource
            .match_evidence
            .iter()
            .any(|entry| entry.contains("event container id")));
    }

    fn build_ambiguous_switch_event_spk() -> Vec<u8> {
        let template = load_reference_spk("0004ea64.spk");
        let report = analyze_spk_objects(&template).expect("analyze template");
        let switch_object = report.objects.first().expect("switch template").clone();
        let switch_payload = object_payload_slice(&template, &switch_object).to_vec();

        let object_count = 2u32;
        let ids = [0x0004_EA64u32, 0x0004_EA64u32];
        let mut data = Vec::new();
        data.extend_from_slice(&SPK_MAGIC.to_le_bytes());
        data.extend_from_slice(&object_count.to_le_bytes());
        for id in ids {
            data.extend_from_slice(&id.to_le_bytes());
        }

        for _index in 0..object_count {
            let size_offset = data.len();
            data.extend_from_slice(&0u32.to_le_bytes());
            let payload_offset = data.len();
            data.extend_from_slice(&switch_payload);
            let object_size = (data.len() - payload_offset) as u32;
            data[size_offset..size_offset + 4].copy_from_slice(&object_size.to_le_bytes());
            while data.len() % 4 != 0 {
                data.push(0);
            }
        }

        let container = crate::spk_container::parse_spk_container(&data).expect("parse synthetic");
        let analysis = analyze_spk_container_objects(&data, &container.objects);
        assert_eq!(analysis.objects.len(), 2);
        data
    }

    #[test]
    fn synthetic_ambiguous_spk_has_two_switch_objects() {
        let spk = build_ambiguous_switch_event_spk();
        let report = analyze_spk_objects(&spk).expect("analyze");
        assert_eq!(report.objects.len(), 2);
        assert!(report
            .objects
            .iter()
            .all(|entry| matches!(entry.kind, SpkObjectKind::SwitchEventDescriptor)));
    }
}
