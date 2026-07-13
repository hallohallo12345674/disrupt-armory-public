use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use walkdir::WalkDir;

use crate::item_localization::{load_workspace_custom_entries, merge_localization_export};
use crate::models::{
    ItemLibPackStep, ItemLibSectionValidation, ItemLocalizationMergeStep,
    ItemLocalizationPackStep, ItemPackReport, ItemPackSourceValidation,
};
use crate::packing::{
    collect_all_files, collect_immediate_files, collect_localization_pack_artifacts,
    copy_localization_pack_artifacts, copy_output_files, create_temp_packing_root,
    detect_output_files, format_entry, normalize_path, output_snapshot_diff,
    parse_external_entries, run_external_packing_tool, run_localization_pack_tool,
};

const ITEMS_LIB: &str = "items.lib.xml";
const ITEMS_DIR: &str = "items";
const INVENTORY_LIB: &str = "iteminventorylists.lib.xml";
const INVENTORY_DIR: &str = "iteminventorylists";
const SHOP_LIB: &str = "shopsettings.lib.xml";
const SHOP_DIR: &str = "shopsettings";

const LIB_MANIFESTS: [(&str, &str); 3] = [
    (ITEMS_LIB, ITEMS_DIR),
    (INVENTORY_LIB, INVENTORY_DIR),
    (SHOP_LIB, SHOP_DIR),
];

pub fn validate_item_pack_sources(
    originals_root: &Path,
) -> Result<ItemPackSourceValidation, String> {
    let originals_root = originals_root
        .canonicalize()
        .map_err(|err| format!("Could not resolve original folder: {err}"))?;
    if !originals_root.is_dir() {
        return Err(format!(
            "Original folder is not a directory: {}",
            originals_root.display()
        ));
    }

    let items = validate_lib_section(&originals_root, ITEMS_LIB, ITEMS_DIR)?;
    let iteminventorylists = validate_lib_section(&originals_root, INVENTORY_LIB, INVENTORY_DIR)?;
    let shopsettings = validate_lib_section(&originals_root, SHOP_LIB, SHOP_DIR)?;

    let ready = items.manifest_found
        && items.folder_found
        && items.missing_files.is_empty()
        && iteminventorylists.manifest_found
        && iteminventorylists.folder_found
        && iteminventorylists.missing_files.is_empty()
        && shopsettings.manifest_found
        && shopsettings.folder_found
        && shopsettings.missing_files.is_empty();

    Ok(ItemPackSourceValidation {
        originals_root: normalize_path(&originals_root),
        items,
        iteminventorylists,
        shopsettings,
        ready,
    })
}

fn resolve_referenced_file_name(raw: &str, manifest_name: &str) -> String {
    if manifest_name == ITEMS_LIB {
        decode_xml_entities(raw)
    } else {
        raw.to_string()
    }
}

fn decode_xml_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index] == b'&' {
            if let Some((decoded, consumed)) = decode_xml_entity(&input[index..]) {
                out.push(decoded);
                index += consumed;
                continue;
            }
        }

        let ch = input[index..].chars().next().expect("valid utf-8");
        out.push(ch);
        index += ch.len_utf8();
    }

    out
}

fn decode_xml_entity(input: &str) -> Option<(char, usize)> {
    let semi = input.find(';')?;
    let entity = &input[..=semi];
    if !entity.starts_with('&') {
        return None;
    }

    let body = &entity[1..entity.len() - 1];
    let decoded = if body == "amp" {
        '&'
    } else if body == "lt" {
        '<'
    } else if body == "gt" {
        '>'
    } else if body == "quot" {
        '"'
    } else if body == "apos" {
        '\''
    } else if let Some(decimal) = body.strip_prefix('#') {
        let code = if let Some(hex) = decimal
            .strip_prefix('x')
            .or_else(|| decimal.strip_prefix('X'))
        {
            u32::from_str_radix(hex, 16).ok()?
        } else {
            decimal.parse::<u32>().ok()?
        };
        char::from_u32(code)?
    } else {
        return None;
    };

    Some((decoded, entity.len()))
}

