use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::models::{
    CustomLocalizationEntry, CustomLocalizationSaveReport, ItemLocalizationFieldSummary,
    ItemLocalizationMergeStep, LocalizationEntry, LocalizationIndex, LocalizationSourceValidation,
    WorkspaceCustomLocalizationState, XmlField,
};

pub const CUSTOM_ENTRIES_REL_PATH: &str = "localization/custom_entries.xml";

pub const SUPPORTED_ITEM_LOC_OBJECT_NAMES: [&str; 3] = [
    "locstridItemNameId",
    "locstridItemDescriptionId",
    "locstridItemLongDescriptionId",
];

const ITEM_LOC_FIELD_LABELS: [(&str, &str); 3] = [
    ("locstridItemNameId", "Item Name"),
    ("locstridItemDescriptionId", "Item Description"),
    ("locstridItemLongDescriptionId", "Item Long Description"),
];

pub fn label_for_item_loc_object(object_name: &str) -> Option<&'static str> {
    ITEM_LOC_FIELD_LABELS
        .iter()
        .find(|(name, _)| *name == object_name)
        .map(|(_, label)| *label)
}

pub fn is_supported_item_loc_object(object_name: &str) -> bool {
    SUPPORTED_ITEM_LOC_OBJECT_NAMES.contains(&object_name)
}

pub fn find_supported_item_localization_fields(
    fields: &[XmlField],
) -> Vec<ItemLocalizationFieldSummary> {
    let mut summaries = Vec::new();

    for object_name in SUPPORTED_ITEM_LOC_OBJECT_NAMES {
        let localization_field = fields.iter().find(|field| {
            field.name == "LocalizationId"
                && field.field_type == "Int64"
                && field
                    .object_path
                    .rsplit('/')
                    .next()
                    .is_some_and(|segment| segment == object_name)
        });

        summaries.push(ItemLocalizationFieldSummary {
            object_name: object_name.to_string(),
            label: label_for_item_loc_object(object_name)
                .unwrap_or(object_name)
                .to_string(),
            localization_field: localization_field.cloned(),
        });
    }

    summaries
}

pub fn parse_localization_file(source: &str) -> Result<Vec<LocalizationEntry>, String> {
    let mut entries = Vec::new();
    let mut cursor = 0usize;

    while let Some(open_rel) = source[cursor..].find('<') {
        let open = cursor + open_rel;
        let Some(close_rel) = source[open..].find('>') else {
            return Err("unterminated XML tag in localization file".to_string());
        };
        let close = open + close_rel;
        let tag = source[open + 1..close].trim();

        if !tag.starts_with("string") || tag.starts_with("stringtable") {
            cursor = close + 1;
            continue;
        }

        let after_string = tag.strip_prefix("string").unwrap_or("");
        if !after_string.is_empty()
            && !after_string.starts_with(' ')
            && !after_string.starts_with('/')
            && !after_string.starts_with('>')
        {
            cursor = close + 1;
            continue;
        }

        let line_id_raw = attr_value(tag, "LineId").ok_or_else(|| {
            format!("string tag without LineId near offset {open}: {tag}")
        })?;
        let value = unescape_xml_attr(
            &attr_value(tag, "value").ok_or_else(|| {
                format!("string tag without value near offset {open}: {tag}")
            })?,
        );
        let line_id = line_id_raw
            .parse::<u64>()
            .map_err(|err| format!("invalid LineId '{line_id_raw}': {err}"))?;

        entries.push(LocalizationEntry { line_id, value });
        cursor = close + 1;
    }

    Ok(entries)
}

