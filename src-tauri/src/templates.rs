use std::fs;
use std::path::Path;

use crate::hash::hash_xml_bin_hex;
use crate::models::{
    ChangeSet, CreatedFile, TemplateEntry, TemplateImportReport, ValidationMessage,
    ValidationSeverity,
};
use crate::xml_indexer::{find_field_value, index_xml};

struct TemplateSpec {
    group: &'static str,
    file_name: &'static str,
    content: &'static str,
}

include!(concat!(env!("OUT_DIR"), "/template_library.rs"));

pub fn iter_weapon_templates() -> impl Iterator<Item = (&'static str, &'static str)> {
    TEMPLATE_LIBRARY
        .iter()
        .filter(|template| template.group == "weapon")
        .map(|template| (template.file_name, template.content))
}

pub fn list_templates() -> Vec<TemplateEntry> {
    TEMPLATE_LIBRARY
        .iter()
        .map(|template| TemplateEntry {
            id: build_template_id(template),
            group: template.group.to_string(),
            name: display_name(template.file_name),
            file_name: template.file_name.to_string(),
            kind: crate::xml_indexer::classify_xml_file(Path::new(template.file_name), None),
        })
        .collect()
}

pub struct TemplateGroupCounts {
    pub weapon: usize,
    pub item: usize,
    pub iteminventorylists: usize,
    pub shopsettings: usize,
}

pub fn template_group_counts() -> TemplateGroupCounts {
    let mut counts = TemplateGroupCounts {
        weapon: 0,
        item: 0,
        iteminventorylists: 0,
        shopsettings: 0,
    };

    for template in TEMPLATE_LIBRARY {
        match template.group {
            "weapon" => counts.weapon += 1,
            "item" => counts.item += 1,
            "iteminventorylists" => counts.iteminventorylists += 1,
            "shopsettings" => counts.shopsettings += 1,
            _ => {}
        }
    }

    counts
}

pub fn import_template(
    template_id: &str,
    workspace_root: &Path,
) -> Result<TemplateImportReport, String> {
    let template = TEMPLATE_LIBRARY
        .iter()
        .find(|candidate| build_template_id(candidate) == template_id)
        .ok_or_else(|| format!("unknown template id: {template_id}"))?;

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

    let workspace_root = workspace_root
        .canonicalize()
        .map_err(|err| format!("failed to resolve workspace root: {err}"))?;
    let target_path = workspace_root.join(template.file_name);
    let target_parent = target_path
        .parent()
        .ok_or_else(|| "template target has no parent directory".to_string())?
        .canonicalize()
        .map_err(|err| format!("failed to resolve template target directory: {err}"))?;

    if target_parent != workspace_root {
        return Err("template target must stay inside the workspace".to_string());
    }
    if target_path.exists() {
        return Err(format!("workspace already contains {}", template.file_name));
    }

    fs::write(&target_path, template.content)
        .map_err(|err| format!("failed to import template {}: {err}", template.file_name))?;

    Ok(TemplateImportReport {
        imported_file_path: normalize_path(&target_path),
        template_id: build_template_id(template),
    })
}

pub fn preview_pistol_template(
    template_param_path: &Path,
    new_internal_name: &str,
) -> Result<ChangeSet, String> {
    if new_internal_name.trim().is_empty() {
        return Err("new internal name is required".to_string());
    }

    let source = fs::read_to_string(template_param_path).map_err(|err| {
        format!(
            "failed to read template {}: {err}",
            template_param_path.display()
        )
    })?;
    let index = index_xml(template_param_path, &source);
    let old_text_name = find_field_value(&index.fields, "text_hidName")
        .ok_or_else(|| "template has no text_hidName".to_string())?;
    let old_short_name = old_text_name
        .strip_prefix("Pistol.")
        .unwrap_or(&old_text_name);
    let new_text_name = format!("Pistol.{new_internal_name}");
    let mut content = source.replace(&old_text_name, &new_text_name);
    content = content.replace(old_short_name, new_internal_name);

    let target_path = template_param_path.with_file_name(format!("Pistol.{new_internal_name}.xml"));
    let item_name = format!("Weapon.Pistols.{new_internal_name}");
    let item_hash = hash_xml_bin_hex(&item_name);

    Ok(ChangeSet {
        title: format!("Create pistol {new_internal_name} from {old_text_name}"),
        patches: Vec::new(),
        created_files: vec![CreatedFile {
            file_path: target_path.to_string_lossy().to_string(),
            content,
        }],
        validations: vec![ValidationMessage {
            file_path: target_path.to_string_lossy().to_string(),
            severity: ValidationSeverity::Warning,
            message: format!(
                "Preview only: generated XML BinHex default {item_hash} for {item_name}"
            ),
        }],
    })
}

fn normalize_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_start_matches("//?/")
        .to_string()
}

fn build_template_id(template: &TemplateSpec) -> String {
    format!("{}:{}", template.group, template.file_name)
}

fn display_name(file_name: &str) -> String {
    file_name
        .strip_suffix(".xml")
        .unwrap_or(file_name)
        .replace('.', " ")
}