fn validate_lib_section(
    originals_root: &Path,
    manifest_name: &str,
    folder_name: &str,
) -> Result<ItemLibSectionValidation, String> {
    let manifest_path = originals_root.join(manifest_name);
    let folder_path = originals_root.join(folder_name);
    let manifest_found = manifest_path.is_file();
    let folder_found = folder_path.is_dir();

    let mut missing_files = Vec::new();
    let mut referenced_count = 0usize;

    if manifest_found {
        let content = fs::read_to_string(&manifest_path).map_err(|err| {
            format!(
                "Manifest {} could not be read: {err}",
                manifest_path.display()
            )
        })?;
        let entries = parse_external_entries(&content)?;
        referenced_count = entries.len();
        for raw_file_name in entries {
            let file_name = resolve_referenced_file_name(&raw_file_name, manifest_name);
            let referenced_path = folder_path.join(&file_name);
            if !referenced_path.is_file() {
                missing_files.push(format!("{folder_name}/{file_name}"));
            }
        }
    }

    missing_files.sort();
    missing_files.dedup();

    Ok(ItemLibSectionValidation {
        manifest_name: manifest_name.to_string(),
        manifest_found,
        folder_found,
        referenced_count,
        missing_files,
    })
}

pub fn pack_item_libraries(
    workspace_root: &Path,
    originals_root: &Path,
    workspace_item_path: &str,
    staging_file_paths: &[String],
    packing_tool_path: &Path,
    output_folder: &Path,
    localization_original_path: Option<&Path>,
    localization_pack_tool_path: Option<&Path>,
) -> Result<ItemPackReport, String> {
    if !packing_tool_path.is_file() {
        return Err(format!(
            "The configured packing tool was not found: {}",
            packing_tool_path.display()
        ));
    }
    fs::create_dir_all(output_folder).map_err(|err| {
        format!(
            "Could not create output folder: {} ({err})",
            output_folder.display()
        )
    })?;

    let validation = validate_item_pack_sources(originals_root)?;
    if !validation.ready {
        let mut missing = Vec::new();
        missing.extend(validation.items.missing_files.clone());
        missing.extend(validation.iteminventorylists.missing_files.clone());
        missing.extend(validation.shopsettings.missing_files.clone());
        if !validation.items.manifest_found {
            missing.push(format!("{ITEMS_LIB} (manifest missing)"));
        }
        if !validation.items.folder_found {
            missing.push(format!("{ITEMS_DIR}/ (folder missing)"));
        }
        if !validation.iteminventorylists.manifest_found {
            missing.push(format!("{INVENTORY_LIB} (manifest missing)"));
        }
        if !validation.iteminventorylists.folder_found {
            missing.push(format!("{INVENTORY_DIR}/ (folder missing)"));
        }
        if !validation.shopsettings.manifest_found {
            missing.push(format!("{SHOP_LIB} (manifest missing)"));
        }
        if !validation.shopsettings.folder_found {
            missing.push(format!("{SHOP_DIR}/ (folder missing)"));
        }
        return Err(format!(
            "Item pack aborted: original sources incomplete. Missing files/folders: {}",
            missing.join(", ")
        ));
    }

    let originals_root = PathBuf::from(&validation.originals_root);
    let workspace_root = workspace_root
        .canonicalize()
        .map_err(|err| format!("Could not resolve workspace: {err}"))?;

    let workspace_item = normalize_workspace_item_path(&workspace_root, workspace_item_path)?;
    let staging_paths = normalize_staging_paths(staging_file_paths)?;

    let temp_root = create_temp_packing_root("item-pack")?;

    copy_originals_to_temp(&originals_root, &temp_root)?;

    let overlaid_workspace_files = overlay_workspace_items(
        std::slice::from_ref(&workspace_item),
        &temp_root.join(ITEMS_DIR),
    )?;

    append_items_lib_entries(
        &temp_root.join(ITEMS_LIB),
        &overlaid_workspace_files
            .iter()
            .filter_map(|path| {
                Path::new(path)
                    .file_name()
                    .and_then(|name| name.to_str())
                    .map(str::to_string)
            })
            .collect::<Vec<_>>(),
    )?;

    let overlaid_staging_files = overlay_staging_files(&staging_paths, &temp_root)?;

    let mut lib_steps = Vec::with_capacity(3);
    for (manifest_name, _) in LIB_MANIFESTS {
        let manifest_path = temp_root.join(manifest_name);
        let before = detect_output_files(&temp_root)?;
        let process_output =
            run_external_packing_tool(packing_tool_path, &manifest_path, &temp_root)?;
        let after = detect_output_files(&temp_root)?;
        let step_output_files = output_snapshot_diff(&before, &after);

        lib_steps.push(ItemLibPackStep {
            lib_file_name: manifest_name.to_string(),
            manifest_path: normalize_path(&manifest_path),
            exit_code: process_output.exit_code,
            stdout: process_output.stdout,
            stderr: process_output.stderr,
            output_files: step_output_files,
        });
    }

    let temp_output_files = detect_output_files(&temp_root)?;
    let mut final_output_files = copy_output_files(&temp_output_files, output_folder)?;

    let custom_state = load_workspace_custom_entries(&workspace_root);
    let (localization_merge_step, localization_pack_step, localization_exit_code) =
        if custom_state.entries.is_empty() {
            (
                Some(ItemLocalizationMergeStep {
                    skipped: true,
                    success: true,
                    original_path: localization_original_path
                        .map(normalize_path)
                        .unwrap_or_default(),
                    output_path: String::new(),
                    original_entry_count: 0,
                    custom_entry_count: 0,
                    merged_entry_count: 0,
                    errors: Vec::new(),
                }),
                Some(ItemLocalizationPackStep {
                    skipped: true,
                    tool_path: localization_pack_tool_path
                        .map(normalize_path)
                        .unwrap_or_default(),
                    input_file: String::new(),
                    working_directory: String::new(),
                    exit_code: 0,
                    stdout: String::new(),
                    stderr: String::new(),
                    output_files: Vec::new(),
                    copied_output_files: Vec::new(),
                }),
                0,
            )
        } else {
            run_localization_merge_and_pack(
                &workspace_root,
                localization_original_path,
                localization_pack_tool_path,
                &custom_state,
                output_folder,
                &temp_root,
                &mut final_output_files,
            )?
        };

    let exit_code = [
        lib_steps.iter().map(|step| step.exit_code).max(),
        Some(localization_exit_code),
    ]
    .into_iter()
    .flatten()
    .max()
    .unwrap_or(-1);

    Ok(ItemPackReport {
        temp_folder: normalize_path(&temp_root),
        output_folder: normalize_path(output_folder),
        output_files: final_output_files
            .into_iter()
            .map(|path| normalize_path(&path))
            .collect(),
        lib_steps,
        localization_merge_step,
        localization_pack_step,
        overlaid_workspace_files,
        overlaid_staging_files,
        exit_code,
    })
}

