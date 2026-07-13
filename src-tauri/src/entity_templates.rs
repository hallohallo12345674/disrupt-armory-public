use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use crate::entity_depload::{
    collect_uids_from_templates, create_workspace_depload_from_uids_with_source,
    prepare_depload_container_inserts_with_source, reference_source_xml,
    resolve_workspace_root_for_entity_library, workspace_depload_path,
    WORKSPACE_DEPLOAD_RELATIVE_PATH,
};
use crate::entity_hex_format::normalize_spaced_hex;
use crate::entity_library::{index_entity_library, strip_utf8_bom, validate_entity_library};
use crate::models::{
    CreateWorkspaceEntityLibraryReport, DeploadContainerInsertResult, EntityLibraryIndex,
    EntityReferenceEntry, EntityTemplateDeploadStatus, EntityTemplateEntry,
    PrepareEntityTemplateInsertReport, TextPatch, ValidationSeverity,
};
use crate::patcher::apply_patches;
use crate::xml_indexer::is_entity_library_xml;

include!(concat!(env!("OUT_DIR"), "/entity_template_source.rs"));

const SOURCE_LOAD_ERROR: &str = "Could not load entity template source.";
const INVALID_SOURCE_ERROR: &str = "Template source is not a valid Entity Library.";
const EMPTY_SELECTION_ERROR: &str = "Select at least one entity template.";
const WORKSPACE_WEAPONS_RELATIVE_PATH: &str = "libraries/Weapons.xml";
const ENTITY_LIBRARY_CHILD_INDENT: &str = "\t";
const INVALID_WORKSPACE_ENTITY_LIBRARY_ERROR: &str =
    "Workspace Entity Library is invalid and cannot be extended.";
const ENTITY_LIBRARY_CLOSE_TAG: &str = "</EntityLibrary>";

pub fn list_entity_templates() -> Result<Vec<EntityTemplateEntry>, String> {
    let source = ENTITY_TEMPLATE_SOURCE_XML;
    list_entity_templates_from_source(source)
}

pub fn create_workspace_entity_library_from_templates(
    workspace_root: &Path,
    template_ids: &[String],
) -> Result<CreateWorkspaceEntityLibraryReport, String> {
    create_workspace_entity_library_from_templates_with_source(
        workspace_root,
        template_ids,
        ENTITY_TEMPLATE_SOURCE_XML,
        reference_source_xml(),
    )
}

pub fn prepare_entity_template_insert(
    workspace_entity_path: &Path,
    template_ids: &[String],
    pending_patches: &[TextPatch],
    pending_depload_patches: &[TextPatch],
) -> Result<PrepareEntityTemplateInsertReport, String> {
    prepare_entity_template_insert_with_source(
        workspace_entity_path,
        template_ids,
        pending_patches,
        pending_depload_patches,
        ENTITY_TEMPLATE_SOURCE_XML,
        reference_source_xml(),
    )
}

fn build_depload_statuses_from_results(
    selected_templates: &[EntityTemplateEntry],
    uid_results: &[DeploadContainerInsertResult],
) -> Vec<EntityTemplateDeploadStatus> {
    selected_templates
        .iter()
        .filter_map(|template| {
            let uid = template.uid.as_deref()?.trim().to_string();
            let uid_result = uid_results
                .iter()
                .find(|result| result.uid.trim() == uid.trim())?;
            Some(EntityTemplateDeploadStatus {
                template_id: template.template_id.clone(),
                template_name: template
                    .hid_name
                    .clone()
                    .unwrap_or_else(|| template.template_id.clone()),
                entity_uid: uid,
                container_id: uid_result.container_id.clone(),
                status: uid_result.status.clone(),
            })
        })
        .collect()
}

fn prepare_entity_template_insert_with_source(
    workspace_entity_path: &Path,
    template_ids: &[String],
    pending_patches: &[TextPatch],
    pending_depload_patches: &[TextPatch],
    template_source: &str,
    depload_source: &str,
) -> Result<PrepareEntityTemplateInsertReport, String> {
    if template_ids.is_empty() {
        return Err(EMPTY_SELECTION_ERROR.to_string());
    }

    if !workspace_entity_path.exists() {
        return Err(format!(
            "Workspace Entity Library does not exist: {}",
            normalize_path(workspace_entity_path)
        ));
    }

    if template_source.trim().is_empty() {
        return Err(SOURCE_LOAD_ERROR.to_string());
    }
    if !is_entity_library_xml(template_source) {
        return Err(INVALID_SOURCE_ERROR.to_string());
    }

    let source = fs::read_to_string(workspace_entity_path)
        .map_err(|err| format!("failed to read {}: {err}", workspace_entity_path.display()))?;
    let stripped = strip_utf8_bom(&source);
    if !is_entity_library_xml(stripped) {
        return Err(format!(
            "{INVALID_WORKSPACE_ENTITY_LIBRARY_ERROR} ({})",
            normalize_path(workspace_entity_path)
        ));
    }

    let file_path_display = normalize_path(workspace_entity_path);
    let file_pending =
        filter_pending_patches_for_file(pending_patches, &file_path_display, workspace_entity_path);

    let validation_source = if file_pending.is_empty() {
        source.clone()
    } else {
        apply_patches(&source, &file_pending).map_err(|err| {
            format!("failed to apply pending EntityLibrary patches: {err}")
        })?
    };

    let existing_errors = validate_entity_library(&validation_source, &file_path_display)
        .into_iter()
        .filter(|message| matches!(message.severity, ValidationSeverity::Error))
        .map(|message| message.message)
        .collect::<Vec<_>>();
    if !existing_errors.is_empty() {
        return Err(format!(
            "{INVALID_WORKSPACE_ENTITY_LIBRARY_ERROR} {}",
            existing_errors.join("; ")
        ));
    }

    let deduped_template_ids = dedupe_template_ids(template_ids);
    let workspace_index = index_entity_library(&validation_source);
    let template_index = index_entity_library(template_source);
    let selected_templates = collect_selected_templates(&template_index, &deduped_template_ids)?;

    if let Err(message) = check_template_duplicates(&workspace_index, &selected_templates) {
        return Ok(PrepareEntityTemplateInsertReport {
            blocked: true,
            patches: Vec::new(),
            depload_patches: Vec::new(),
            depload_blocked: false,
            depload_message: None,
            depload_statuses: Vec::new(),
            template_ids: deduped_template_ids,
            message,
        });
    }

    let template_uids = collect_uids_from_templates(&template_index, &deduped_template_ids)?;
    let workspace_root = resolve_workspace_root_for_entity_library(workspace_entity_path)?;
    let depload_path = workspace_depload_path(&workspace_root);
    let (depload_patches, depload_uid_results, depload_warnings) =
        match prepare_depload_container_inserts_with_source(
            &depload_path,
            &template_uids,
            pending_depload_patches,
            depload_source,
        ) {
            Ok(result) => result,
            Err(message) => {
                return Ok(PrepareEntityTemplateInsertReport {
                    blocked: true,
                    patches: Vec::new(),
                    depload_patches: Vec::new(),
                    depload_blocked: true,
                    depload_message: Some(message.clone()),
                    depload_statuses: Vec::new(),
                    template_ids: deduped_template_ids,
                    message: format!("Depload preparation blocked: {message}"),
                });
            }
        };
    let depload_statuses =
        build_depload_statuses_from_results(&selected_templates, &depload_uid_results);
    let depload_message = if depload_warnings.is_empty() {
        None
    } else {
        Some(depload_warnings.join(" "))
    };

    let blocks = extract_template_blocks(
        template_source,
        &template_index.entries,
        &deduped_template_ids,
    )?;
    let insert_position = find_entity_library_append_position(&source)?;
    let child_indent = detect_entity_reference_child_indent(&source);
    let new_normalized_blocks = blocks
        .iter()
        .map(|block| normalize_entity_reference_block_for_library(block, &child_indent))
        .collect::<Vec<_>>();
    let existing_blocks = if file_pending.is_empty() {
        Vec::new()
    } else {
        extract_virtual_insert_blocks(&source, &validation_source)
    };
    let mut all_blocks = existing_blocks;
    all_blocks.extend(new_normalized_blocks);
    let separator = entity_library_insert_separator(&source, insert_position);
    let new_text = format!("{separator}{}\n", all_blocks.join("\n\n"));
    let label = build_entity_template_insert_label(&selected_templates);
    let patch = TextPatch {
        file_path: file_path_display.clone(),
        label,
        value_start: insert_position,
        value_end: insert_position,
        old_text: String::new(),
        new_text,
    };

    let mut validation_patches = file_pending
        .iter()
        .filter(|pending| !is_entity_template_insert_patch(pending))
        .cloned()
        .collect::<Vec<_>>();
    validation_patches.push(patch.clone());

    let patched = apply_patches(&source, &validation_patches)
        .map_err(|err| format!("prepared EntityLibrary insert failed to apply: {err}"))?;
    let validation_errors = validate_entity_library(&patched, &file_path_display)
        .into_iter()
        .filter(|message| matches!(message.severity, ValidationSeverity::Error))
        .map(|message| message.message)
        .collect::<Vec<_>>();
    if !validation_errors.is_empty() {
        return Err(format!(
            "prepared EntityLibrary insert failed validation: {}",
            validation_errors.join("; ")
        ));
    }

    Ok(PrepareEntityTemplateInsertReport {
        blocked: false,
        patches: vec![patch],
        depload_patches,
        depload_blocked: false,
        depload_message,
        depload_statuses,
        template_ids: deduped_template_ids,
        message: format!(
            "Prepared insertion of {} EntityReference template(s) into {file_path_display}.",
            all_blocks.len()
        ),
    })
}