#[cfg(test)]
mod tests {
    use super::{import_template, list_templates, normalize_path, preview_pistol_template};
    use crate::hash::hash_xml_bin_hex;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn preview_uses_xml_bin_hex_default_for_generated_item_hash() {
        let test_dir = std::env::current_dir()
            .expect("current dir")
            .join("target")
            .join("template-tests");
        fs::create_dir_all(&test_dir).expect("create test dir");
        let template_path = test_dir.join(format!("Pistol.Template.{}.xml", std::process::id()));
        fs::write(
            &template_path,
            r#"<?xml version="1.0" encoding="utf-8"?>
<object name="libobj">
  <field name="text_hidName" type="String">Pistol.Template</field>
  <field name="hidName" type="BinHex">00000000</field>
  <field name="hidKey" type="BinHex">00000000</field>
</object>
"#,
        )
        .expect("write template");

        let report = preview_pistol_template(&template_path, "UnitTest").expect("preview template");
        let item_name = "Weapon.Pistols.UnitTest";
        let expected_hash = hash_xml_bin_hex(item_name);
        let message = &report.validations[0].message;

        assert!(message.contains("XML BinHex default"));
        assert!(message.contains(item_name));
        assert!(message.contains(&expected_hash));
    }

    #[test]
    fn template_catalog_contains_weapon_templates() {
        let templates = list_templates();
        let expected_weapon_templates = fs::read_dir("template_library/weapon")
            .expect("read weapon template library")
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().and_then(|ext| ext.to_str()) == Some("xml"))
            .count();

        assert!(templates.iter().any(|template| template.group == "weapon"));
        assert_eq!(
            templates
                .iter()
                .filter(|template| template.group == "weapon")
                .count(),
            expected_weapon_templates
        );
        assert!(templates
            .iter()
            .any(|template| template.file_name == "Pistol.SW500.xml"));
        assert!(templates.len() > 8);
    }

    #[test]
    fn imports_template_into_workspace() {
        let workspace = test_workspace("import");

        let report =
            import_template("weapon:Pistol.SW500.xml", &workspace).expect("import template");
        let imported_path = workspace.join("Pistol.SW500.xml");

        assert_eq!(report.template_id, "weapon:Pistol.SW500.xml");
        assert!(imported_path.exists());
        assert_eq!(report.imported_file_path, normalize_path(&imported_path));
    }

    #[test]
    fn import_does_not_overwrite_existing_workspace_file() {
        let workspace = test_workspace("conflict");
        let target = workspace.join("Pistol.SW500.xml");
        fs::write(&target, "existing").expect("write existing file");

        let error = import_template("weapon:Pistol.SW500.xml", &workspace).expect_err("conflict");

        assert!(error.contains("already contains"));
        assert_eq!(fs::read_to_string(target).expect("read target"), "existing");
    }

    #[test]
    fn template_catalog_contains_item_templates() {
        let templates = list_templates();
        let item_templates: Vec<_> = templates
            .iter()
            .filter(|template| template.group == "item")
            .collect();

        assert!(
            item_templates
                .iter()
                .any(|template| template.file_name == "Weapon.Pistols.Fixture.xml"),
            "embedded item fixture template must be present"
        );
        assert!(
            item_templates
                .iter()
                .all(|template| template.id.starts_with("item:")),
            "item templates must use item: template ids"
        );
        assert!(
            item_templates.len() >= 99,
            "embedded item templates must include weapon item library"
        );
        assert!(
            item_templates
                .iter()
                .all(|template| template.file_name.starts_with("Weapon.")),
            "item templates must be weapon item xml files"
        );
    }

    #[test]
    fn imports_item_template_into_workspace() {
        let workspace = test_workspace("item-import");

        let report = import_template("item:Weapon.Pistols.Fixture.xml", &workspace)
            .expect("import item template");
        let imported_path = workspace.join("Weapon.Pistols.Fixture.xml");

        assert_eq!(report.template_id, "item:Weapon.Pistols.Fixture.xml");
        assert!(imported_path.exists());
        assert_eq!(report.imported_file_path, normalize_path(&imported_path));
    }

    #[test]
    fn item_import_does_not_overwrite_existing_workspace_file() {
        let workspace = test_workspace("item-conflict");
        let target = workspace.join("Weapon.Pistols.Fixture.xml");
        fs::write(&target, "existing").expect("write existing file");

        let error =
            import_template("item:Weapon.Pistols.Fixture.xml", &workspace).expect_err("conflict");

        assert!(error.contains("already contains"));
        assert_eq!(fs::read_to_string(target).expect("read target"), "existing");
    }

    #[test]
    fn import_rejects_unknown_template_id() {
        let workspace = test_workspace("unknown");

        let error = import_template("weapon:missing", &workspace).expect_err("unknown template");

        assert!(error.contains("unknown template id"));
    }

    fn test_workspace(label: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        let path = std::env::current_dir()
            .expect("current dir")
            .join("target")
            .join("template-import-tests")
            .join(format!("{label}-{}-{unique}", std::process::id()));
        fs::create_dir_all(&path).expect("create test workspace");
        path
    }
}
