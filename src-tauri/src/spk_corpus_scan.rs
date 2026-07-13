//! SPK corpus scan for the Coverage Testing Tool (Issue #83, #84).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use walkdir::WalkDir;

use crate::models::{
    SpkConvertDiagnostic, SpkCoverageFileResult, SpkCoverageObjectSnapshot, SpkCoverageScanMode,
    SpkCoverageScanProgress, SpkCoverageScanReport,
};
use crate::spk_container::{parse_spk_container, SPK_MAGIC};
use crate::spk_coverage_aggregate::build_coverage_summary;
use crate::spk_decode::{
    SpkDecodedBody, SpkNestedResourceBody, PLAY_EVENT_CRC_MISMATCH_PREFIX,
    STOP_EVENT_CRC_MISMATCH_PREFIX, SWITCH_EVENT_CRC_MISMATCH_PREFIX,
};
use crate::spk_object::{
    analyze_spk_container_objects, analyze_spk_objects, SpkNestedResourceKind, SpkObjectAnalysisReport,
    SpkObjectKind, SpkParsedObject, DISCRIMINATOR_MULTI_EVENT, DISCRIMINATOR_PLAY_EVENT,
    DISCRIMINATOR_RESOURCE, DISCRIMINATOR_SAMPLE_RESOURCE, DISCRIMINATOR_STOP_EVENT,
    DISCRIMINATOR_SWITCH_EVENT, DISCRIMINATOR_SWITCH_RESOURCE,
};
use crate::spk_xml::convert_spk_report_to_xml_with_meta;

const CATEGORY_SUCCESS: &str = "success";
const CATEGORY_SUCCESS_WITH_WARNINGS: &str = "success_with_warnings";
const CATEGORY_PARTIAL_CONVERSION: &str = "partial_conversion";
const CATEGORY_UNSUPPORTED_TOP_LEVEL: &str = "unsupported_top_level_type";
const CATEGORY_UNSUPPORTED_NESTED: &str = "unsupported_nested_resource";
const CATEGORY_UNKNOWN_DISCRIMINATOR: &str = "unknown_discriminator";
const CATEGORY_CONTAINER_PARSE: &str = "container_parse_error";
const CATEGORY_MALFORMED_OBJECT: &str = "malformed_object";
const CATEGORY_DECODE_ERROR: &str = "decode_error";
const CATEGORY_OTHER: &str = "other_conversion_error";

const COVERAGE_FULLY_SUPPORTED: &str = "fully_supported";
const COVERAGE_SUPPORTED_WITH_WARNINGS: &str = "supported_with_warnings";
const COVERAGE_PARTIAL: &str = "partial";
const COVERAGE_UNSUPPORTED: &str = "unsupported";
const COVERAGE_ERROR: &str = "error";

const OBJECT_FULLY_DECODED: &str = "fully_decoded";
const OBJECT_PARTIAL: &str = "partial";
const OBJECT_UNSUPPORTED: &str = "unsupported";
const OBJECT_ERROR: &str = "error";

pub fn collect_spk_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    if !root.exists() {
        return Err(format!("scan folder does not exist: {}", root.display()));
    }
    if !root.is_dir() {
        return Err(format!("scan path is not a directory: {}", root.display()));
    }

    let mut files = Vec::new();
    for entry in WalkDir::new(root).into_iter() {
        let entry = entry.map_err(|err| format!("failed to walk scan folder {}: {err}", root.display()))?;
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let is_spk = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("spk"));
        if is_spk {
            files.push(path.to_path_buf());
        }
    }

    files.sort();
    Ok(files)
}

pub fn run_spk_corpus_scan(
    root: &Path,
    mode: SpkCoverageScanMode,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(SpkCoverageScanProgress),
) -> Result<SpkCoverageScanReport, String> {
    let files = collect_spk_files(root)?;
    let scan_root = root.to_string_lossy().into_owned();
    let mode_label = scan_mode_label(mode).to_string();
    let discovered = files.len();

    let mut report = SpkCoverageScanReport {
        scan_root: scan_root.clone(),
        mode: mode_label,
        files_discovered: discovered,
        files_processed: 0,
        success_count: 0,
        warning_partial_count: 0,
        unsupported_count: 0,
        error_count: 0,
        cancelled: false,
        global_error: None,
        coverage_summary: Default::default(),
        file_results: Vec::new(),
    };

    on_progress(empty_progress(discovered, false));

    for file_path in files {
        if cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            report.coverage_summary = build_coverage_summary(&report.file_results);
            on_progress(build_progress(&report, None, true));
            return Ok(report);
        }

        let current_file = file_path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_string);
        on_progress(build_progress(&report, current_file.clone(), false));

        let file_result = analyze_spk_file(&file_path, root, mode);
        update_counters(&mut report, &file_result);
        report.files_processed += 1;
        report.file_results.push(file_result);

        on_progress(build_progress(&report, current_file, false));
    }

    report.coverage_summary = build_coverage_summary(&report.file_results);
    Ok(report)
}

fn empty_progress(files_discovered: usize, cancelled: bool) -> SpkCoverageScanProgress {
    SpkCoverageScanProgress {
        files_discovered,
        files_processed: 0,
        success_count: 0,
        warning_partial_count: 0,
        unsupported_count: 0,
        error_count: 0,
        current_file: None,
        cancelled,
    }
}

fn build_progress(
    report: &SpkCoverageScanReport,
    current_file: Option<String>,
    cancelled: bool,
) -> SpkCoverageScanProgress {
    SpkCoverageScanProgress {
        files_discovered: report.files_discovered,
        files_processed: report.files_processed,
        success_count: report.success_count,
        warning_partial_count: report.warning_partial_count,
        unsupported_count: report.unsupported_count,
        error_count: report.error_count,
        current_file,
        cancelled,
    }
}

