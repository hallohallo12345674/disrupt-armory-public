use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::models::WeaponPackReport;
use crate::templates::iter_weapon_templates;

const BASE_WEAPON_LIB_XML: &str = include_str!("../packing_assets/weapon.lib.xml");
const WEAPON_SUBDIR: &str = "weapon";
const WEAPON_LIB_FILE_NAME: &str = "weapon.lib.xml";

pub fn pack_weapon_library(
    workspace_root: &Path,
    selected_file_paths: &[String],
    packing_tool_path: &Path,
    output_folder: &Path,
) -> Result<WeaponPackReport, String> {
    if !packing_tool_path.is_file() {
        return Err(format!(
            "The configured packing tool was not found: {}",
            packing_tool_path.display()
        ));
    }
    fs::create_dir_all(output_folder).map_err(|err| {
        format!(
            "Der Output-Ordner konnte nicht erstellt werden: {} ({err})",
            output_folder.display()
        )
    })?;
    if !output_folder.is_dir() {
        return Err(format!(
            "Der Output-Ordner ist nicht verfügbar: {}",
            output_folder.display()
        ));
    }

    let workspace_root = workspace_root
        .canonicalize()
        .map_err(|err| format!("failed to resolve workspace root: {err}"))?;
    if !workspace_root.is_dir() {
        return Err(format!(
            "workspace is not a directory: {}",
            workspace_root.display()
        ));
    }

    let selected_paths = normalize_selected_paths(&workspace_root, selected_file_paths)?;
    let temp_root = create_temp_packing_root("pack")?;
    let weapon_dir = temp_root.join(WEAPON_SUBDIR);
    fs::create_dir_all(&weapon_dir).map_err(|err| {
        format!(
            "failed to create weapon directory {}: {err}",
            weapon_dir.display()
        )
    })?;

    copy_weapon_templates(&weapon_dir)?;
    copy_selected_workspace_files(&workspace_root, &selected_paths, &weapon_dir)?;

    let weapon_lib_path = temp_root.join(WEAPON_LIB_FILE_NAME);
    let weapon_lib_xml = build_weapon_lib_xml(&weapon_dir, &selected_paths)?;
    fs::write(&weapon_lib_path, &weapon_lib_xml)
        .map_err(|err| format!("failed to write {}: {err}", weapon_lib_path.display()))?;

    let process_output =
        run_external_packing_tool(packing_tool_path, &weapon_lib_path, &temp_root)?;
    let temp_output_files = detect_output_files(&temp_root)?;
    let final_output_files = if process_output.exit_code == 0 {
        copy_output_files(&temp_output_files, output_folder)?
    } else {
        Vec::new()
    };

    Ok(WeaponPackReport {
        exit_code: process_output.exit_code,
        stdout: process_output.stdout,
        stderr: process_output.stderr,
        temp_folder: normalize_path(&temp_root),
        weapon_lib_xml_path: normalize_path(&weapon_lib_path),
        working_directory: normalize_path(&temp_root),
        output_folder: normalize_path(output_folder),
        output_files: final_output_files
            .into_iter()
            .map(|path| normalize_path(&path))
            .collect(),
        selected_files: selected_paths
            .iter()
            .map(|path| normalize_path(path))
            .collect(),
    })
}

pub(crate) struct ProcessOutput {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
}

fn normalize_selected_paths(
    workspace_root: &Path,
    selected_file_paths: &[String],
) -> Result<Vec<PathBuf>, String> {
    if selected_file_paths.is_empty() {
        return Err(
            "Mindestens eine Workspace-XML-Datei muss für das Packen ausgewählt werden."
                .to_string(),
        );
    }

    let mut normalized = Vec::with_capacity(selected_file_paths.len());
    for raw_path in selected_file_paths {
        let path = PathBuf::from(raw_path);
        let canonical = path
            .canonicalize()
            .map_err(|err| format!("failed to resolve selected file {}: {err}", path.display()))?;

        if !canonical.is_file() {
            return Err(format!(
                "selected file is not a file: {}",
                canonical.display()
            ));
        }
        if canonical.extension().and_then(|ext| ext.to_str()) != Some("xml") {
            return Err(format!(
                "selected file is not an XML file: {}",
                canonical.display()
            ));
        }

        let parent = canonical
            .parent()
            .ok_or_else(|| format!("selected file has no parent: {}", canonical.display()))?
            .canonicalize()
            .map_err(|err| format!("failed to resolve parent of {}: {err}", canonical.display()))?;

        if parent != workspace_root {
            return Err(format!(
                "selected file must be inside workspace root: {}",
                canonical.display()
            ));
        }

        normalized.push(canonical);
    }

    normalized.sort();
    normalized.dedup();
    Ok(normalized)
}