pub fn validate_localization_source(path: &Path) -> LocalizationSourceValidation {
    let display_path = normalize_path(path);
    let mut errors = Vec::new();

    if !path.is_file() {
        return LocalizationSourceValidation {
            path: display_path,
            valid: false,
            entry_count: 0,
            errors: vec![format!("localization file not found: {}", path.display())],
        };
    }

    let source = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(err) => {
            return LocalizationSourceValidation {
                path: display_path,
                valid: false,
                entry_count: 0,
                errors: vec![format!("failed to read localization file: {err}")],
            };
        }
    };

    if !source.contains("<stringtable") {
        errors.push("root <stringtable> not found".to_string());
    }

    match parse_localization_file(&source) {
        Ok(entries) => {
            if entries.is_empty() {
                errors.push("no localization string entries found".to_string());
            }
            LocalizationSourceValidation {
                path: display_path,
                valid: errors.is_empty(),
                entry_count: entries.len(),
                errors,
            }
        }
        Err(message) => LocalizationSourceValidation {
            path: display_path,
            valid: false,
            entry_count: 0,
            errors: vec![message],
        },
    }
}

pub fn load_localization_index(path: &Path) -> Result<LocalizationIndex, String> {
    let validation = validate_localization_source(path);
    if !validation.valid {
        return Err(validation.errors.join("; "));
    }

    let source = fs::read_to_string(path)
        .map_err(|err| format!("failed to read localization file {}: {err}", path.display()))?;
    let entries = parse_localization_file(&source)?;

    Ok(LocalizationIndex {
        path: normalize_path(path),
        entry_count: entries.len(),
        entries,
    })
}

pub fn find_next_free_localization_line_id(start: u64, used_ids: &HashSet<u64>) -> Option<u64> {
    let mut candidate = start;
    for _ in 0..1_000_000 {
        if !used_ids.contains(&candidate) {
            return Some(candidate);
        }
        candidate = candidate.saturating_add(1);
    }
    None
}

pub fn parse_custom_entries_xml(source: &str) -> Result<Vec<CustomLocalizationEntry>, String> {
    Ok(parse_localization_file(source)?
        .into_iter()
        .map(|entry| CustomLocalizationEntry {
            line_id: entry.line_id.to_string(),
            value: entry.value,
        })
        .collect())
}

pub fn build_custom_entries_xml(entries: &[CustomLocalizationEntry]) -> String {
    let mut sorted = entries.to_vec();
    sorted.sort_by(|left, right| {
        left.line_id
            .parse::<u64>()
            .unwrap_or(0)
            .cmp(&right.line_id.parse::<u64>().unwrap_or(0))
    });

    let mut lines = vec![
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>".to_string(),
        "<stringtable language=\"english\">".to_string(),
        "  <section name=\"DUMMY\">".to_string(),
    ];

    for entry in sorted {
        lines.push(format!(
            "    <string enum=\"dummy\" LineId=\"{}\" value=\"{}\" />",
            escape_xml_attr(&entry.line_id),
            escape_xml_attr(&entry.value),
        ));
    }

    lines.push("  </section>".to_string());
    lines.push("</stringtable>".to_string());
    lines.join("\n")
}

pub fn load_workspace_custom_entries(
    workspace_root: &Path,
) -> WorkspaceCustomLocalizationState {
    let file_path = workspace_root.join(CUSTOM_ENTRIES_REL_PATH);
    let display_path = normalize_path(&file_path);

    if !file_path.is_file() {
        return WorkspaceCustomLocalizationState {
            file_path: display_path,
            valid: true,
            entries: Vec::new(),
            errors: Vec::new(),
        };
    }

    let source = match fs::read_to_string(&file_path) {
        Ok(content) => content,
        Err(err) => {
            return WorkspaceCustomLocalizationState {
                file_path: display_path,
                valid: false,
                entries: Vec::new(),
                errors: vec![format!("failed to read custom localization file: {err}")],
            };
        }
    };

    match parse_custom_entries_xml(&source) {
        Ok(entries) => WorkspaceCustomLocalizationState {
            file_path: display_path,
            valid: true,
            entries,
            errors: Vec::new(),
        },
        Err(message) => WorkspaceCustomLocalizationState {
            file_path: display_path,
            valid: false,
            entries: Vec::new(),
            errors: vec![message],
        },
    }
}

