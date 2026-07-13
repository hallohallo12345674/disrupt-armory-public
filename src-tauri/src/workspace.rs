use std::fs;
use std::path::Path;

use walkdir::WalkDir;

use crate::models::{
    RenameXmlFileReport, ValidationMessage, ValidationSeverity, WorkspaceScan, XmlFileSummary,
};
use crate::xml_indexer::{find_field_value, index_xml};

pub fn scan_workspace(root: &Path, include_ai: bool) -> Result<WorkspaceScan, String> {
    if !root.exists() {
        return Err(format!("workspace does not exist: {}", root.display()));
    }

    let mut files = Vec::new();
    let mut references = Vec::new();
    let mut validations = Vec::new();

    for entry in WalkDir::new(root).into_iter().filter_map(Result::ok) {
        let path = entry.path();
        if !entry.file_type().is_file()
            || path.extension().and_then(|ext| ext.to_str()) != Some("xml")
        {
            continue;
        }
        if !include_ai
            && path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.contains("AI"))
        {
            continue;
        }

        match index_file(root, path) {
            Ok((summary, mut hashes, mut messages)) => {
                files.push(summary);
                references.append(&mut hashes);
                validations.append(&mut messages);
            }
            Err(message) => validations.push(ValidationMessage {
                file_path: relative_id(root, path),
                severity: ValidationSeverity::Error,
                message,
            }),
        }
    }

    files.sort_by(|left, right| left.path.cmp(&right.path));

    Ok(WorkspaceScan {
        root: root.to_string_lossy().to_string(),
        files,
        references,
        validations,
    })
}

pub fn rename_workspace_xml_file(
    workspace_root: &Path,
    current_path: &Path,
    new_text_hid_name: &str,
) -> Result<RenameXmlFileReport, String> {
    if !workspace_root.exists() {
        return Err(format!(
            "workspace does not exist: {}",
            workspace_root.display()
        ));
    }
    if !workspace_root.is_dir() {
        return Err(format!(
            "workspace is not a directory: {}",
            workspace_root.display()
        ));
    }
    if !current_path.exists() {
        return Err(format!(
            "XML file does not exist: {}",
            current_path.display()
        ));
    }
    if !current_path.is_file() {
        return Err(format!(
            "XML path is not a file: {}",
            current_path.display()
        ));
    }
    if !current_path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("xml"))
    {
        return Err("only XML files can be renamed".to_string());
    }

    let workspace_root = workspace_root
        .canonicalize()
        .map_err(|err| format!("failed to resolve workspace root: {err}"))?;
    let current_path = current_path
        .canonicalize()
        .map_err(|err| format!("failed to resolve XML file path: {err}"))?;
    let template_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("template_library");
    if template_root.exists() {
        let template_root = template_root
            .canonicalize()
            .map_err(|err| format!("failed to resolve template library: {err}"))?;
        if current_path.starts_with(&template_root) {
            return Err("template library files cannot be renamed".to_string());
        }
    }
    if !current_path.starts_with(&workspace_root) {
        return Err("XML file must be inside the active workspace".to_string());
    }

    let target_file_name = safe_xml_file_name(new_text_hid_name)?;
    let current_file_name = current_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "XML file has no valid file name".to_string())?;
    if current_file_name == target_file_name {
        return Ok(RenameXmlFileReport {
            old_file_path: normalize_path(&current_path),
            new_file_path: normalize_path(&current_path),
            file_name: target_file_name,
            renamed: false,
        });
    }

    let parent = current_path
        .parent()
        .ok_or_else(|| "XML file has no parent directory".to_string())?;
    let target_path = parent.join(&target_file_name);
    if target_path.exists() {
        return Err(format!("workspace already contains {target_file_name}"));
    }

    fs::rename(&current_path, &target_path).map_err(|err| {
        format!(
            "failed to rename {} to {}: {err}",
            current_path.display(),
            target_path.display()
        )
    })?;

    Ok(RenameXmlFileReport {
        old_file_path: normalize_path(&current_path),
        new_file_path: normalize_path(&target_path),
        file_name: target_file_name,
        renamed: true,
    })
}

