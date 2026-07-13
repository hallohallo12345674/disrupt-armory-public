//! Structured SPK coverage report export for AI-assisted analysis (Issue #85).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::models::{
    SpkConvertDiagnostic, SpkCoverageExportResult, SpkCoverageFileResult, SpkCoverageScanReport,
    SpkCoverageTypeAggregate, SpkCoverageTypeExample,
};

pub const REPORT_SCHEMA_VERSION: u32 = 1;
pub const REPORT_DIR_NAME: &str = "spk-coverage-report";

const UNCONSUMED_DIAGNOSTIC_CODE: &str = "object_consumed_fewer_bytes";

#[derive(Debug, Clone)]
pub struct SpkCoverageExportOptions {
    pub scan_completed_at: Option<String>,
}

impl Default for SpkCoverageExportOptions {
    fn default() -> Self {
        Self {
            scan_completed_at: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ExportManifest {
    schema_version: u32,
    scan_timestamp: Option<String>,
    exported_at: String,
    scan_mode: String,
    scan_source: String,
    scan_completed: bool,
    scan_aborted: bool,
    files_discovered: usize,
    files_processed: usize,
    app_version: String,
    global_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct ExportSummary {
    total_files: usize,
    fully_supported_files: usize,
    supported_with_warnings_files: usize,
    partial_files: usize,
    unsupported_files: usize,
    error_files: usize,
    full_support_coverage_percent: Option<f64>,
    total_objects: Option<usize>,
    fully_decoded_objects: Option<usize>,
    partial_objects: Option<usize>,
    unsupported_objects: Option<usize>,
    error_objects: Option<usize>,
    unknown_top_level_type_count: usize,
    unknown_nested_type_count: usize,
    unique_unknown_discriminator_count: usize,
    files_with_unconsumed_bytes: usize,
    files_with_fallback_conversion: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ExportTypeEntry {
    type_name: String,
    discriminator: Option<String>,
    support_status: String,
    occurrences: usize,
    affected_files: usize,
    first_example: String,
    smallest_example: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct ExportDiagnosticEntry {
    diagnostic_code: String,
    severity: String,
    occurrences: usize,
    affected_files: usize,
    first_example: String,
    smallest_example: Option<String>,
    remaining_byte_distribution: Option<BTreeMap<String, usize>>,
    minimum_remaining_bytes: Option<usize>,
    maximum_remaining_bytes: Option<usize>,
    common_remaining_bytes: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
struct ExportReferenceCase {
    relative_path: String,
    file_size: u64,
    relevant_discriminator: Option<String>,
    type_category: String,
    object_index: Option<u32>,
    object_id: Option<String>,
    offset: Option<usize>,
    diagnostic_code: Option<String>,
    type_name: Option<String>,
}

struct DiagnosticAccumulator {
    code: String,
    severity_rank: u8,
    severity_label: String,
    occurrence_count: usize,
    affected_files: HashSet<String>,
    remaining_bytes: Vec<usize>,
    first_example: Option<SpkCoverageTypeExample>,
    smallest_example: Option<SpkCoverageTypeExample>,
}

pub fn export_spk_coverage_report(
    report: &SpkCoverageScanReport,
    parent_dir: &Path,
    options: SpkCoverageExportOptions,
) -> Result<SpkCoverageExportResult, String> {
    if report.files_processed == 0 {
        return Err("cannot export an empty SPK coverage scan report".to_string());
    }

    let output_dir = parent_dir.join(REPORT_DIR_NAME);
    if output_dir.exists() {
        let entries = fs::read_dir(&output_dir)
            .map_err(|error| format!("failed to inspect existing export directory: {error}"))?;
        if entries.filter_map(Result::ok).next().is_some() {
            return Err(format!(
                "export directory already exists and is not empty: {}",
                output_dir.display()
            ));
        }
    } else {
        fs::create_dir_all(&output_dir)
            .map_err(|error| format!("failed to create export directory: {error}"))?;
    }

    let mut files_written = Vec::new();
    let export_summary = build_export_summary(report);
    let export_diagnostics = build_export_diagnostics(&report.file_results);
    let reference_cases = build_reference_cases(report);

    let manifest_path = output_dir.join("manifest.json");
    write_json_file(&manifest_path, &build_manifest(report, &options))?;
    files_written.push(manifest_path);

    let summary_path = output_dir.join("summary.json");
    write_json_file(&summary_path, &export_summary)?;
    files_written.push(summary_path);

    let top_level_path = output_dir.join("top_level_types.json");
    write_json_file(
        &top_level_path,
        &map_type_entries(&report.coverage_summary.top_level_types),
    )?;
    files_written.push(top_level_path);

    let nested_path = output_dir.join("nested_resource_types.json");
    write_json_file(
        &nested_path,
        &map_type_entries(&report.coverage_summary.nested_resource_types),
    )?;
    files_written.push(nested_path);

    let diagnostics_path = output_dir.join("diagnostics.json");
    write_json_file(&diagnostics_path, &export_diagnostics)?;
    files_written.push(diagnostics_path);

    let reference_path = output_dir.join("reference_cases.json");
    write_json_file(&reference_path, &reference_cases)?;
    files_written.push(reference_path);

    let files_path = output_dir.join("files.ndjson");
    write_files_ndjson(&files_path, report)?;
    files_written.push(files_path);

    let ai_summary_path = output_dir.join("ai_summary.md");
    write_ai_summary(
        &ai_summary_path,
        report,
        &export_summary,
        &export_diagnostics,
        &reference_cases,
    )?;
    files_written.push(ai_summary_path);

    Ok(SpkCoverageExportResult {
        output_dir: output_dir.to_string_lossy().into_owned(),
        files_written: files_written
            .into_iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect(),
    })
}

fn build_manifest(report: &SpkCoverageScanReport, options: &SpkCoverageExportOptions) -> ExportManifest {
    ExportManifest {
        schema_version: REPORT_SCHEMA_VERSION,
        scan_timestamp: options.scan_completed_at.clone(),
        exported_at: current_rfc3339_timestamp(),
        scan_mode: report.mode.clone(),
        scan_source: report.scan_root.clone(),
        scan_completed: !report.cancelled && report.files_processed == report.files_discovered,
        scan_aborted: report.cancelled,
        files_discovered: report.files_discovered,
        files_processed: report.files_processed,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        global_error: report.global_error.clone(),
    }
}

fn build_export_summary(report: &SpkCoverageScanReport) -> ExportSummary {
    let summary = &report.coverage_summary;
    let unknown_top_level = summary
        .top_level_types
        .iter()
        .filter(|entry| is_unknown_type_entry(entry))
        .count();
    let unknown_nested = summary
        .nested_resource_types
        .iter()
        .filter(|entry| is_unknown_type_entry(entry))
        .count();

    let mut unknown_discriminators = HashSet::new();
    for entry in summary
        .top_level_types
        .iter()
        .chain(summary.nested_resource_types.iter())
        .filter(|entry| is_unknown_type_entry(entry))
    {
        if let Some(discriminator) = entry.discriminator {
            unknown_discriminators.insert(discriminator);
        }
    }

    let files_with_unconsumed_bytes = report
        .file_results
        .iter()
        .filter(|file| {
            file.diagnostics
                .iter()
                .any(|diag| diag.code == UNCONSUMED_DIAGNOSTIC_CODE)
        })
        .count();

    let files_with_fallback_conversion = report
        .file_results
        .iter()
        .filter(|file| {
            file.scan_status == "partial_conversion"
                || file.coverage_status == "partial"
                || file.analysis_status.as_deref() == Some("partial")
        })
        .count();

    ExportSummary {
        total_files: summary.total_files_scanned,
        fully_supported_files: summary.fully_supported_files,
        supported_with_warnings_files: summary.supported_with_warnings_files,
        partial_files: summary.partial_files,
        unsupported_files: summary.unsupported_files,
        error_files: summary.error_files,
        full_support_coverage_percent: summary.full_support_coverage_percent,
        total_objects: summary.total_objects,
        fully_decoded_objects: summary.fully_decoded_objects,
        partial_objects: summary.partial_objects,
        unsupported_objects: summary.unsupported_objects,
        error_objects: summary.error_objects,
        unknown_top_level_type_count: unknown_top_level,
        unknown_nested_type_count: unknown_nested,
        unique_unknown_discriminator_count: unknown_discriminators.len(),
        files_with_unconsumed_bytes,
        files_with_fallback_conversion,
    }
}

fn map_type_entries(entries: &[SpkCoverageTypeAggregate]) -> Vec<ExportTypeEntry> {
    entries
        .iter()
        .map(|entry| ExportTypeEntry {
            type_name: entry.type_key.clone(),
            discriminator: entry.discriminator.map(format_discriminator),
            support_status: entry.support_status.clone(),
            occurrences: entry.occurrence_count,
            affected_files: entry.affected_file_count,
            first_example: format_example_path(&entry.first_example),
            smallest_example: entry
                .smallest_example
                .as_ref()
                .map(format_example_path),
        })
        .collect()
}

fn build_export_diagnostics(file_results: &[SpkCoverageFileResult]) -> Vec<ExportDiagnosticEntry> {
    let mut map: HashMap<String, DiagnosticAccumulator> = HashMap::new();

    for file in file_results {
        let example = file_type_example(file);
        for diagnostic in &file.diagnostics {
            let entry = map
                .entry(diagnostic.code.clone())
                .or_insert_with(|| DiagnosticAccumulator {
                    code: diagnostic.code.clone(),
                    severity_rank: 0,
                    severity_label: diagnostic.severity.clone(),
                    occurrence_count: 0,
                    affected_files: HashSet::new(),
                    remaining_bytes: Vec::new(),
                    first_example: None,
                    smallest_example: None,
                });
            entry.occurrence_count += 1;
            entry.affected_files.insert(file.file_path.clone());
            update_severity(entry, diagnostic);
            if let Some(remaining) = diagnostic.remaining_bytes {
                entry.remaining_bytes.push(remaining);
            }
            update_example_pair(&mut entry.first_example, &mut entry.smallest_example, &example);
        }
    }

    let mut entries: Vec<ExportDiagnosticEntry> = map
        .into_values()
        .map(|entry| {
            let distribution = remaining_byte_distribution(&entry.remaining_bytes);
            let minimum_remaining_bytes = entry.remaining_bytes.iter().copied().min();
            let maximum_remaining_bytes = entry.remaining_bytes.iter().copied().max();
            let common_remaining_bytes = mode_remaining_bytes(&entry.remaining_bytes);
            ExportDiagnosticEntry {
                diagnostic_code: entry.code,
                severity: entry.severity_label,
                occurrences: entry.occurrence_count,
                affected_files: entry.affected_files.len(),
                first_example: format_example_path(
                    entry
                        .first_example
                        .as_ref()
                        .expect("diagnostic aggregate must have first example"),
                ),
                smallest_example: entry
                    .smallest_example
                    .as_ref()
                    .map(format_example_path),
                remaining_byte_distribution: distribution,
                minimum_remaining_bytes,
                maximum_remaining_bytes,
                common_remaining_bytes,
            }
        })
        .collect();

    entries.sort_by(|left, right| {
        right
            .affected_files
            .cmp(&left.affected_files)
            .then_with(|| right.occurrences.cmp(&left.occurrences))
            .then_with(|| left.diagnostic_code.cmp(&right.diagnostic_code))
    });
    entries
}

fn build_reference_cases(report: &SpkCoverageScanReport) -> Vec<ExportReferenceCase> {
    let mut cases = Vec::new();

    for entry in report
        .coverage_summary
        .top_level_types
        .iter()
        .filter(|entry| entry.support_status == "unsupported")
    {
        if let Some(case) = reference_case_from_type_aggregate(entry, "top_level", report) {
            cases.push(case);
        }
    }

    for entry in report
        .coverage_summary
        .nested_resource_types
        .iter()
        .filter(|entry| entry.support_status == "unsupported")
    {
        if let Some(case) = reference_case_from_type_aggregate(entry, "nested", report) {
            cases.push(case);
        }
    }

    cases
}

fn reference_case_from_type_aggregate(
    entry: &SpkCoverageTypeAggregate,
    type_category: &str,
    report: &SpkCoverageScanReport,
) -> Option<ExportReferenceCase> {
    let file = report
        .file_results
        .iter()
        .find(|file| file.relative_path == entry.first_example.relative_path)?;

    let diagnostic = file.diagnostics.iter().find(|diag| {
        if type_category == "nested" {
            diag.code == "unknown_resource_type"
        } else {
            diag.code == "unknown_object_type"
        }
    });

    Some(ExportReferenceCase {
        relative_path: entry.first_example.relative_path.clone(),
        file_size: entry.first_example.file_size,
        relevant_discriminator: entry.discriminator.map(format_discriminator),
        type_category: type_category.to_string(),
        object_index: diagnostic
            .and_then(|diag| diag.object_index)
            .or(file.problematic_object_index),
        object_id: diagnostic
            .and_then(|diag| diag.object_id)
            .or(file.object_id)
            .map(format_object_id),
        offset: diagnostic
            .and_then(|diag| diag.file_offset)
            .or(file.object_offset),
        diagnostic_code: diagnostic.map(|diag| diag.code.clone()),
        type_name: Some(entry.type_key.clone()),
    })
}

fn write_files_ndjson(path: &Path, report: &SpkCoverageScanReport) -> Result<(), String> {
    let file = File::create(path).map_err(|error| format!("failed to create NDJSON file: {error}"))?;
    let mut writer = BufWriter::new(file);

    let mut file_results = report.file_results.clone();
    file_results.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));

    for file_result in &file_results {
        let line = serde_json::to_string(file_result)
            .map_err(|error| format!("failed to serialize file result: {error}"))?;
        writer
            .write_all(line.as_bytes())
            .and_then(|_| writer.write_all(b"\n"))
            .map_err(|error| format!("failed to write NDJSON line: {error}"))?;
    }

    writer
        .flush()
        .map_err(|error| format!("failed to flush NDJSON file: {error}"))?;
    Ok(())
}

fn write_ai_summary(
    path: &Path,
    report: &SpkCoverageScanReport,
    summary: &ExportSummary,
    diagnostics: &[ExportDiagnosticEntry],
    reference_cases: &[ExportReferenceCase],
) -> Result<(), String> {
    let mut lines = Vec::new();

    lines.push("# SPK Coverage AI Summary".to_string());
    lines.push(String::new());
    lines.push("## Scan metadata".to_string());
    lines.push(format!("- Scan source: `{}`", report.scan_root));
    lines.push(format!("- Scan mode: `{}`", report.mode));
    lines.push(format!(
        "- Scan completed: {}",
        !report.cancelled && report.files_processed == report.files_discovered
    ));
    lines.push(format!("- Scan aborted: {}", report.cancelled));
    lines.push(format!(
        "- Files discovered / processed: {} / {}",
        report.files_discovered, report.files_processed
    ));
    if report.cancelled {
        lines.push(String::new());
        lines.push(
            "> **Incomplete scan:** This report was exported from a cancelled or partial corpus scan. Do not treat it as full corpus coverage."
                .to_string(),
        );
    }

    lines.push(String::new());
    lines.push("## Coverage summary".to_string());
    lines.push(format!("- Total files: {}", summary.total_files));
    lines.push(format!(
        "- Fully supported: {}",
        summary.fully_supported_files
    ));
    lines.push(format!(
        "- Supported with warnings: {}",
        summary.supported_with_warnings_files
    ));
    lines.push(format!("- Partial: {}", summary.partial_files));
    lines.push(format!("- Unsupported: {}", summary.unsupported_files));
    lines.push(format!("- Errors: {}", summary.error_files));
    if let Some(percent) = summary.full_support_coverage_percent {
        lines.push(format!("- Full support coverage: {percent:.1}%"));
    }
    if let Some(total_objects) = summary.total_objects {
        lines.push(format!("- Total objects: {total_objects}"));
        lines.push(format!(
            "- Fully decoded objects: {}",
            summary.fully_decoded_objects.unwrap_or(0)
        ));
        lines.push(format!(
            "- Partial objects: {}",
            summary.partial_objects.unwrap_or(0)
        ));
        lines.push(format!(
            "- Unsupported objects: {}",
            summary.unsupported_objects.unwrap_or(0)
        ));
        lines.push(format!(
            "- Error objects: {}",
            summary.error_objects.unwrap_or(0)
        ));
    }

    append_prioritized_types(
        &mut lines,
        "Highest-impact unsupported top-level types",
        &report.coverage_summary.top_level_types,
    );
    append_prioritized_types(
        &mut lines,
        "Highest-impact unsupported nested resource types",
        &report.coverage_summary.nested_resource_types,
    );

    lines.push(String::new());
    lines.push("## Most common diagnostic codes".to_string());
    for (index, entry) in diagnostics.iter().take(10).enumerate() {
        lines.push(format!(
            "{}. `{}` — occurrences: {}, affected files: {}",
            index + 1,
            entry.diagnostic_code,
            entry.occurrences,
            entry.affected_files
        ));
        if let Some(distribution) = &entry.remaining_byte_distribution {
            let top = distribution
                .iter()
                .take(5)
                .map(|(size, count)| format!("{size}={count}"))
                .collect::<Vec<_>>()
                .join(", ");
            if !top.is_empty() {
                lines.push(format!("   Remaining-byte distribution: {top}"));
            }
        }
    }

    lines.push(String::new());
    lines.push("## Recommended reference cases".to_string());
    for (index, case) in reference_cases.iter().take(10).enumerate() {
        lines.push(format!("### Priority {}", index + 1));
        lines.push(format!("- Type: {}", case.type_name.as_deref().unwrap_or("—")));
        lines.push(format!("- Category: {}", case.type_category));
        lines.push(format!("- Relative path: `{}`", case.relative_path));
        lines.push(format!("- File size: {} bytes", case.file_size));
        if let Some(discriminator) = &case.relevant_discriminator {
            lines.push(format!("- Discriminator: {discriminator}"));
        }
        if let Some(code) = &case.diagnostic_code {
            lines.push(format!("- Diagnostic code: `{code}`"));
        }
    }

    lines.push(String::new());
    lines.push("## Status semantics".to_string());
    lines.push("- **Fully supported:** Container parsed, objects handled, no unsupported types, no critical unresolved gaps.".to_string());
    lines.push("- **Supported with warnings:** Conversion succeeded but warnings remain (for example unconsumed bytes or non-fatal decode warnings).".to_string());
    lines.push("- **Partial:** Known structure with incomplete semantic understanding or partial conversion.".to_string());
    lines.push("- **Unsupported:** Unknown top-level or nested resource types, or explicit unsupported classification.".to_string());
    lines.push("- **Error:** Container parse failure, malformed objects, or blocking conversion errors.".to_string());
    lines.push(String::new());
    lines.push("- Unsupported does **not** mean the scan was aborted.".to_string());
    lines.push("- Unknown top-level types are treated as unsupported.".to_string());
    lines.push("- Unknown nested resource types are treated as unsupported.".to_string());
    lines.push("- Fallback XML does **not** imply full support.".to_string());
    lines.push("- Unconsumed bytes indicate incomplete semantic understanding.".to_string());

    lines.push(String::new());
    lines.push("## Known limitations".to_string());
    lines.push("- This export does not include full SPK binaries, audio payloads, or large raw hex dumps.".to_string());
    lines.push("- ID mapping for `326931fb.spk` remains unresolved in the converter.".to_string());
    lines.push("- The tool prioritizes coverage gaps; it does not perform automatic reverse engineering.".to_string());

    fs::write(path, lines.join("\n"))
        .map_err(|error| format!("failed to write ai_summary.md: {error}"))?;
    Ok(())
}

fn append_prioritized_types(
    lines: &mut Vec<String>,
    title: &str,
    entries: &[SpkCoverageTypeAggregate],
) {
    let unsupported: Vec<_> = entries
        .iter()
        .filter(|entry| entry.support_status == "unsupported")
        .collect();
    if unsupported.is_empty() {
        return;
    }

    lines.push(String::new());
    lines.push(format!("## {title}"));
    for (index, entry) in unsupported.iter().take(10).enumerate() {
        lines.push(format!("### Priority {}", index + 1));
        lines.push(format!("- Type: {}", entry.type_key));
        if let Some(discriminator) = entry.discriminator {
            lines.push(format!("- Discriminator: {}", format_discriminator(discriminator)));
        }
        lines.push(format!("- Occurrences: {}", entry.occurrence_count));
        lines.push(format!("- Affected files: {}", entry.affected_file_count));
        lines.push(format!(
            "- First example: `{}`",
            entry.first_example.relative_path
        ));
        if let Some(smallest) = &entry.smallest_example {
            lines.push(format!(
                "- Smallest example: `{}`",
                smallest.relative_path
            ));
        }
    }
}

fn write_json_file<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let json = serde_json::to_string_pretty(value)
        .map_err(|error| format!("failed to serialize {}: {error}", path.display()))?;
    fs::write(path, json).map_err(|error| format!("failed to write {}: {error}", path.display()))
}

fn file_type_example(file: &SpkCoverageFileResult) -> SpkCoverageTypeExample {
    SpkCoverageTypeExample {
        file_path: file.file_path.clone(),
        file_name: file.file_name.clone(),
        relative_path: file.relative_path.clone(),
        file_size: file.file_size,
    }
}

fn update_example_pair(
    first: &mut Option<SpkCoverageTypeExample>,
    smallest: &mut Option<SpkCoverageTypeExample>,
    example: &SpkCoverageTypeExample,
) {
    if first.is_none() {
        *first = Some(example.clone());
    }
    match smallest {
        Some(current) if example.file_size < current.file_size => {
            *smallest = Some(example.clone());
        }
        None => *smallest = Some(example.clone()),
        _ => {}
    }
}

fn update_severity(accumulator: &mut DiagnosticAccumulator, diagnostic: &SpkConvertDiagnostic) {
    let rank = severity_rank(&diagnostic.severity);
    if rank >= accumulator.severity_rank {
        accumulator.severity_rank = rank;
        accumulator.severity_label = diagnostic.severity.clone();
    }
}

fn severity_rank(severity: &str) -> u8 {
    match severity {
        "error" => 3,
        "warning" => 2,
        "info" => 1,
        _ => 0,
    }
}

fn remaining_byte_distribution(values: &[usize]) -> Option<BTreeMap<String, usize>> {
    if values.is_empty() {
        return None;
    }
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for value in values {
        counts
            .entry(value.to_string())
            .and_modify(|count| *count += 1)
            .or_insert(1);
    }
    Some(counts)
}

fn mode_remaining_bytes(values: &[usize]) -> Option<usize> {
    if values.is_empty() {
        return None;
    }
    let mut counts: HashMap<usize, usize> = HashMap::new();
    for value in values {
        *counts.entry(*value).or_insert(0) += 1;
    }
    counts
        .into_iter()
        .max_by(|left, right| {
            left.1
                .cmp(&right.1)
                .then_with(|| left.0.cmp(&right.0))
        })
        .map(|(value, _)| value)
}

fn is_unknown_type_entry(entry: &SpkCoverageTypeAggregate) -> bool {
    entry.type_key.starts_with("Unknown ") || entry.support_status == "unsupported"
}

fn format_discriminator(value: u32) -> String {
    format!("0x{:08X}", value)
}

fn format_object_id(value: u32) -> String {
    format!("0x{:08X}", value)
}

fn format_example_path(example: &SpkCoverageTypeExample) -> String {
    example.relative_path.clone()
}

fn current_rfc3339_timestamp() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    format!("{seconds}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::SpkCoverageObjectSnapshot;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_parent_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        std::env::temp_dir().join(format!("spk-coverage-export-{label}-{nanos}"))
    }

    fn example_file(name: &str, size: u64, remaining: Option<usize>) -> SpkCoverageFileResult {
        let mut diagnostics = Vec::new();
        if let Some(remaining_bytes) = remaining {
            diagnostics.push(SpkConvertDiagnostic {
                code: UNCONSUMED_DIAGNOSTIC_CODE.to_string(),
                severity: "warning".to_string(),
                message: "remaining bytes".to_string(),
                object_index: Some(0),
                object_id: Some(1),
                file_offset: Some(64),
                discriminator: None,
                consumed_bytes: Some(32),
                remaining_bytes: Some(remaining_bytes),
            });
        }
        diagnostics.push(SpkConvertDiagnostic {
            code: "unknown_object_type".to_string(),
            severity: "error".to_string(),
            message: "unknown top-level".to_string(),
            object_index: Some(0),
            object_id: Some(1),
            file_offset: Some(64),
            discriminator: Some(0x014B_E188),
            consumed_bytes: None,
            remaining_bytes: None,
        });

        SpkCoverageFileResult {
            file_path: format!("C:/scan/{name}"),
            file_name: name.to_string(),
            relative_path: name.to_string(),
            file_size: size,
            magic_valid: true,
            scan_status: "unsupported_top_level_type".to_string(),
            error_category: Some("unsupported_top_level_type".to_string()),
            error_message: None,
            container_parse_ok: true,
            object_count: Some(1),
            analysis_status: Some("partial".to_string()),
            xml_conversion_status: None,
            warning_count: 1,
            problematic_object_index: Some(0),
            object_id: Some(1),
            object_offset: Some(64),
            object_size: Some(36),
            top_level_type: Some("Unknown 0x014BE188".to_string()),
            type_discriminator: Some(0x014B_E188),
            nested_resource_discriminator: None,
            nested_resource_type: None,
            consumed_bytes: None,
            remaining_bytes: remaining,
            diagnostics,
            coverage_status: "unsupported".to_string(),
            object_snapshots: vec![SpkCoverageObjectSnapshot {
                top_level_type: "Unknown 0x014BE188".to_string(),
                type_discriminator: Some(0x014B_E188),
                nested_resource_type: None,
                nested_discriminator: None,
                object_coverage: "unsupported".to_string(),
            }],
        }
    }

    fn sample_report(cancelled: bool, file_count: usize) -> SpkCoverageScanReport {
        let file_results: Vec<_> = (0..file_count)
            .map(|index| {
                let remaining = if index % 2 == 0 { Some(4) } else { Some(8) };
                example_file(
                    &format!("soundbinary/{index:08}.spk"),
                    1000 + index as u64,
                    remaining,
                )
            })
            .collect();
        let coverage_summary = crate::spk_coverage_aggregate::build_coverage_summary(&file_results);
        SpkCoverageScanReport {
            scan_root: "C:/corpus".to_string(),
            mode: "analysis".to_string(),
            files_discovered: file_count,
            files_processed: file_count,
            success_count: 0,
            warning_partial_count: 0,
            unsupported_count: file_count,
            error_count: 0,
            cancelled,
            global_error: None,
            coverage_summary,
            file_results,
        }
    }

    #[test]
    fn export_writes_all_report_artifacts() {
        let parent = temp_parent_dir("full");
        fs::create_dir_all(&parent).expect("temp dir");
        let report = sample_report(false, 3);

        let result = export_spk_coverage_report(
            &report,
            &parent,
            SpkCoverageExportOptions {
                scan_completed_at: Some("2026-07-09T00:00:00Z".to_string()),
            },
        )
        .expect("export");

        assert!(result.output_dir.ends_with(REPORT_DIR_NAME));
        assert_eq!(result.files_written.len(), 8);
        for name in [
            "manifest.json",
            "summary.json",
            "top_level_types.json",
            "nested_resource_types.json",
            "diagnostics.json",
            "reference_cases.json",
            "files.ndjson",
            "ai_summary.md",
        ] {
            assert!(
                result
                    .files_written
                    .iter()
                    .any(|path| path.replace('\\', "/").ends_with(name)),
                "missing {name}"
            );
        }

        let manifest: ExportManifest = serde_json::from_str(
            &fs::read_to_string(parent.join(REPORT_DIR_NAME).join("manifest.json"))
                .expect("manifest"),
        )
        .expect("manifest json");
        assert_eq!(manifest.schema_version, REPORT_SCHEMA_VERSION);
        assert!(manifest.scan_completed);
        assert!(!manifest.scan_aborted);

        let _ = fs::remove_dir_all(parent);
    }

    #[test]
    fn ndjson_writes_one_line_per_file_without_monolithic_array() {
        let parent = temp_parent_dir("ndjson");
        fs::create_dir_all(&parent).expect("temp dir");
        let report = sample_report(false, 25);
        export_spk_coverage_report(&report, &parent, SpkCoverageExportOptions::default())
            .expect("export");

        let ndjson =
            fs::read_to_string(parent.join(REPORT_DIR_NAME).join("files.ndjson")).expect("ndjson");
        let lines: Vec<_> = ndjson.lines().collect();
        assert_eq!(lines.len(), 25);
        assert!(!ndjson.trim_start().starts_with('['));

        let _ = fs::remove_dir_all(parent);
    }

    #[test]
    fn unknown_types_remain_grouped_in_export() {
        let parent = temp_parent_dir("unknown");
        fs::create_dir_all(&parent).expect("temp dir");
        let report = sample_report(false, 4);
        export_spk_coverage_report(&report, &parent, SpkCoverageExportOptions::default())
            .expect("export");

        let top_level: Vec<ExportTypeEntry> = serde_json::from_str(
            &fs::read_to_string(parent.join(REPORT_DIR_NAME).join("top_level_types.json"))
                .expect("top level"),
        )
        .expect("top level json");
        assert_eq!(top_level.len(), 1);
        assert_eq!(top_level[0].type_name, "Unknown 0x014BE188");
        assert_eq!(top_level[0].occurrences, 4);

        let _ = fs::remove_dir_all(parent);
    }

    #[test]
    fn remaining_byte_distribution_is_exported() {
        let diagnostics = build_export_diagnostics(&[
            example_file("a.spk", 100, Some(4)),
            example_file("b.spk", 200, Some(4)),
            example_file("c.spk", 300, Some(8)),
        ]);
        let entry = diagnostics
            .iter()
            .find(|entry| entry.diagnostic_code == UNCONSUMED_DIAGNOSTIC_CODE)
            .expect("unconsumed diagnostic");
        assert_eq!(entry.occurrences, 3);
        assert_eq!(
            entry
                .remaining_byte_distribution
                .as_ref()
                .and_then(|map| map.get("4")),
            Some(&2)
        );
        assert_eq!(entry.common_remaining_bytes, Some(4));
    }

    #[test]
    fn ai_summary_contains_semantics_and_priorities() {
        let parent = temp_parent_dir("summary");
        fs::create_dir_all(&parent).expect("temp dir");
        let report = sample_report(false, 2);
        export_spk_coverage_report(&report, &parent, SpkCoverageExportOptions::default())
            .expect("export");

        let summary =
            fs::read_to_string(parent.join(REPORT_DIR_NAME).join("ai_summary.md")).expect("summary");
        assert!(summary.contains("## Status semantics"));
        assert!(summary.contains("Unknown top-level types are treated as unsupported"));
        assert!(summary.contains("### Priority 1"));
        assert!(summary.contains("Unknown 0x014BE188"));

        let _ = fs::remove_dir_all(parent);
    }

    #[test]
    fn aborted_scan_is_marked_in_manifest_and_summary() {
        let parent = temp_parent_dir("aborted");
        fs::create_dir_all(&parent).expect("temp dir");
        let mut report = sample_report(true, 2);
        report.files_discovered = 10;
        report.files_processed = 2;
        report.cancelled = true;
        export_spk_coverage_report(&report, &parent, SpkCoverageExportOptions::default())
            .expect("export");

        let manifest: ExportManifest = serde_json::from_str(
            &fs::read_to_string(parent.join(REPORT_DIR_NAME).join("manifest.json"))
                .expect("manifest"),
        )
        .expect("manifest json");
        assert!(!manifest.scan_completed);
        assert!(manifest.scan_aborted);

        let ai_summary =
            fs::read_to_string(parent.join(REPORT_DIR_NAME).join("ai_summary.md")).expect("summary");
        assert!(ai_summary.contains("Incomplete scan"));

        let _ = fs::remove_dir_all(parent);
    }
}
