use std::fs;
use std::path::{Path, PathBuf};

use tauri::Manager;

use crate::models::{
    ItemsItemEntrySummary, PrepareItemsItemReport, StagedListTemplateReport, TemplateEntry,
    TextPatch, XmlField,
};
use crate::xml_indexer::{classify_xml_file, index_xml};

struct TemplateSpec {
    group: &'static str,
    file_name: &'static str,
    content: &'static str,
}

include!(concat!(env!("OUT_DIR"), "/template_library.rs"));

const STAGING_DIR_NAME: &str = "item_list_staging";

pub fn list_assignment_templates(list_kind: &str) -> Result<Vec<TemplateEntry>, String> {
    let templates: Vec<TemplateEntry> = TEMPLATE_LIBRARY
        .iter()
        .filter(|template| matches_assignment_template(template, list_kind))
        .map(|template| TemplateEntry {
            id: build_template_id(template),
            group: template.group.to_string(),
            name: display_name(template.file_name),
            file_name: template.file_name.to_string(),
            kind: classify_xml_file(Path::new(template.file_name), None),
        })
        .collect();

    if templates.is_empty() {
        return Err(format!(
            "no assignment templates found for kind: {list_kind}"
        ));
    }

    Ok(templates)
}

pub fn stage_assignment_template(
    template_id: &str,
    app: &tauri::AppHandle,
) -> Result<StagedListTemplateReport, String> {
    let template = find_template(template_id)
        .ok_or_else(|| format!("unknown assignment template id: {template_id}"))?;

    if !matches_assignment_group(template.group, template.file_name) {
        return Err(format!(
            "template {template_id} is not an assignment list template"
        ));
    }

    let working_path = staging_path(app, template.group, template.file_name)?;
    if let Some(parent) = working_path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            format!(
                "failed to create staging directory {}: {err}",
                parent.display()
            )
        })?;
    }

    fs::write(&working_path, template.content).map_err(|err| {
        format!(
            "failed to write staging copy {}: {err}",
            working_path.display()
        )
    })?;

    let source = template.content;
    let index = index_xml(&working_path, source);
    let entries = extract_items_item_entries(&index.fields);
    let list_container = detect_list_container(&entries, &index.fields);
    let default_insert_index = default_insert_index(&entries);

    Ok(StagedListTemplateReport {
        template_id: template_id.to_string(),
        file_name: template.file_name.to_string(),
        group: template.group.to_string(),
        working_path: normalize_path(&working_path),
        list_container,
        entries,
        default_insert_index,
    })
}

pub fn prepare_items_item_insert(
    working_path: &str,
    hid_key: &str,
    insert_index: usize,
) -> Result<PrepareItemsItemReport, String> {
    let hid_key = hid_key.trim().to_uppercase();
    if !is_valid_hid_key(&hid_key) {
        return Err("invalid hidKey for itemsItem insertion".to_string());
    }

    let path = Path::new(working_path);
    let source = fs::read_to_string(path)
        .map_err(|err| format!("failed to read staging file {}: {err}", path.display()))?;
    let index = index_xml(path, &source);
    let entries = extract_items_item_entries(&index.fields);

    if entries
        .iter()
        .any(|entry| entry.value.eq_ignore_ascii_case(&hid_key))
    {
        return Ok(PrepareItemsItemReport {
            already_present: true,
            patches: Vec::new(),
            insert_index,
            message: format!("hidKey {hid_key} is already present in this list."),
        });
    }

    if insert_index > entries.len() {
        return Err(format!(
            "insert index {insert_index} is out of range for {} entries",
            entries.len()
        ));
    }

    let list_fields = list_items_item_fields(&index.fields);
    let reference_field = reference_items_item_field(&list_fields, insert_index)?;
    let insert_position = if insert_index < entries.len() {
        find_item_insert_anchor(&source, reference_field)?
    } else {
        let list_container = detect_list_container(&entries, &index.fields);
        find_list_append_position(&source, &list_container)?
    };
    let (object_indent, field_indent) = detect_item_block_format(&source, reference_field)?;
    let block = format_item_object_block(&hid_key, &object_indent, &field_indent);

    let patch = TextPatch {
        file_path: normalize_path(path),
        label: format!("insert itemsItem {hid_key}"),
        value_start: insert_position,
        value_end: insert_position,
        old_text: String::new(),
        new_text: block,
    };

    Ok(PrepareItemsItemReport {
        already_present: false,
        patches: vec![patch],
        insert_index,
        message: format!("Prepared itemsItem insertion for hidKey {hid_key}."),
    })
}

