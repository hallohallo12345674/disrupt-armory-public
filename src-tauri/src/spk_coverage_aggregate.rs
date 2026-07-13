//! Corpus-wide SPK coverage aggregation (Issue #84, Integration Schritt 2).

use std::collections::{HashMap, HashSet};

use crate::models::{
    SpkCoverageDiagnosticAggregate, SpkCoverageFileResult, SpkCoverageSummary,
    SpkCoverageTypeAggregate, SpkCoverageTypeExample,
};

const COVERAGE_FULLY_SUPPORTED: &str = "fully_supported";
const COVERAGE_SUPPORTED_WITH_WARNINGS: &str = "supported_with_warnings";
const COVERAGE_PARTIAL: &str = "partial";
const COVERAGE_UNSUPPORTED: &str = "unsupported";
const COVERAGE_ERROR: &str = "error";

const OBJECT_FULLY_DECODED: &str = "fully_decoded";
const OBJECT_PARTIAL: &str = "partial";
const OBJECT_UNSUPPORTED: &str = "unsupported";
const OBJECT_ERROR: &str = "error";

const UNCONSUMED_DIAGNOSTIC_CODES: &[&str] = &[
    "object_consumed_fewer_bytes",
    "unknown_wave_marker_list",
    "missing_decoded_body",
];

struct TypeAccumulator {
    type_key: String,
    discriminator: Option<u32>,
    occurrence_count: usize,
    affected_files: HashSet<String>,
    object_coverages: Vec<String>,
    first_example: Option<SpkCoverageTypeExample>,
    smallest_example: Option<SpkCoverageTypeExample>,
}

struct DiagnosticAccumulator {
    code: String,
    occurrence_count: usize,
    affected_files: HashSet<String>,
    remaining_bytes: Vec<usize>,
    first_example: Option<SpkCoverageTypeExample>,
    smallest_example: Option<SpkCoverageTypeExample>,
}

pub fn build_coverage_summary(file_results: &[SpkCoverageFileResult]) -> SpkCoverageSummary {
    let mut summary = SpkCoverageSummary {
        total_files_scanned: file_results.len(),
        ..SpkCoverageSummary::default()
    };

    if file_results.is_empty() {
        return summary;
    }

    let mut top_level: HashMap<String, TypeAccumulator> = HashMap::new();
    let mut nested: HashMap<String, TypeAccumulator> = HashMap::new();
    let mut diag_map: HashMap<String, DiagnosticAccumulator> = HashMap::new();

    let mut total_objects = 0usize;
    let mut fully_decoded = 0usize;
    let mut partial_objects = 0usize;
    let mut unsupported_objects = 0usize;
    let mut error_objects = 0usize;
    let mut has_snapshots = false;

    for file in file_results {
        match file.coverage_status.as_str() {
            COVERAGE_FULLY_SUPPORTED => summary.fully_supported_files += 1,
            COVERAGE_SUPPORTED_WITH_WARNINGS => summary.supported_with_warnings_files += 1,
            COVERAGE_PARTIAL => summary.partial_files += 1,
            COVERAGE_UNSUPPORTED => summary.unsupported_files += 1,
            COVERAGE_ERROR => summary.error_files += 1,
            _ => summary.partial_files += 1,
        }

        let example = file_type_example(file);

        if !file.object_snapshots.is_empty() {
            has_snapshots = true;
        }

        for snapshot in &file.object_snapshots {
            total_objects += 1;
            match snapshot.object_coverage.as_str() {
                OBJECT_FULLY_DECODED => fully_decoded += 1,
                OBJECT_PARTIAL => partial_objects += 1,
                OBJECT_UNSUPPORTED => unsupported_objects += 1,
                OBJECT_ERROR => error_objects += 1,
                _ => partial_objects += 1,
            }

            accumulate_type(
                &mut top_level,
                &snapshot.top_level_type,
                snapshot.type_discriminator,
                &snapshot.object_coverage,
                &file.file_path,
                &example,
            );

            if let Some(nested_type) = snapshot.nested_resource_type.as_ref() {
                accumulate_type(
                    &mut nested,
                    nested_type,
                    snapshot.nested_discriminator,
                    &snapshot.object_coverage,
                    &file.file_path,
                    &example,
                );
            }
        }

        for diagnostic in &file.diagnostics {
            if diagnostic.code == "unknown_object_type" || diagnostic.code == "unknown_resource_type"
            {
                continue;
            }
            if !UNCONSUMED_DIAGNOSTIC_CODES.contains(&diagnostic.code.as_str()) {
                continue;
            }

            let entry = diag_map
                .entry(diagnostic.code.clone())
                .or_insert_with(|| DiagnosticAccumulator {
                    code: diagnostic.code.clone(),
                    occurrence_count: 0,
                    affected_files: HashSet::new(),
                    remaining_bytes: Vec::new(),
                    first_example: None,
                    smallest_example: None,
                });
            entry.occurrence_count += 1;
            entry.affected_files.insert(file.file_path.clone());
            if let Some(remaining) = diagnostic.remaining_bytes {
                entry.remaining_bytes.push(remaining);
            }
            update_example_pair(&mut entry.first_example, &mut entry.smallest_example, &example);
        }
    }

    if summary.total_files_scanned > 0 {
        summary.full_support_coverage_percent = Some(
            (summary.fully_supported_files as f64 / summary.total_files_scanned as f64) * 100.0,
        );
    }

    if has_snapshots {
        summary.total_objects = Some(total_objects);
        summary.fully_decoded_objects = Some(fully_decoded);
        summary.partial_objects = Some(partial_objects);
        summary.unsupported_objects = Some(unsupported_objects);
        summary.error_objects = Some(error_objects);
    }

    summary.top_level_types = finalize_type_aggregates(top_level);
    summary.nested_resource_types = finalize_type_aggregates(nested);
    summary.unconsumed_diagnostics = finalize_diagnostic_aggregates(diag_map);

    summary
}