fn run_localization_merge_and_pack(
    _workspace_root: &Path,
    localization_original_path: Option<&Path>,
    localization_pack_tool_path: Option<&Path>,
    custom_state: &crate::models::WorkspaceCustomLocalizationState,
    output_folder: &Path,
    _temp_root: &Path,
    final_output_files: &mut Vec<PathBuf>,
) -> Result<
    (
        Option<ItemLocalizationMergeStep>,
        Option<ItemLocalizationPackStep>,
        i32,
    ),
    String,
> {
    if !custom_state.valid {
        return Err(format!(
            "Item pack blocked: custom localization file is invalid: {}",
            custom_state.errors.join("; ")
        ));
    }

    let original_path = localization_original_path.ok_or_else(|| {
        "Item pack blocked: Localization Original File is missing in app settings.".to_string()
    })?;
    let pack_tool_path = localization_pack_tool_path.ok_or_else(|| {
        "Item pack blocked: Localization pack tool is missing in app settings.".to_string()
    })?;

    let merged_file_name = original_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "localization original file has no file name".to_string())?;
    let merged_output_path = output_folder.join(merged_file_name);
    let merge_report = merge_localization_export(
        original_path,
        &custom_state.entries,
        &merged_output_path,
    )?;

    if !merge_report.success {
        return Err(format!(
            "Localization merge failed: {}",
            merge_report.errors.join("; ")
        ));
    }

    final_output_files.push(merged_output_path.clone());
    final_output_files.sort();
    final_output_files.dedup();

    let tool_dir = pack_tool_path.parent().ok_or_else(|| {
        format!(
            "localization pack tool has no parent directory: {}",
            pack_tool_path.display()
        )
    })?;

    let before_output = collect_all_files(output_folder)?;
    let before_tool = collect_immediate_files(tool_dir)?;

    let process_output = run_localization_pack_tool(pack_tool_path, &merged_output_path)?;

    let after_output = collect_all_files(output_folder)?;
    let after_tool = collect_immediate_files(tool_dir)?;

    let new_in_output = output_snapshot_diff(&before_output, &after_output);
    let new_in_tool = output_snapshot_diff(&before_tool, &after_tool);
    let artifacts = collect_localization_pack_artifacts(tool_dir, &merged_output_path);

    let mut sources_to_copy = new_in_tool
        .iter()
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    for artifact in &artifacts {
        if !sources_to_copy
            .iter()
            .any(|path| normalize_path(path) == normalize_path(artifact))
        {
            sources_to_copy.push(artifact.clone());
        }
    }
    for path in &new_in_output {
        let path_buf = PathBuf::from(path);
        if !sources_to_copy
            .iter()
            .any(|existing| normalize_path(existing) == normalize_path(&path_buf))
        {
            sources_to_copy.push(path_buf);
        }
    }

    let copied_targets = if sources_to_copy.is_empty() {
        Vec::new()
    } else {
        copy_localization_pack_artifacts(&sources_to_copy, output_folder)?
    };
    let copied_output_files: Vec<String> = copied_targets
        .iter()
        .map(|path| normalize_path(path))
        .collect();

    let mut pack_output_files = new_in_output;
    pack_output_files.extend(new_in_tool);
    for artifact in artifacts {
        let normalized = normalize_path(&artifact);
        if !pack_output_files.contains(&normalized) {
            pack_output_files.push(normalized);
        }
    }
    pack_output_files.sort();
    pack_output_files.dedup();

    for copied in &copied_output_files {
        final_output_files.push(PathBuf::from(copied));
    }
    final_output_files.sort();
    final_output_files.dedup();

    let pack_step = ItemLocalizationPackStep {
        skipped: false,
        tool_path: normalize_path(pack_tool_path),
        input_file: normalize_path(&merged_output_path),
        working_directory: normalize_path(tool_dir),
        exit_code: process_output.exit_code,
        stdout: process_output.stdout,
        stderr: process_output.stderr,
        output_files: pack_output_files,
        copied_output_files,
    };

    Ok((
        Some(merge_report),
        Some(pack_step),
        process_output.exit_code,
    ))
}

