use std::fs;
use std::path::{Path, PathBuf};

use crate::entity_depload::WORKSPACE_DEPLOAD_RELATIVE_PATH;
use crate::entity_library::validate_entity_library;
use crate::entity_library_manifest::{
    write_standard_entity_library_rt_manifest, ENTITY_LIBRARY_RT_FILE_NAME,
};
use crate::models::{EntityPackReport, EntityPackStep, ValidationSeverity};
use crate::packing::{
    collect_all_files, copy_output_files, create_temp_packing_root, normalize_path,
    output_snapshot_diff, run_external_packing_tool, ProcessOutput,
};
use crate::xml_indexer::is_entity_library_xml;

const WORKSPACE_WEAPONS_RELATIVE_PATH: &str = "libraries/Weapons.xml";
const ENTITY_LIBRARY_PACK_STEP: &str = "EntityLibrary Pack";
const DEPLOAD_PACK_STEP: &str = "Depload Pack";
pub const DEPLOAD_PACK_FILE_SUFFIX: &str = "_depload.dat.converted.xml";

pub fn normalize_depload_name_prefix(input: &str) -> Result<String, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(
            "Entity pack blocked: Depload file name prefix is missing. Enter only the prefix, e.g. G19."
                .to_string(),
        );
    }

    let prefix = if let Some(stripped) = trimmed.strip_suffix(DEPLOAD_PACK_FILE_SUFFIX) {
        stripped.trim()
    } else {
        trimmed
    };

    if prefix.is_empty() {
        return Err(
            "Entity pack blocked: Depload file name prefix is missing. Enter only the prefix, e.g. G19."
                .to_string(),
        );
    }

    Ok(prefix.to_string())
}