fn create_workspace_entity_library_from_templates_with_source(
    workspace_root: &Path,
    template_ids: &[String],
    source: &str,
    depload_source: &str,
) -> Result<CreateWorkspaceEntityLibraryReport, String> {
    if template_ids.is_empty() {
        return Err(EMPTY_SELECTION_ERROR.to_string());
    }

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

    if source.trim().is_empty() {
        return Err(SOURCE_LOAD_ERROR.to_string());
    }
    if !is_entity_library_xml(source) {
        return Err(INVALID_SOURCE_ERROR.to_string());
    }

    let workspace_root = workspace_root
        .canonicalize()
        .map_err(|err| format!("failed to resolve workspace root: {err}"))?;

    let deduped_template_ids = dedupe_template_ids(template_ids);
    let index = index_entity_library(source);
    let blocks = extract_template_blocks(source, &index.entries, &deduped_template_ids)?;

    let target_path = workspace_root.join(WORKSPACE_WEAPONS_RELATIVE_PATH);
    if target_path.exists() {
        return Err(format!(
            "workspace already contains {WORKSPACE_WEAPONS_RELATIVE_PATH}"
        ));
    }

    let content = build_workspace_entity_library_xml(&blocks);
    let target_path_display = normalize_path(&target_path);
    let validation_errors = validate_entity_library(&content, &target_path_display)
        .into_iter()
        .filter(|message| matches!(message.severity, ValidationSeverity::Error))
        .map(|message| message.message)
        .collect::<Vec<_>>();
    if !validation_errors.is_empty() {
        return Err(format!(
            "generated EntityLibrary failed validation: {}",
            validation_errors.join("; ")
        ));
    }

    let template_uids = collect_uids_from_templates(&index, &deduped_template_ids)?;
    let selected_templates = collect_selected_templates(&index, &deduped_template_ids)?;
    let depload_path = workspace_depload_path(&workspace_root);

    let depload_prepare_result = if depload_path.exists() {
        Some(
            prepare_depload_container_inserts_with_source(
                &depload_path,
                &template_uids,
                &[],
                depload_source,
            )
            .map_err(|message| format!("Depload preparation blocked: {message}"))?,
        )
    } else {
        None
    };

    if let Some(parent) = target_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create directory {}: {err}", parent.display()))?;
    }

    fs::write(&target_path, &content)
        .map_err(|err| format!("failed to write {WORKSPACE_WEAPONS_RELATIVE_PATH}: {err}"))?;

    let (created_depload_path, depload_patches, depload_message, depload_statuses) =
        if let Some((depload_patches, depload_uid_results, depload_warnings)) =
            depload_prepare_result
        {
            let depload_message = if depload_warnings.is_empty() {
                None
            } else {
                Some(depload_warnings.join(" "))
            };
            let depload_statuses =
                build_depload_statuses_from_results(&selected_templates, &depload_uid_results);
            (None, depload_patches, depload_message, depload_statuses)
        } else {
            let depload_content =
                create_workspace_depload_from_uids_with_source(depload_source, &template_uids)?;
            fs::write(&depload_path, &depload_content).map_err(|err| {
                format!("failed to write {WORKSPACE_DEPLOAD_RELATIVE_PATH}: {err}")
            })?;
            (Some(normalize_path(&depload_path)), Vec::new(), None, Vec::new())
        };

    Ok(CreateWorkspaceEntityLibraryReport {
        created_file_path: target_path_display,
        created_depload_path,
        depload_patches,
        depload_message,
        depload_statuses,
        template_ids: deduped_template_ids,
        entity_count: blocks.len(),
    })
}

fn list_entity_templates_from_source(source: &str) -> Result<Vec<EntityTemplateEntry>, String> {
    if source.trim().is_empty() {
        return Err(SOURCE_LOAD_ERROR.to_string());
    }

    if !is_entity_library_xml(source) {
        return Err(INVALID_SOURCE_ERROR.to_string());
    }

    let index = index_entity_library(source);
    let templates = index
        .entries
        .into_iter()
        .map(map_entry_to_template)
        .collect();

    Ok(templates)
}

fn dedupe_template_ids(template_ids: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut deduped = Vec::new();
    for template_id in template_ids {
        if seen.insert(template_id.clone()) {
            deduped.push(template_id.clone());
        }
    }
    deduped
}

fn parse_template_entry_index(template_id: &str) -> Result<usize, String> {
    let Some(entry_index_text) = template_id.strip_prefix("entity:") else {
        return Err(format!("unknown template id: {template_id}"));
    };
    entry_index_text
        .parse::<usize>()
        .map_err(|_| format!("unknown template id: {template_id}"))
}

fn extract_template_blocks(
    source: &str,
    entries: &[EntityReferenceEntry],
    template_ids: &[String],
) -> Result<Vec<String>, String> {
    let source = strip_utf8_bom(source);
    let mut blocks = Vec::with_capacity(template_ids.len());
    for template_id in template_ids {
        let entry_index = parse_template_entry_index(template_id)?;
        let entry = entries
            .get(entry_index)
            .ok_or_else(|| format!("unknown template id: {template_id}"))?;
        blocks.push(source[entry.block_start..entry.block_end].to_string());
    }
    Ok(blocks)
}

fn leading_whitespace_len(line: &str) -> usize {
    line.chars()
        .take_while(|ch| matches!(ch, ' ' | '\t'))
        .count()
}

fn strip_leading_whitespace(line: &str, amount: usize) -> String {
    let mut remaining = amount;
    let mut stripped = String::new();
    let mut chars = line.chars();
    while remaining > 0 {
        match chars.next() {
            Some(' ' | '\t') => remaining -= 1,
            other => {
                if let Some(ch) = other {
                    stripped.push(ch);
                }
                stripped.extend(chars);
                return stripped;
            }
        }
    }
    stripped.extend(chars);
    stripped
}

fn continuation_min_indent(lines: &[&str]) -> usize {
    lines
        .iter()
        .skip(1)
        .filter(|line| !line.trim().is_empty())
        .map(|line| leading_whitespace_len(line))
        .min()
        .unwrap_or(0)
}