fn normalize_workspace_item_path(
    workspace_root: &Path,
    workspace_item_path: &str,
) -> Result<PathBuf, String> {
    if workspace_item_path.trim().is_empty() {
        return Err(
            "Exactly one workspace item XML must be selected for packing.".to_string(),
        );
    }

    let path = PathBuf::from(workspace_item_path);
    let canonical = path.canonicalize().map_err(|err| {
        format!(
            "Workspace item {} could not be resolved: {err}",
            path.display()
        )
    })?;

    if !canonical.is_file() {
        return Err(format!(
            "Workspace item file is not a file: {}",
            canonical.display()
        ));
    }
    if canonical.extension().and_then(|ext| ext.to_str()) != Some("xml") {
        return Err(format!(
            "Workspace item file is not an XML file: {}",
            canonical.display()
        ));
    }

    if !canonical.starts_with(workspace_root) {
        return Err(format!(
            "Workspace item file does not belong to the workspace: {}",
            canonical.display()
        ));
    }

    Ok(canonical)
}

fn normalize_staging_paths(staging_file_paths: &[String]) -> Result<Vec<PathBuf>, String> {
    let mut normalized = Vec::new();
    for raw_path in staging_file_paths {
        if raw_path.trim().is_empty() {
            continue;
        }
        let path = PathBuf::from(raw_path);
        let canonical = path.canonicalize().map_err(|err| {
            format!(
                "Staging file could not be resolved {}: {err}",
                path.display()
            )
        })?;
        if !canonical.is_file() {
            return Err(format!(
                "Staging file is not a file: {}",
                canonical.display()
            ));
        }
        normalized.push(canonical);
    }
    normalized.sort();
    normalized.dedup();
    Ok(normalized)
}

fn copy_originals_to_temp(originals_root: &Path, temp_root: &Path) -> Result<(), String> {
    for (manifest_name, folder_name) in LIB_MANIFESTS {
        let manifest_source = originals_root.join(manifest_name);
        let folder_source = originals_root.join(folder_name);
        fs::copy(&manifest_source, temp_root.join(manifest_name)).map_err(|err| {
            format!(
                "Manifest {} could not be copied: {err}",
                manifest_source.display()
            )
        })?;
        copy_dir_recursive(&folder_source, &temp_root.join(folder_name))?;
    }
    Ok(())
}