fn temp_base_dir() -> PathBuf {
    #[cfg(test)]
    {
        if let Ok(dir) = std::env::current_dir() {
            let test_dir = dir.join("target").join("packing-temp");
            if fs::create_dir_all(&test_dir).is_ok() {
                return test_dir;
            }
        }
    }

    std::env::temp_dir()
}

pub(crate) fn create_temp_packing_root(prefix: &str) -> Result<PathBuf, String> {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|err| format!("failed to read system time: {err}"))?
        .as_nanos();
    let temp_root = temp_base_dir().join(format!(
        "lib-analyse-{prefix}-{}-{unique}",
        std::process::id()
    ));
    fs::create_dir_all(&temp_root).map_err(|err| {
        format!(
            "failed to create temp packing folder {}: {err}",
            temp_root.display()
        )
    })?;
    Ok(temp_root)
}

fn copy_weapon_templates(weapon_dir: &Path) -> Result<(), String> {
    for (file_name, content) in iter_weapon_templates() {
        let target = weapon_dir.join(file_name);
        fs::write(&target, content)
            .map_err(|err| format!("failed to write template {}: {err}", target.display()))?;
    }
    Ok(())
}

fn copy_selected_workspace_files(
    _workspace_root: &Path,
    selected_paths: &[PathBuf],
    weapon_dir: &Path,
) -> Result<(), String> {
    for selected_path in selected_paths {
        let file_name = selected_path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| format!("selected file has no name: {}", selected_path.display()))?;
        let target = weapon_dir.join(file_name);
        fs::copy(selected_path, &target).map_err(|err| {
            format!(
                "failed to copy workspace file {} into {}: {err}",
                selected_path.display(),
                target.display()
            )
        })?;
    }
    Ok(())
}

fn build_weapon_lib_xml(weapon_dir: &Path, selected_paths: &[PathBuf]) -> Result<String, String> {
    let weapon_files = list_weapon_files(weapon_dir)?;
    let base_entries = parse_external_entries(BASE_WEAPON_LIB_XML)?;
    let mut seen = HashSet::new();
    let mut lines = Vec::new();

    for entry in &base_entries {
        if !weapon_files.contains(entry) {
            continue;
        }
        if seen.insert(entry.clone()) {
            lines.push(format_entry(entry));
        }
    }

    let mut append_candidates = BTreeSet::new();
    for file_name in weapon_files {
        if !seen.contains(&file_name) {
            append_candidates.insert(file_name);
        }
    }
    for selected_path in selected_paths {
        let file_name = selected_path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| format!("selected file has no name: {}", selected_path.display()))?
            .to_string();
        if seen.insert(file_name.clone()) {
            append_candidates.insert(file_name);
        }
    }

    for file_name in append_candidates {
        lines.push(format_entry(&file_name));
        seen.insert(file_name);
    }

    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<object name=\"lib\" def=\"Weapon\">\n{}\n</object>\n",
        lines.join("\n")
    ))
}

fn list_weapon_files(weapon_dir: &Path) -> Result<BTreeSet<String>, String> {
    let mut files = BTreeSet::new();
    for entry in fs::read_dir(weapon_dir).map_err(|err| {
        format!(
            "failed to read weapon directory {}: {err}",
            weapon_dir.display()
        )
    })? {
        let entry = entry.map_err(|err| format!("failed to read weapon directory entry: {err}"))?;
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some("xml") {
            if let Some(file_name) = path.file_name().and_then(|name| name.to_str()) {
                files.insert(file_name.to_string());
            }
        }
    }
    Ok(files)
}

pub(crate) fn parse_external_entries(source: &str) -> Result<Vec<String>, String> {
    let mut entries = Vec::new();
    for line in source.lines() {
        if let Some(file_name) = extract_external_file_name(line) {
            entries.push(file_name);
        }
    }
    Ok(entries)
}