pub fn rename_workspace_spk_xml_file(
    workspace_root: &Path,
    current_path: &Path,
    new_spk_id: &str,
) -> Result<RenameXmlFileReport, String> {
    if !workspace_root.exists() {
        return Err(format!(
            "workspace does not exist: {}",
            workspace_root.display()
        ));
    }
    if !workspace_root.is_dir() {
        return Err(format!(
            "workspace is not a directory: {}",
            workspace_root.display()
        ));
    }
    if !current_path.exists() {
        return Err(format!(
            "SPK XML file does not exist: {}",
            current_path.display()
        ));
    }
    if !current_path.is_file() {
        return Err(format!(
            "SPK XML path is not a file: {}",
            current_path.display()
        ));
    }

    let current_file_name = current_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "SPK XML file has no valid file name".to_string())?;
    if !current_file_name.to_ascii_lowercase().ends_with(".spk.xml") {
        return Err("only *.spk.xml workspace files can be renamed by SPK id".to_string());
    }

    let workspace_root = workspace_root
        .canonicalize()
        .map_err(|err| format!("failed to resolve workspace root: {err}"))?;
    let current_path = current_path
        .canonicalize()
        .map_err(|err| format!("failed to resolve SPK XML file path: {err}"))?;
    let template_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("template_library");
    if template_root.exists() {
        let template_root = template_root
            .canonicalize()
            .map_err(|err| format!("failed to resolve template library: {err}"))?;
        if current_path.starts_with(&template_root) {
            return Err("template library files cannot be renamed".to_string());
        }
    }
    if !current_path.starts_with(&workspace_root) {
        return Err("SPK XML file must be inside the active workspace".to_string());
    }

    let target_file_name = safe_spk_xml_file_name(new_spk_id)?;
    let current_file_name = current_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "SPK XML file has no valid file name".to_string())?;
    if current_file_name == target_file_name {
        return Ok(RenameXmlFileReport {
            old_file_path: normalize_path(&current_path),
            new_file_path: normalize_path(&current_path),
            file_name: target_file_name,
            renamed: false,
        });
    }

    let parent = current_path
        .parent()
        .ok_or_else(|| "SPK XML file has no parent directory".to_string())?;
    let target_path = parent.join(&target_file_name);
    if target_path.exists() {
        return Err(format!("workspace already contains {target_file_name}"));
    }

    fs::rename(&current_path, &target_path).map_err(|err| {
        format!(
            "failed to rename {} to {}: {err}",
            current_path.display(),
            target_path.display()
        )
    })?;

    Ok(RenameXmlFileReport {
        old_file_path: normalize_path(&current_path),
        new_file_path: normalize_path(&target_path),
        file_name: target_file_name,
        renamed: true,
    })
}

fn index_file(
    root: &Path,
    path: &Path,
) -> Result<
    (
        XmlFileSummary,
        Vec<crate::models::HashReference>,
        Vec<ValidationMessage>,
    ),
    String,
> {
    let source = fs::read_to_string(path)
        .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
    let index = index_xml(path, &source);
    let id = relative_id(root, path);
    let text_hid_name = find_field_value(&index.fields, "text_hidName");
    let hid_name = find_field_value(&index.fields, "hidName");
    let hid_key = find_field_value(&index.fields, "hidKey");
    let summary = XmlFileSummary {
        id,
        path: path.to_string_lossy().replace('\\', "/"),
        name: path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_string(),
        kind: index.kind,
        text_hid_name,
        hid_name,
        hid_key,
        field_count: index.fields.len(),
        curve_count: index.curves.len(),
        hash_count: index.hashes.len(),
    };

    Ok((summary, index.hashes, index.validations))
}

fn relative_id(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn normalize_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_start_matches("//?/")
        .to_string()
}

fn safe_xml_file_name(new_text_hid_name: &str) -> Result<String, String> {
    let trimmed = new_text_hid_name.trim();
    if trimmed.is_empty() {
        return Err("text_hidName is required for file rename".to_string());
    }
    if trimmed == "." || trimmed == ".." {
        return Err("text_hidName cannot be a relative path segment".to_string());
    }
    if trimmed.contains('/') || trimmed.contains('\\') || trimmed.contains("..") {
        return Err("text_hidName cannot contain path segments".to_string());
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    {
        return Err("text_hidName contains invalid filename characters".to_string());
    }

    let reserved_name = trimmed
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
        return Err("text_hidName resolves to a reserved Windows filename".to_string());
    }

    Ok(format!("{trimmed}.xml"))
}