fn normalize_entity_reference_block_for_library(block: &str, prefix: &str) -> String {
    let lines: Vec<&str> = block.trim_end().lines().collect();
    if lines.is_empty() {
        return String::new();
    }

    let continuation_min = continuation_min_indent(&lines);
    lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            if line.is_empty() {
                return String::new();
            }
            if index == 0 {
                return format!("{prefix}{}", line.trim_start());
            }
            format!(
                "{prefix}{}",
                strip_leading_whitespace(line, continuation_min)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn build_workspace_entity_library_xml(blocks: &[String]) -> String {
    let indented_blocks = blocks
        .iter()
        .map(|block| {
            normalize_entity_reference_block_for_library(block, ENTITY_LIBRARY_CHILD_INDENT)
        })
        .collect::<Vec<_>>();
    let mut content = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<EntityLibrary>\n");
    content.push_str(&indented_blocks.join("\n\n"));
    content.push_str("\n</EntityLibrary>\n");
    content
}

fn normalize_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_start_matches("//?/")
        .to_string()
}

fn map_entry_to_template(entry: EntityReferenceEntry) -> EntityTemplateEntry {
    let hid_name = entry
        .entity_hid_name
        .as_ref()
        .map(|span| span.value.clone());
    let hid_name_prefix = hid_name.as_deref().and_then(extract_hid_name_prefix);

    EntityTemplateEntry {
        template_id: format!("entity:{}", entry.entry_index),
        entry_index: entry.entry_index,
        hid_name,
        uid: entry.uid.as_ref().map(|span| span.value.clone()),
        dis_entity_id: entry.dis_entity_id.as_ref().map(|span| span.value.clone()),
        weapon_weapon_player: entry
            .weapon_links
            .weapon_weapon_player
            .as_ref()
            .map(|span| span.value.clone()),
        interaction_pickup_items_item: entry
            .pickup_links
            .interaction_pickup_items_item
            .as_ref()
            .map(|span| span.value.clone()),
        hid_name_prefix,
    }
}

fn extract_hid_name_prefix(hid_name: &str) -> Option<String> {
    let trimmed = hid_name.trim();
    let last_dot = trimmed.rfind('.')?;
    if last_dot == 0 {
        return None;
    }

    let prefix = trimmed[..last_dot].trim();
    if prefix.is_empty() {
        None
    } else {
        Some(prefix.to_string())
    }
}

fn collect_selected_templates(
    template_index: &EntityLibraryIndex,
    template_ids: &[String],
) -> Result<Vec<EntityTemplateEntry>, String> {
    let catalog: HashMap<String, EntityTemplateEntry> = template_index
        .entries
        .iter()
        .cloned()
        .map(|entry| {
            let template = map_entry_to_template(entry);
            (template.template_id.clone(), template)
        })
        .collect();

    template_ids
        .iter()
        .map(|template_id| {
            catalog
                .get(template_id)
                .cloned()
                .ok_or_else(|| format!("unknown template id: {template_id}"))
        })
        .collect()
}

fn check_template_duplicates(
    workspace_index: &EntityLibraryIndex,
    templates: &[EntityTemplateEntry],
) -> Result<(), String> {
    let mut seen_uids: HashSet<String> = HashSet::new();
    let mut seen_hid_names: HashSet<String> = HashSet::new();
    let mut seen_dis_entity_ids: HashSet<String> = HashSet::new();

    for entry in &workspace_index.entries {
        if let Some(uid) = entry.uid.as_ref() {
            seen_uids.insert(normalize_spaced_hex(uid.value.trim()));
        }
        if let Some(hid_name) = entry.entity_hid_name.as_ref() {
            seen_hid_names.insert(hid_name.value.trim().to_string());
        }
        if let Some(dis_entity_id) = entry.dis_entity_id.as_ref() {
            seen_dis_entity_ids.insert(normalize_spaced_hex(dis_entity_id.value.trim()));
        }
    }

    for template in templates {
        if let Some(uid) = template.uid.as_deref() {
            let key = normalize_spaced_hex(uid.trim());
            if seen_uids.contains(&key) {
                return Err(format!(
                    "Cannot insert template: UID already exists: {uid}"
                ));
            }
        }
        if let Some(hid_name) = template.hid_name.as_deref() {
            let key = hid_name.trim().to_string();
            if seen_hid_names.contains(&key) {
                return Err(format!(
                    "Cannot insert template: hidName already exists: {hid_name}"
                ));
            }
        }
        if let Some(dis_entity_id) = template.dis_entity_id.as_deref() {
            let key = normalize_spaced_hex(dis_entity_id.trim());
            if seen_dis_entity_ids.contains(&key) {
                return Err(format!(
                    "Cannot insert template: disEntityId already exists: {dis_entity_id}"
                ));
            }
        }
    }

    Ok(())
}

fn find_entity_library_append_position(source: &str) -> Result<usize, String> {
    source
        .rfind(ENTITY_LIBRARY_CLOSE_TAG)
        .ok_or_else(|| "failed to locate closing </EntityLibrary> tag".to_string())
}

fn detect_entity_reference_child_indent(source: &str) -> String {
    for line in source.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("<EntityReference") {
            let leading_len = line.len().saturating_sub(trimmed.len());
            return line[..leading_len].to_string();
        }
    }
    ENTITY_LIBRARY_CHILD_INDENT.to_string()
}

fn entity_library_insert_separator(source: &str, insert_position: usize) -> String {
    let before = source[..insert_position].trim_end();
    if before.ends_with("<EntityLibrary>") {
        "\n".to_string()
    } else if before.ends_with('\n') {
        "\n".to_string()
    } else {
        "\n\n".to_string()
    }
}

fn build_entity_template_insert_label(templates: &[EntityTemplateEntry]) -> String {
    if templates.len() == 1 {
        let hid_name = templates[0]
            .hid_name
            .as_deref()
            .unwrap_or("EntityReference");
        return format!("insert EntityReference {hid_name}");
    }
    format!("insert {} EntityReference template(s)", templates.len())
}

fn normalize_comparable_path(path: &str) -> String {
    path.trim()
        .replace('\\', "/")
        .trim_start_matches("//?/")
        .trim_end_matches('/')
        .to_string()
}

fn paths_refer_to_same_file(left: &str, right: &str) -> bool {
    normalize_comparable_path(left).eq_ignore_ascii_case(&normalize_comparable_path(right))
}

fn filter_pending_patches_for_file(
    pending_patches: &[TextPatch],
    file_path_display: &str,
    workspace_entity_path: &Path,
) -> Vec<TextPatch> {
    let canonical = normalize_path(workspace_entity_path);
    pending_patches
        .iter()
        .filter(|patch| {
            paths_refer_to_same_file(&patch.file_path, file_path_display)
                || paths_refer_to_same_file(&patch.file_path, &canonical)
        })
        .cloned()
        .collect()
}

fn is_entity_template_insert_patch(patch: &TextPatch) -> bool {
    patch.value_start == patch.value_end
        && patch.old_text.is_empty()
        && patch
            .label
            .to_ascii_lowercase()
            .starts_with("insert entityreference")
}