pub(crate) fn extract_external_file_name(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if !trimmed.starts_with("<object") || !trimmed.contains("external=") {
        return None;
    }

    let quote = trimmed.find('"')?;
    let rest = &trimmed[quote + 1..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

pub(crate) fn format_entry(file_name: &str) -> String {
    format!("  <object external=\"{file_name}\" />")
}

pub(crate) fn run_external_packing_tool(
    packing_tool_path: &Path,
    weapon_lib_path: &Path,
    working_directory: &Path,
) -> Result<ProcessOutput, String> {
    let output = Command::new(packing_tool_path)
        .arg(weapon_lib_path)
        .current_dir(working_directory)
        .output()
        .map_err(|err| {
            format!(
                "failed to start packing tool {}: {err}",
                packing_tool_path.display()
            )
        })?;

    Ok(process_output_from(output))
}

fn is_batch_pack_tool(tool_path: &Path) -> bool {
    tool_path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            let lower = ext.to_ascii_lowercase();
            lower == "bat" || lower == "cmd"
        })
}

fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        path
    }
}

pub(crate) fn run_localization_pack_tool(
    tool_path: &Path,
    input_xml_path: &Path,
) -> Result<ProcessOutput, String> {
    let working_directory = tool_path.parent().ok_or_else(|| {
        format!(
            "localization pack tool has no parent directory: {}",
            tool_path.display()
        )
    })?;

    let input_xml_path = strip_verbatim_prefix(
        input_xml_path
            .canonicalize()
            .unwrap_or_else(|_| input_xml_path.to_path_buf()),
    );

    let output = if cfg!(windows)
        && is_batch_pack_tool(tool_path)
        && tool_path.to_string_lossy().contains('&')
    {
        run_localization_pack_tool_via_wrapper(tool_path, &input_xml_path, working_directory)?
    } else {
        Command::new(tool_path)
            .arg(&input_xml_path)
            .current_dir(working_directory)
            .output()
            .map_err(|err| {
                format!(
                    "failed to start localization pack tool {}: {err}",
                    tool_path.display()
                )
            })?
    };

    Ok(process_output_from(output))
}

fn run_localization_pack_tool_via_wrapper(
    tool_path: &Path,
    input_xml_path: &Path,
    working_directory: &Path,
) -> Result<std::process::Output, String> {
    let wrapper_path = working_directory.join(format!(
        ".disruptarmory_loc_pack_{}.cmd",
        std::process::id()
    ));
    let script = format!(
        "@echo off\r\n@call \"{}\" \"{}\"\r\n",
        tool_path.display(),
        input_xml_path.display()
    );
    fs::write(&wrapper_path, script).map_err(|err| {
        format!(
            "failed to write localization pack wrapper {}: {err}",
            wrapper_path.display()
        )
    })?;

    let output = Command::new(&wrapper_path)
        .current_dir(working_directory)
        .output()
        .map_err(|err| {
            format!(
                "failed to start localization pack wrapper {}: {err}",
                wrapper_path.display()
            )
        });

    let _ = fs::remove_file(&wrapper_path);
    output
}

fn process_output_from(output: std::process::Output) -> ProcessOutput {
    ProcessOutput {
        exit_code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
    }
}

pub(crate) fn detect_output_files(temp_root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut output_files = Vec::new();
    collect_output_files(temp_root, &mut output_files)?;
    output_files.sort();
    output_files.dedup();
    Ok(output_files)
}

fn collect_output_files(dir: &Path, output_files: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in fs::read_dir(dir)
        .map_err(|err| format!("failed to read output directory {}: {err}", dir.display()))?
    {
        let entry = entry.map_err(|err| format!("failed to read output directory entry: {err}"))?;
        let path = entry.path();
        if path.is_dir() {
            collect_output_files(&path, output_files)?;
            continue;
        }

        let extension = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if extension == "lib" || extension == "bin" {
            output_files.push(path);
        }
    }
    Ok(())
}

pub(crate) const LOCALIZATION_PACK_ARTIFACT_EXTENSIONS: &[&str] = &["loc", "bin", "dat"];