fn find_template(template_id: &str) -> Option<&'static TemplateSpec> {
    TEMPLATE_LIBRARY
        .iter()
        .find(|template| build_template_id(template) == template_id)
}

fn matches_assignment_template(template: &TemplateSpec, list_kind: &str) -> bool {
    matches_assignment_group(template.group, template.file_name)
        && match list_kind {
            "category" => {
                template.group == "iteminventorylists"
                    && template.file_name.starts_with("Weapon Categories.")
            }
            "gunshop" => {
                template.group == "shopsettings" && template.file_name.starts_with("GunShop.")
            }
            _ => false,
        }
}

fn matches_assignment_group(group: &str, file_name: &str) -> bool {
    (group == "iteminventorylists" && file_name.starts_with("Weapon Categories."))
        || (group == "shopsettings" && file_name.starts_with("GunShop."))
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

fn staging_path(app: &tauri::AppHandle, group: &str, file_name: &str) -> Result<PathBuf, String> {
    let config_dir = app
        .path()
        .app_config_dir()
        .map_err(|err| format!("failed to resolve app config dir: {err}"))?;
    Ok(config_dir
        .join(STAGING_DIR_NAME)
        .join(group)
        .join(file_name))
}

fn normalize_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_start_matches("//?/")
        .to_string()
}

fn is_valid_hid_key(value: &str) -> bool {
    value.len() == 8
        && value.chars().all(|ch| ch.is_ascii_hexdigit())
        && !value.eq_ignore_ascii_case("FF")
}

pub fn extract_items_item_entries(fields: &[XmlField]) -> Vec<ItemsItemEntrySummary> {
    let mut entries: Vec<(usize, ItemsItemEntrySummary)> = fields
        .iter()
        .filter(|field| field.name == "itemsItem" && is_list_item_field(field))
        .map(|field| {
            let value = field.value.trim().to_uppercase();
            let is_terminator = value == "FF";
            (
                field.value_start,
                ItemsItemEntrySummary {
                    index: 0,
                    value,
                    is_terminator,
                },
            )
        })
        .collect();

    entries.sort_by_key(|(start, _)| *start);
    entries
        .into_iter()
        .enumerate()
        .map(|(index, (_, entry))| ItemsItemEntrySummary { index, ..entry })
        .collect()
}

fn is_list_item_field(field: &XmlField) -> bool {
    field.object_path.ends_with("/Items/Item")
        || field.object_path.ends_with("/InventoryItems/Item")
}

fn detect_list_container(entries: &[ItemsItemEntrySummary], fields: &[XmlField]) -> String {
    if let Some(field) = fields
        .iter()
        .filter(|field| field.name == "itemsItem" && is_list_item_field(field))
        .find(|field| field.object_path.contains("InventoryItems"))
    {
        let _ = field;
        return "InventoryItems".to_string();
    }

    if entries.is_empty() {
        return "Items".to_string();
    }

    fields
        .iter()
        .find(|field| field.name == "itemsItem" && is_list_item_field(field))
        .map(|field| {
            if field.object_path.contains("InventoryItems") {
                "InventoryItems".to_string()
            } else {
                "Items".to_string()
            }
        })
        .unwrap_or_else(|| "Items".to_string())
}

fn default_insert_index(entries: &[ItemsItemEntrySummary]) -> usize {
    entries
        .iter()
        .find(|entry| entry.is_terminator)
        .map(|entry| entry.index)
        .unwrap_or(entries.len())
}

fn list_items_item_fields(fields: &[XmlField]) -> Vec<&XmlField> {
    let mut list_fields: Vec<&XmlField> = fields
        .iter()
        .filter(|field| field.name == "itemsItem" && is_list_item_field(field))
        .collect();
    list_fields.sort_by_key(|field| field.value_start);
    list_fields
}

fn reference_items_item_field<'a>(
    list_fields: &'a [&'a XmlField],
    insert_index: usize,
) -> Result<&'a XmlField, String> {
    if list_fields.is_empty() {
        return Err("no itemsItem fields found in list".to_string());
    }
    if insert_index < list_fields.len() {
        Ok(list_fields[insert_index])
    } else {
        Ok(list_fields[list_fields.len() - 1])
    }
}

fn find_line_start(source: &str, offset: usize) -> usize {
    source[..offset]
        .rfind('\n')
        .map(|index| index + 1)
        .unwrap_or(0)
}