fn copy_dir_recursive(source: &Path, target: &Path) -> Result<(), String> {
    fs::create_dir_all(target).map_err(|err| {
        format!(
            "Target folder {} could not be created: {err}",
            target.display()
        )
    })?;

    for entry in WalkDir::new(source).min_depth(1) {
        let entry = entry.map_err(|err| {
            format!(
                "Folder {} could not be read: {err}",
                source.display()
            )
        })?;
        let relative = entry
            .path()
            .strip_prefix(source)
            .map_err(|err| format!("failed to strip prefix: {err}"))?;
        let target_path = target.join(relative);
        if entry.file_type().is_dir() {
            fs::create_dir_all(&target_path).map_err(|err| {
                format!(
                    "Subfolder {} could not be created: {err}",
                    target_path.display()
                )
            })?;
        } else {
            if let Some(parent) = target_path.parent() {
                fs::create_dir_all(parent).map_err(|err| {
                    format!(
                        "Parent folder {} could not be created: {err}",
                        parent.display()
                    )
                })?;
            }
            fs::copy(entry.path(), &target_path).map_err(|err| {
                format!(
                    "File {} could not be copied to {}: {err}",
                    entry.path().display(),
                    target_path.display()
                )
            })?;
        }
    }
    Ok(())
}

fn overlay_workspace_items(
    workspace_items: &[PathBuf],
    items_dir: &Path,
) -> Result<Vec<String>, String> {
    fs::create_dir_all(items_dir).map_err(|err| {
        format!(
            "items folder {} could not be created: {err}",
            items_dir.display()
        )
    })?;

    let mut overlaid = Vec::new();
    for source in workspace_items {
        let file_name = source
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| format!("Workspace item has no file name: {}", source.display()))?;
        let target = items_dir.join(file_name);
        fs::copy(source, &target).map_err(|err| {
            format!(
                "Workspace item {} could not be copied to {}: {err}",
                source.display(),
                target.display()
            )
        })?;
        overlaid.push(normalize_path(&target));
    }
    Ok(overlaid)
}

pub(crate) fn append_items_lib_entries(
    manifest_path: &Path,
    workspace_file_names: &[String],
) -> Result<(), String> {
    let content = fs::read_to_string(manifest_path).map_err(|err| {
        format!(
            "items.lib.xml {} could not be read: {err}",
            manifest_path.display()
        )
    })?;
    let existing = parse_external_entries(&content)?;
    let mut seen: HashSet<String> = existing.into_iter().collect();
    let mut to_add = BTreeSet::new();
    for file_name in workspace_file_names {
        if seen.insert(file_name.clone()) {
            to_add.insert(file_name.clone());
        }
    }
    if to_add.is_empty() {
        return Ok(());
    }

    let closing_tag = "</object>";
    let Some(pos) = content.rfind(closing_tag) else {
        return Err(format!(
            "items.lib.xml {} does not contain a closing object tag",
            manifest_path.display()
        ));
    };

    let mut new_content = String::with_capacity(content.len() + to_add.len() * 48);
    new_content.push_str(&content[..pos]);
    if !content[..pos].ends_with('\n') {
        new_content.push('\n');
    }
    for file_name in to_add {
        new_content.push_str(&format_entry(&file_name));
        new_content.push('\n');
    }
    new_content.push_str(&content[pos..]);

    fs::write(manifest_path, new_content).map_err(|err| {
        format!(
            "items.lib.xml {} could not be written: {err}",
            manifest_path.display()
        )
    })?;
    Ok(())
}

fn overlay_staging_files(
    staging_paths: &[PathBuf],
    temp_root: &Path,
) -> Result<Vec<String>, String> {
    let mut overlaid = Vec::new();
    for source in staging_paths {
        let normalized_source = normalize_path(source);
        let target_dir = if normalized_source.contains(INVENTORY_DIR) {
            temp_root.join(INVENTORY_DIR)
        } else if normalized_source.contains(SHOP_DIR) {
            temp_root.join(SHOP_DIR)
        } else {
            return Err(format!(
                "Staging file belongs to neither {INVENTORY_DIR} nor {SHOP_DIR}: {}",
                source.display()
            ));
        };

        let file_name = source
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| format!("Staging file has no file name: {}", source.display()))?;
        let target = target_dir.join(file_name);
        fs::copy(source, &target).map_err(|err| {
            format!(
                "Staging file {} could not be copied to {}: {err}",
                source.display(),
                target.display()
            )
        })?;
        overlaid.push(normalize_path(&target));
    }
    Ok(overlaid)
}

#[cfg(test)]
mod tests {
    use super::{
        append_items_lib_entries, decode_xml_entities, overlay_staging_files, pack_item_libraries,
        validate_item_pack_sources, INVENTORY_DIR, ITEMS_DIR, ITEMS_LIB, SHOP_DIR,
    };
    use crate::packing::{detect_output_files, output_snapshot_diff, parse_external_entries};
    use crate::settings::DEFAULT_PACK_OUTPUT_DIR_NAME;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn decode_xml_entities_resolves_standard_entities() {
        assert_eq!(decode_xml_entities("Tools&amp;Apps"), "Tools&Apps");
        assert_eq!(decode_xml_entities("a&lt;b&gt;c&quot;d&apos;"), "a<b>c\"d'");
        assert_eq!(decode_xml_entities("hash&#38;mark"), "hash&mark");
        assert_eq!(decode_xml_entities("hex&#x26;mark"), "hex&mark");
        assert_eq!(decode_xml_entities("plain.xml"), "plain.xml");
    }