pub(crate) fn collect_localization_pack_artifacts(
    tool_dir: &Path,
    input_xml_path: &Path,
) -> Vec<PathBuf> {
    let Some(stem) = input_xml_path
        .file_stem()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
    else {
        return Vec::new();
    };

    let mut search_dirs = vec![tool_dir.to_path_buf()];
    if let Some(input_dir) = input_xml_path.parent() {
        if input_dir != tool_dir {
            search_dirs.push(input_dir.to_path_buf());
        }
    }

    let mut found = Vec::new();
    for dir in search_dirs {
        for extension in LOCALIZATION_PACK_ARTIFACT_EXTENSIONS {
            let candidate = dir.join(format!("{stem}.{extension}"));
            if candidate.is_file() {
                found.push(candidate);
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

fn paths_refer_to_same_file(left: &Path, right: &Path) -> bool {
    normalize_path(left) == normalize_path(right)
        || left
            .canonicalize()
            .ok()
            .zip(right.canonicalize().ok())
            .is_some_and(|(left_canonical, right_canonical)| left_canonical == right_canonical)
}

pub(crate) fn copy_output_files(
    source_files: &[PathBuf],
    output_folder: &Path,
) -> Result<Vec<PathBuf>, String> {
    copy_localization_pack_artifacts(source_files, output_folder)
}

pub(crate) fn copy_localization_pack_artifacts(
    source_files: &[PathBuf],
    output_folder: &Path,
) -> Result<Vec<PathBuf>, String> {
    let mut copied = Vec::new();
    for source in source_files {
        let file_name = source
            .file_name()
            .ok_or_else(|| format!("pack output has no file name: {}", source.display()))?;
        let target = output_folder.join(file_name);
        if paths_refer_to_same_file(source, &target) {
            copied.push(target);
            continue;
        }

        let should_copy = match (source.metadata(), target.metadata()) {
            (Ok(source_meta), Ok(target_meta)) => target_meta
                .modified()
                .ok()
                .zip(source_meta.modified().ok())
                .is_none_or(|(target_modified, source_modified)| source_modified > target_modified),
            (_, Err(_)) => true,
            (Err(_), Ok(_)) => {
                return Err(format!(
                    "failed to read pack output metadata: {}",
                    source.display()
                ));
            }
        };

        if should_copy {
            fs::copy(source, &target).map_err(|err| {
                format!(
                    "failed to copy pack output {} to {}: {err}",
                    source.display(),
                    target.display()
                )
            })?;
        }

        if target.is_file() {
            copied.push(target);
        }
    }
    copied.sort();
    copied.dedup();
    Ok(copied)
}

pub(crate) fn normalize_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_start_matches("//?/")
        .to_string()
}

pub(crate) fn collect_immediate_files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    if !dir.is_dir() {
        return Ok(files);
    }
    for entry in fs::read_dir(dir)
        .map_err(|err| format!("failed to read directory {}: {err}", dir.display()))?
    {
        let entry = entry.map_err(|err| format!("failed to read directory entry: {err}"))?;
        let path = entry.path();
        if path.is_file() {
            files.push(path);
        }
    }
    files.sort();
    files.dedup();
    Ok(files)
}

pub(crate) fn collect_all_files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    collect_all_files_recursive(dir, &mut files)?;
    files.sort();
    files.dedup();
    Ok(files)
}

fn collect_all_files_recursive(dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in fs::read_dir(dir)
        .map_err(|err| format!("failed to read directory {}: {err}", dir.display()))?
    {
        let entry = entry.map_err(|err| format!("failed to read directory entry: {err}"))?;
        let path = entry.path();
        if path.is_dir() {
            collect_all_files_recursive(&path, files)?;
            continue;
        }
        files.push(path);
    }
    Ok(())
}

pub(crate) fn output_snapshot_diff(before: &[PathBuf], after: &[PathBuf]) -> Vec<String> {
    let before_set: HashSet<String> = before.iter().map(|path| normalize_path(path)).collect();
    let mut diff: Vec<String> = after
        .iter()
        .filter(|path| !before_set.contains(&normalize_path(path)))
        .map(|path| normalize_path(path))
        .collect();
    diff.sort();
    diff.dedup();
    diff
}

#[cfg(test)]
mod localization_pack_tool_tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn run_localization_pack_tool_invokes_batch_with_input_beside_output() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        let tool_dir = std::env::temp_dir().join(format!(
            "loc-pack-runner-{}-{unique}",
            std::process::id()
        ));
        let output_dir = tool_dir.join("packed");
        fs::create_dir_all(&output_dir).expect("output dir");

        let bat_path = tool_dir.join("DRAG_DROP_STUB.cmd");
        fs::write(
            &bat_path,
            "@echo off\r\n\
             set \"OUT=%~dp1%~n1.loc\"\r\n\
             echo packed>\"%OUT%\"\r\n\
             exit /b 0\r\n",
        )
        .expect("write bat");

        let input_xml = output_dir.join("main_english.xml");
        fs::write(&input_xml, "<stringtable />").expect("write xml");

        let result =
            run_localization_pack_tool(&bat_path, &input_xml).expect("run localization pack");

        assert_eq!(result.exit_code, 0);
        assert!(output_dir.join("main_english.loc").is_file());
    }

    #[test]
    fn run_localization_pack_tool_invokes_batch_with_ampersand_in_name() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        let tool_dir = std::env::temp_dir().join(format!(
            "loc-pack-amp-{}-{unique}",
            std::process::id()
        ));
        let output_dir = tool_dir.join("packed");
        fs::create_dir_all(&output_dir).expect("output dir");

        let bat_path = tool_dir.join("DRAG&DROP_STUB.cmd");
        fs::write(
            &bat_path,
            "@echo off\r\n\
             echo packed>\"%~dp0%~n1.loc\"\r\n\
             exit /b 0\r\n",
        )
        .expect("write bat");

        let input_xml = output_dir.join("main_english.xml");
        fs::write(&input_xml, "<stringtable />").expect("write xml");

        let result =
            run_localization_pack_tool(&bat_path, &input_xml).expect("run localization pack");

        assert_eq!(result.exit_code, 0);
        assert!(tool_dir.join("main_english.loc").is_file());
    }
}