pub fn save_workspace_custom_entries(
    workspace_root: &Path,
    entries: Vec<CustomLocalizationEntry>,
) -> Result<CustomLocalizationSaveReport, String> {
    let file_path = workspace_root.join(CUSTOM_ENTRIES_REL_PATH);
    let display_path = normalize_path(&file_path);

    if file_path.is_file() {
        let existing = load_workspace_custom_entries(workspace_root);
        if !existing.valid {
            return Err(format!(
                "custom localization file is invalid and will not be overwritten: {}",
                existing.errors.join("; ")
            ));
        }
    }

    let mut merged: BTreeMap<String, CustomLocalizationEntry> = BTreeMap::new();
    if file_path.is_file() {
        let existing = load_workspace_custom_entries(workspace_root);
        for entry in existing.entries {
            merged.insert(entry.line_id.clone(), entry);
        }
    }

    for entry in entries {
        merged.insert(entry.line_id.clone(), entry);
    }

    let merged_entries: Vec<CustomLocalizationEntry> = merged.into_values().collect();
    let content = build_custom_entries_xml(&merged_entries);

    if let Some(parent) = file_path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            format!(
                "failed to create localization directory {}: {err}",
                parent.display()
            )
        })?;
    }

    let mut backup_path = None;
    if file_path.is_file() {
        let backup = backup_path_for(&file_path)?;
        let original = fs::read_to_string(&file_path).map_err(|err| {
            format!(
                "failed to read custom localization file {}: {err}",
                file_path.display()
            )
        })?;
        fs::write(&backup, original.as_bytes()).map_err(|err| {
            format!("failed to write backup {}: {err}", backup.display())
        })?;
        backup_path = Some(normalize_path(&backup));
    }

    fs::write(&file_path, content.as_bytes()).map_err(|err| {
        format!(
            "failed to write custom localization file {}: {err}",
            file_path.display()
        )
    })?;

    Ok(CustomLocalizationSaveReport {
        file_path: display_path,
        backup_path,
        entry_count: merged_entries.len(),
    })
}

pub fn collect_used_line_ids_from_original(index: &LocalizationIndex) -> HashSet<u64> {
    index.entries.iter().map(|entry| entry.line_id).collect()
}

pub fn build_custom_entry_line(entry: &CustomLocalizationEntry) -> String {
    format!(
        "    <string enum=\"dummy\" LineId=\"{}\" value=\"{}\" />",
        escape_xml_attr(&entry.line_id),
        escape_xml_attr(&entry.value),
    )
}

fn find_custom_entry_insertion_point(source: &str) -> Result<usize, String> {
    let stringtable_close = source
        .rfind("</stringtable>")
        .ok_or_else(|| "closing </stringtable> not found in localization file".to_string())?;
    let section_close = source[..stringtable_close]
        .rfind("</section>")
        .ok_or_else(|| "closing </section> not found in localization file".to_string())?;
    Ok(section_close)
}

pub fn build_merged_localization_source(
    original_source: &str,
    custom_entries: &[CustomLocalizationEntry],
) -> Result<String, String> {
    if custom_entries.is_empty() {
        return Ok(original_source.to_string());
    }

    let insertion_point = find_custom_entry_insertion_point(original_source)?;
    let mut sorted = custom_entries.to_vec();
    sorted.sort_by(|left, right| {
        left.line_id
            .parse::<u64>()
            .unwrap_or(0)
            .cmp(&right.line_id.parse::<u64>().unwrap_or(0))
    });

    let mut custom_lines = String::new();
    for entry in &sorted {
        custom_lines.push_str(&build_custom_entry_line(entry));
        custom_lines.push('\n');
    }

    let mut merged = String::with_capacity(original_source.len() + custom_lines.len());
    merged.push_str(&original_source[..insertion_point]);
    merged.push_str(&custom_lines);
    merged.push_str(&original_source[insertion_point..]);
    Ok(merged)
}