fn update_counters(report: &mut SpkCoverageScanReport, file_result: &SpkCoverageFileResult) {
    match file_result.scan_status.as_str() {
        CATEGORY_SUCCESS => report.success_count += 1,
        CATEGORY_SUCCESS_WITH_WARNINGS | CATEGORY_PARTIAL_CONVERSION => {
            report.warning_partial_count += 1;
        }
        CATEGORY_UNSUPPORTED_TOP_LEVEL
        | CATEGORY_UNSUPPORTED_NESTED
        | CATEGORY_UNKNOWN_DISCRIMINATOR => report.unsupported_count += 1,
        _ => report.error_count += 1,
    }
}

fn analyze_spk_file(path: &Path, root: &Path, mode: SpkCoverageScanMode) -> SpkCoverageFileResult {
    let file_path = path.to_string_lossy().into_owned();
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("unknown.spk")
        .to_string();
    let relative_path = path
        .strip_prefix(root)
        .map(|relative| relative.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| file_name.clone());

    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(err) => {
            return build_read_error_result(
                file_path,
                file_name,
                relative_path,
                format!("failed to read file metadata: {err}"),
            );
        }
    };

    let file_size = metadata.len();
    let data = match fs::read(path) {
        Ok(data) => data,
        Err(err) => {
            return build_read_error_result(
                file_path,
                file_name,
                relative_path,
                format!("failed to read file: {err}"),
            );
        }
    };

    let magic_valid = is_magic_valid(&data);
    match mode {
        SpkCoverageScanMode::Analysis => analyze_file_analysis_mode(
            file_path,
            file_name,
            relative_path,
            file_size,
            magic_valid,
            &data,
        ),
        SpkCoverageScanMode::FullConversion => analyze_file_full_conversion_mode(
            file_path,
            file_name,
            relative_path,
            file_size,
            magic_valid,
            &data,
        ),
    }
}

fn build_read_error_result(
    file_path: String,
    file_name: String,
    relative_path: String,
    message: String,
) -> SpkCoverageFileResult {
    SpkCoverageFileResult {
        file_path,
        file_name,
        relative_path,
        file_size: 0,
        magic_valid: false,
        scan_status: CATEGORY_OTHER.to_string(),
        error_category: Some(CATEGORY_OTHER.to_string()),
        error_message: Some(message),
        container_parse_ok: false,
        object_count: None,
        analysis_status: None,
        xml_conversion_status: None,
        warning_count: 0,
        problematic_object_index: None,
        object_id: None,
        object_offset: None,
        object_size: None,
        top_level_type: None,
        type_discriminator: None,
        nested_resource_discriminator: None,
        nested_resource_type: None,
        consumed_bytes: None,
        remaining_bytes: None,
        diagnostics: Vec::new(),
        coverage_status: COVERAGE_ERROR.to_string(),
        object_snapshots: Vec::new(),
    }
}

fn is_magic_valid(data: &[u8]) -> bool {
    if data.len() < 4 {
        return false;
    }
    let magic = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
    magic == SPK_MAGIC
}

fn analyze_file_analysis_mode(
    file_path: String,
    file_name: String,
    relative_path: String,
    file_size: u64,
    magic_valid: bool,
    data: &[u8],
) -> SpkCoverageFileResult {
    if !magic_valid {
        return finalize_file_result(
            file_path,
            file_name,
            relative_path,
            file_size,
            magic_valid,
            false,
            None,
            Some("invalid_magic".to_string()),
            None,
            Vec::new(),
            Vec::new(),
            None,
            Vec::new(),
        );
    }

    let container = match parse_spk_container(data) {
        Ok(container) => container,
        Err(err) => {
            return finalize_file_result(
                file_path,
                file_name,
                relative_path,
                file_size,
                magic_valid,
                false,
                None,
                Some("container_parse_failed".to_string()),
                None,
                Vec::new(),
                vec![container_parse_diagnostic(&err.to_string())],
                Some(err.to_string()),
                Vec::new(),
            );
        }
    };

    let object_count = container.objects.len();
    let report = analyze_spk_container_objects(data, &container.objects);
    let object_snapshots = build_object_snapshots(&report);
    let diagnostics = build_analysis_diagnostics(&report);
    let warnings = report.warnings.clone();

    finalize_file_result(
        file_path,
        file_name,
        relative_path,
        file_size,
        magic_valid,
        true,
        Some(object_count),
        Some(analysis_status_label(&report, &diagnostics)),
        None,
        warnings,
        diagnostics,
        None,
        object_snapshots,
    )
}

fn analyze_file_full_conversion_mode(
    file_path: String,
    file_name: String,
    relative_path: String,
    file_size: u64,
    magic_valid: bool,
    data: &[u8],
) -> SpkCoverageFileResult {
    if !magic_valid {
        return finalize_file_result(
            file_path,
            file_name,
            relative_path,
            file_size,
            magic_valid,
            false,
            None,
            None,
            Some("invalid_magic".to_string()),
            Vec::new(),
            Vec::new(),
            None,
            Vec::new(),
        );
    }

    let report = match analyze_spk_objects(data) {
        Ok(report) => report,
        Err(err) => {
            return finalize_file_result(
                file_path,
                file_name,
                relative_path,
                file_size,
                magic_valid,
                false,
                None,
                None,
                Some("failed".to_string()),
                Vec::new(),
                vec![container_parse_diagnostic(&err.to_string())],
                Some(err.to_string()),
                Vec::new(),
            );
        }
    };

    let object_snapshots = build_object_snapshots(&report);
    let conversion = convert_spk_report_to_xml_with_meta(&report, data);

    finalize_file_result(
        file_path,
        file_name,
        relative_path,
        file_size,
        magic_valid,
        true,
        Some(conversion.container_object_count),
        None,
        Some(conversion.overall_status),
        conversion.warnings,
        conversion.diagnostics,
        None,
        object_snapshots,
    )
}

fn container_parse_diagnostic(message: &str) -> SpkConvertDiagnostic {
    SpkConvertDiagnostic {
        code: "container_parse_error".to_string(),
        severity: "error".to_string(),
        message: message.to_string(),
        object_index: None,
        object_id: None,
        file_offset: None,
        discriminator: None,
        consumed_bytes: None,
        remaining_bytes: None,
    }
}