fn extract_virtual_insert_blocks(disk_source: &str, virtual_source: &str) -> Vec<String> {
    let disk_stripped = strip_utf8_bom(disk_source);
    let virtual_stripped = strip_utf8_bom(virtual_source);
    let disk_index = index_entity_library(disk_stripped);
    let virtual_index = index_entity_library(virtual_stripped);

    let disk_uids: HashSet<String> = disk_index
        .entries
        .iter()
        .filter_map(|entry| entry.uid.as_ref())
        .map(|uid| normalize_spaced_hex(uid.value.trim()))
        .collect();

    virtual_index
        .entries
        .iter()
        .filter_map(|entry| {
            let uid = entry.uid.as_ref()?;
            let key = normalize_spaced_hex(uid.value.trim());
            if disk_uids.contains(&key) {
                return None;
            }
            Some(virtual_stripped[entry.block_start..entry.block_end].to_string())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::path::PathBuf;

    const SINGLE_ENTITY_REFERENCE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
  <EntityReference UID="9F BD 06 81">
    <Entity hidName="Weapons.Pistols.P9mm" disEntityId="E9 05">
      <Components />
    </Entity>
  </EntityReference>
</EntityLibrary>
"#;

    const INVALID_SOURCE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<object name="libobj">
  <field name="text_hidName" type="String">Pistol.P9mm</field>
</object>
"#;

    const TWO_ENTITY_REFERENCE_SOURCE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
  <EntityReference UID="9F BD 06 81">
    <Entity hidName="Weapons.Pistols.P9mm" disEntityId="E9 05">
      <Components />
    </Entity>
  </EntityReference>
  <EntityReference UID="52 E7 7D 05">
    <Entity hidName="Weapons.Pistols.G19" disEntityId="E9 7D">
      <Components />
    </Entity>
  </EntityReference>
</EntityLibrary>
"#;

    const TEST_DEPLOAD_SOURCE: &str = r#"<?xml version="1.0" encoding="utf-8" standalone="yes"?>
<root>
  <CBinaryResourceContainer ID="__Unknown\8106BD9F">
    <CPhysResource ID="__Unknown\39019A94" />
    <CGeometryResource ID="__Unknown\38D29E40" />
    <CSkeletonResource ID="__Unknown\EA508500" />
  </CBinaryResourceContainer>
  <CBinaryResourceContainer ID="__Unknown\057DE752">
    <CPhysResource ID="__Unknown\39019A94" />
    <CGeometryResource ID="__Unknown\982AF9A6" />
  </CBinaryResourceContainer>
</root>
"#;

    fn temp_workspace(label: &str) -> PathBuf {
        use std::time::{SystemTime, UNIX_EPOCH};

        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        let path = std::env::current_dir()
            .expect("current dir")
            .join("target")
            .join("entity-template-tests")
            .join(format!("{label}-{}-{unique}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create test workspace");
        path
    }

    #[test]
    fn extract_hid_name_prefix_returns_category_prefix() {
        assert_eq!(
            extract_hid_name_prefix("Weapons.Pistols.P9mm").as_deref(),
            Some("Weapons.Pistols")
        );
        assert_eq!(
            extract_hid_name_prefix("Weapons.SniperRifles.SVD").as_deref(),
            Some("Weapons.SniperRifles")
        );
        assert_eq!(extract_hid_name_prefix("Weapons"), None);
        assert_eq!(extract_hid_name_prefix(""), None);
    }

    #[test]
    fn map_entry_preserves_optional_fields() {
        let index = index_entity_library(SINGLE_ENTITY_REFERENCE);
        let template = map_entry_to_template(index.entries[0].clone());

        assert_eq!(template.template_id, "entity:0");
        assert_eq!(template.hid_name.as_deref(), Some("Weapons.Pistols.P9mm"));
        assert_eq!(template.uid.as_deref(), Some("9F BD 06 81"));
        assert_eq!(template.dis_entity_id.as_deref(), Some("E9 05"));
        assert_eq!(template.hid_name_prefix.as_deref(), Some("Weapons.Pistols"));
        assert!(template.weapon_weapon_player.is_none());
        assert!(template.interaction_pickup_items_item.is_none());
    }

    #[test]
    fn list_entity_templates_rejects_invalid_source() {
        let error = list_entity_templates_from_source(INVALID_SOURCE).unwrap_err();
        assert_eq!(error, INVALID_SOURCE_ERROR);
    }

    #[test]
    fn list_entity_templates_rejects_empty_source() {
        let error = list_entity_templates_from_source("   ").unwrap_err();
        assert_eq!(error, SOURCE_LOAD_ERROR);
    }

    #[test]
    fn list_entity_templates_returns_p9mm_metadata() {
        let templates = list_entity_templates().expect("embedded entity template source");
        let p9mm = templates
            .iter()
            .find(|template| template.hid_name.as_deref() == Some("Weapons.Pistols.P9mm"))
            .expect("P9mm template");

        assert_eq!(p9mm.uid.as_deref(), Some("9F BD 06 81"));
        assert_eq!(p9mm.dis_entity_id.as_deref(), Some("E9 05"));
        assert_eq!(p9mm.weapon_weapon_player.as_deref(), Some("83 0E 19 DB"));
        assert_eq!(
            p9mm.interaction_pickup_items_item.as_deref(),
            Some("4E E0 43 87")
        );
        assert_eq!(p9mm.hid_name_prefix.as_deref(), Some("Weapons.Pistols"));
    }

    #[test]
    fn list_entity_templates_returns_many_unique_ids() {
        let templates = list_entity_templates().expect("embedded entity template source");
        assert!(templates.len() >= 85);

        let template_ids: HashSet<&str> = templates
            .iter()
            .map(|template| template.template_id.as_str())
            .collect();
        assert_eq!(template_ids.len(), templates.len());

        for template in &templates {
            assert!(template.template_id.starts_with("entity:"));
        }
    }

    #[test]
    fn build_workspace_entity_library_xml_indents_single_block() {
        let block = r#"<EntityReference UID="9F BD 06 81">
    <Entity hidName="Weapons.Pistols.P9mm" disEntityId="E9 05">
      <Components />
    </Entity>
  </EntityReference>"#
            .to_string();
        let content = build_workspace_entity_library_xml(&[block]);

        assert!(
            content.starts_with("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<EntityLibrary>\n")
        );
        assert!(content.ends_with("</EntityLibrary>\n"));
        assert!(content.contains("<EntityLibrary>\n\t<EntityReference"));
        assert!(!content.contains("<EntityLibrary>\n<EntityReference"));
    }

    #[test]
    fn normalize_entity_reference_block_preserves_inner_levels() {
        let block = "<EntityReference\n\t\tUID=\"B5 C2 AB D7\">\n\t\t<Entity\n\t\t\thidName=\"Weapons.SniperRifles.SVD\"\n\t\t\tdisEntityId=\"B4 05\">\n\t\t\t<Components />\n\t\t</Entity>\n\t</EntityReference>";
        let normalized =
            normalize_entity_reference_block_for_library(block, ENTITY_LIBRARY_CHILD_INDENT);

        assert!(normalized.starts_with("\t<EntityReference\n\t\tUID="));
        assert!(normalized.contains("\n\t\t<Entity\n"));
        assert!(normalized.contains("\n\t\t\thidName=\"Weapons.SniperRifles.SVD\""));
        assert!(
            !normalized.contains("\n\t\t\tUID="),
            "UID line must not be indented one level too deep"
        );
    }

    #[test]
    fn normalize_entity_reference_block_closing_tags_match_opening() {
        let block = "<EntityReference\n\t\tUID=\"B5 C2 AB D7\">\n\t\t<Entity\n\t\t\thidName=\"Weapons.SniperRifles.SVD\"\n\t\t\tdisEntityId=\"B4 05\">\n\t\t\t<Components />\n\t\t</Entity>\n\t</EntityReference>";
        let normalized =
            normalize_entity_reference_block_for_library(block, ENTITY_LIBRARY_CHILD_INDENT);

        assert!(normalized.contains("\n\t\t<Entity\n"));
        assert!(normalized.contains("\n\t\t</Entity>\n"));
        assert!(normalized.starts_with("\t<EntityReference"));
        assert!(normalized.ends_with("\n\t</EntityReference>"));
    }

    #[test]
    fn embedded_template_block_has_consistent_inner_indent() {
        let index = index_entity_library(TWO_ENTITY_REFERENCE_SOURCE);
        let source = strip_utf8_bom(TWO_ENTITY_REFERENCE_SOURCE);
        let block = source[index.entries[0].block_start..index.entries[0].block_end].to_string();
        let content = build_workspace_entity_library_xml(&[block]);

        assert!(content.contains("<EntityLibrary>\n\t<EntityReference"));
        assert!(
            !content.contains("\n\t\t\tUID="),
            "UID must be exactly one level deeper than EntityReference, not two extra tabs"
        );

        let validations = validate_entity_library(&content, "libraries/Weapons.xml");
        assert!(validations
            .iter()
            .all(|message| !matches!(message.severity, ValidationSeverity::Error)));
    }

    #[test]
    fn build_workspace_entity_library_xml_indents_multiple_blocks() {
        let block_a = r#"<EntityReference UID="9F BD 06 81">
    <Entity hidName="Weapons.Pistols.P9mm" disEntityId="E9 05" />
  </EntityReference>"#
            .to_string();
        let block_b = r#"<EntityReference UID="52 E7 7D 05">
    <Entity hidName="Weapons.Pistols.G19" disEntityId="E9 7D" />
  </EntityReference>"#
            .to_string();
        let content = build_workspace_entity_library_xml(&[block_a, block_b]);

        assert!(content.contains("\t<EntityReference UID=\"9F BD 06 81\">"));
        assert!(content.contains("\t<EntityReference UID=\"52 E7 7D 05\">"));
        assert!(content.contains("</EntityReference>\n\n\t<EntityReference"));
    }

    #[test]
    fn build_workspace_entity_library_xml_entity_reference_not_at_line_start() {
        let index = index_entity_library(TWO_ENTITY_REFERENCE_SOURCE);
        let source = strip_utf8_bom(TWO_ENTITY_REFERENCE_SOURCE);
        let block = source[index.entries[0].block_start..index.entries[0].block_end].to_string();
        let content = build_workspace_entity_library_xml(&[block]);

        assert!(
            !content.contains("<EntityLibrary>\n<EntityReference"),
            "EntityReference must not appear at line start directly under EntityLibrary"
        );
    }

    #[test]
    fn create_workspace_entity_library_rejects_empty_selection() {
        let workspace = temp_workspace("empty-selection");
        let error = create_workspace_entity_library_from_templates_with_source(
            &workspace,
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .unwrap_err();
        assert_eq!(error, EMPTY_SELECTION_ERROR);
        assert!(!workspace.join(WORKSPACE_WEAPONS_RELATIVE_PATH).exists());
        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn create_workspace_entity_library_rejects_unknown_template_id() {
        let workspace = temp_workspace("unknown-template");
        let error = create_workspace_entity_library_from_templates_with_source(
            &workspace,
            &["entity:not-a-number".to_string()],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .unwrap_err();
        assert!(error.contains("unknown template id"));
        assert!(!workspace.join(WORKSPACE_WEAPONS_RELATIVE_PATH).exists());
        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn create_workspace_entity_library_rejects_out_of_range_template_id() {
        let workspace = temp_workspace("out-of-range");
        let error = create_workspace_entity_library_from_templates_with_source(
            &workspace,
            &["entity:999999".to_string()],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .unwrap_err();
        assert!(error.contains("unknown template id"));
        assert!(!workspace.join(WORKSPACE_WEAPONS_RELATIVE_PATH).exists());
        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn create_workspace_entity_library_creates_single_template_file() {
        let workspace = temp_workspace("single-template");
        let report = create_workspace_entity_library_from_templates_with_source(
            &workspace,
            &["entity:0".to_string()],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("create workspace entity library");

        let created_path = workspace.join(WORKSPACE_WEAPONS_RELATIVE_PATH);
        assert!(created_path.exists());
        assert_eq!(report.entity_count, 1);
        assert_eq!(report.template_ids, vec!["entity:0".to_string()]);

        let content = fs::read_to_string(&created_path).expect("read created file");
        assert!(content.contains("<EntityLibrary>"));
        assert!(content.contains("Weapons.Pistols.P9mm"));
        assert!(!content.contains("Weapons.Pistols.G19"));
        assert_eq!(content.matches("<EntityReference").count(), 1);
        assert!(content.len() < TWO_ENTITY_REFERENCE_SOURCE.len());
        assert!(
            content.contains("<EntityLibrary>\n\t<EntityReference"),
            "EntityReference should be indented inside EntityLibrary"
        );
        assert!(
            !content.contains("<EntityLibrary>\n<EntityReference"),
            "EntityReference must not start at column 0 after EntityLibrary"
        );

        let validations = validate_entity_library(&content, &report.created_file_path);
        assert!(validations
            .iter()
            .all(|message| !matches!(message.severity, ValidationSeverity::Error)));

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn create_workspace_entity_library_creates_multiple_template_file() {
        let workspace = temp_workspace("multiple-templates");
        let report = create_workspace_entity_library_from_templates_with_source(
            &workspace,
            &["entity:0".to_string(), "entity:1".to_string()],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("create workspace entity library");

        let content = fs::read_to_string(workspace.join(WORKSPACE_WEAPONS_RELATIVE_PATH))
            .expect("read created file");
        assert_eq!(content.matches("<EntityReference").count(), 2);
        assert!(content.contains("Weapons.Pistols.P9mm"));
        assert!(content.contains("Weapons.Pistols.G19"));
        assert_eq!(report.entity_count, 2);
        assert_eq!(
            report.template_ids,
            vec!["entity:0".to_string(), "entity:1".to_string()]
        );
        assert!(
            content.contains("</EntityReference>\n\n\t<EntityReference"),
            "multiple EntityReferences should be separated by a blank line and indented"
        );
        assert!(
            !content.contains("<EntityLibrary>\n<EntityReference"),
            "EntityReference must not start at column 0 after EntityLibrary"
        );

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn create_workspace_entity_library_blocks_when_file_exists() {
        let workspace = temp_workspace("file-exists");
        let libraries_dir = workspace.join("libraries");
        fs::create_dir_all(&libraries_dir).expect("libraries dir");
        let existing_path = libraries_dir.join("Weapons.xml");
        fs::write(&existing_path, "<EntityLibrary></EntityLibrary>").expect("write existing file");

        let error = create_workspace_entity_library_from_templates_with_source(
            &workspace,
            &["entity:0".to_string()],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .unwrap_err();
        assert!(error.contains(WORKSPACE_WEAPONS_RELATIVE_PATH));

        let existing_content = fs::read_to_string(existing_path).expect("read existing file");
        assert_eq!(existing_content, "<EntityLibrary></EntityLibrary>");

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn create_workspace_entity_library_prepares_depload_patches_when_depload_exists() {
        let workspace = temp_workspace("create-with-existing-depload");
        write_workspace_depload(
            &workspace,
            r#"<?xml version="1.0" encoding="utf-8" standalone="yes"?>
<root>
  <CBinaryResourceContainer ID="__Unknown\057DE752">
    <CPhysResource ID="__Unknown\39019A94" />
  </CBinaryResourceContainer>
</root>"#,
        );

        let report = create_workspace_entity_library_from_templates_with_source(
            &workspace,
            &["entity:0".to_string()],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("create workspace entity library");

        assert!(workspace.join(WORKSPACE_WEAPONS_RELATIVE_PATH).exists());
        assert!(workspace_depload_path(&workspace).exists());
        assert!(report.created_depload_path.is_none());
        assert_eq!(report.depload_patches.len(), 1);
        assert!(report
            .depload_patches[0]
            .new_text
            .contains("__Unknown\\8106BD9F"));
        assert_eq!(report.depload_statuses.len(), 1);
        assert_eq!(report.depload_statuses[0].status, "inserted");

        let depload_on_disk =
            fs::read_to_string(workspace_depload_path(&workspace)).expect("read depload");
        assert!(!depload_on_disk.contains("__Unknown\\8106BD9F"));

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn create_workspace_entity_library_skips_existing_depload_container_when_depload_exists() {
        let workspace = temp_workspace("create-skip-existing-depload");
        write_workspace_depload(&workspace, TEST_DEPLOAD_SOURCE);

        let report = create_workspace_entity_library_from_templates_with_source(
            &workspace,
            &["entity:0".to_string()],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("create workspace entity library");

        assert!(report.created_depload_path.is_none());
        assert!(report.depload_patches.is_empty());
        assert_eq!(report.depload_statuses.len(), 1);
        assert_eq!(report.depload_statuses[0].status, "already_present");

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn create_workspace_entity_library_prepares_multiple_depload_patches_when_depload_exists() {
        let workspace = temp_workspace("create-multiple-depload-patches");
        write_workspace_depload(
            &workspace,
            r#"<?xml version="1.0" encoding="utf-8" standalone="yes"?>
<root>
  <CBinaryResourceContainer ID="__Unknown\99999999">
    <CPhysResource ID="__Unknown\39019A94" />
  </CBinaryResourceContainer>
</root>"#,
        );

        let report = create_workspace_entity_library_from_templates_with_source(
            &workspace,
            &["entity:0".to_string(), "entity:1".to_string()],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("create workspace entity library");

        assert_eq!(report.entity_count, 2);
        assert!(report.created_depload_path.is_none());
        assert_eq!(report.depload_patches.len(), 1);
        assert!(report
            .depload_patches[0]
            .new_text
            .contains("__Unknown\\8106BD9F"));
        assert!(report
            .depload_patches[0]
            .new_text
            .contains("__Unknown\\057DE752"));
        assert_eq!(report.depload_statuses.len(), 2);
        assert!(report
            .depload_statuses
            .iter()
            .all(|status| status.status == "inserted"));

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn create_workspace_entity_library_creates_libraries_directory() {
        let workspace = temp_workspace("create-libraries-dir");
        assert!(!workspace.join("libraries").exists());

        create_workspace_entity_library_from_templates_with_source(
            &workspace,
            &["entity:0".to_string()],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("create workspace entity library");

        assert!(workspace.join("libraries").is_dir());
        assert!(workspace.join(WORKSPACE_WEAPONS_RELATIVE_PATH).is_file());

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn extract_template_blocks_handles_utf8_bom_source() {
        let source = format!("\u{FEFF}{TWO_ENTITY_REFERENCE_SOURCE}");
        let index = index_entity_library(&source);
        let blocks = extract_template_blocks(&source, &index.entries, &["entity:0".to_string()])
            .expect("extract template block");

        assert_eq!(blocks.len(), 1);
        assert!(blocks[0].starts_with("<EntityReference"));
        assert!(blocks[0].contains("</EntityReference>"));
        assert!(blocks[0].contains("Weapons.Pistols.P9mm"));
    }

    fn p9mm_template_id() -> String {
        list_entity_templates()
            .expect("embedded entity template source")
            .into_iter()
            .find(|template| template.hid_name.as_deref() == Some("Weapons.Pistols.P9mm"))
            .expect("P9mm template")
            .template_id
    }

    #[test]
    fn embedded_p9mm_extracted_block_indexes_in_workspace_wrapper() {
        let source = strip_utf8_bom(ENTITY_TEMPLATE_SOURCE_XML);
        let index = index_entity_library(source);
        let p9mm = index
            .entries
            .iter()
            .find(|entry| {
                entry
                    .entity_hid_name
                    .as_ref()
                    .is_some_and(|span| span.value == "Weapons.Pistols.P9mm")
            })
            .expect("P9mm template");

        let block = &source[p9mm.block_start..p9mm.block_end];
        assert!(
            block.contains("</EntityReference>"),
            "extracted P9mm block should include closing tag"
        );

        let block_index = index_entity_library(block);
        assert_eq!(
            block_index.entity_count, 1,
            "standalone extracted block should index as one entity"
        );

        let content = build_workspace_entity_library_xml(&[block.to_string()]);
        let wrapped_index = index_entity_library(&content);
        assert_eq!(
            wrapped_index.entity_count, 1,
            "wrapped extracted block should index as one entity"
        );
    }

    #[test]
    fn embedded_p9mm_built_workspace_passes_validation() {
        let source = strip_utf8_bom(ENTITY_TEMPLATE_SOURCE_XML);
        let index = index_entity_library(source);
        let p9mm = index
            .entries
            .iter()
            .find(|entry| {
                entry
                    .entity_hid_name
                    .as_ref()
                    .is_some_and(|span| span.value == "Weapons.Pistols.P9mm")
            })
            .expect("P9mm template");

        let block = source[p9mm.block_start..p9mm.block_end].to_string();
        let content = build_workspace_entity_library_xml(&[block]);
        let validation_errors = validate_entity_library(&content, "libraries/Weapons.xml")
            .into_iter()
            .filter(|message| matches!(message.severity, ValidationSeverity::Error))
            .map(|message| message.message)
            .collect::<Vec<_>>();
        assert!(
            validation_errors.is_empty(),
            "unexpected validation errors: {validation_errors:?}"
        );
    }

    #[test]
    fn create_workspace_entity_library_from_embedded_p9mm_template() {
        let workspace = temp_workspace("embedded-p9mm-create");
        let template_id = p9mm_template_id();
        let report =
            create_workspace_entity_library_from_templates(&workspace, &[template_id.clone()])
                .expect("create workspace entity library from embedded source");

        let content = fs::read_to_string(workspace.join(WORKSPACE_WEAPONS_RELATIVE_PATH))
            .expect("read created file");
        assert!(content.contains("Weapons.Pistols.P9mm"));
        assert_eq!(report.entity_count, 1);
        assert!(content.len() < ENTITY_TEMPLATE_SOURCE_XML.len());
        assert!(
            content.contains("<EntityLibrary>\n\t<EntityReference"),
            "embedded P9mm workspace file should indent EntityReference inside EntityLibrary"
        );

        let _ = fs::remove_dir_all(workspace);
    }

    fn write_workspace_entity_library(workspace: &Path, content: &str) -> PathBuf {
        let libraries_dir = workspace.join("libraries");
        fs::create_dir_all(&libraries_dir).expect("libraries dir");
        let path = libraries_dir.join("Weapons.xml");
        fs::write(&path, content).expect("write workspace entity library");
        path
    }

    #[test]
    fn prepare_entity_template_insert_rejects_empty_selection() {
        let workspace = temp_workspace("prepare-empty-selection");
        let path = write_workspace_entity_library(&workspace, SINGLE_ENTITY_REFERENCE);
        let error =
            prepare_entity_template_insert_with_source(&path, &[], &[], &[], TWO_ENTITY_REFERENCE_SOURCE, TEST_DEPLOAD_SOURCE)
                .unwrap_err();
        assert_eq!(error, EMPTY_SELECTION_ERROR);
        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_entity_template_insert_rejects_invalid_workspace_file() {
        let workspace = temp_workspace("prepare-invalid-workspace");
        let path = workspace.join("invalid.xml");
        fs::write(&path, INVALID_SOURCE).expect("write invalid file");
        let error = prepare_entity_template_insert_with_source(
            &path,
            &["entity:1".to_string()],
            &[],
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .unwrap_err();
        assert!(error.contains(INVALID_WORKSPACE_ENTITY_LIBRARY_ERROR));
        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_entity_template_insert_appends_single_template() {
        let workspace = temp_workspace("prepare-single-append");
        let path = write_workspace_entity_library(&workspace, SINGLE_ENTITY_REFERENCE);
        let report = prepare_entity_template_insert_with_source(
            &path,
            &["entity:1".to_string()],
            &[],
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("prepare append");

        assert!(!report.blocked);
        assert_eq!(report.patches.len(), 1);
        assert_eq!(report.template_ids, vec!["entity:1".to_string()]);

        let original = fs::read_to_string(&path).expect("read original");
        let patched = apply_patches(&original, &report.patches).expect("apply patches");
        assert!(patched.contains("Weapons.Pistols.P9mm"));
        assert!(patched.contains("Weapons.Pistols.G19"));
        assert_eq!(patched.matches("<EntityReference").count(), 2);
        assert!(patched.contains("</EntityReference>"));
        assert!(!patched.contains("</EntityReference></EntityLibrary>"));
        assert!(patched.contains("<EntityReference UID=\"52 E7 7D 05\">"));

        let validations = validate_entity_library(&patched, "libraries/Weapons.xml");
        assert!(validations
            .iter()
            .all(|message| !matches!(message.severity, ValidationSeverity::Error)));

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_entity_template_insert_appends_multiple_templates() {
        let workspace = temp_workspace("prepare-multiple-append");
        let path = write_workspace_entity_library(&workspace, SINGLE_ENTITY_REFERENCE);
        let report = prepare_entity_template_insert_with_source(
            &path,
            &["entity:1".to_string(), "entity:1".to_string()],
            &[],
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("prepare append");

        assert!(!report.blocked);
        assert_eq!(report.patches.len(), 1);
        assert_eq!(report.template_ids, vec!["entity:1".to_string()]);

        let original = fs::read_to_string(&path).expect("read original");
        let patched = apply_patches(&original, &report.patches).expect("apply patches");
        assert_eq!(patched.matches("<EntityReference").count(), 2);

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_entity_template_insert_preserves_existing_indent() {
        let workspace = temp_workspace("prepare-indent");
        let path = write_workspace_entity_library(&workspace, SINGLE_ENTITY_REFERENCE);
        let report = prepare_entity_template_insert_with_source(
            &path,
            &["entity:1".to_string()],
            &[],
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("prepare append");

        let original = fs::read_to_string(&path).expect("read original");
        let patched = apply_patches(&original, &report.patches).expect("apply patches");
        assert!(patched.contains("\n  <EntityReference UID=\"52 E7 7D 05\">"));
        assert!(!patched.contains("\n<EntityReference UID=\"52 E7 7D 05\">"));

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_entity_template_insert_blocks_duplicate_uid() {
        let workspace = temp_workspace("prepare-dup-uid");
        let path = write_workspace_entity_library(&workspace, SINGLE_ENTITY_REFERENCE);
        let report = prepare_entity_template_insert_with_source(
            &path,
            &["entity:0".to_string()],
            &[],
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("prepare append");

        assert!(report.blocked);
        assert!(report.patches.is_empty());
        assert!(report.message.contains("UID already exists"));
        assert!(report.message.contains("9F BD 06 81"));

        let original = fs::read_to_string(&path).expect("read original");
        assert_eq!(original, SINGLE_ENTITY_REFERENCE);

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_entity_template_insert_blocks_duplicate_hid_name() {
        let workspace = temp_workspace("prepare-dup-hidname");
        let content = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
  <EntityReference UID="AA BB CC DD">
    <Entity hidName="Weapons.Pistols.G19" disEntityId="E9 7D">
      <Components />
    </Entity>
  </EntityReference>
</EntityLibrary>
"#;
        let path = write_workspace_entity_library(&workspace, content);
        let report = prepare_entity_template_insert_with_source(
            &path,
            &["entity:1".to_string()],
            &[],
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("prepare append");

        assert!(report.blocked);
        assert!(report.patches.is_empty());
        assert!(report.message.contains("hidName already exists"));
        assert!(report.message.contains("Weapons.Pistols.G19"));

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_entity_template_insert_blocks_duplicate_dis_entity_id() {
        let workspace = temp_workspace("prepare-dup-dis");
        let content = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
  <EntityReference UID="AA BB CC DD">
    <Entity hidName="Weapons.Pistols.Custom" disEntityId="E9 7D">
      <Components />
    </Entity>
  </EntityReference>
</EntityLibrary>
"#;
        let path = write_workspace_entity_library(&workspace, content);
        let report = prepare_entity_template_insert_with_source(
            &path,
            &["entity:1".to_string()],
            &[],
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("prepare append");

        assert!(report.blocked);
        assert!(report.patches.is_empty());
        assert!(report.message.contains("disEntityId already exists"));
        assert!(report.message.contains("E9 7D"));

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_entity_template_insert_closing_tag_on_own_line() {
        let workspace = temp_workspace("prepare-close-tag-own-line");
        let path = write_workspace_entity_library(&workspace, SINGLE_ENTITY_REFERENCE);
        let report = prepare_entity_template_insert_with_source(
            &path,
            &["entity:1".to_string()],
            &[],
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("prepare append");

        let original = fs::read_to_string(&path).expect("read original");
        let patched = apply_patches(&original, &report.patches).expect("apply patches");
        assert!(!patched.contains("</EntityReference></EntityLibrary>"));

        let close_idx = patched
            .rfind(ENTITY_LIBRARY_CLOSE_TAG)
            .expect("closing tag");
        assert_eq!(
            patched.as_bytes().get(close_idx.wrapping_sub(1)),
            Some(&b'\n'),
            "character before </EntityLibrary> must be newline"
        );

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_entity_template_insert_handles_same_line_close_tag() {
        let workspace = temp_workspace("prepare-same-line-close");
        let content = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
  <EntityReference UID="9F BD 06 81">
    <Entity hidName="Weapons.Pistols.P9mm" disEntityId="E9 05">
      <Components />
    </Entity>
  </EntityReference></EntityLibrary>
"#;
        let path = write_workspace_entity_library(&workspace, content);
        let report = prepare_entity_template_insert_with_source(
            &path,
            &["entity:1".to_string()],
            &[],
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("prepare append");

        let original = fs::read_to_string(&path).expect("read original");
        let patched = apply_patches(&original, &report.patches).expect("apply patches");
        assert!(!patched.contains("</EntityReference></EntityLibrary>"));

        let close_idx = patched
            .rfind(ENTITY_LIBRARY_CLOSE_TAG)
            .expect("closing tag");
        assert_eq!(
            patched.as_bytes().get(close_idx.wrapping_sub(1)),
            Some(&b'\n'),
            "character before </EntityLibrary> must be newline"
        );

        let validations = validate_entity_library(&patched, "libraries/Weapons.xml");
        assert!(validations
            .iter()
            .all(|message| !matches!(message.severity, ValidationSeverity::Error)));

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_entity_template_insert_handles_utf8_bom_workspace() {
        let workspace = temp_workspace("prepare-bom-workspace");
        let path = write_workspace_entity_library(
            &workspace,
            &format!("\u{FEFF}{SINGLE_ENTITY_REFERENCE}"),
        );
        let report = prepare_entity_template_insert_with_source(
            &path,
            &["entity:1".to_string()],
            &[],
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("prepare append");

        assert!(!report.blocked);
        let original = fs::read_to_string(&path).expect("read original");
        let patched = apply_patches(&original, &report.patches).expect("apply patches");
        assert!(patched.contains("Weapons.Pistols.G19"));

        let _ = fs::remove_dir_all(workspace);
    }

    const EMPTY_ENTITY_LIBRARY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
</EntityLibrary>
"#;

    fn entity_attribute_patch(
        file_path: &str,
        source: &str,
        entry_index: usize,
        attribute: &str,
        new_value: &str,
    ) -> TextPatch {
        let index = index_entity_library(source);
        let entry = &index.entries[entry_index];
        let span = match attribute {
            "hidName" => entry
                .entity_hid_name
                .as_ref()
                .expect("hidName span"),
            "uid" => entry.uid.as_ref().expect("uid span"),
            "disEntityId" => entry.dis_entity_id.as_ref().expect("disEntityId span"),
            _ => panic!("unsupported attribute: {attribute}"),
        };
        TextPatch {
            file_path: file_path.to_string(),
            label: format!("EntityReference.{attribute}"),
            value_start: span.value_start,
            value_end: span.value_end,
            old_text: span.value.clone(),
            new_text: new_value.to_string(),
        }
    }

    #[test]
    fn prepare_entity_template_insert_accumulates_pending_inserts_without_save() {
        let workspace = temp_workspace("prepare-pending-accumulate");
        let path = write_workspace_entity_library(&workspace, EMPTY_ENTITY_LIBRARY);

        let first = prepare_entity_template_insert_with_source(
            &path,
            &["entity:0".to_string()],
            &[],
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("first prepare");
        assert!(!first.blocked);
        assert_eq!(first.patches.len(), 1);

        let pending = first.patches.clone();
        let second = prepare_entity_template_insert_with_source(
            &path,
            &["entity:1".to_string()],
            &pending,
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("second prepare");
        assert!(!second.blocked);
        assert_eq!(second.patches.len(), 1);

        let original = fs::read_to_string(&path).expect("read original");
        let patched = apply_patches(&original, &second.patches).expect("apply cumulative insert");
        assert!(patched.contains("Weapons.Pistols.P9mm"));
        assert!(patched.contains("Weapons.Pistols.G19"));
        assert_eq!(patched.matches("<EntityReference").count(), 2);
        assert!(!patched.contains("</EntityReference></EntityLibrary>"));

        let validations = validate_entity_library(&patched, "libraries/Weapons.xml");
        assert!(validations
            .iter()
            .all(|message| !matches!(message.severity, ValidationSeverity::Error)));

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_entity_template_insert_blocks_duplicate_from_pending_insert() {
        let workspace = temp_workspace("prepare-pending-dup-insert");
        let path = write_workspace_entity_library(&workspace, EMPTY_ENTITY_LIBRARY);

        let first = prepare_entity_template_insert_with_source(
            &path,
            &["entity:0".to_string()],
            &[],
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("first prepare");

        let report = prepare_entity_template_insert_with_source(
            &path,
            &["entity:0".to_string()],
            &first.patches,
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("duplicate prepare");

        assert!(report.blocked);
        assert!(report.patches.is_empty());
        assert!(report.message.contains("UID already exists"));
        assert!(report.message.contains("9F BD 06 81"));

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_entity_template_insert_blocks_duplicate_hid_name_from_pending_attribute() {
        let workspace = temp_workspace("prepare-pending-dup-hidname-attr");
        let path = write_workspace_entity_library(&workspace, SINGLE_ENTITY_REFERENCE);
        let file_path = path.to_string_lossy().to_string();
        let pending = vec![entity_attribute_patch(
            &file_path,
            SINGLE_ENTITY_REFERENCE,
            0,
            "hidName",
            "Weapons.Pistols.G19",
        )];

        let report = prepare_entity_template_insert_with_source(
            &path,
            &["entity:1".to_string()],
            &pending,
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("prepare append");

        assert!(report.blocked);
        assert!(report.patches.is_empty());
        assert!(report.message.contains("hidName already exists"));
        assert!(report.message.contains("Weapons.Pistols.G19"));

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_entity_template_insert_blocks_duplicate_uid_from_pending_attribute() {
        let workspace = temp_workspace("prepare-pending-dup-uid-attr");
        let path = write_workspace_entity_library(&workspace, SINGLE_ENTITY_REFERENCE);
        let file_path = path.to_string_lossy().to_string();
        let pending = vec![entity_attribute_patch(
            &file_path,
            SINGLE_ENTITY_REFERENCE,
            0,
            "uid",
            "52 E7 7D 05",
        )];

        let report = prepare_entity_template_insert_with_source(
            &path,
            &["entity:1".to_string()],
            &pending,
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("prepare append");

        assert!(report.blocked);
        assert!(report.patches.is_empty());
        assert!(report.message.contains("UID already exists"));
        assert!(report.message.contains("52 E7 7D 05"));

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_entity_template_insert_blocks_duplicate_dis_entity_id_from_pending_attribute() {
        let workspace = temp_workspace("prepare-pending-dup-dis-attr");
        let path = write_workspace_entity_library(&workspace, SINGLE_ENTITY_REFERENCE);
        let file_path = path.to_string_lossy().to_string();
        let pending = vec![entity_attribute_patch(
            &file_path,
            SINGLE_ENTITY_REFERENCE,
            0,
            "disEntityId",
            "E9 7D",
        )];

        let report = prepare_entity_template_insert_with_source(
            &path,
            &["entity:1".to_string()],
            &pending,
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("prepare append");

        assert!(report.blocked);
        assert!(report.patches.is_empty());
        assert!(report.message.contains("disEntityId already exists"));
        assert!(report.message.contains("E9 7D"));

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_entity_template_insert_pending_second_insert_keeps_closing_tag_on_own_line() {
        let workspace = temp_workspace("prepare-pending-second-close-tag");
        let path = write_workspace_entity_library(&workspace, EMPTY_ENTITY_LIBRARY);

        let first = prepare_entity_template_insert_with_source(
            &path,
            &["entity:0".to_string()],
            &[],
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("first prepare");

        let second = prepare_entity_template_insert_with_source(
            &path,
            &["entity:1".to_string()],
            &first.patches,
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("second prepare");

        let original = fs::read_to_string(&path).expect("read original");
        let patched = apply_patches(&original, &second.patches).expect("apply patches");
        assert!(!patched.contains("</EntityReference></EntityLibrary>"));
        assert!(second.patches[0].new_text.ends_with('\n'));

        let _ = fs::remove_dir_all(workspace);
    }

    fn write_workspace_depload(workspace: &Path, content: &str) {
        fs::write(workspace_depload_path(workspace), content).expect("write workspace depload");
    }

    #[test]
    fn prepare_entity_template_insert_appends_missing_depload_container() {
        let workspace = temp_workspace("prepare-append-depload");
        let path = write_workspace_entity_library(&workspace, EMPTY_ENTITY_LIBRARY);
        write_workspace_depload(
            &workspace,
            r#"<?xml version="1.0" encoding="utf-8" standalone="yes"?>
<root>
  <CBinaryResourceContainer ID="__Unknown\057DE752">
    <CPhysResource ID="__Unknown\39019A94" />
  </CBinaryResourceContainer>
</root>"#,
        );

        let report = prepare_entity_template_insert_with_source(
            &path,
            &["entity:0".to_string()],
            &[],
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("prepare");

        assert!(!report.blocked);
        assert_eq!(report.patches.len(), 1);
        assert_eq!(report.depload_patches.len(), 1);
        assert!(report
            .depload_patches[0]
            .new_text
            .contains("__Unknown\\8106BD9F"));

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_entity_template_insert_skips_existing_depload_container() {
        let workspace = temp_workspace("prepare-skip-existing-depload");
        let path = write_workspace_entity_library(&workspace, EMPTY_ENTITY_LIBRARY);
        write_workspace_depload(&workspace, TEST_DEPLOAD_SOURCE);

        let report = prepare_entity_template_insert_with_source(
            &path,
            &["entity:0".to_string()],
            &[],
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("prepare");

        assert!(!report.blocked);
        assert_eq!(report.patches.len(), 1);
        assert!(report.depload_patches.is_empty());

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_entity_template_insert_warns_on_missing_depload_reference() {
        let workspace = temp_workspace("prepare-missing-depload-reference");
        let path = write_workspace_entity_library(&workspace, EMPTY_ENTITY_LIBRARY);
        write_workspace_depload(
            &workspace,
            r#"<?xml version="1.0" encoding="utf-8" standalone="yes"?><root></root>"#,
        );

        let report = prepare_entity_template_insert_with_source(
            &path,
            &["entity:0".to_string()],
            &[],
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            r#"<?xml version="1.0" encoding="utf-8" standalone="yes"?><root></root>"#,
        )
        .expect("prepare");

        assert!(!report.blocked);
        assert_eq!(report.patches.len(), 1);
        assert!(report.depload_patches.is_empty());
        assert!(report.depload_message.as_ref().is_some_and(|msg| msg.contains("8106BD9F")));

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_entity_template_insert_pending_depload_container_blocks_duplicate() {
        let workspace = temp_workspace("prepare-pending-depload-container");
        let path = write_workspace_entity_library(&workspace, EMPTY_ENTITY_LIBRARY);
        write_workspace_depload(
            &workspace,
            r#"<?xml version="1.0" encoding="utf-8" standalone="yes"?><root></root>"#,
        );

        let first = prepare_entity_template_insert_with_source(
            &path,
            &["entity:0".to_string()],
            &[],
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("first prepare");
        assert_eq!(first.depload_patches.len(), 1);

        let second = prepare_entity_template_insert_with_source(
            &path,
            &["entity:1".to_string()],
            &first.patches,
            &first.depload_patches,
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("second prepare");

        assert!(!second.blocked);
        assert_eq!(second.depload_patches.len(), 1);
        assert!(second
            .depload_patches[0]
            .new_text
            .contains("__Unknown\\8106BD9F"));
        assert!(second
            .depload_patches[0]
            .new_text
            .contains("__Unknown\\057DE752"));

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_entity_template_insert_accumulates_depload_without_save() {
        let workspace = temp_workspace("prepare-accumulate-depload");
        let path = write_workspace_entity_library(&workspace, EMPTY_ENTITY_LIBRARY);
        write_workspace_depload(
            &workspace,
            r#"<?xml version="1.0" encoding="utf-8" standalone="yes"?><root></root>"#,
        );

        let first = prepare_entity_template_insert_with_source(
            &path,
            &["entity:0".to_string()],
            &[],
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("first prepare");
        assert_eq!(first.depload_patches.len(), 1);

        let second = prepare_entity_template_insert_with_source(
            &path,
            &["entity:1".to_string()],
            &first.patches,
            &first.depload_patches,
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("second prepare");

        assert!(!second.blocked);
        assert_eq!(second.depload_patches.len(), 1);
        assert!(second
            .depload_patches[0]
            .new_text
            .contains("__Unknown\\8106BD9F"));
        assert!(second
            .depload_patches[0]
            .new_text
            .contains("__Unknown\\057DE752"));
        assert_eq!(
            second
                .depload_statuses
                .iter()
                .find(|status| status.template_id == "entity:1")
                .map(|status| status.status.as_str()),
            Some("inserted")
        );

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_entity_template_insert_depload_status_already_present() {
        let workspace = temp_workspace("prepare-depload-already-present");
        let path = write_workspace_entity_library(&workspace, EMPTY_ENTITY_LIBRARY);
        write_workspace_depload(&workspace, TEST_DEPLOAD_SOURCE);

        let report = prepare_entity_template_insert_with_source(
            &path,
            &["entity:0".to_string()],
            &[],
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("prepare");

        assert_eq!(
            report
                .depload_statuses
                .iter()
                .find(|status| status.template_id == "entity:0")
                .map(|status| status.status.as_str()),
            Some("already_present")
        );
        assert!(report.depload_patches.is_empty());

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_entity_template_insert_three_templates_mixed_depload() {
        let workspace = temp_workspace("prepare-three-mixed-depload");
        let path = write_workspace_entity_library(&workspace, EMPTY_ENTITY_LIBRARY);
        write_workspace_depload(
            &workspace,
            r#"<?xml version="1.0" encoding="utf-8" standalone="yes"?>
<root>
  <CBinaryResourceContainer ID="__Unknown\8106BD9F">
    <CPhysResource ID="__Unknown\39019A94" />
  </CBinaryResourceContainer>
</root>"#,
        );

        let report = prepare_entity_template_insert_with_source(
            &path,
            &[
                "entity:0".to_string(),
                "entity:1".to_string(),
            ],
            &[],
            &[],
            TWO_ENTITY_REFERENCE_SOURCE,
            TEST_DEPLOAD_SOURCE,
        )
        .expect("prepare");

        assert!(!report.blocked);
        assert_eq!(report.depload_patches.len(), 1);
        assert!(report.depload_patches[0].new_text.contains("__Unknown\\057DE752"));
        assert!(!report.depload_patches[0].new_text.contains("__Unknown\\8106BD9F"));
        assert_eq!(
            report
                .depload_statuses
                .iter()
                .find(|status| status.template_id == "entity:0")
                .map(|status| status.status.as_str()),
            Some("already_present")
        );
        assert_eq!(
            report
                .depload_statuses
                .iter()
                .find(|status| status.template_id == "entity:1")
                .map(|status| status.status.as_str()),
            Some("inserted")
        );

        let _ = fs::remove_dir_all(workspace);
    }
}