pub fn merge_localization_export(
    original_path: &Path,
    custom_entries: &[CustomLocalizationEntry],
    output_path: &Path,
) -> Result<ItemLocalizationMergeStep, String> {
    let original_display = normalize_path(original_path);
    let output_display = normalize_path(output_path);

    if custom_entries.is_empty() {
        return Ok(ItemLocalizationMergeStep {
            skipped: true,
            success: true,
            original_path: original_display,
            output_path: output_display,
            original_entry_count: 0,
            custom_entry_count: 0,
            merged_entry_count: 0,
            errors: Vec::new(),
        });
    }

    let validation = validate_localization_source(original_path);
    if !validation.valid {
        return Ok(ItemLocalizationMergeStep {
            skipped: false,
            success: false,
            original_path: original_display,
            output_path: output_display,
            original_entry_count: validation.entry_count,
            custom_entry_count: custom_entries.len(),
            merged_entry_count: 0,
            errors: validation.errors,
        });
    }

    let mut errors = Vec::new();
    for entry in custom_entries {
        if entry.value.trim().is_empty() {
            errors.push(format!(
                "custom localization entry {} has empty text",
                entry.line_id
            ));
        }
    }
    if !errors.is_empty() {
        return Ok(ItemLocalizationMergeStep {
            skipped: false,
            success: false,
            original_path: original_display,
            output_path: output_display,
            original_entry_count: validation.entry_count,
            custom_entry_count: custom_entries.len(),
            merged_entry_count: 0,
            errors,
        });
    }

    let index = load_localization_index(original_path)?;
    let original_ids = collect_used_line_ids_from_original(&index);
    for entry in custom_entries {
        let line_id = entry.line_id.parse::<u64>().map_err(|err| {
            format!("invalid custom LineId '{}': {err}", entry.line_id)
        })?;
        if original_ids.contains(&line_id) {
            errors.push(format!(
                "custom LineId {line_id} already exists in the original localization file"
            ));
        }
    }
    if !errors.is_empty() {
        return Ok(ItemLocalizationMergeStep {
            skipped: false,
            success: false,
            original_path: original_display,
            output_path: output_display,
            original_entry_count: index.entry_count,
            custom_entry_count: custom_entries.len(),
            merged_entry_count: 0,
            errors,
        });
    }

    let original_source = fs::read_to_string(original_path).map_err(|err| {
        format!(
            "failed to read localization file {}: {err}",
            original_path.display()
        )
    })?;
    let merged_source = build_merged_localization_source(&original_source, custom_entries)?;
    let merged_entries = parse_localization_file(&merged_source)?;
    let expected_count = index.entry_count + custom_entries.len();
    if merged_entries.len() != expected_count {
        return Ok(ItemLocalizationMergeStep {
            skipped: false,
            success: false,
            original_path: original_display,
            output_path: output_display,
            original_entry_count: index.entry_count,
            custom_entry_count: custom_entries.len(),
            merged_entry_count: merged_entries.len(),
            errors: vec![format!(
                "merged localization entry count mismatch: expected {expected_count}, got {}",
                merged_entries.len()
            )],
        });
    }

    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            format!(
                "failed to create localization output directory {}: {err}",
                parent.display()
            )
        })?;
    }

    fs::write(output_path, merged_source.as_bytes()).map_err(|err| {
        format!(
            "failed to write merged localization file {}: {err}",
            output_path.display()
        )
    })?;

    Ok(ItemLocalizationMergeStep {
        skipped: false,
        success: true,
        original_path: original_display,
        output_path: output_display,
        original_entry_count: index.entry_count,
        custom_entry_count: custom_entries.len(),
        merged_entry_count: merged_entries.len(),
        errors: Vec::new(),
    })
}

fn attr_value(tag: &str, attr: &str) -> Option<String> {
    let needle = format!("{attr}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')?;
    Some(tag[start..start + end].to_string())
}

fn escape_xml_attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_xml_attr(value: &str) -> String {
    value
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

fn normalize_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_start_matches("//?/")
        .to_string()
}

fn backup_path_for(path: &Path) -> Result<PathBuf, String> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|err| format!("system clock error: {err}"))?
        .as_secs();
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("custom_entries.xml");
    Ok(path.with_file_name(format!("{file_name}.{stamp}.bak")))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::xml_indexer::index_xml;

    const SAMPLE_LOC: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<stringtable language="english">
  <section name="DUMMY">
    <string enum="dummy" LineId="105541" value="P–9mm" />
    <string enum="dummy" LineId="105542" value="Semi-Auto Pistol" />
    <string enum="dummy" LineId="19001000" value="Taken" />
  </section>