fn build_analysis_diagnostics(report: &SpkObjectAnalysisReport) -> Vec<SpkConvertDiagnostic> {
    let mut diagnostics = Vec::new();

    for unknown in &report.unknown_types {
        let code = if unknown.discriminator == 0 {
            "malformed_object".to_string()
        } else {
            "unknown_object_type".to_string()
        };
        diagnostics.push(SpkConvertDiagnostic {
            code,
            severity: "unsupported".to_string(),
            message: format!(
                "unknown object type 0x{:08X} at index {} (id 0x{:08X}, offset 0x{:X})",
                unknown.discriminator, unknown.index, unknown.object_id, unknown.file_offset
            ),
            object_index: Some(unknown.index),
            object_id: Some(unknown.object_id),
            file_offset: Some(unknown.file_offset),
            discriminator: Some(unknown.discriminator),
            consumed_bytes: None,
            remaining_bytes: None,
        });
    }

    for object in &report.objects {
        if let Some(nested) = object.nested_resource.as_ref() {
            if let SpkNestedResourceKind::Unknown { discriminator } = nested.kind {
                diagnostics.push(SpkConvertDiagnostic {
                    code: "unknown_resource_type".to_string(),
                    severity: "unsupported".to_string(),
                    message: format!(
                        "unknown nested resource type 0x{discriminator:08X} at object index {}",
                        object.index
                    ),
                    object_index: Some(object.index),
                    object_id: Some(object.object_id),
                    file_offset: Some(object.payload_offset + nested.offset_in_payload),
                    discriminator: Some(discriminator),
                    consumed_bytes: None,
                    remaining_bytes: None,
                });
            }
        }

        if object.decoded.is_none()
            && !matches!(object.kind, SpkObjectKind::Unknown { .. })
            && object.decode_meta.warnings.is_empty()
        {
            diagnostics.push(SpkConvertDiagnostic {
                code: "missing_decoded_body".to_string(),
                severity: "warning".to_string(),
                message: format!("missing decoded body at object index {}", object.index),
                object_index: Some(object.index),
                object_id: Some(object.object_id),
                file_offset: Some(object.payload_offset),
                discriminator: None,
                consumed_bytes: None,
                remaining_bytes: None,
            });
        }

        if !object.decode_meta.remainder.is_empty() {
            diagnostics.push(SpkConvertDiagnostic {
                code: "object_consumed_fewer_bytes".to_string(),
                severity: "warning".to_string(),
                message: format!(
                    "object consumed fewer bytes than declared size at index {}",
                    object.index
                ),
                object_index: Some(object.index),
                object_id: Some(object.object_id),
                file_offset: Some(object.payload_offset),
                discriminator: None,
                consumed_bytes: Some(object.decode_meta.consumed_bytes),
                remaining_bytes: Some(object.decode_meta.remainder.len()),
            });
        }

        for warning in &object.decode_meta.warnings {
            if let Some(diagnostic) = diagnostic_from_play_event_crc_warning(object, warning) {
                diagnostics.push(diagnostic);
            } else if let Some(diagnostic) = diagnostic_from_switch_event_crc_warning(object, warning) {
                diagnostics.push(diagnostic);
            } else if let Some(diagnostic) = diagnostic_from_stop_event_crc_warning(object, warning) {
                diagnostics.push(diagnostic);
            }
        }
    }

    diagnostics
}

fn diagnostic_from_play_event_crc_warning(
    object: &SpkParsedObject,
    warning: &str,
) -> Option<SpkConvertDiagnostic> {
    let rest = warning.strip_prefix(PLAY_EVENT_CRC_MISMATCH_PREFIX)?;
    let mut stored_crc = None;
    let mut calculated_crc = None;
    let mut crc_offset = None;

    for part in rest.split_whitespace() {
        if let Some(value) = part.strip_prefix("stored=0x") {
            stored_crc = u32::from_str_radix(value, 16).ok();
        } else if let Some(value) = part.strip_prefix("calculated=0x") {
            calculated_crc = u32::from_str_radix(value, 16).ok();
        } else if let Some(value) = part.strip_prefix("crc_offset=0x") {
            crc_offset = usize::from_str_radix(value, 16).ok();
        }
    }

    let (stored_crc, calculated_crc, crc_offset) = (stored_crc?, calculated_crc?, crc_offset?);

    Some(SpkConvertDiagnostic {
        code: PLAY_EVENT_CRC_MISMATCH_PREFIX.to_string(),
        severity: "warning".to_string(),
        message: format!(
            "PlayEventDescriptor CRC32 mismatch at index {} (id 0x{:08X}, offset 0x{:X}): stored=0x{stored_crc:08X}, calculated=0x{calculated_crc:08X}",
            object.index, object.object_id, object.payload_offset + crc_offset
        ),
        object_index: Some(object.index),
        object_id: Some(object.object_id),
        file_offset: Some(object.payload_offset + crc_offset),
        discriminator: Some(DISCRIMINATOR_PLAY_EVENT),
        consumed_bytes: Some(object.decode_meta.consumed_bytes),
        remaining_bytes: if object.decode_meta.remainder.is_empty() {
            None
        } else {
            Some(object.decode_meta.remainder.len())
        },
    })
}