    #[test]
    fn validate_resolves_xml_entities_in_items_manifest() {
        let originals = test_originals("validate-entities");
        write_manifest(
            &originals,
            ITEMS_LIB,
            r#"<?xml version="1.0" encoding="utf-8"?>
<object name="lib" def="Item">
  <object external="SurvivalGuide.Tutorials.Tools&amp;Apps.Blackout.xml" />
</object>
"#,
        );
        fs::create_dir_all(originals.join(ITEMS_DIR)).expect("items dir");
        fs::write(
            originals
                .join(ITEMS_DIR)
                .join("SurvivalGuide.Tutorials.Tools&Apps.Blackout.xml"),
            "<xml />",
        )
        .expect("write item with ampersand");

        setup_inventory_and_shop(&originals);

        let report = validate_item_pack_sources(&originals).expect("validate");
        assert!(report.ready);
        assert!(report.items.missing_files.is_empty());
    }

    #[test]
    fn validate_detects_missing_referenced_files() {
        let originals = test_originals("validate-missing");
        write_manifest(
            &originals,
            ITEMS_LIB,
            r#"<?xml version="1.0" encoding="utf-8"?>
<object name="lib" def="Item">
  <object external="Weapon.Pistols.A.xml" />
</object>
"#,
        );
        fs::create_dir_all(originals.join(ITEMS_DIR)).expect("items dir");
        fs::write(
            originals.join(ITEMS_DIR).join("Weapon.Pistols.B.xml"),
            "<xml />",
        )
        .expect("write orphan");

        setup_inventory_and_shop(&originals);

        let report = validate_item_pack_sources(&originals).expect("validate");
        assert!(!report.ready);
        assert!(report
            .items
            .missing_files
            .contains(&"items/Weapon.Pistols.A.xml".to_string()));
    }

    #[test]
    fn validate_passes_when_all_referenced_files_exist() {
        let originals = test_originals("validate-ok");
        setup_full_originals(&originals);

        let report = validate_item_pack_sources(&originals).expect("validate");
        assert!(report.ready);
        assert_eq!(report.items.referenced_count, 1);
    }

    #[test]
    fn append_items_lib_adds_new_entries_without_duplicates() {
        let temp = test_originals("append-lib");
        let manifest_path = temp.join(ITEMS_LIB);
        fs::write(
            &manifest_path,
            r#"<?xml version="1.0" encoding="utf-8"?>
<object name="lib" def="Item">
  <object external="Weapon.Pistols.A.xml" />
</object>
"#,
        )
        .expect("write manifest");

        append_items_lib_entries(
            &manifest_path,
            &[
                "Weapon.Pistols.A.xml".to_string(),
                "Weapon.Pistols.New.xml".to_string(),
            ],
        )
        .expect("append");

        let content = fs::read_to_string(&manifest_path).expect("read manifest");
        let entries = parse_external_entries(&content).expect("parse");
        assert_eq!(entries.len(), 2);
        assert!(entries.contains(&"Weapon.Pistols.New.xml".to_string()));
    }

    #[test]
    fn staging_overlay_copies_to_correct_subdir() {
        let temp = test_originals("staging-overlay");
        fs::create_dir_all(temp.join(INVENTORY_DIR)).expect("inventory dir");
        fs::create_dir_all(temp.join(SHOP_DIR)).expect("shop dir");

        let inventory_staging = temp.join("staging").join(INVENTORY_DIR);
        fs::create_dir_all(&inventory_staging).expect("staging inventory");
        let inventory_file = inventory_staging.join("Weapon Categories.Test.xml");
        fs::write(&inventory_file, "category-version").expect("write category");

        let shop_staging = temp.join("staging").join(SHOP_DIR);
        fs::create_dir_all(&shop_staging).expect("staging shop");
        let shop_file = shop_staging.join("GunShop.Test.xml");
        fs::write(&shop_file, "shop-version").expect("write shop");

        let overlaid = overlay_staging_files(&[inventory_file.clone(), shop_file.clone()], &temp)
            .expect("overlay");

        assert_eq!(overlaid.len(), 2);
        assert_eq!(
            fs::read_to_string(temp.join(INVENTORY_DIR).join("Weapon Categories.Test.xml"))
                .expect("read category"),
            "category-version"
        );
        assert_eq!(
            fs::read_to_string(temp.join(SHOP_DIR).join("GunShop.Test.xml")).expect("read shop"),
            "shop-version"
        );
    }