</stringtable>
"#;

    const P9MM_ITEM_XML: &str = include_str!("../template_library/item/Weapon.Pistols.P9mm.xml");

    #[test]
    fn parse_localization_file_reads_line_ids_and_values() {
        let entries = parse_localization_file(SAMPLE_LOC).expect("parse");
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].line_id, 105541);
        assert_eq!(entries[0].value, "P–9mm");
    }

    #[test]
    fn find_supported_item_localization_fields_finds_three_fields() {
        let index = index_xml(
            std::path::Path::new("Weapon.Pistols.P9mm.xml"),
            P9MM_ITEM_XML,
        );
        let fields = find_supported_item_localization_fields(&index.fields);
        assert_eq!(fields.len(), 3);
        assert!(fields
            .iter()
            .all(|field| field.localization_field.is_some()));
        assert_eq!(fields[0].object_name, "locstridItemNameId");
        assert_eq!(
            fields[0]
                .localization_field
                .as_ref()
                .map(|field| field.value.as_str()),
            Some("105541")
        );
    }

    #[test]
    fn find_next_free_localization_line_id_skips_used_values() {
        let used = HashSet::from([19001000, 19001001, 19001002, 19001003]);
        assert_eq!(
            find_next_free_localization_line_id(19001000, &used),
            Some(19001004)
        );
    }

    #[test]
    fn custom_entries_xml_roundtrip_and_escaping() {
        let entries = vec![
            CustomLocalizationEntry {
                line_id: "19001004".to_string(),
                value: "Glock 19 & Gen \"5\"".to_string(),
            },
            CustomLocalizationEntry {
                line_id: "19001005".to_string(),
                value: "Semi-Auto Pistol".to_string(),
            },
        ];
        let xml = build_custom_entries_xml(&entries);
        assert!(xml.contains("value=\"Glock 19 &amp; Gen &quot;5&quot;\""));
        let parsed = parse_custom_entries_xml(&xml).expect("parse custom");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].value, "Glock 19 & Gen \"5\"");
    }

    #[test]
    fn load_workspace_custom_entries_missing_file_is_valid_empty() {
        let temp = std::env::temp_dir().join(format!(
            "item_loc_empty_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&temp).expect("temp dir");
        let state = load_workspace_custom_entries(&temp);
        assert!(state.valid);
        assert!(state.entries.is_empty());
        let _ = fs::remove_dir_all(temp);
    }

    #[test]
    fn load_workspace_custom_entries_invalid_file_is_not_valid() {
        let temp = std::env::temp_dir().join(format!(
            "item_loc_invalid_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let loc_dir = temp.join("localization");
        fs::create_dir_all(&loc_dir).expect("loc dir");
        fs::write(loc_dir.join("custom_entries.xml"), "<broken").expect("write broken");
        let state = load_workspace_custom_entries(&temp);
        assert!(!state.valid);
        assert!(!state.errors.is_empty());
        let _ = fs::remove_dir_all(temp);
    }

    #[test]
    fn save_workspace_custom_entries_writes_backup_and_merges_by_line_id() {
        let temp = std::env::temp_dir().join(format!(
            "item_loc_save_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&temp).expect("temp dir");

        let first = vec![CustomLocalizationEntry {
            line_id: "19001004".to_string(),
            value: "First".to_string(),
        }];
        let report = save_workspace_custom_entries(&temp, first).expect("first save");
        assert!(report.backup_path.is_none());

        let second = vec![CustomLocalizationEntry {
            line_id: "19001004".to_string(),
            value: "Updated".to_string(),
        }];
        let report = save_workspace_custom_entries(&temp, second).expect("second save");
        assert!(report.backup_path.is_some());

        let state = load_workspace_custom_entries(&temp);
        assert!(state.valid);
        assert_eq!(state.entries.len(), 1);
        assert_eq!(state.entries[0].value, "Updated");

        let _ = fs::remove_dir_all(temp);
    }

    #[test]
    fn merge_localization_export_skips_empty_custom_entries() {
        let temp = std::env::temp_dir().join(format!(
            "item_loc_merge_skip_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&temp).expect("temp dir");
        let original = temp.join("main_english.xml");
        fs::write(&original, SAMPLE_LOC).expect("write original");
        let output = temp.join("merged.xml");

        let report = merge_localization_export(&original, &[], &output).expect("merge");
        assert!(report.skipped);
        assert!(report.success);
        assert!(!output.is_file());

        let _ = fs::remove_dir_all(temp);
    }

    #[test]
    fn merge_localization_export_appends_custom_entries() {
        let temp = std::env::temp_dir().join(format!(
            "item_loc_merge_ok_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&temp).expect("temp dir");
        let original = temp.join("main_english.xml");
        fs::write(&original, SAMPLE_LOC).expect("write original");
        let output = temp.join("merged.xml");

        let custom = vec![
            CustomLocalizationEntry {
                line_id: "19001004".to_string(),
                value: "Glock 19 Gen 5".to_string(),
            },
            CustomLocalizationEntry {
                line_id: "19001005".to_string(),
                value: "Semi-Auto Pistol".to_string(),
            },
        ];

        let report = merge_localization_export(&original, &custom, &output).expect("merge");
        assert!(!report.skipped);
        assert!(report.success);
        assert_eq!(report.original_entry_count, 3);
        assert_eq!(report.custom_entry_count, 2);
        assert_eq!(report.merged_entry_count, 5);

        let merged = fs::read_to_string(&output).expect("read merged");
        assert!(merged.contains("LineId=\"105541\""));
        assert!(merged.contains("LineId=\"19001004\""));
        assert!(merged.contains("value=\"Glock 19 Gen 5\""));
        let entries = parse_localization_file(&merged).expect("parse merged");
        assert_eq!(entries.len(), 5);

        let _ = fs::remove_dir_all(temp);
    }

    #[test]
    fn merge_localization_export_rejects_original_id_collision() {
        let temp = std::env::temp_dir().join(format!(
            "item_loc_merge_collision_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&temp).expect("temp dir");
        let original = temp.join("main_english.xml");
        fs::write(&original, SAMPLE_LOC).expect("write original");
        let output = temp.join("merged.xml");

        let custom = vec![CustomLocalizationEntry {
            line_id: "105541".to_string(),
            value: "Duplicate".to_string(),
        }];

        let report = merge_localization_export(&original, &custom, &output).expect("merge");
        assert!(!report.skipped);
        assert!(!report.success);
        assert!(!output.is_file());
        assert!(report.errors.iter().any(|err| err.contains("105541")));

        let _ = fs::remove_dir_all(temp);
    }

    #[test]
    fn merge_localization_export_escapes_custom_values() {
        let temp = std::env::temp_dir().join(format!(
            "item_loc_merge_escape_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&temp).expect("temp dir");
        let original = temp.join("main_english.xml");
        fs::write(&original, SAMPLE_LOC).expect("write original");
        let output = temp.join("merged.xml");

        let custom = vec![CustomLocalizationEntry {
            line_id: "19001004".to_string(),
            value: "Glock 19 & Gen \"5\"".to_string(),
        }];

        let report = merge_localization_export(&original, &custom, &output).expect("merge");
        assert!(report.success);
        let merged = fs::read_to_string(&output).expect("read merged");
        assert!(merged.contains("value=\"Glock 19 &amp; Gen &quot;5&quot;\""));

        let _ = fs::remove_dir_all(temp);
    }

    #[test]
    fn merge_localization_export_rejects_empty_custom_text() {
        let temp = std::env::temp_dir().join(format!(
            "item_loc_merge_empty_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&temp).expect("temp dir");
        let original = temp.join("main_english.xml");
        fs::write(&original, SAMPLE_LOC).expect("write original");
        let output = temp.join("merged.xml");

        let custom = vec![CustomLocalizationEntry {
            line_id: "19001004".to_string(),
            value: "   ".to_string(),
        }];

        let report = merge_localization_export(&original, &custom, &output).expect("merge");
        assert!(!report.success);
        assert!(!output.is_file());

        let _ = fs::remove_dir_all(temp);
    }
}