fn diagnostic_from_switch_event_crc_warning(
    object: &SpkParsedObject,
    warning: &str,
) -> Option<SpkConvertDiagnostic> {
    let rest = warning.strip_prefix(SWITCH_EVENT_CRC_MISMATCH_PREFIX)?;
    let mut stored_crc = None;
    let mut calculated_crc = None;
    let mut crc_offset = None;

    for part in rest.split_whitespace() {
        if let Some(value) = part.strip_prefix("stored=0x") {
            stored_crc = u32::from_str_radix(value, 16).ok();
        } else if let Some(value) = part.strip_prefix("calculated=0x") {
            calculated_crc = u32::from_str_radix(value, 16).ok();
        } else if let Some(value) = part.strip_prefix("crc_offset=0x") {
            crc_offset = usize::from_str_radix(value, 16).ok();
        }
    }

    let (stored_crc, calculated_crc, crc_offset) = (stored_crc?, calculated_crc?, crc_offset?);

    Some(SpkConvertDiagnostic {
        code: SWITCH_EVENT_CRC_MISMATCH_PREFIX.to_string(),
        severity: "warning".to_string(),
        message: format!(
            "SwitchEventDescriptor CRC32 mismatch at index {} (id 0x{:08X}, offset 0x{:X}): stored=0x{stored_crc:08X}, calculated=0x{calculated_crc:08X}",
            object.index, object.object_id, object.payload_offset + crc_offset
        ),
        object_index: Some(object.index),
        object_id: Some(object.object_id),
        file_offset: Some(object.payload_offset + crc_offset),
        discriminator: Some(DISCRIMINATOR_SWITCH_EVENT),
        consumed_bytes: Some(object.decode_meta.consumed_bytes),
        remaining_bytes: if object.decode_meta.remainder.is_empty() {
            None
        } else {
            Some(object.decode_meta.remainder.len())
        },
    })
}

fn diagnostic_from_stop_event_crc_warning(
    object: &SpkParsedObject,
    warning: &str,
) -> Option<SpkConvertDiagnostic> {
    let rest = warning.strip_prefix(STOP_EVENT_CRC_MISMATCH_PREFIX)?;
    let mut stored_crc = None;
    let mut calculated_crc = None;
    let mut crc_offset = None;

    for part in rest.split_whitespace() {
        if let Some(value) = part.strip_prefix("stored=0x") {
            stored_crc = u32::from_str_radix(value, 16).ok();
        } else if let Some(value) = part.strip_prefix("calculated=0x") {
            calculated_crc = u32::from_str_radix(value, 16).ok();
        } else if let Some(value) = part.strip_prefix("crc_offset=0x") {
            crc_offset = usize::from_str_radix(value, 16).ok();
        }
    }

    let (stored_crc, calculated_crc, crc_offset) = (stored_crc?, calculated_crc?, crc_offset?);

    Some(SpkConvertDiagnostic {
        code: STOP_EVENT_CRC_MISMATCH_PREFIX.to_string(),
        severity: "warning".to_string(),
        message: format!(
            "StopEventDescriptor CRC32 mismatch at index {} (id 0x{:08X}, offset 0x{:X}): stored=0x{stored_crc:08X}, calculated=0x{calculated_crc:08X}",
            object.index, object.object_id, object.payload_offset + crc_offset
        ),
        object_index: Some(object.index),
        object_id: Some(object.object_id),
        file_offset: Some(object.payload_offset + crc_offset),
        discriminator: Some(DISCRIMINATOR_STOP_EVENT),
        consumed_bytes: Some(object.decode_meta.consumed_bytes),
        remaining_bytes: if object.decode_meta.remainder.is_empty() {
            None
        } else {
            Some(object.decode_meta.remainder.len())
        },
    })
}

fn analysis_status_label(
    report: &SpkObjectAnalysisReport,
    diagnostics: &[SpkConvertDiagnostic],
) -> String {
    if diagnostics.iter().any(|entry| entry.severity == "error") {
        "failed".to_string()
    } else if !diagnostics.is_empty() || !report.warnings.is_empty() {
        "partial".to_string()
    } else {
        "success".to_string()
    }
}

fn finalize_file_result(
    file_path: String,
    file_name: String,
    relative_path: String,
    file_size: u64,
    magic_valid: bool,
    container_parse_ok: bool,
    object_count: Option<usize>,
    analysis_status: Option<String>,
    xml_conversion_status: Option<String>,
    warnings: Vec<String>,
    diagnostics: Vec<SpkConvertDiagnostic>,
    forced_error_message: Option<String>,
    object_snapshots: Vec<SpkCoverageObjectSnapshot>,
) -> SpkCoverageFileResult {
    let warning_count = warnings.len() + diagnostics.len();
    let (scan_status, error_category, error_message) = classify_spk_coverage_file(
        magic_valid,
        container_parse_ok,
        analysis_status.as_deref(),
        xml_conversion_status.as_deref(),
        &warnings,
        &diagnostics,
        forced_error_message.as_deref(),
    );

    let coverage_status = derive_coverage_status(
        &scan_status,
        &diagnostics,
        &object_snapshots,
        container_parse_ok,
        forced_error_message.is_some(),
    );

    let context = pick_object_context(&diagnostics, error_category.as_deref());

    SpkCoverageFileResult {
        file_path,
        file_name,
        relative_path,
        file_size,
        magic_valid,
        scan_status,
        error_category,
        error_message,
        container_parse_ok,
        object_count,
        analysis_status,
        xml_conversion_status,
        warning_count,
        problematic_object_index: context.object_index,
        object_id: context.object_id,
        object_offset: context.file_offset,
        object_size: context.object_size,
        top_level_type: context.top_level_type,
        type_discriminator: context.type_discriminator,
        nested_resource_discriminator: context.nested_resource_discriminator,
        nested_resource_type: context.nested_resource_type,
        consumed_bytes: context.consumed_bytes,
        remaining_bytes: context.remaining_bytes,
        diagnostics,
        coverage_status,
        object_snapshots,
    }
}

struct ObjectContext {
    object_index: Option<u32>,
    object_id: Option<u32>,
    file_offset: Option<usize>,
    object_size: Option<u32>,
    top_level_type: Option<String>,
    type_discriminator: Option<u32>,
    nested_resource_discriminator: Option<u32>,
    nested_resource_type: Option<String>,
    consumed_bytes: Option<usize>,
    remaining_bytes: Option<usize>,
}