    #[test]
    fn pack_rejects_empty_workspace_item_path() {
        let workspace = test_originals("pack-empty-item");
        let originals = test_originals("pack-empty-originals");
        setup_full_originals(&originals);
        let tool = write_item_stub_tool("pack-empty-item");
        let output = workspace.join(DEFAULT_PACK_OUTPUT_DIR_NAME);

        let error = pack_item_libraries(
            &workspace,
            &originals,
            "",
            &[],
            &tool,
            &output,
            None,
            None,
        )
        .expect_err("empty item path");

        assert!(error.contains("Exactly one workspace item XML"));
    }

    #[test]
    fn pack_runs_three_lib_steps_with_per_step_output_files() {
        let workspace = test_originals("pack-workspace");
        let originals = test_originals("pack-originals");
        setup_full_originals(&originals);

        let workspace_item = workspace.join("Weapon.Pistols.Custom.xml");
        fs::write(&workspace_item, "<object name=\"libobj\" />").expect("write item");

        let tool = write_item_stub_tool("pack-three");
        let output = workspace.join(DEFAULT_PACK_OUTPUT_DIR_NAME);

        let report = pack_item_libraries(
            &workspace,
            &originals,
            &workspace_item.to_string_lossy(),
            &[],
            &tool,
            &output,
            None,
            None,
        )
        .expect("pack");

        assert_eq!(report.lib_steps.len(), 3);
        assert_eq!(report.exit_code, 0);
        assert!(report.localization_merge_step.as_ref().is_some_and(|step| step.skipped));
        assert!(report.localization_pack_step.as_ref().is_some_and(|step| step.skipped));
        assert_eq!(report.lib_steps[0].lib_file_name, "items.lib.xml");
        assert_eq!(
            report.lib_steps[1].lib_file_name,
            "iteminventorylists.lib.xml"
        );
        assert_eq!(report.lib_steps[2].lib_file_name, "shopsettings.lib.xml");
        assert!(report.lib_steps[0].stdout.contains("packing-ok"));
        assert!(report
            .lib_steps
            .iter()
            .all(|step| !step.output_files.is_empty()));
        assert!(report
            .output_files
            .iter()
            .any(|path| path.ends_with("items.lib")));
    }

    #[test]
    fn pack_runs_localization_merge_and_pack_when_custom_entries_exist() {
        let workspace = test_originals("pack-loc-workspace");
        let originals = test_originals("pack-loc-originals");
        setup_full_originals(&originals);

        let workspace_item = workspace.join("Weapon.Pistols.Custom.xml");
        fs::write(&workspace_item, "<object name=\"libobj\" />").expect("write item");

        let loc_dir = workspace.join("localization");
        fs::create_dir_all(&loc_dir).expect("loc dir");
        fs::write(
            loc_dir.join("custom_entries.xml"),
            r#"<?xml version="1.0" encoding="utf-8"?>
<stringtable language="english">
  <section name="DUMMY">
    <string enum="dummy" LineId="19001004" value="Custom Name" />
  </section>
</stringtable>
"#,
        )
        .expect("write custom entries");

        let original_loc = originals.join("main_english.xml");
        fs::write(
            &original_loc,
            r#"<?xml version="1.0" encoding="utf-8"?>
<stringtable language="english">
  <section name="DUMMY">
    <string enum="dummy" LineId="105541" value="P-9mm" />
  </section>
</stringtable>
"#,
        )
        .expect("write original loc");

        let item_tool = write_item_stub_tool("pack-loc-item");
        let loc_tool = write_loc_stub_tool("pack-loc-tool", "loc");
        let output = workspace.join(DEFAULT_PACK_OUTPUT_DIR_NAME);

        let report = pack_item_libraries(
            &workspace,
            &originals,
            &workspace_item.to_string_lossy(),
            &[],
            &item_tool,
            &output,
            Some(&original_loc),
            Some(&loc_tool),
        )
        .expect("pack");

        assert_eq!(report.lib_steps.len(), 3);
        let merge = report
            .localization_merge_step
            .as_ref()
            .expect("merge step");
        assert!(!merge.skipped);
        assert!(merge.success);
        assert_eq!(merge.custom_entry_count, 1);
        assert_eq!(merge.merged_entry_count, 2);

        let pack = report
            .localization_pack_step
            .as_ref()
            .expect("loc pack step");
        assert!(!pack.skipped);
        assert_eq!(pack.exit_code, 0);
        assert!(output.join("main_english.xml").is_file());
        assert!(output.join("main_english.loc").is_file());
        assert!(loc_tool.parent().expect("stub parent").join("main_english.loc").is_file());
    }