pub fn validate_depload_name_prefix(prefix: &str) -> Result<(), String> {
    if prefix.is_empty() {
        return Err(
            "Entity pack blocked: Depload file name prefix is missing. Enter only the prefix, e.g. G19."
                .to_string(),
        );
    }
    if prefix == "." || prefix == ".." {
        return Err(
            "Entity pack blocked: Depload file name prefix must not be a relative path component."
                .to_string(),
        );
    }
    if prefix.contains('/') || prefix.contains('\\') || prefix.contains("..") {
        return Err(
            "Entity pack blocked: Depload file name prefix must not contain path segments."
                .to_string(),
        );
    }
    if prefix
        .chars()
        .any(|ch| ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    {
        return Err(
            "Entity pack blocked: Depload file name prefix contains invalid file name characters."
                .to_string(),
        );
    }

    let reserved_name = prefix
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let reserved = matches!(reserved_name.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || reserved_name.strip_prefix("COM").is_some_and(|value| {
            matches!(value, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")
        })
        || reserved_name.strip_prefix("LPT").is_some_and(|value| {
            matches!(value, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")
        });
    if reserved {
        return Err(
            "Entity pack blocked: Depload file name prefix is a reserved Windows file name."
                .to_string(),
        );
    }

    Ok(())
}

pub fn build_depload_pack_file_name(prefix: &str) -> String {
    format!("{prefix}{DEPLOAD_PACK_FILE_SUFFIX}")
}

pub fn pack_entity_library(
    workspace_root: &Path,
    entity_library_tool_path: &Path,
    depload_tool_path: &Path,
    output_folder: &Path,
    depload_name_prefix: &str,
) -> Result<EntityPackReport, String> {
    let prefix = normalize_depload_name_prefix(depload_name_prefix)?;
    validate_depload_name_prefix(&prefix)?;
    let depload_pack_file_name = build_depload_pack_file_name(&prefix);

    if !entity_library_tool_path.is_file() {
        return Err(format!(
            "The configured Entity Library pack tool was not found: {}",
            entity_library_tool_path.display()
        ));
    }
    if !depload_tool_path.is_file() {
        return Err(format!(
            "The configured Depload pack tool was not found: {}",
            depload_tool_path.display()
        ));
    }

    fs::create_dir_all(output_folder).map_err(|err| {
        format!(
            "Could not create output folder: {} ({err})",
            output_folder.display()
        )
    })?;

    let workspace_root = workspace_root
        .canonicalize()
        .map_err(|err| format!("Could not resolve workspace: {err}"))?;
    if !workspace_root.is_dir() {
        return Err(format!(
            "Workspace ist kein Verzeichnis: {}",
            workspace_root.display()
        ));
    }

    let weapons_path = workspace_root.join(WORKSPACE_WEAPONS_RELATIVE_PATH);
    if !weapons_path.is_file() {
        return Err(format!(
            "Entity pack blocked: {WORKSPACE_WEAPONS_RELATIVE_PATH} is missing in the workspace."
        ));
    }

    let weapons_content = fs::read_to_string(&weapons_path).map_err(|err| {
        format!(
            "{WORKSPACE_WEAPONS_RELATIVE_PATH} could not be read: {err}"
        )
    })?;
    validate_workspace_entity_library(&weapons_path, &weapons_content)?;

    let depload_path = workspace_root.join(WORKSPACE_DEPLOAD_RELATIVE_PATH);
    if !depload_path.is_file() {
        return Err(format!(
            "Entity pack blocked: {WORKSPACE_DEPLOAD_RELATIVE_PATH} is missing in the workspace."
        ));
    }

    let temp_root = create_temp_packing_root("entity-pack")?;
    prepare_temp_pack_folder(
        &temp_root,
        &weapons_path,
        &depload_path,
        &depload_pack_file_name,
    )?;

    let manifest_path = temp_root.join(ENTITY_LIBRARY_RT_FILE_NAME);
    let temp_depload_path = temp_root.join(&depload_pack_file_name);

    let entity_before = collect_all_files(&temp_root)?;
    let entity_process = run_external_packing_tool(
        entity_library_tool_path,
        &manifest_path,
        &temp_root,
    )?;
    let entity_after = collect_all_files(&temp_root)?;
    let entity_output_files = output_snapshot_diff(&entity_before, &entity_after);

    let entity_library_step = build_pack_step(
        ENTITY_LIBRARY_PACK_STEP,
        entity_library_tool_path,
        &manifest_path,
        &temp_root,
        &entity_process,
        entity_output_files.clone(),
        Vec::new(),
        None,
        None,
    );

    if entity_process.exit_code != 0 {
        return Ok(EntityPackReport {
            temp_folder: normalize_path(&temp_root),
            output_folder: normalize_path(output_folder),
            overall_status: "error".to_string(),
            exit_code: entity_process.exit_code,
            entity_library_step: Some(entity_library_step),
            depload_step: None,
            output_files: Vec::new(),
        });
    }

    let depload_before = collect_all_files(&temp_root)?;
    let depload_process =
        run_external_packing_tool(depload_tool_path, &temp_depload_path, &temp_root)?;
    let depload_after = collect_all_files(&temp_root)?;
    let depload_output_files = output_snapshot_diff(&depload_before, &depload_after);

    let paths_to_copy = if depload_process.exit_code == 0 {
        dedupe_sorted(
            entity_library_step
                .output_files
                .iter()
                .chain(depload_output_files.iter())
                .cloned()
                .collect(),
        )
    } else {
        entity_library_step.output_files.clone()
    };

    let copied_output_files = copy_paths_to_output(&paths_to_copy, output_folder)?;

    let entity_copied = filter_copied_outputs(&entity_library_step.output_files, &copied_output_files);
    let depload_copied = filter_copied_outputs(&depload_output_files, &copied_output_files);

    let mut entity_step_with_copies = entity_library_step;
    entity_step_with_copies.copied_output_files = entity_copied;

    let depload_step = build_pack_step(
        DEPLOAD_PACK_STEP,
        depload_tool_path,
        &temp_depload_path,
        &temp_root,
        &depload_process,
        depload_output_files,
        depload_copied,
        Some(WORKSPACE_DEPLOAD_RELATIVE_PATH.to_string()),
        Some(depload_pack_file_name.clone()),
    );

    let overall_status = if depload_process.exit_code == 0 {
        "success"
    } else {
        "partial"
    };
    let exit_code = if depload_process.exit_code == 0 {
        0
    } else {
        depload_process.exit_code
    };

    Ok(EntityPackReport {
        temp_folder: normalize_path(&temp_root),
        output_folder: normalize_path(output_folder),
        overall_status: overall_status.to_string(),
        exit_code,
        entity_library_step: Some(entity_step_with_copies),
        depload_step: Some(depload_step),
        output_files: copied_output_files,
    })
}

fn validate_workspace_entity_library(weapons_path: &Path, content: &str) -> Result<(), String> {
    if !is_entity_library_xml(content) {
        return Err(format!(
            "Entity pack blocked: {} is not a valid Entity Library.",
            weapons_path.display()
        ));
    }

    let validations = validate_entity_library(content, &weapons_path.to_string_lossy());
    let errors: Vec<String> = validations
        .iter()
        .filter(|message| matches!(message.severity, ValidationSeverity::Error))
        .map(|message| message.message.clone())
        .collect();
    if !errors.is_empty() {
        return Err(format!(
            "Entity pack blocked: Entity Library validation failed: {}",
            errors.join("; ")
        ));
    }

    Ok(())
}

fn prepare_temp_pack_folder(
    temp_root: &Path,
    weapons_path: &Path,
    depload_path: &Path,
    depload_pack_file_name: &str,
) -> Result<(), String> {
    let manifest_path = temp_root.join(ENTITY_LIBRARY_RT_FILE_NAME);
    write_standard_entity_library_rt_manifest(&manifest_path)?;

    let libraries_dir = temp_root.join("libraries");
    fs::create_dir_all(&libraries_dir).map_err(|err| {
        format!(
            "Could not create temp folder {}: {err}",
            libraries_dir.display()
        )
    })?;

    fs::copy(weapons_path, libraries_dir.join("Weapons.xml")).map_err(|err| {
        format!(
            "Could not copy Weapons.xml to temp pack folder: {err}"
        )
    })?;

    fs::copy(depload_path, temp_root.join(depload_pack_file_name)).map_err(|err| {
        format!(
            "Could not copy Depload file to temp pack folder: {err}"
        )
    })?;

    Ok(())
}

fn build_pack_step(
    step_name: &str,
    tool_path: &Path,
    input_path: &Path,
    working_directory: &Path,
    process: &ProcessOutput,
    output_files: Vec<String>,
    copied_output_files: Vec<String>,
    depload_source_file: Option<String>,
    depload_pack_file_name: Option<String>,
) -> EntityPackStep {
    EntityPackStep {
        step_name: step_name.to_string(),
        tool_path: normalize_path(tool_path),
        input_file: normalize_path(input_path),
        working_directory: normalize_path(working_directory),
        exit_code: process.exit_code,
        stdout: process.stdout.clone(),
        stderr: process.stderr.clone(),
        output_files,
        copied_output_files,
        depload_source_file,
        depload_pack_file_name,
    }
}

fn copy_paths_to_output(paths: &[String], output_folder: &Path) -> Result<Vec<String>, String> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }

    let source_paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    let copied = copy_output_files(&source_paths, output_folder)?;
    Ok(copied.into_iter().map(|path| normalize_path(&path)).collect())
}

fn dedupe_sorted(mut values: Vec<String>) -> Vec<String> {
    values.sort();
    values.dedup();
    values
}

fn filter_copied_outputs(outputs: &[String], copied: &[String]) -> Vec<String> {
    outputs
        .iter()
        .filter(|path| copied.iter().any(|copied_path| paths_match(path, copied_path)))
        .cloned()
        .collect()
}

fn paths_match(left: &str, right: &str) -> bool {
    normalize_path(Path::new(left)) == normalize_path(Path::new(right))
        || Path::new(left)
            .file_name()
            .is_some_and(|left_name| Path::new(right).file_name() == Some(left_name))
}

#[cfg(test)]
mod tests {
    use super::{
        build_depload_pack_file_name, normalize_depload_name_prefix, pack_entity_library,
        prepare_temp_pack_folder, validate_depload_name_prefix, validate_workspace_entity_library,
        DEPLOAD_PACK_FILE_SUFFIX, WORKSPACE_WEAPONS_RELATIVE_PATH,
    };
    use crate::entity_depload::WORKSPACE_DEPLOAD_RELATIVE_PATH;
    use crate::entity_library_manifest::{
        build_standard_entity_library_rt_xml, ENTITY_LIBRARY_RT_FILE_NAME,
    };
    use crate::packing::collect_all_files;
    use crate::settings::DEFAULT_PACK_OUTPUT_DIR_NAME;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    const TEST_DEPLOAD_PREFIX: &str = "testmod";
    const MINIMAL_ENTITY_LIBRARY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
</EntityLibrary>"#;

    const MINIMAL_DEPLOAD: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<root>
</root>"#;

    fn test_depload_pack_file_name() -> String {
        build_depload_pack_file_name(TEST_DEPLOAD_PREFIX)
    }

    fn test_depload_output_dat() -> String {
        format!("{TEST_DEPLOAD_PREFIX}_depload.dat")
    }

    #[test]
    fn normalizes_full_depload_file_name_to_prefix() {
        let full_name = build_depload_pack_file_name("G19");
        let prefix = normalize_depload_name_prefix(&full_name).expect("normalize");
        assert_eq!(prefix, "G19");
        assert_eq!(build_depload_pack_file_name(&prefix), full_name);
    }

    #[test]
    fn rejects_empty_depload_prefix() {
        let error = normalize_depload_name_prefix("   ").expect_err("empty");
        assert!(error.contains("prefix is missing"));
        let validate_error = validate_depload_name_prefix("").expect_err("validate empty");
        assert!(validate_error.contains("prefix is missing"));
    }

    #[test]
    fn rejects_invalid_depload_prefix_characters() {
        let error = validate_depload_name_prefix("G19\\Test").expect_err("path separator");
        assert!(error.contains("path segments"));
        let reserved = validate_depload_name_prefix("CON").expect_err("reserved");
        assert!(reserved.contains("reserved Windows"));
    }

    #[test]
    fn rejects_missing_weapons_xml() {
        let workspace = test_workspace("missing-weapons");
        let entity_tool = write_stub_tool("entity-missing-weapons", "entitylibrary_rt.fcb");
        let depload_tool = write_stub_tool("depload-missing-weapons", &test_depload_output_dat());

        let error = pack_entity_library(
            &workspace,
            &entity_tool,
            &depload_tool,
            &workspace.join(DEFAULT_PACK_OUTPUT_DIR_NAME),
            TEST_DEPLOAD_PREFIX,
        )
        .expect_err("missing weapons");

        assert!(error.contains("Weapons.xml"));
    }

    #[test]
    fn rejects_missing_depload_file() {
        let workspace = test_workspace("missing-depload");
        write_workspace_weapons(&workspace, MINIMAL_ENTITY_LIBRARY);
        let entity_tool = write_stub_tool("entity-missing-depload", "entitylibrary_rt.fcb");
        let depload_tool = write_stub_tool("depload-missing-depload", &test_depload_output_dat());

        let error = pack_entity_library(
            &workspace,
            &entity_tool,
            &depload_tool,
            &workspace.join(DEFAULT_PACK_OUTPUT_DIR_NAME),
            TEST_DEPLOAD_PREFIX,
        )
        .expect_err("missing depload");

        assert!(error.contains(WORKSPACE_DEPLOAD_RELATIVE_PATH));
    }

    #[test]
    fn rejects_invalid_entity_library_root() {
        let workspace = test_workspace("invalid-root");
        let weapons = workspace.join(WORKSPACE_WEAPONS_RELATIVE_PATH);
        fs::create_dir_all(weapons.parent().expect("libraries parent")).expect("create libraries");
        fs::write(&weapons, "<object name=\"libobj\" />").expect("write invalid weapons");
        write_workspace_depload(&workspace, MINIMAL_DEPLOAD);

        let error = validate_workspace_entity_library(&weapons, "<object name=\"libobj\" />")
            .expect_err("invalid root");

        assert!(error.contains("not a valid Entity Library"));
    }

    #[test]
    fn temp_folder_contains_manifest_weapons_and_custom_depload_name() {
        let workspace = test_workspace("temp-structure");
        let weapons = write_workspace_weapons(&workspace, MINIMAL_ENTITY_LIBRARY);
        let depload = write_workspace_depload(&workspace, MINIMAL_DEPLOAD);
        let temp = workspace.join("temp");
        fs::create_dir_all(&temp).expect("create temp");
        let pack_file_name = test_depload_pack_file_name();

        prepare_temp_pack_folder(
            &temp,
            Path::new(&weapons),
            Path::new(&depload),
            &pack_file_name,
        )
        .expect("prepare temp");

        let manifest = fs::read_to_string(temp.join(ENTITY_LIBRARY_RT_FILE_NAME)).expect("manifest");
        assert_eq!(manifest, build_standard_entity_library_rt_xml());
        assert!(temp.join("libraries/Weapons.xml").is_file());
        assert!(temp.join(&pack_file_name).is_file());
        assert!(!temp.join(WORKSPACE_DEPLOAD_RELATIVE_PATH).exists());
        assert!(pack_file_name.ends_with(DEPLOAD_PACK_FILE_SUFFIX));
    }

    #[test]
    fn entity_failure_skips_depload_step() {
        let workspace = test_workspace("entity-failure");
        write_workspace_weapons(&workspace, MINIMAL_ENTITY_LIBRARY);
        write_workspace_depload(&workspace, MINIMAL_DEPLOAD);
        let entity_tool = write_failing_stub_tool("entity-fail");
        let depload_tool = write_stub_tool("depload-after-fail", &test_depload_output_dat());

        let report = pack_entity_library(
            &workspace,
            &entity_tool,
            &depload_tool,
            &workspace.join(DEFAULT_PACK_OUTPUT_DIR_NAME),
            TEST_DEPLOAD_PREFIX,
        )
        .expect("pack report");

        assert_eq!(report.overall_status, "error");
        assert!(report.entity_library_step.is_some());
        assert!(report.depload_step.is_none());
        assert!(report.output_files.is_empty());
    }

    #[test]
    fn successful_pack_runs_both_steps_and_copies_outputs() {
        let workspace = test_workspace("success");
        write_workspace_weapons(&workspace, MINIMAL_ENTITY_LIBRARY);
        write_workspace_depload(&workspace, MINIMAL_DEPLOAD);
        let entity_tool = write_stub_tool("entity-success", "entitylibrary_rt.fcb");
        let depload_output = test_depload_output_dat();
        let depload_tool = write_stub_tool("depload-success", &depload_output);
        let output_folder = workspace.join(DEFAULT_PACK_OUTPUT_DIR_NAME);

        let report = pack_entity_library(
            &workspace,
            &entity_tool,
            &depload_tool,
            &output_folder,
            TEST_DEPLOAD_PREFIX,
        )
        .expect("pack");

        assert_eq!(report.overall_status, "success");
        assert_eq!(report.exit_code, 0);
        assert!(report.entity_library_step.is_some());
        let depload_step = report.depload_step.expect("depload step");
        assert_eq!(
            depload_step.depload_source_file.as_deref(),
            Some(WORKSPACE_DEPLOAD_RELATIVE_PATH)
        );
        assert_eq!(
            depload_step.depload_pack_file_name.as_deref(),
            Some(test_depload_pack_file_name().as_str())
        );
        assert!(output_folder.join("entitylibrary_rt.fcb").is_file());
        assert!(output_folder.join(&depload_output).is_file());
        assert_eq!(collect_all_files(&output_folder).expect("list outputs").len(), 2);
    }

    #[test]
    fn depload_failure_reports_partial_success_and_keeps_entity_outputs() {
        let workspace = test_workspace("partial");
        write_workspace_weapons(&workspace, MINIMAL_ENTITY_LIBRARY);
        write_workspace_depload(&workspace, MINIMAL_DEPLOAD);
        let entity_tool = write_stub_tool("entity-partial", "entitylibrary_rt.fcb");
        let depload_tool = write_failing_stub_tool("depload-partial");
        let output_folder = workspace.join(DEFAULT_PACK_OUTPUT_DIR_NAME);

        let report = pack_entity_library(
            &workspace,
            &entity_tool,
            &depload_tool,
            &output_folder,
            TEST_DEPLOAD_PREFIX,
        )
        .expect("pack");

        assert_eq!(report.overall_status, "partial");
        assert!(report.depload_step.is_some());
        assert!(output_folder.join("entitylibrary_rt.fcb").is_file());
        assert!(!output_folder.join(test_depload_output_dat()).exists());
    }

    fn test_workspace(label: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        let path = std::env::current_dir()
            .expect("current dir")
            .join("target")
            .join("entity-packing-tests")
            .join(format!("{label}-{}-{unique}", std::process::id()));
        fs::create_dir_all(&path).expect("create test workspace");
        path
    }

    fn write_workspace_weapons(workspace: &Path, content: &str) -> String {
        let path = workspace.join(WORKSPACE_WEAPONS_RELATIVE_PATH);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create libraries dir");
        }
        fs::write(&path, content).expect("write weapons");
        path.to_string_lossy().to_string()
    }

    fn write_workspace_depload(workspace: &Path, content: &str) -> String {
        let path = workspace.join(WORKSPACE_DEPLOAD_RELATIVE_PATH);
        fs::write(&path, content).expect("write depload");
        path.to_string_lossy().to_string()
    }

    fn write_stub_tool(label: &str, output_file_name: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        let path = std::env::current_dir()
            .expect("current dir")
            .join("target")
            .join("entity-packing-tests")
            .join(format!(
                "entity-pack-stub-{label}-{}-{unique}.cmd",
                std::process::id()
            ));
        fs::create_dir_all(path.parent().expect("stub parent")).expect("create stub dir");
        let script = format!(
            "@echo {label}-ok\r\n@echo {label}-stderr 1>&2\r\necho packed>{output_file_name}\r\nexit /b 0\r\n"
        );
        fs::write(&path, script).expect("write stub tool");
        path
    }

    fn write_failing_stub_tool(label: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        let path = std::env::current_dir()
            .expect("current dir")
            .join("target")
            .join("entity-packing-tests")
            .join(format!(
                "entity-pack-fail-{label}-{}-{unique}.cmd",
                std::process::id()
            ));
        fs::create_dir_all(path.parent().expect("stub parent")).expect("create stub dir");
        fs::write(
            &path,
            "@echo failed\r\n@echo failed 1>&2\r\nexit /b 1\r\n",
        )
        .expect("write failing stub");
        path
    }
}