fn pick_object_context(
    diagnostics: &[SpkConvertDiagnostic],
    error_category: Option<&str>,
) -> ObjectContext {
    let preferred_codes: &[&str] = match error_category {
        Some(CATEGORY_UNSUPPORTED_NESTED) => &["unknown_resource_type"],
        Some(CATEGORY_UNSUPPORTED_TOP_LEVEL) | Some(CATEGORY_UNKNOWN_DISCRIMINATOR) => {
            &["unknown_object_type"]
        }
        Some(CATEGORY_MALFORMED_OBJECT) => &["malformed_object", "unknown_object_type"],
        Some(CATEGORY_DECODE_ERROR) => &["missing_decoded_body"],
        Some(CATEGORY_CONTAINER_PARSE) => &["container_parse_error"],
        _ => &[
            "unknown_resource_type",
            "unknown_object_type",
            "missing_decoded_body",
            "object_consumed_fewer_bytes",
            "container_parse_error",
        ],
    };

    let diagnostic = preferred_codes
        .iter()
        .find_map(|code| diagnostics.iter().find(|entry| entry.code == *code))
        .or_else(|| diagnostics.first());

    let Some(diagnostic) = diagnostic else {
        return ObjectContext {
            object_index: None,
            object_id: None,
            file_offset: None,
            object_size: None,
            top_level_type: None,
            type_discriminator: None,
            nested_resource_discriminator: None,
            nested_resource_type: None,
            consumed_bytes: None,
            remaining_bytes: None,
        };
    };

    let nested_resource_type = if diagnostic.code == "unknown_resource_type" {
        diagnostic.discriminator.map(|value| format!("Unknown 0x{value:08X}"))
    } else {
        None
    };

    ObjectContext {
        object_index: diagnostic.object_index,
        object_id: diagnostic.object_id,
        file_offset: diagnostic.file_offset,
        object_size: None,
        top_level_type: diagnostic
            .discriminator
            .filter(|_| diagnostic.code == "unknown_object_type")
            .map(|value| format!("Unknown 0x{value:08X}")),
        type_discriminator: diagnostic
            .discriminator
            .filter(|_| diagnostic.code == "unknown_object_type"),
        nested_resource_discriminator: diagnostic
            .discriminator
            .filter(|_| diagnostic.code == "unknown_resource_type"),
        nested_resource_type,
        consumed_bytes: diagnostic.consumed_bytes,
        remaining_bytes: diagnostic.remaining_bytes,
    }
}

fn classify_spk_coverage_file(
    magic_valid: bool,
    container_parse_ok: bool,
    analysis_status: Option<&str>,
    xml_conversion_status: Option<&str>,
    warnings: &[String],
    diagnostics: &[SpkConvertDiagnostic],
    forced_error_message: Option<&str>,
) -> (String, Option<String>, Option<String>) {
    if let Some(message) = forced_error_message {
        if !magic_valid {
            return (
                CATEGORY_CONTAINER_PARSE.to_string(),
                Some(CATEGORY_CONTAINER_PARSE.to_string()),
                Some(message.to_string()),
            );
        }
        return (
            CATEGORY_CONTAINER_PARSE.to_string(),
            Some(CATEGORY_CONTAINER_PARSE.to_string()),
            Some(message.to_string()),
        );
    }

    if !magic_valid {
        return (
            CATEGORY_CONTAINER_PARSE.to_string(),
            Some(CATEGORY_CONTAINER_PARSE.to_string()),
            Some("invalid SPK magic".to_string()),
        );
    }

    if !container_parse_ok {
        let message = diagnostics
            .first()
            .map(|entry| entry.message.clone())
            .or_else(|| warnings.first().cloned())
            .unwrap_or_else(|| "container parse failed".to_string());
        return (
            CATEGORY_CONTAINER_PARSE.to_string(),
            Some(CATEGORY_CONTAINER_PARSE.to_string()),
            Some(message),
        );
    }

    let category = derive_primary_category(diagnostics, xml_conversion_status);
    let scan_status = match category.as_str() {
        CATEGORY_SUCCESS => CATEGORY_SUCCESS.to_string(),
        CATEGORY_SUCCESS_WITH_WARNINGS => CATEGORY_SUCCESS_WITH_WARNINGS.to_string(),
        CATEGORY_PARTIAL_CONVERSION => CATEGORY_PARTIAL_CONVERSION.to_string(),
        other => other.to_string(),
    };

    let error_message = if category == CATEGORY_SUCCESS || category == CATEGORY_SUCCESS_WITH_WARNINGS {
        None
    } else {
        diagnostics
            .first()
            .map(|entry| entry.message.clone())
            .or_else(|| warnings.first().cloned())
    };

    let error_category = if category == CATEGORY_SUCCESS {
        None
    } else {
        Some(category.clone())
    };

    if category == CATEGORY_SUCCESS && !warnings.is_empty() {
        return (
            CATEGORY_SUCCESS_WITH_WARNINGS.to_string(),
            Some(CATEGORY_SUCCESS_WITH_WARNINGS.to_string()),
            warnings.first().cloned(),
        );
    }

    if category == CATEGORY_SUCCESS
        && analysis_status.is_some_and(|status| status == "partial")
        && xml_conversion_status.is_none()
    {
        return (
            CATEGORY_PARTIAL_CONVERSION.to_string(),
            Some(CATEGORY_PARTIAL_CONVERSION.to_string()),
            diagnostics.first().map(|entry| entry.message.clone()),
        );
    }

    (scan_status, error_category, error_message)
}

fn derive_primary_category(
    diagnostics: &[SpkConvertDiagnostic],
    xml_conversion_status: Option<&str>,
) -> String {
    if let Some(status) = xml_conversion_status {
        if status == "partial" {
            return CATEGORY_PARTIAL_CONVERSION.to_string();
        }
        if status == "failed" {
            return classify_from_diagnostics(diagnostics)
                .unwrap_or_else(|| CATEGORY_OTHER.to_string());
        }
    }

    if diagnostics.is_empty() {
        return CATEGORY_SUCCESS.to_string();
    }

    classify_from_diagnostics(diagnostics).unwrap_or_else(|| {
        if diagnostics
            .iter()
            .any(|entry| entry.code == "object_consumed_fewer_bytes")
        {
            CATEGORY_SUCCESS_WITH_WARNINGS.to_string()
        } else {
            CATEGORY_PARTIAL_CONVERSION.to_string()
        }
    })
}