#[cfg(test)]
mod tests {
    use super::{
        build_weapon_lib_xml, collect_all_files, copy_weapon_templates, extract_external_file_name,
        list_weapon_files, normalize_path, output_snapshot_diff, pack_weapon_library,
        parse_external_entries, BASE_WEAPON_LIB_XML, WEAPON_LIB_FILE_NAME, WEAPON_SUBDIR,
    };
    use crate::settings::DEFAULT_PACK_OUTPUT_DIR_NAME;
    use crate::templates::iter_weapon_templates;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn base_weapon_lib_lists_external_entries() {
        let entries = parse_external_entries(BASE_WEAPON_LIB_XML).expect("parse base lib");

        assert!(!entries.is_empty());
        assert!(entries.contains(&"Pistol.SW500.xml".to_string()));
    }

    #[test]
    fn temp_folder_contains_weapon_lib_and_weapon_directory() {
        let workspace = test_workspace("structure");
        let selected = write_workspace_file(&workspace, "Pistol.SW500.xml", "<xml />");
        let tool = write_stub_tool("structure");

        let report = pack_weapon_library(
            &workspace,
            &[selected],
            &tool,
            &workspace.join(DEFAULT_PACK_OUTPUT_DIR_NAME),
        )
        .expect("pack");

        assert!(PathBuf::from(&report.temp_folder)
            .join(WEAPON_LIB_FILE_NAME)
            .is_file());
        assert!(PathBuf::from(&report.temp_folder)
            .join(WEAPON_SUBDIR)
            .is_dir());
    }

    #[test]
    fn copies_all_weapon_templates() {
        let workspace = test_workspace("templates");
        let selected = write_workspace_file(&workspace, "Pistol.SW500.xml", "workspace-version");
        let tool = write_stub_tool("templates");
        let expected_count = iter_weapon_templates().count();

        let report = pack_weapon_library(
            &workspace,
            &[selected],
            &tool,
            &workspace.join(DEFAULT_PACK_OUTPUT_DIR_NAME),
        )
        .expect("pack");
        let weapon_dir = PathBuf::from(&report.temp_folder).join(WEAPON_SUBDIR);
        let copied = list_weapon_files(&weapon_dir).expect("list weapon files");

        assert_eq!(copied.len(), expected_count);
        assert!(copied.contains("Pistol.P9mm.xml"));
    }

    #[test]
    fn only_selected_workspace_files_are_copied() {
        let workspace = test_workspace("selection");
        let selected = write_workspace_file(&workspace, "Pistol.SW500.xml", "selected-version");
        let ignored = write_workspace_file(&workspace, "Pistol.P9mm.xml", "ignored-version");
        let tool = write_stub_tool("selection");
        let _ = ignored;

        let report = pack_weapon_library(
            &workspace,
            &[selected.clone()],
            &tool,
            &workspace.join(DEFAULT_PACK_OUTPUT_DIR_NAME),
        )
        .expect("pack");
        let weapon_dir = PathBuf::from(&report.temp_folder).join(WEAPON_SUBDIR);

        assert_eq!(
            fs::read_to_string(weapon_dir.join("Pistol.SW500.xml")).expect("read selected"),
            "selected-version"
        );
        assert_ne!(
            fs::read_to_string(weapon_dir.join("Pistol.P9mm.xml")).expect("read template copy"),
            "ignored-version"
        );
    }