fn safe_spk_xml_file_name(new_spk_id: &str) -> Result<String, String> {
    let trimmed = new_spk_id.trim().to_ascii_lowercase();
    if trimmed.len() != 8 {
        return Err("SPK id must be exactly 8 hex characters".to_string());
    }
    if !trimmed.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return Err("SPK id must contain only hex characters".to_string());
    }
    Ok(format!("{trimmed}.spk.xml"))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::{rename_workspace_spk_xml_file, rename_workspace_xml_file, scan_workspace};
    use crate::models::XmlFileKind;

    #[test]
    fn scans_workspace_xml_files_without_ai_by_default() {
        let scan = scan_workspace(Path::new(".."), false).expect("workspace scan");
        assert!(scan
            .files
            .iter()
            .any(|file| file.name == "Pistol.SW500.xml"));
        assert!(!scan.files.iter().any(|file| file.name.contains("AI")));
        assert!(scan
            .files
            .iter()
            .any(|file| file.kind == XmlFileKind::WeaponParam));
        assert!(!scan.references.is_empty());
    }

    #[test]
    fn renames_workspace_xml_file_from_text_hid_name() {
        let workspace = test_workspace("rename");
        let source = workspace.join("Pistol.Old.xml");
        fs::write(&source, "<object name=\"libobj\"></object>").expect("write source");

        let report = rename_workspace_xml_file(&workspace, &source, "Pistol.New")
            .expect("rename workspace XML file");
        let target = workspace.join("Pistol.New.xml");

        assert!(report.renamed);
        assert_eq!(report.file_name, "Pistol.New.xml");
        assert_eq!(Path::new(&report.new_file_path), target);
        assert!(!source.exists());
        assert!(target.exists());
    }

    #[test]
    fn rename_keeps_xml_extension_and_trims_text_hid_name() {
        let workspace = test_workspace("trim");
        let source = workspace.join("Pistol.Old.xml");
        fs::write(&source, "<object name=\"libobj\"></object>").expect("write source");

        let report = rename_workspace_xml_file(&workspace, &source, "  Pistol.Trimmed  ")
            .expect("rename workspace XML file");

        assert_eq!(report.file_name, "Pistol.Trimmed.xml");
        assert!(workspace.join("Pistol.Trimmed.xml").exists());
    }

    #[test]
    fn rename_does_not_overwrite_existing_xml_file() {
        let workspace = test_workspace("conflict");
        let source = workspace.join("Pistol.Old.xml");
        let target = workspace.join("Pistol.Existing.xml");
        fs::write(&source, "source").expect("write source");
        fs::write(&target, "target").expect("write target");

        let error = rename_workspace_xml_file(&workspace, &source, "Pistol.Existing")
            .expect_err("target conflict");

        assert!(error.contains("already contains"));
        assert_eq!(fs::read_to_string(&source).expect("read source"), "source");
        assert_eq!(fs::read_to_string(&target).expect("read target"), "target");
    }

    #[test]
    fn rename_rejects_unsafe_text_hid_names() {
        let workspace = test_workspace("unsafe");
        let source = workspace.join("Pistol.Old.xml");
        fs::write(&source, "source").expect("write source");

        for value in [
            "",
            "../Pistol.Bad",
            "Pistol/Bad",
            "Pistol\\Bad",
            "Pistol:Bad",
            "CON",
        ] {
            let error =
                rename_workspace_xml_file(&workspace, &source, value).expect_err("unsafe name");
            assert!(
                error.contains("text_hidName"),
                "expected text_hidName error for {value}, got {error}"
            );
        }
        assert!(source.exists());
    }

    #[test]
    fn rename_rejects_current_path_outside_workspace() {
        let workspace = test_workspace("root");
        let outside = test_workspace("outside").join("Pistol.Outside.xml");
        fs::write(&outside, "outside").expect("write outside");

        let error = rename_workspace_xml_file(&workspace, &outside, "Pistol.New")
            .expect_err("outside workspace");

        assert!(error.contains("inside the active workspace"));
        assert!(outside.exists());
    }

    #[test]
    fn rename_rejects_template_library_files() {
        let template_file = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("template_library")
            .join("weapon")
            .join("Pistol.SW500.xml");
        let template_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("template_library");

        let error = rename_workspace_xml_file(&template_root, &template_file, "Pistol.New")
            .expect_err("template library file");

        assert!(error.contains("template library files cannot be renamed"));
    }

    #[test]
    fn rename_noops_when_target_name_matches_current_name() {
        let workspace = test_workspace("noop");
        let source = workspace.join("Pistol.Same.xml");
        fs::write(&source, "source").expect("write source");

        let report =
            rename_workspace_xml_file(&workspace, &source, "Pistol.Same").expect("noop rename");

        assert!(!report.renamed);
        assert_eq!(report.old_file_path, report.new_file_path);
        assert!(source.exists());
    }

    #[test]
    fn renames_workspace_spk_xml_file_by_spk_id() {
        let workspace = test_workspace("spk-rename");
        let source = workspace.join("14355f64.spk.xml");
        fs::write(&source, "<Root></Root>").expect("write source");

        let report = rename_workspace_spk_xml_file(&workspace, &source, "003A9714")
            .expect("rename spk xml");
        let target = workspace.join("003a9714.spk.xml");

        assert!(report.renamed);
        assert_eq!(report.file_name, "003a9714.spk.xml");
        assert!(!source.exists());
        assert!(target.exists());
    }

    #[test]
    fn spk_rename_rejects_invalid_id() {
        let workspace = test_workspace("spk-invalid");
        let source = workspace.join("14355f64.spk.xml");
        fs::write(&source, "<Root></Root>").expect("write source");

        let error = rename_workspace_spk_xml_file(&workspace, &source, "abc")
            .expect_err("invalid spk id");
        assert!(error.contains("8 hex"));
        assert!(source.exists());
    }

    #[test]
    fn spk_rename_rejects_target_conflict() {
        let workspace = test_workspace("spk-conflict");
        let source = workspace.join("14355f64.spk.xml");
        let existing = workspace.join("003a9714.spk.xml");
        fs::write(&source, "<Root></Root>").expect("write source");
        fs::write(&existing, "<Root></Root>").expect("write existing");

        let error = rename_workspace_spk_xml_file(&workspace, &source, "003a9714")
            .expect_err("target conflict");
        assert!(error.contains("003a9714.spk.xml"));
        assert!(source.exists());
    }

    fn test_workspace(label: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        let path = std::env::current_dir()
            .expect("current dir")
            .join("target")
            .join("workspace-rename-tests")
            .join(format!("{label}-{}-{unique}", std::process::id()));
        fs::create_dir_all(&path).expect("create test workspace");
        path
    }
}