    #[test]
    fn output_snapshot_diff_returns_only_new_files() {
        let temp = test_originals("snapshot-diff");
        fs::write(temp.join("items.lib"), "a").expect("write a");
        let before = detect_output_files(&temp).expect("before");
        fs::write(temp.join("shopsettings.lib"), "b").expect("write b");
        let after = detect_output_files(&temp).expect("after");
        let diff = output_snapshot_diff(&before, &after);
        assert_eq!(diff.len(), 1);
        assert!(diff[0].ends_with("shopsettings.lib"));
    }

    fn setup_inventory_and_shop(originals: &Path) {
        write_manifest(
            originals,
            "iteminventorylists.lib.xml",
            r#"<?xml version="1.0" encoding="utf-8"?>
<object name="lib" def="ItemInventoryList">
  <object external="Weapon Categories.Test.xml" />
</object>
"#,
        );
        write_manifest(
            originals,
            "shopsettings.lib.xml",
            r#"<?xml version="1.0" encoding="utf-8"?>
<object name="lib" def="ShopSetting">
  <object external="GunShop.Test.xml" />
</object>
"#,
        );
        fs::create_dir_all(originals.join(INVENTORY_DIR)).expect("inventory dir");
        fs::create_dir_all(originals.join(SHOP_DIR)).expect("shop dir");
        fs::write(
            originals
                .join(INVENTORY_DIR)
                .join("Weapon Categories.Test.xml"),
            "<xml />",
        )
        .expect("inventory xml");
        fs::write(originals.join(SHOP_DIR).join("GunShop.Test.xml"), "<xml />").expect("shop xml");
    }

    fn setup_full_originals(originals: &Path) {
        write_manifest(
            originals,
            ITEMS_LIB,
            r#"<?xml version="1.0" encoding="utf-8"?>
<object name="lib" def="Item">
  <object external="Weapon.Pistols.A.xml" />
</object>
"#,
        );
        fs::create_dir_all(originals.join(ITEMS_DIR)).expect("items dir");
        fs::write(
            originals.join(ITEMS_DIR).join("Weapon.Pistols.A.xml"),
            "<xml />",
        )
        .expect("write item xml");
        setup_inventory_and_shop(originals);
    }

    fn write_manifest(originals: &Path, name: &str, content: &str) {
        fs::write(originals.join(name), content).expect("write manifest");
    }

    fn test_originals(label: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        let path = std::env::current_dir()
            .expect("current dir")
            .join("target")
            .join("item-packing-tests")
            .join(format!("{label}-{}-{unique}", std::process::id()));
        fs::create_dir_all(&path).expect("create test dir");
        path
    }

    fn write_loc_stub_tool(label: &str, output_extension: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        let path = std::env::current_dir()
            .expect("current dir")
            .join("target")
            .join("item-packing-tests")
            .join(format!(
                "loc-pack-stub-{label}-{}-{unique}.cmd",
                std::process::id()
            ));
        fs::create_dir_all(path.parent().expect("stub parent")).expect("create stub dir");
        fs::write(
            &path,
            format!(
                "@echo off\r\n\
                 echo loc-pack-ok\r\n\
                 echo loc-pack-ok 1>&2\r\n\
                 echo packed>\"%~dp0%~n1.{output_extension}\"\r\n\
                 exit /b 0\r\n"
            ),
        )
        .expect("write stub");
        path
    }

    fn write_item_stub_tool(label: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        let path = std::env::current_dir()
            .expect("current dir")
            .join("target")
            .join("item-packing-tests")
            .join(format!(
                "item-pack-stub-{label}-{}-{unique}.cmd",
                std::process::id()
            ));
        fs::create_dir_all(path.parent().expect("stub parent")).expect("create stub dir");
        fs::write(
            &path,
            "@echo off\r\n\
             echo packing-ok\r\n\
             echo packing-ok 1>&2\r\n\
             echo packed>%~n1\r\n\
             exit /b 0\r\n",
        )
        .expect("write stub");
        path
    }
}
