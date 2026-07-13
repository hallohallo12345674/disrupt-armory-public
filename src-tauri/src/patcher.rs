use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::models::{CreatedFile, SaveReport, TextPatch, ValidationMessage, ValidationSeverity};
use crate::xml_indexer::index_xml_for_save;

pub fn save_changes(
    patches: Vec<TextPatch>,
    created_files: Vec<CreatedFile>,
) -> Result<SaveReport, String> {
    let mut backups = Vec::new();
    let mut changed_files = BTreeSet::new();
    let mut validations = Vec::new();

    for created in created_files {
        let target = Path::new(&created.file_path);
        if target.exists() {
            return Err(format!("target file already exists: {}", target.display()));
        }
        validate_source(&created.file_path, &created.content, &mut validations)?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("failed to create {}: {err}", parent.display()))?;
        }
        fs::write(target, created.content.as_bytes())
            .map_err(|err| format!("failed to write {}: {err}", target.display()))?;
        changed_files.insert(created.file_path);
    }

    for (file_path, file_patches) in group_patches(patches) {
        let path = Path::new(&file_path);
        let original = fs::read_to_string(path)
            .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
        let patched = apply_patches(&original, &file_patches)?;
        validate_source(&file_path, &patched, &mut validations)?;
        let backup = backup_path(path)?;
        fs::write(&backup, original.as_bytes())
            .map_err(|err| format!("failed to write backup {}: {err}", backup.display()))?;
        fs::write(path, patched.as_bytes())
            .map_err(|err| format!("failed to write {}: {err}", path.display()))?;
        backups.push(backup.to_string_lossy().to_string());
        changed_files.insert(file_path);
    }

    Ok(SaveReport {
        changed_files: changed_files.into_iter().collect(),
        backups,
        validations,
    })
}

pub fn apply_patches(original: &str, patches: &[TextPatch]) -> Result<String, String> {
    let mut ordered = patches.to_vec();
    ordered.sort_by_key(|patch| patch.value_start);
    let mut previous_end = 0usize;
    for patch in &ordered {
        if patch.value_start < previous_end {
            return Err(format!("overlapping patch: {}", patch.label));
        }
        if patch.value_end > original.len() || patch.value_start > patch.value_end {
            return Err(format!("patch span out of bounds: {}", patch.label));
        }
        if &original[patch.value_start..patch.value_end] != patch.old_text {
            return Err(format!("patch old text mismatch: {}", patch.label));
        }
        previous_end = patch.value_end;
    }

    let mut output = original.to_string();
    for patch in ordered.iter().rev() {
        output.replace_range(patch.value_start..patch.value_end, &patch.new_text);
    }
    Ok(output)
}

fn group_patches(patches: Vec<TextPatch>) -> BTreeMap<String, Vec<TextPatch>> {
    let mut grouped: BTreeMap<String, Vec<TextPatch>> = BTreeMap::new();
    for patch in patches {
        grouped
            .entry(patch.file_path.clone())
            .or_default()
            .push(patch);
    }
    grouped
}

fn validate_source(
    file_path: &str,
    source: &str,
    validations: &mut Vec<ValidationMessage>,
) -> Result<(), String> {
    let index = index_xml_for_save(Path::new(file_path), source);
    let error_messages: Vec<String> = index
        .validations
        .iter()
        .filter(|message| matches!(message.severity, ValidationSeverity::Error))
        .map(|message| message.message.clone())
        .collect();
    validations.extend(index.validations);
    if !error_messages.is_empty() {
        Err(format!(
            "validation failed for {file_path}: {}",
            error_messages.join("; ")
        ))
    } else {
        Ok(())
    }
}

fn backup_path(path: &Path) -> Result<std::path::PathBuf, String> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|err| format!("system clock error: {err}"))?
        .as_secs();
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file.xml");
    Ok(path.with_file_name(format!("{file_name}.{stamp}.bak")))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{apply_patches, save_changes};
    use crate::models::TextPatch;

    #[test]
    fn applies_targeted_patch_only() {
        let source = "<field>abc</field>";
        let patched = apply_patches(
            source,
            &[TextPatch {
                file_path: "test.xml".to_string(),
                label: "field".to_string(),
                value_start: 7,
                value_end: 10,
                old_text: "abc".to_string(),
                new_text: "xyz".to_string(),
            }],
        )
        .expect("patch");
        assert_eq!(patched, "<field>xyz</field>");
    }

    #[test]
    fn saves_weapon_item_patch_without_curve_validation_errors() {
        let dir =
            std::env::temp_dir().join(format!("lib-analyse-tool-item-save-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("create temp dir");
        let file_path = dir.join("Weapon.Pistols.G19.xml");
        let source = r#"<object name="libobj">
  <object name="curveBad">
    <field name="hidNumKnots" type="Enum">2</field>
    <object name="Knots">
      <object name="Knot">
        <field name="Value" type="Vector">1,2,3,4</field>
        <field name="Info" type="Vector">1,2,3,4</field>
        <field name="Type" type="Enum">0</field>
      </object>
    </object>
  </object>
  <field name="text_hidName" type="String">Weapon.Pistols.G19</field>
  <field name="hidName" type="BinHex">12345678</field>
  <field name="hidKey" type="BinHex">12345678</field>
</object>"#;
        fs::write(&file_path, source).expect("write temp item xml");
        let file_path = file_path.to_string_lossy().replace('\\', "/");
        let value_start = source.find("Weapon.Pistols.G19").expect("value start");
        let value_end = value_start + "Weapon.Pistols.G19".len();

        let report = save_changes(
            vec![TextPatch {
                file_path: file_path.clone(),
                label: "text_hidName".to_string(),
                value_start,
                value_end,
                old_text: "Weapon.Pistols.G19".to_string(),
                new_text: "Weapon.Pistols.G19.Custom".to_string(),
            }],
            Vec::new(),
        )
        .expect("save weapon item patch");

        assert_eq!(report.changed_files, vec![file_path.clone()]);
        let saved = fs::read_to_string(&file_path).expect("read saved item xml");
        assert!(saved.contains("Weapon.Pistols.G19.Custom"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn save_spk_xml_patch_fails_validation_and_keeps_disk_unchanged() {
        let dir = std::env::temp_dir().join(format!(
            "lib-analyse-tool-spk-save-fail-{}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        let source = fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../docs/SPK-XML_Tool/references/0004ea64.spk.xml"),
        )
        .expect("read reference SPK XML");
        let file_path = dir.join("0004ea64.spk.xml");
        fs::write(&file_path, &source).expect("write temp SPK XML");
        let file_path = file_path.to_string_lossy().replace('\\', "/");

        let invalid_hex = "0004eaZZ";
        let value_start = source
            .find("0004eaa6")
            .expect("defaultEvent hex in reference XML");
        let value_end = value_start + "0004eaa6".len();

        let result = save_changes(
            vec![TextPatch {
                file_path: file_path.clone(),
                label: "defaultEvent".to_string(),
                value_start,
                value_end,
                old_text: "0004eaa6".to_string(),
                new_text: invalid_hex.to_string(),
            }],
            Vec::new(),
        );

        let error = result.expect_err("invalid SPK XML patch should fail save validation");
        assert!(
            error.contains("validation failed"),
            "expected validation error, got: {error}"
        );
        let on_disk = fs::read_to_string(&file_path).expect("read unchanged SPK XML");
        assert_eq!(on_disk, source);
        assert!(!on_disk.contains(invalid_hex));
        let _ = fs::remove_dir_all(dir);
    }
}