fn detect_line_leading_whitespace(source: &str, offset: usize) -> String {
    let line_start = find_line_start(source, offset);
    source[line_start..offset]
        .chars()
        .take_while(|ch| ch.is_whitespace())
        .collect()
}

fn find_field_tag_start(source: &str, field_value_start: usize) -> Result<usize, String> {
    source[..field_value_start]
        .rfind("<field")
        .ok_or_else(|| "failed to locate itemsItem field tag".to_string())
}

fn find_item_insert_anchor(source: &str, reference_field: &XmlField) -> Result<usize, String> {
    let object_start = find_item_object_start(source, reference_field.value_start)?;
    Ok(find_line_start(source, object_start))
}

fn detect_item_block_format(
    source: &str,
    reference_field: &XmlField,
) -> Result<(String, String), String> {
    let object_start = find_item_object_start(source, reference_field.value_start)?;
    let object_indent = detect_line_leading_whitespace(source, object_start);
    let field_tag_start = find_field_tag_start(source, reference_field.value_start)?;
    let field_indent = detect_line_leading_whitespace(source, field_tag_start);
    Ok((object_indent, field_indent))
}

fn format_item_object_block(hid_key: &str, object_indent: &str, field_indent: &str) -> String {
    format!(
        "{object_indent}<object name=\"Item\">\n{field_indent}<field name=\"itemsItem\" type=\"BinHex\">{hid_key}</field>\n{object_indent}</object>\n"
    )
}

fn find_item_object_start(source: &str, field_value_start: usize) -> Result<usize, String> {
    let before = &source[..field_value_start];
    let marker = "<object name=\"Item\">";
    before
        .rfind(marker)
        .ok_or_else(|| "failed to locate Item object block for insertion".to_string())
}

fn find_list_append_position(source: &str, list_container: &str) -> Result<usize, String> {
    let open_marker = format!("<object name=\"{list_container}\">");
    let open_index = source
        .find(&open_marker)
        .ok_or_else(|| format!("failed to locate {list_container} list container"))?;
    let search_start = open_index + open_marker.len();
    let close_marker = "  </object>";
    let relative_close = source[search_start..]
        .rfind(close_marker)
        .ok_or_else(|| format!("failed to locate closing tag for {list_container}"))?;
    Ok(search_start + relative_close)
}

#[cfg(test)]
mod tests {
    use super::{
        default_insert_index, extract_items_item_entries, is_valid_hid_key,
        list_assignment_templates, prepare_items_item_insert,
    };
    use crate::patcher::apply_patches;
    use crate::xml_indexer::index_xml;
    use std::fs;
    use std::path::{Path, PathBuf};

    const CATEGORY_SAMPLE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<object name="libobj">
  <object name="Items">
    <object name="Item">
      <field name="itemsItem" type="BinHex">4EE04387</field>
    </object>
    <object name="Item">
      <field name="itemsItem" type="BinHex">FF</field>
    </object>
  </object>
</object>
"#;

    const GUNSHOP_SAMPLE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<object name="libobj">
  <object name="InventoryItems">
    <object name="Item">
      <field name="itemsItem" type="BinHex">5D699383</field>
    </object>
    <object name="Item">
      <field name="itemsItem" type="BinHex">FF</field>
    </object>
  </object>
</object>
"#;

    #[test]
    fn lists_category_and_gunshop_assignment_templates() {
        let categories = list_assignment_templates("category").expect("category templates");
        assert!(categories
            .iter()
            .all(|entry| entry.group == "iteminventorylists"));
        assert!(categories
            .iter()
            .any(|entry| entry.file_name == "Weapon Categories.One-Handed.xml"));

        let gunshops = list_assignment_templates("gunshop").expect("gunshop templates");
        assert!(gunshops.iter().all(|entry| entry.group == "shopsettings"));
        assert!(gunshops
            .iter()
            .any(|entry| entry.file_name == "GunShop.Template.01_Loop.xml"));
    }