fn file_type_example(file: &SpkCoverageFileResult) -> SpkCoverageTypeExample {
    SpkCoverageTypeExample {
        file_path: file.file_path.clone(),
        file_name: file.file_name.clone(),
        relative_path: file.relative_path.clone(),
        file_size: file.file_size,
    }
}

fn accumulate_type(
    map: &mut HashMap<String, TypeAccumulator>,
    type_key: &str,
    discriminator: Option<u32>,
    object_coverage: &str,
    file_path: &str,
    example: &SpkCoverageTypeExample,
) {
    let entry = map
        .entry(type_key.to_string())
        .or_insert_with(|| TypeAccumulator {
            type_key: type_key.to_string(),
            discriminator,
            occurrence_count: 0,
            affected_files: HashSet::new(),
            object_coverages: Vec::new(),
            first_example: None,
            smallest_example: None,
        });
    entry.occurrence_count += 1;
    entry.affected_files.insert(file_path.to_string());
    entry.object_coverages.push(object_coverage.to_string());
    update_example_pair(&mut entry.first_example, &mut entry.smallest_example, example);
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

fn aggregate_support_status(object_coverages: &[String]) -> String {
    if object_coverages
        .iter()
        .any(|coverage| coverage == OBJECT_UNSUPPORTED)
    {
        return "unsupported".to_string();
    }
    if object_coverages
        .iter()
        .any(|coverage| coverage == OBJECT_ERROR)
    {
        return "partially_supported".to_string();
    }
    if object_coverages
        .iter()
        .any(|coverage| coverage == OBJECT_PARTIAL)
    {
        return "partially_supported".to_string();
    }
    if object_coverages
        .iter()
        .all(|coverage| coverage == OBJECT_FULLY_DECODED)
    {
        return "supported".to_string();
    }
    "unknown".to_string()
}

fn finalize_type_aggregates(map: HashMap<String, TypeAccumulator>) -> Vec<SpkCoverageTypeAggregate> {
    let mut entries: Vec<SpkCoverageTypeAggregate> = map
        .into_values()
        .map(|entry| {
            let support_status = if entry.type_key.starts_with("Unknown ") {
                "unsupported".to_string()
            } else {
                aggregate_support_status(&entry.object_coverages)
            };
            SpkCoverageTypeAggregate {
                type_key: entry.type_key,
                discriminator: entry.discriminator,
                occurrence_count: entry.occurrence_count,
                affected_file_count: entry.affected_files.len(),
                support_status,
                first_example: entry
                    .first_example
                    .expect("type aggregate must have first example"),
                smallest_example: entry.smallest_example,
            }
        })
        .collect();

    entries.sort_by(|left, right| {
        right
            .affected_file_count
            .cmp(&left.affected_file_count)
            .then_with(|| right.occurrence_count.cmp(&left.occurrence_count))
            .then_with(|| left.type_key.cmp(&right.type_key))
    });
    entries
}

fn finalize_diagnostic_aggregates(
    map: HashMap<String, DiagnosticAccumulator>,
) -> Vec<SpkCoverageDiagnosticAggregate> {
    let mut entries: Vec<SpkCoverageDiagnosticAggregate> = map
        .into_values()
        .map(|entry| {
            let total_remaining_bytes = if entry.remaining_bytes.is_empty() {
                None
            } else {
                Some(entry.remaining_bytes.iter().sum())
            };
            let common_remaining_bytes = mode_remaining_bytes(&entry.remaining_bytes);
            SpkCoverageDiagnosticAggregate {
                code: entry.code,
                occurrence_count: entry.occurrence_count,
                affected_file_count: entry.affected_files.len(),
                total_remaining_bytes,
                common_remaining_bytes,
                first_example: entry
                    .first_example
                    .expect("diagnostic aggregate must have first example"),
                smallest_example: entry.smallest_example,
            }
        })
        .collect();

    entries.sort_by(|left, right| {
        right
            .affected_file_count
            .cmp(&left.affected_file_count)
            .then_with(|| right.occurrence_count.cmp(&left.occurrence_count))
            .then_with(|| left.code.cmp(&right.code))
    });
    entries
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
            right
                .1
                .cmp(&left.1)
                .then_with(|| left.0.cmp(&right.0))
        })
        .map(|(value, _)| value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::SpkCoverageObjectSnapshot;

    fn example_file(name: &str, size: u64) -> SpkCoverageFileResult {
        SpkCoverageFileResult {
            file_path: format!("/scan/{name}"),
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
            object_offset: Some(0),
            object_size: Some(36),
            top_level_type: Some("Unknown 0x014BE188".to_string()),
            type_discriminator: Some(0x014B_E188),
            nested_resource_discriminator: None,
            nested_resource_type: None,
            consumed_bytes: None,
            remaining_bytes: None,
            diagnostics: Vec::new(),
            coverage_status: COVERAGE_UNSUPPORTED.to_string(),
            object_snapshots: vec![SpkCoverageObjectSnapshot {
                top_level_type: "Unknown 0x014BE188".to_string(),
                type_discriminator: Some(0x014B_E188),
                nested_resource_type: None,
                nested_discriminator: None,
                object_coverage: OBJECT_UNSUPPORTED.to_string(),
            }],
        }
    }

    #[test]
    fn same_discriminator_aggregated_across_files() {
        let summary = build_coverage_summary(&[
            example_file("00001623.spk", 1200),
            example_file("00001624.spk", 800),
            example_file("00001625.spk", 1500),
        ]);

        assert_eq!(summary.unsupported_files, 3);
        assert_eq!(summary.top_level_types.len(), 1);
        let entry = &summary.top_level_types[0];
        assert_eq!(entry.type_key, "Unknown 0x014BE188");
        assert_eq!(entry.discriminator, Some(0x014B_E188));
        assert_eq!(entry.occurrence_count, 3);
        assert_eq!(entry.affected_file_count, 3);
        assert_eq!(entry.support_status, "unsupported");
        assert_eq!(entry.first_example.file_name, "00001623.spk");
        assert_eq!(
            entry.smallest_example.as_ref().unwrap().file_name,
            "00001624.spk"
        );
    }

    #[test]
    fn top_level_and_nested_aggregation_separate() {
        let mut file = example_file("resource.spk", 500);
        file.object_snapshots.push(SpkCoverageObjectSnapshot {
            top_level_type: "ResourceDescriptor".to_string(),
            type_discriminator: Some(0x17CE_46D9),
            nested_resource_type: Some("Unknown 0x8F3F8A20".to_string()),
            nested_discriminator: Some(0x8F3F_8A20),
            object_coverage: OBJECT_UNSUPPORTED.to_string(),
        });

        let summary = build_coverage_summary(&[file]);
        assert_eq!(summary.top_level_types.len(), 2);
        assert_eq!(summary.nested_resource_types.len(), 1);
        assert_eq!(summary.nested_resource_types[0].type_key, "Unknown 0x8F3F8A20");
        assert_eq!(summary.nested_resource_types[0].support_status, "unsupported");
    }

    #[test]
    fn file_coverage_counts_by_coverage_status() {
        let mut supported = example_file("ok.spk", 100);
        supported.coverage_status = COVERAGE_FULLY_SUPPORTED.to_string();
        supported.scan_status = "success".to_string();
        supported.object_snapshots = vec![SpkCoverageObjectSnapshot {
            top_level_type: "SndData".to_string(),
            type_discriminator: None,
            nested_resource_type: None,
            nested_discriminator: None,
            object_coverage: OBJECT_FULLY_DECODED.to_string(),
        }];

        let summary = build_coverage_summary(&[supported, example_file("bad.spk", 200)]);
        assert_eq!(summary.fully_supported_files, 1);
        assert_eq!(summary.unsupported_files, 1);
        assert_eq!(summary.full_support_coverage_percent, Some(50.0));
    }
}