fn classify_from_diagnostics(diagnostics: &[SpkConvertDiagnostic]) -> Option<String> {
    let mut best: Option<(&str, u8)> = None;

    for diagnostic in diagnostics {
        let (category, priority) = match diagnostic.code.as_str() {
            "container_parse_error" => (CATEGORY_CONTAINER_PARSE, 100),
            "malformed_object" => (CATEGORY_MALFORMED_OBJECT, 90),
            "unknown_object_type" => {
                if diagnostic.discriminator.is_some_and(|value| value == 0) {
                    (CATEGORY_MALFORMED_OBJECT, 90)
                } else {
                    (CATEGORY_UNSUPPORTED_TOP_LEVEL, 80)
                }
            }
            "unknown_resource_type" => (CATEGORY_UNSUPPORTED_NESTED, 75),
            "missing_decoded_body" => (CATEGORY_DECODE_ERROR, 70),
            "unknown_wave_marker_list" => (CATEGORY_DECODE_ERROR, 65),
            "object_consumed_fewer_bytes" => (CATEGORY_SUCCESS_WITH_WARNINGS, 20),
            _ => (CATEGORY_OTHER, 50),
        };

        if best.is_none_or(|(_, current)| priority > current) {
            best = Some((category, priority));
        }
    }

    best.map(|(category, _)| category.to_string())
}

fn scan_mode_label(mode: SpkCoverageScanMode) -> &'static str {
    match mode {
        SpkCoverageScanMode::Analysis => "analysis",
        SpkCoverageScanMode::FullConversion => "full_conversion",
    }
}

pub fn build_object_snapshots(report: &SpkObjectAnalysisReport) -> Vec<SpkCoverageObjectSnapshot> {
    report
        .objects
        .iter()
        .map(|object| {
            let (top_level_type, type_discriminator) = top_level_type_name(&object.kind);
            let (nested_resource_type, nested_discriminator) = nested_type_from_object(object);
            SpkCoverageObjectSnapshot {
                top_level_type,
                type_discriminator,
                nested_resource_type,
                nested_discriminator,
                object_coverage: object_coverage_for(object),
            }
        })
        .collect()
}

fn top_level_type_name(kind: &SpkObjectKind) -> (String, Option<u32>) {
    match kind {
        SpkObjectKind::SndData => ("SndData".to_string(), None),
        SpkObjectKind::SwitchEventDescriptor => (
            "SwitchEventDescriptor".to_string(),
            Some(DISCRIMINATOR_SWITCH_EVENT),
        ),
        SpkObjectKind::ResourceDescriptor => (
            "ResourceDescriptor".to_string(),
            Some(DISCRIMINATOR_RESOURCE),
        ),
        SpkObjectKind::PlayEventDescriptor => (
            "PlayEventDescriptor".to_string(),
            Some(DISCRIMINATOR_PLAY_EVENT),
        ),
        SpkObjectKind::MultiEventDescriptor => (
            "MultiEventDescriptor".to_string(),
            Some(DISCRIMINATOR_MULTI_EVENT),
        ),
        SpkObjectKind::StopEventDescriptor => (
            "StopEventDescriptor".to_string(),
            Some(DISCRIMINATOR_STOP_EVENT),
        ),
        SpkObjectKind::Unknown { discriminator } => {
            (format!("Unknown 0x{discriminator:08X}"), Some(*discriminator))
        }
    }
}

fn nested_type_from_object(object: &SpkParsedObject) -> (Option<String>, Option<u32>) {
    if let Some(nested) = &object.nested_resource {
        return nested_type_name(&nested.kind);
    }

    if let Some(SpkDecodedBody::Resource(resource)) = &object.decoded {
        return match &resource.nested {
            SpkNestedResourceBody::Sample(_) => (
                Some("SampleResourceDescriptor".to_string()),
                Some(DISCRIMINATOR_SAMPLE_RESOURCE),
            ),
            SpkNestedResourceBody::Switch(_) => (
                Some("SwitchResourceDescriptor".to_string()),
                Some(DISCRIMINATOR_SWITCH_RESOURCE),
            ),
            SpkNestedResourceBody::Unknown { discriminator, .. } => (
                Some(format!("Unknown 0x{discriminator:08X}")),
                Some(*discriminator),
            ),
        };
    }

    (None, None)
}

fn nested_type_name(kind: &SpkNestedResourceKind) -> (Option<String>, Option<u32>) {
    match kind {
        SpkNestedResourceKind::SampleResourceDescriptor => (
            Some("SampleResourceDescriptor".to_string()),
            Some(DISCRIMINATOR_SAMPLE_RESOURCE),
        ),
        SpkNestedResourceKind::SwitchResourceDescriptor => (
            Some("SwitchResourceDescriptor".to_string()),
            Some(DISCRIMINATOR_SWITCH_RESOURCE),
        ),
        SpkNestedResourceKind::Unknown { discriminator } => (
            Some(format!("Unknown 0x{discriminator:08X}")),
            Some(*discriminator),
        ),
        SpkNestedResourceKind::NotFound => (None, None),
    }
}

fn object_coverage_for(object: &SpkParsedObject) -> String {
    if matches!(object.kind, SpkObjectKind::Unknown { .. }) {
        return OBJECT_UNSUPPORTED.to_string();
    }

    if let Some(nested) = &object.nested_resource {
        if matches!(nested.kind, SpkNestedResourceKind::Unknown { .. }) {
            return OBJECT_UNSUPPORTED.to_string();
        }
    }

    if let Some(SpkDecodedBody::Resource(resource)) = &object.decoded {
        if matches!(resource.nested, SpkNestedResourceBody::Unknown { .. }) {
            return OBJECT_UNSUPPORTED.to_string();
        }
    }

    if object.decoded.is_none() {
        if object
            .decode_meta
            .warnings
            .iter()
            .any(|warning| warning.contains("payload too small"))
        {
            return OBJECT_ERROR.to_string();
        }
        return OBJECT_PARTIAL.to_string();
    }

    if !object.decode_meta.remainder.is_empty() || !object.decode_meta.warnings.is_empty() {
        return OBJECT_PARTIAL.to_string();
    }

    OBJECT_FULLY_DECODED.to_string()
}