    #[test]
    fn extracts_items_item_entries_and_default_index_before_ff() {
        let index = index_xml(Path::new("test.xml"), CATEGORY_SAMPLE);
        let entries = extract_items_item_entries(&index.fields);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].value, "4EE04387");
        assert!(entries[1].is_terminator);
        assert_eq!(default_insert_index(&entries), 1);
    }

    #[test]
    fn detects_duplicate_hid_key() {
        let path = write_sample("duplicate.xml", CATEGORY_SAMPLE);
        let report = prepare_items_item_insert(&path.to_string_lossy(), "4EE04387", 1)
            .expect("prepare insert");
        assert!(report.already_present);
        assert!(report.patches.is_empty());
    }

    #[test]
    fn insert_before_ff_preserves_terminator_indent() {
        let path = write_sample("category-insert-indent.xml", CATEGORY_SAMPLE);
        let report = prepare_items_item_insert(&path.to_string_lossy(), "AABBCCDD", 1)
            .expect("prepare insert");
        assert!(!report.already_present);
        assert_eq!(report.patches.len(), 1);

        let source = fs::read_to_string(&path).expect("read sample");
        let patched = apply_patches(&source, &report.patches).expect("apply patch");

        let new_block = "    <object name=\"Item\">\n      <field name=\"itemsItem\" type=\"BinHex\">AABBCCDD</field>\n    </object>\n";
        let ff_block =
            "    <object name=\"Item\">\n      <field name=\"itemsItem\" type=\"BinHex\">FF</field>\n    </object>";
        assert!(
            patched.contains(&(format!("{new_block}{ff_block}"))),
            "expected new Item block before unchanged FF block with matching indent"
        );
    }

    #[test]
    fn insert_append_uses_sibling_item_indent() {
        let path = write_sample("category-append-indent.xml", CATEGORY_SAMPLE);
        let index = index_xml(&path, CATEGORY_SAMPLE);
        let entries = extract_items_item_entries(&index.fields);

        let report = prepare_items_item_insert(&path.to_string_lossy(), "11223344", entries.len())
            .expect("prepare insert");
        assert!(!report.already_present);

        let source = fs::read_to_string(&path).expect("read sample");
        let patched = apply_patches(&source, &report.patches).expect("apply patch");

        let appended_block = "    <object name=\"Item\">\n      <field name=\"itemsItem\" type=\"BinHex\">11223344</field>\n    </object>\n  </object>";
        assert!(
            patched.contains(appended_block),
            "append insert should use sibling Item indent directly before container close"
        );
    }

    #[test]
    fn prepares_valid_insert_patch_for_category_list() {
        let path = write_sample("category-insert.xml", CATEGORY_SAMPLE);
        let report = prepare_items_item_insert(&path.to_string_lossy(), "AABBCCDD", 1)
            .expect("prepare insert");
        assert!(!report.already_present);
        assert_eq!(report.patches.len(), 1);

        let source = fs::read_to_string(&path).expect("read sample");
        let patched = apply_patches(&source, &report.patches).expect("apply patch");
        let index = index_xml(&path, &patched);
        let entries = extract_items_item_entries(&index.fields);
        assert_eq!(entries.len(), 3);
        assert!(entries.iter().any(|entry| entry.value == "AABBCCDD"));
        assert!(entries.last().expect("terminator").is_terminator);
    }

    #[test]
    fn prepares_valid_insert_patch_for_gunshop_list() {
        let path = write_sample("gunshop-insert.xml", GUNSHOP_SAMPLE);
        let index = index_xml(&path, GUNSHOP_SAMPLE);
        let entries = extract_items_item_entries(&index.fields);
        let insert_index = default_insert_index(&entries);

        let report = prepare_items_item_insert(&path.to_string_lossy(), "11223344", insert_index)
            .expect("prepare insert");
        assert!(!report.already_present);

        let source = fs::read_to_string(&path).expect("read sample");
        let patched = apply_patches(&source, &report.patches).expect("apply patch");
        let patched_index = index_xml(&path, &patched);
        let patched_entries = extract_items_item_entries(&patched_index.fields);
        assert!(patched_entries
            .iter()
            .any(|entry| entry.value == "11223344"));
    }

    #[test]
    fn rejects_invalid_hid_keys() {
        let path = write_sample("invalid.xml", CATEGORY_SAMPLE);
        let error = prepare_items_item_insert(&path.to_string_lossy(), "FF", 0).expect_err("ff");
        assert!(error.contains("invalid hidKey"));
    }

    #[test]
    fn validates_hid_key_format() {
        assert!(is_valid_hid_key("AABBCCDD"));
        assert!(!is_valid_hid_key("FF"));
        assert!(!is_valid_hid_key("abc"));
    }

    fn write_sample(name: &str, content: &str) -> PathBuf {
        let path = std::env::current_dir()
            .expect("current dir")
            .join("target")
            .join("item-list-assignment-tests")
            .join(format!("{}-{}", name, std::process::id()));
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create test dir");
        }
        fs::write(&path, content).expect("write sample");
        path
    }
}