    #[test]
    fn selected_workspace_file_overwrites_template_copy() {
        let workspace = test_workspace("overwrite");
        let selected = write_workspace_file(&workspace, "Pistol.SW500.xml", "workspace-overwrite");
        let tool = write_stub_tool("overwrite");

        let report = pack_weapon_library(
            &workspace,
            &[selected],
            &tool,
            &workspace.join(DEFAULT_PACK_OUTPUT_DIR_NAME),
        )
        .expect("pack");
        let weapon_dir = PathBuf::from(&report.temp_folder).join(WEAPON_SUBDIR);

        assert_eq!(
            fs::read_to_string(weapon_dir.join("Pistol.SW500.xml")).expect("read overwritten"),
            "workspace-overwrite"
        );
    }

    #[test]
    fn selected_new_workspace_file_is_appended_to_weapon_lib() {
        let workspace = test_workspace("append");
        let selected = write_workspace_file(
            &workspace,
            "Pistol.MeineNeueWaffe.xml",
            "<object name=\"libobj\" />",
        );
        let tool = write_stub_tool("append");

        let report = pack_weapon_library(
            &workspace,
            &[selected],
            &tool,
            &workspace.join(DEFAULT_PACK_OUTPUT_DIR_NAME),
        )
        .expect("pack");
        let weapon_lib =
            fs::read_to_string(PathBuf::from(&report.temp_folder).join(WEAPON_LIB_FILE_NAME))
                .expect("read weapon lib");
        let entries = parse_external_entries(&weapon_lib).expect("parse weapon lib");

        assert!(entries.contains(&"Pistol.MeineNeueWaffe.xml".to_string()));
        assert_eq!(
            entries
                .iter()
                .filter(|entry| *entry == "Pistol.MeineNeueWaffe.xml")
                .count(),
            1
        );
    }

    #[test]
    fn weapon_lib_avoids_duplicate_external_entries() {
        let workspace = test_workspace("duplicates");
        let selected = write_workspace_file(&workspace, "Pistol.SW500.xml", "workspace-version");
        let tool = write_stub_tool("duplicates");

        let report = pack_weapon_library(
            &workspace,
            &[selected],
            &tool,
            &workspace.join(DEFAULT_PACK_OUTPUT_DIR_NAME),
        )
        .expect("pack");
        let weapon_lib =
            fs::read_to_string(PathBuf::from(&report.temp_folder).join(WEAPON_LIB_FILE_NAME))
                .expect("read weapon lib");
        let entries = parse_external_entries(&weapon_lib).expect("parse weapon lib");
        let unique: std::collections::BTreeSet<_> = entries.iter().cloned().collect();

        assert_eq!(entries.len(), unique.len());
    }

    #[test]
    fn external_process_report_contains_paths_and_streams() {
        let workspace = test_workspace("process");
        let selected = write_workspace_file(&workspace, "Pistol.SW500.xml", "workspace-version");
        let tool = write_stub_tool("process");
        let output_folder = workspace.join(DEFAULT_PACK_OUTPUT_DIR_NAME);
        fs::create_dir_all(&output_folder).expect("create output folder");

        let report =
            pack_weapon_library(&workspace, &[selected], &tool, &output_folder).expect("pack");

        assert_eq!(report.exit_code, 0);
        assert!(report.stdout.contains("packing-ok"));
        assert_eq!(report.working_directory, report.temp_folder);
        assert!(report.weapon_lib_xml_path.ends_with(WEAPON_LIB_FILE_NAME));
        assert_eq!(report.output_folder, normalize_path(&output_folder));
        assert!(report
            .output_files
            .iter()
            .any(|path| path.ends_with("weapon.lib")));
    }