fn derive_coverage_status(
    scan_status: &str,
    diagnostics: &[SpkConvertDiagnostic],
    object_snapshots: &[SpkCoverageObjectSnapshot],
    container_parse_ok: bool,
    forced_error: bool,
) -> String {
    if forced_error
        || !container_parse_ok
        || matches!(
            scan_status,
            CATEGORY_CONTAINER_PARSE | CATEGORY_MALFORMED_OBJECT | CATEGORY_DECODE_ERROR | CATEGORY_OTHER
        )
    {
        return COVERAGE_ERROR.to_string();
    }

    let has_unsupported = diagnostics.iter().any(|entry| {
        entry.code == "unknown_object_type" || entry.code == "unknown_resource_type"
    }) || object_snapshots
        .iter()
        .any(|snapshot| snapshot.object_coverage == OBJECT_UNSUPPORTED)
        || matches!(
            scan_status,
            CATEGORY_UNSUPPORTED_TOP_LEVEL | CATEGORY_UNSUPPORTED_NESTED | CATEGORY_UNKNOWN_DISCRIMINATOR
        );

    if has_unsupported {
        return COVERAGE_UNSUPPORTED.to_string();
    }

    if scan_status == CATEGORY_PARTIAL_CONVERSION
        || object_snapshots
            .iter()
            .any(|snapshot| snapshot.object_coverage == OBJECT_PARTIAL)
    {
        return COVERAGE_PARTIAL.to_string();
    }

    let has_warning_only = scan_status == CATEGORY_SUCCESS_WITH_WARNINGS
        || diagnostics.iter().any(|entry| {
            entry.code == "object_consumed_fewer_bytes"
                || entry.code == "unknown_wave_marker_list"
                || entry.severity == "warning"
        })
        || object_snapshots
            .iter()
            .any(|snapshot| snapshot.object_coverage == OBJECT_ERROR);

    if has_warning_only {
        if object_snapshots
            .iter()
            .any(|snapshot| snapshot.object_coverage == OBJECT_ERROR)
        {
            return COVERAGE_PARTIAL.to_string();
        }
        return COVERAGE_SUPPORTED_WITH_WARNINGS.to_string();
    }

    if scan_status == CATEGORY_SUCCESS {
        return COVERAGE_FULLY_SUPPORTED.to_string();
    }

    COVERAGE_PARTIAL.to_string()
}