    #[test]
    fn copies_pack_output_to_workspace_packed_folder() {
        let workspace = test_workspace("packed-output");
        let selected = write_workspace_file(&workspace, "Pistol.SW500.xml", "workspace-version");
        let tool = write_stub_tool("packed-output");
        let output_folder = workspace.join(DEFAULT_PACK_OUTPUT_DIR_NAME);

        let report =
            pack_weapon_library(&workspace, &[selected], &tool, &output_folder).expect("pack");

        assert_eq!(report.output_folder, normalize_path(&output_folder));
        assert!(output_folder.join("weapon.lib").is_file());
        assert!(report
            .output_files
            .iter()
            .any(|path| path.ends_with("weapon.lib")));
        assert_ne!(report.temp_folder, report.output_folder);
    }

    #[test]
    fn copies_pack_output_to_custom_output_folder() {
        let workspace = test_workspace("custom-pack-workspace");
        let output_folder = test_workspace("custom-pack-output");
        let selected = write_workspace_file(&workspace, "Pistol.SW500.xml", "workspace-version");
        let tool = write_stub_tool("custom-pack");

        let report =
            pack_weapon_library(&workspace, &[selected], &tool, &output_folder).expect("pack");

        assert_eq!(report.output_folder, normalize_path(&output_folder));
        assert!(output_folder.join("weapon.lib").is_file());
        assert!(!report.output_folder.contains("Packed"));
    }

    #[test]
    fn build_weapon_lib_keeps_base_order_and_appends_new_files() {
        let temp = test_workspace("lib-builder");
        let weapon_dir = temp.join(WEAPON_SUBDIR);
        fs::create_dir_all(&weapon_dir).expect("create weapon dir");
        copy_weapon_templates(&weapon_dir).expect("copy templates");
        let selected_path = temp.join("Pistol.Custom.New.xml");
        fs::write(&selected_path, "new").expect("write new file");
        fs::copy(&selected_path, weapon_dir.join("Pistol.Custom.New.xml"))
            .expect("copy to weapon dir");

        let xml = build_weapon_lib_xml(&weapon_dir, &[selected_path]).expect("build lib");
        let entries = parse_external_entries(&xml).expect("parse lib");
        let base_entries = parse_external_entries(BASE_WEAPON_LIB_XML).expect("parse base");

        assert!(entries.windows(2).all(|window| {
            let left = base_entries.iter().position(|entry| entry == &window[0]);
            let right = base_entries.iter().position(|entry| entry == &window[1]);
            match (left, right) {
                (Some(left_index), Some(right_index)) => left_index <= right_index,
                _ => true,
            }
        }));
        assert!(entries.contains(&"Pistol.Custom.New.xml".to_string()));
    }

    #[test]
    fn extract_external_file_name_reads_object_entries() {
        assert_eq!(
            extract_external_file_name(r#"<object external="Pistol.P9mm.xml" />"#),
            Some("Pistol.P9mm.xml".to_string())
        );
    }

    #[test]
    fn output_snapshot_diff_returns_only_new_files() {
        let temp = test_workspace("snapshot-diff");
        fs::write(temp.join("items.lib"), "a").expect("write a");
        let before = collect_all_files(&temp).expect("before");
        fs::write(temp.join("entitylibrary_rt.fcb"), "b").expect("write b");
        let after = collect_all_files(&temp).expect("after");
        let diff = output_snapshot_diff(&before, &after);
        assert_eq!(diff.len(), 1);
        assert!(diff[0].ends_with("entitylibrary_rt.fcb"));
    }

    fn test_workspace(label: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        let path = std::env::current_dir()
            .expect("current dir")
            .join("target")
            .join("packing-tests")
            .join(format!("{label}-{}-{unique}", std::process::id()));
        fs::create_dir_all(&path).expect("create test workspace");
        path
    }

    fn write_workspace_file(workspace: &PathBuf, file_name: &str, content: &str) -> String {
        let path = workspace.join(file_name);
        fs::write(&path, content).expect("write workspace file");
        path.to_string_lossy().to_string()
    }

    fn write_stub_tool(label: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        let path = std::env::current_dir()
            .expect("current dir")
            .join("target")
            .join("packing-tests")
            .join(format!(
                "packing-stub-{label}-{}-{unique}.cmd",
                std::process::id()
            ));
        fs::create_dir_all(path.parent().expect("stub parent")).expect("create stub dir");
        fs::write(
            &path,
            "@echo packing-ok\r\n@echo packing-ok 1>&2\r\necho packed>weapon.lib\r\nexit /b 0\r\n",
        )
        .expect("write stub tool");
        path
    }
}