pub fn parse_scan_mode(mode: &str) -> Result<SpkCoverageScanMode, String> {
    match mode {
        "analysis" => Ok(SpkCoverageScanMode::Analysis),
        "full_conversion" => Ok(SpkCoverageScanMode::FullConversion),
        other => Err(format!("unsupported SPK coverage scan mode: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::atomic::AtomicBool;

    use crate::spk_container::SPK_MAGIC;

    fn reference_spk_path(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("docs")
            .join("SPK-XML_Tool")
            .join("references")
            .join(name)
    }

    fn copy_reference_spk(temp_dir: &Path, name: &str) -> PathBuf {
        let source = reference_spk_path(name);
        let target = temp_dir.join(name);
        fs::copy(&source, &target).expect("reference spk should copy");
        target
    }

    fn write_invalid_magic_spk(path: &Path) {
        let mut file = fs::File::create(path).expect("invalid spk should be created");
        file.write_all(&[0x00, 0x01, 0x02, 0x03])
            .expect("invalid spk should be written");
    }

    fn unique_temp_dir(prefix: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("{prefix}-{nanos}"))
    }

    #[test]
    fn collect_spk_files_finds_nested_spk_files() {
        let temp_dir = unique_temp_dir("spk-coverage-collect");
        fs::create_dir_all(&temp_dir).expect("temp dir");
        let nested = temp_dir.join("nested");
        fs::create_dir_all(&nested).expect("nested dir");
        copy_reference_spk(&nested, "0000462b.spk");
        copy_reference_spk(&temp_dir, "0004ea64.spk");

        let files = collect_spk_files(&temp_dir).expect("collect should succeed");
        assert_eq!(files.len(), 2);
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn multi_file_scan_processes_all_reference_files() {
        let temp_dir = unique_temp_dir("spk-coverage-multi");
        fs::create_dir_all(&temp_dir).expect("temp dir");
        copy_reference_spk(&temp_dir, "0000462b.spk");
        copy_reference_spk(&temp_dir, "0004ea64.spk");

        let cancel = AtomicBool::new(false);
        let report = run_spk_corpus_scan(
            &temp_dir,
            SpkCoverageScanMode::FullConversion,
            &cancel,
            |_| {},
        )
        .expect("scan should succeed");

        assert_eq!(report.files_discovered, 2);
        assert_eq!(report.files_processed, 2);
        assert_eq!(report.file_results.len(), 2);
        assert!(report.success_count + report.warning_partial_count >= 1);
        assert!(!report.cancelled);
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn defective_spk_between_valid_files_does_not_abort_scan() {
        let temp_dir = unique_temp_dir("spk-coverage-broken");
        fs::create_dir_all(&temp_dir).expect("temp dir");
        copy_reference_spk(&temp_dir, "0000462b.spk");
        let broken = temp_dir.join("broken.spk");
        write_invalid_magic_spk(&broken);
        copy_reference_spk(&temp_dir, "0004ea64.spk");

        let cancel = AtomicBool::new(false);
        let report = run_spk_corpus_scan(
            &temp_dir,
            SpkCoverageScanMode::FullConversion,
            &cancel,
            |_| {},
        )
        .expect("scan should continue after single file failure");

        assert_eq!(report.files_processed, 3);
        let broken_result = report
            .file_results
            .iter()
            .find(|entry| entry.file_name == "broken.spk")
            .expect("broken file result");
        assert_eq!(broken_result.error_category.as_deref(), Some(CATEGORY_CONTAINER_PARSE));
        assert!(!report.cancelled);
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn per_file_diagnostics_include_path_size_and_object_count() {
        let temp_dir = unique_temp_dir("spk-coverage-diag");
        fs::create_dir_all(&temp_dir).expect("temp dir");
        copy_reference_spk(&temp_dir, "0000462b.spk");

        let cancel = AtomicBool::new(false);
        let report = run_spk_corpus_scan(
            &temp_dir,
            SpkCoverageScanMode::Analysis,
            &cancel,
            |_| {},
        )
        .expect("analysis scan should succeed");

        let entry = &report.file_results[0];
        assert_eq!(entry.file_name, "0000462b.spk");
        assert!(entry.file_size > 0);
        assert!(entry.object_count.is_some());
        assert!(entry.container_parse_ok);
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn cancel_stops_scan_and_keeps_processed_results() {
        let temp_dir = unique_temp_dir("spk-coverage-cancel");
        fs::create_dir_all(&temp_dir).expect("temp dir");
        copy_reference_spk(&temp_dir, "0000462b.spk");
        copy_reference_spk(&temp_dir, "0004ea64.spk");

        let cancel = AtomicBool::new(false);
        let report = run_spk_corpus_scan(
            &temp_dir,
            SpkCoverageScanMode::Analysis,
            &cancel,
            |progress| {
                if progress.files_processed >= 1 {
                    cancel.store(true, Ordering::Relaxed);
                }
            },
        )
        .expect("cancelled scan should still return report");

        assert!(report.cancelled);
        assert!(report.files_processed >= 1);
        assert!(report.files_processed < report.files_discovered);
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn magic_check_matches_spk_header() {
        let header = SPK_MAGIC.to_le_bytes().to_vec();
        assert!(is_magic_valid(&header));
        assert!(!is_magic_valid(&[0x01, 0x02, 0x03, 0x04]));
    }

    fn write_test_header(payload: &mut [u8], type_discriminator: u32) {
        payload[0..4].copy_from_slice(&crate::spk_object::SPK_OBJECT_HEADER_PREFIX.to_le_bytes());
        payload[4..8].copy_from_slice(&1u32.to_le_bytes());
        payload[8..12].copy_from_slice(&2u32.to_le_bytes());
        payload[12..16].copy_from_slice(&3u32.to_le_bytes());
        payload[16..20].copy_from_slice(&4u32.to_le_bytes());
        payload[20..24].copy_from_slice(&5u32.to_le_bytes());
        payload[24..28].copy_from_slice(&2u32.to_le_bytes());
        payload[28..32].copy_from_slice(&type_discriminator.to_le_bytes());
        payload[32..36].copy_from_slice(&0x1234_5678u32.to_le_bytes());
    }

    fn write_unknown_top_level_spk(path: &Path, discriminator: u32) {
        let mut data = vec![0u8; 52];
        data[0..4].copy_from_slice(&SPK_MAGIC.to_le_bytes());
        data[4..8].copy_from_slice(&1u32.to_le_bytes());
        data[8..12].copy_from_slice(&0x1111_1111u32.to_le_bytes());
        data[12..16].copy_from_slice(&36u32.to_le_bytes());
        write_test_header(&mut data[16..52], discriminator);
        fs::write(path, data).expect("unknown spk should write");
    }

    #[test]
    fn unknown_object_type_maps_to_unsupported_coverage_status() {
        let temp_dir = unique_temp_dir("spk-coverage-unsupported");
        fs::create_dir_all(&temp_dir).expect("temp dir");
        write_unknown_top_level_spk(&temp_dir.join("unknown.spk"), 0xAABB_CCDD);

        let cancel = AtomicBool::new(false);
        let report = run_spk_corpus_scan(
            &temp_dir,
            SpkCoverageScanMode::Analysis,
            &cancel,
            |_| {},
        )
        .expect("scan should succeed");

        let entry = &report.file_results[0];
        assert_eq!(entry.coverage_status, COVERAGE_UNSUPPORTED);
        assert_eq!(report.unsupported_count, 1);
        assert_eq!(report.coverage_summary.unsupported_files, 1);
        assert!(entry.diagnostics.iter().any(|diag| diag.code == "unknown_object_type"));
        assert!(
            entry
                .diagnostics
                .iter()
                .any(|diag| diag.severity == "unsupported")
        );
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn full_conversion_unknown_type_is_unsupported_not_fully_supported() {
        let temp_dir = unique_temp_dir("spk-coverage-full-unsupported");
        fs::create_dir_all(&temp_dir).expect("temp dir");
        write_unknown_top_level_spk(&temp_dir.join("unknown.spk"), 0xAABB_CCDD);

        let cancel = AtomicBool::new(false);
        let report = run_spk_corpus_scan(
            &temp_dir,
            SpkCoverageScanMode::FullConversion,
            &cancel,
            |_| {},
        )
        .expect("scan should succeed");

        let entry = &report.file_results[0];
        assert_eq!(entry.xml_conversion_status.as_deref(), Some("partial"));
        assert_eq!(entry.coverage_status, COVERAGE_UNSUPPORTED);
        assert_eq!(report.coverage_summary.fully_supported_files, 0);
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn reference_spk_scan_builds_coverage_summary() {
        let temp_dir = unique_temp_dir("spk-coverage-summary");
        fs::create_dir_all(&temp_dir).expect("temp dir");
        copy_reference_spk(&temp_dir, "0000462b.spk");

        let cancel = AtomicBool::new(false);
        let report = run_spk_corpus_scan(
            &temp_dir,
            SpkCoverageScanMode::Analysis,
            &cancel,
            |_| {},
        )
        .expect("scan should succeed");

        assert_eq!(report.coverage_summary.total_files_scanned, 1);
        assert!(report.coverage_summary.total_objects.is_some());
        assert!(!report.coverage_summary.top_level_types.is_empty());
        let _ = fs::remove_dir_all(&temp_dir);
    }
}
