use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use crate::entity_depload_format::{
    format_depload_unknown_id, spaced_bytes_to_depload_id, spaced_uid_to_depload_id,
};
use crate::entity_library::strip_utf8_bom;
use crate::hash::hash_soundbinary_spk_path;
use crate::models::{
    DepLoadChildResource, DepLoadContainerEntry, DeploadContainerInsertResult, DepLoadIndex,
    EntityReferenceEntry, PrepareEntityDepLoadSyncReport, TextPatch,
};
use crate::patcher::apply_patches;

include!(concat!(env!("OUT_DIR"), "/entity_depload_source.rs"));

pub fn reference_source_xml() -> &'static str {
    ENTITY_DEPLOAD_SOURCE_XML
}

pub const WORKSPACE_DEPLOAD_RELATIVE_PATH: &str = "windy_city_depload.dat.converted.xml";
const DEPLOAD_ROOT_CLOSE_TAG: &str = "</root>";
const CONTAINER_OPEN_PREFIX: &str = "<CBinaryResourceContainer";
const DEPLOAD_ROOT_CHILD_INDENT: &str = "  ";

pub fn index_entity_depload(source: &str) -> DepLoadIndex {
    let source = strip_utf8_bom(source);
    let containers = index_binary_resource_containers(source)
        .into_iter()
        .map(|raw| {
            let child_resources = parse_child_resources(source, raw.block_start, raw.block_end);
            DepLoadContainerEntry {
                container_id: raw.container_id,
                id_value_start: raw.id_value_start,
                id_value_end: raw.id_value_end,
                block_start: raw.block_start,
                block_end: raw.block_end,
                child_resources,
            }
        })
        .collect::<Vec<_>>();
    let container_count = containers.len();
    DepLoadIndex {
        container_count,
        containers,
    }
}

pub fn find_container_by_depload_id<'a>(
    index: &'a DepLoadIndex,
    depload_id: &str,
) -> Option<&'a DepLoadContainerEntry> {
    let normalized = depload_id.trim().to_uppercase();
    index
        .containers
        .iter()
        .find(|entry| entry.container_id.eq_ignore_ascii_case(&normalized))
}

pub fn is_syncable_depload_attribute(attr_name: &str) -> bool {
    attr_name == "UID" || map_entity_attr_to_resource_type(attr_name).is_some()
}

fn resolve_sync_container<'a>(
    disk_index: &'a DepLoadIndex,
    virtual_index: &'a DepLoadIndex,
    depload_id: &str,
) -> Option<&'a DepLoadContainerEntry> {
    if let Some(entry) = find_container_by_depload_id(virtual_index, depload_id) {
        return Some(entry);
    }

    let disk_entry = find_container_by_depload_id(disk_index, depload_id)?;
    let block_start = disk_entry.block_start;
    virtual_index
        .containers
        .iter()
        .find(|entry| entry.block_start == block_start)
        .or(Some(disk_entry))
}

fn skipped_no_change_report() -> PrepareEntityDepLoadSyncReport {
    PrepareEntityDepLoadSyncReport {
        patches: Vec::new(),
        warnings: Vec::new(),
        skipped: true,
        blocking_error: None,
        no_mapping: false,
    }
}

fn no_mapping_report(attr_name: &str) -> PrepareEntityDepLoadSyncReport {
    let message = format!(
        "No Depload mapping for field {attr_name}; Depload was not changed."
    );
    PrepareEntityDepLoadSyncReport {
        patches: Vec::new(),
        warnings: vec![message],
        skipped: true,
        blocking_error: None,
        no_mapping: true,
    }
}

fn blocking_report(error: String, warnings: Vec<String>) -> PrepareEntityDepLoadSyncReport {
    PrepareEntityDepLoadSyncReport {
        patches: Vec::new(),
        warnings,
        skipped: true,
        blocking_error: Some(error),
        no_mapping: false,
    }
}

fn skipped_workspace_report(message: String) -> PrepareEntityDepLoadSyncReport {
    PrepareEntityDepLoadSyncReport {
        patches: Vec::new(),
        warnings: vec![message],
        skipped: true,
        blocking_error: None,
        no_mapping: false,
    }
}

fn success_report(patches: Vec<TextPatch>, warnings: Vec<String>) -> PrepareEntityDepLoadSyncReport {
    PrepareEntityDepLoadSyncReport {
        patches,
        warnings,
        skipped: false,
        blocking_error: None,
        no_mapping: false,
    }
}

fn span_explained_by_pending_patch(
    virtual_span: &str,
    value_start: usize,
    value_end: usize,
    pending: &[TextPatch],
) -> bool {
    pending.iter().any(|patch| {
        patch.value_start == value_start
            && patch.value_end == value_end
            && patch.new_text == virtual_span
    })
}

fn build_span_sync_report(
    file_path_display: String,
    label: String,
    disk_source: &str,
    virtual_source: &str,
    value_start: usize,
    value_end: usize,
    expected_old_unknown: &str,
    new_unknown: String,
    file_pending: &[TextPatch],
    span_error_label: &str,
) -> PrepareEntityDepLoadSyncReport {
    let virtual_span = if value_end <= virtual_source.len() && value_start <= value_end {
        &virtual_source[value_start..value_end]
    } else {
        return blocking_report(
            format!("{span_error_label}: virtual span out of bounds"),
            Vec::new(),
        );
    };

    let disk_span = if value_end <= disk_source.len() && value_start <= value_end {
        &disk_source[value_start..value_end]
    } else {
        ""
    };

    if virtual_span == new_unknown {
        return success_report(Vec::new(), Vec::new());
    }

    if virtual_span == expected_old_unknown
        || span_explained_by_pending_patch(virtual_span, value_start, value_end, file_pending)
    {
        return success_report(
            vec![TextPatch {
                file_path: file_path_display,
                label,
                value_start,
                value_end,
                old_text: if disk_span.is_empty() {
                    virtual_span.to_string()
                } else {
                    disk_span.to_string()
                },
                new_text: new_unknown,
            }],
            Vec::new(),
        );
    }

    blocking_report(
        format!("{span_error_label}: {virtual_span}"),
        Vec::new(),
    )
}

fn find_disk_container<'a>(
    disk_index: &'a DepLoadIndex,
    virtual_container: &DepLoadContainerEntry,
) -> Option<&'a DepLoadContainerEntry> {
    disk_index
        .containers
        .iter()
        .find(|entry| entry.block_start == virtual_container.block_start)
}

fn resolve_resource_child_for_sync<'a>(
    disk_container: &'a DepLoadContainerEntry,
    virtual_container: &'a DepLoadContainerEntry,
    resource_type: &str,
    old_resource_id: &str,
    new_resource_id: &str,
    virtual_source: &str,
    sound_sync_context: Option<(&str, &str, &str)>,
) -> Result<Option<(&'a DepLoadChildResource, &'a DepLoadChildResource)>, String> {
    let old_matches: Vec<usize> = disk_container
        .child_resources
        .iter()
        .enumerate()
        .filter(|(_, child)| {
            child.resource_type == resource_type
                && child
                    .resource_id
                    .eq_ignore_ascii_case(old_resource_id)
        })
        .map(|(index, _)| index)
        .collect();

    if old_matches.len() == 1 {
        let index = old_matches[0];
        return Ok(Some((
            &disk_container.child_resources[index],
            &virtual_container.child_resources[index],
        )));
    }

    if old_matches.len() > 1 {
        if resource_type == "CSoundResource" {
            if let Some((attr_name, old_spk_id, container_id)) = sound_sync_context {
                return Err(format!(
                    "Found {} CSoundResource entries matching old {attr_name} {old_spk_id} (hash {old_resource_id}) in container {container_id}.",
                    old_matches.len()
                ));
            }
        }
        return Err(format!(
            "Depload sync for {resource_type}: ambiguous matches for id {old_resource_id}."
        ));
    }

    let new_unknown = format_depload_unknown_id(new_resource_id);
    let new_matches: Vec<usize> = virtual_container
        .child_resources
        .iter()
        .enumerate()
        .filter(|(_, child)| {
            child.resource_type == resource_type
                && child
                    .resource_id
                    .eq_ignore_ascii_case(new_resource_id)
        })
        .map(|(index, _)| index)
        .collect();

    if new_matches.len() == 1 {
        let virtual_child = &virtual_container.child_resources[new_matches[0]];
        let virtual_span =
            &virtual_source[virtual_child.id_value_start..virtual_child.id_value_end];
        if virtual_span == new_unknown {
            return Ok(None);
        }
    }

    if resource_type == "CSoundResource" {
        if let Some((attr_name, old_spk_id, container_id)) = sound_sync_context {
            return Err(format!(
                "No CSoundResource matching old {attr_name} {old_spk_id} (hash {old_resource_id}) was found in container {container_id}."
            ));
        }
    }

    let type_matches: Vec<usize> = disk_container
        .child_resources
        .iter()
        .enumerate()
        .filter(|(_, child)| child.resource_type == resource_type)
        .map(|(index, _)| index)
        .collect();

    if type_matches.len() == 1 {
        let index = type_matches[0];
        if virtual_container.child_resources.len() > index {
            return Ok(Some((
                &disk_container.child_resources[index],
                &virtual_container.child_resources[index],
            )));
        }
    }

    Err(format!(
        "Depload sync for {resource_type}: {} unique matches (expected exactly 1).",
        type_matches.len()
    ))
}

pub fn extract_container_blocks_for_uids(
    source: &str,
    uids: &[String],
) -> Result<Vec<String>, String> {
    let index = index_entity_depload(source);
    let mut blocks = Vec::with_capacity(uids.len());
    for uid in uids {
        let depload_id = spaced_uid_to_depload_id(uid.trim()).ok_or_else(|| {
            format!("invalid EntityReference UID for depload extraction: {uid}")
        })?;
        let container = find_container_by_depload_id(&index, &depload_id).ok_or_else(|| {
            format!(
                "no CBinaryResourceContainer found for UID {uid} (depload id {depload_id})"
            )
        })?;
        blocks.push(source[container.block_start..container.block_end].to_string());
    }
    Ok(blocks)
}

pub fn extract_container_blocks_for_uids_from_reference(
    uids: &[String],
) -> Result<Vec<String>, String> {
    extract_container_blocks_for_uids(ENTITY_DEPLOAD_SOURCE_XML, uids)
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

pub fn normalize_depload_container_block_for_workspace(block: &str) -> String {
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
                return format!("{DEPLOAD_ROOT_CHILD_INDENT}{}", line.trim_start());
            }
            format!(
                "{DEPLOAD_ROOT_CHILD_INDENT}{}",
                strip_leading_whitespace(line, continuation_min)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn build_workspace_depload_xml(blocks: &[String]) -> String {
    let mut content = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"yes\"?>\n<root>\n",
    );
    for block in blocks {
        let normalized = normalize_depload_container_block_for_workspace(block);
        content.push_str(&normalized);
        if !normalized.ends_with('\n') {
            content.push('\n');
        }
    }
    content.push_str("</root>\n");
    content
}

pub fn create_workspace_depload_from_uids_with_source(
    depload_source: &str,
    uids: &[String],
) -> Result<String, String> {
    let blocks = extract_container_blocks_for_uids(depload_source, uids)?;
    Ok(build_workspace_depload_xml(&blocks))
}

pub fn create_workspace_depload_from_uids(uids: &[String]) -> Result<String, String> {
    create_workspace_depload_from_uids_with_source(ENTITY_DEPLOAD_SOURCE_XML, uids)
}

pub fn workspace_depload_path(workspace_root: &Path) -> std::path::PathBuf {
    workspace_root.join(WORKSPACE_DEPLOAD_RELATIVE_PATH)
}

pub fn resolve_workspace_root_for_entity_library(
    workspace_entity_path: &Path,
) -> Result<std::path::PathBuf, String> {
    let normalized = normalize_path(workspace_entity_path);
    let normalized = normalized.replace('\\', "/");
    if normalized.ends_with("libraries/Weapons.xml") {
        workspace_entity_path
            .parent()
            .and_then(|libraries| libraries.parent())
            .map(|root| root.to_path_buf())
            .ok_or_else(|| {
                format!(
                    "failed to resolve workspace root from entity library path: {}",
                    workspace_entity_path.display()
                )
            })
    } else {
        workspace_entity_path
            .parent()
            .map(|parent| parent.to_path_buf())
            .ok_or_else(|| {
                format!(
                    "failed to resolve workspace root from entity library path: {}",
                    workspace_entity_path.display()
                )
            })
    }
}

fn find_depload_append_position(source: &str) -> Result<usize, String> {
    source
        .rfind(DEPLOAD_ROOT_CLOSE_TAG)
        .ok_or_else(|| "failed to locate closing </root> tag in depload file".to_string())
}

fn depload_insert_separator(source: &str, insert_position: usize) -> String {
    let before = source[..insert_position].trim_end();
    if before.ends_with("<root>") || before.ends_with("<root>\n") {
        "\n".to_string()
    } else if before.ends_with('\n') {
        "\n".to_string()
    } else {
        "\n\n".to_string()
    }
}

pub fn is_entity_depload_insert_patch(patch: &TextPatch) -> bool {
    patch.value_start == patch.value_end
        && patch.old_text.is_empty()
        && patch
            .label
            .to_ascii_lowercase()
            .starts_with("insert depload container")
}

fn extract_virtual_depload_insert_blocks(disk_source: &str, virtual_source: &str) -> Vec<String> {
    let disk_stripped = strip_utf8_bom(disk_source);
    let virtual_stripped = strip_utf8_bom(virtual_source);
    let disk_index = index_entity_depload(disk_stripped);
    let virtual_index = index_entity_depload(virtual_stripped);

    let disk_ids: HashSet<String> = disk_index
        .containers
        .iter()
        .map(|entry| entry.container_id.to_uppercase())
        .collect();

    virtual_index
        .containers
        .iter()
        .filter(|entry| !disk_ids.contains(&entry.container_id.to_uppercase()))
        .map(|entry| virtual_stripped[entry.block_start..entry.block_end].to_string())
        .collect()
}

pub fn prepare_depload_container_inserts_with_source(
    workspace_depload_path: &Path,
    uids: &[String],
    pending_depload_patches: &[TextPatch],
    depload_source: &str,
) -> Result<(Vec<TextPatch>, Vec<DeploadContainerInsertResult>, Vec<String>), String> {
    if uids.is_empty() {
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    }

    let file_path_display = normalize_path(workspace_depload_path);
    let disk_source = if workspace_depload_path.exists() {
        fs::read_to_string(workspace_depload_path).map_err(|err| {
            format!(
                "failed to read workspace depload {}: {err}",
                workspace_depload_path.display()
            )
        })?
    } else {
        String::new()
    };

    let file_pending: Vec<TextPatch> = pending_depload_patches
        .iter()
        .filter(|patch| paths_refer_to_same_file(&patch.file_path, &file_path_display))
        .cloned()
        .collect();

    let validation_source = if disk_source.is_empty() && file_pending.is_empty() {
        String::new()
    } else if file_pending.is_empty() {
        disk_source.clone()
    } else if disk_source.is_empty() {
        apply_patches("", &file_pending).map_err(|err| {
            format!("failed to apply pending depload patches on empty file: {err}")
        })?
    } else {
        apply_patches(&disk_source, &file_pending).map_err(|err| {
            format!("failed to apply pending depload patches: {err}")
        })?
    };

    let disk_index = if disk_source.trim().is_empty() {
        DepLoadIndex {
            container_count: 0,
            containers: Vec::new(),
        }
    } else {
        index_entity_depload(&disk_source)
    };

    let virtual_index = if validation_source.trim().is_empty() {
        DepLoadIndex {
            container_count: 0,
            containers: Vec::new(),
        }
    } else {
        index_entity_depload(&validation_source)
    };

    let mut container_id_counts: HashMap<String, usize> = HashMap::new();
    for entry in &virtual_index.containers {
        *container_id_counts
            .entry(entry.container_id.to_uppercase())
            .or_insert(0) += 1;
    }
    if container_id_counts.values().any(|count| *count > 1) {
        return Err(
            "ambiguous workspace Depload container id; refusing unsafe container insert".to_string(),
        );
    }

    let disk_ids: HashSet<String> = disk_index
        .containers
        .iter()
        .map(|entry| entry.container_id.to_uppercase())
        .collect();
    let virtual_ids: HashSet<String> = virtual_index
        .containers
        .iter()
        .map(|entry| entry.container_id.to_uppercase())
        .collect();

    let mut new_blocks = Vec::new();
    let mut warnings = Vec::new();
    let mut uid_results = Vec::new();
    for uid in uids {
        let depload_id = spaced_uid_to_depload_id(uid.trim()).ok_or_else(|| {
            format!("invalid EntityReference UID for depload insert: {uid}")
        })?;
        let normalized_id = depload_id.to_uppercase();

        if disk_ids.contains(&normalized_id) {
            uid_results.push(DeploadContainerInsertResult {
                uid: uid.clone(),
                container_id: depload_id.clone(),
                status: "already_present".to_string(),
            });
            continue;
        }

        if virtual_ids.contains(&normalized_id) {
            uid_results.push(DeploadContainerInsertResult {
                uid: uid.clone(),
                container_id: depload_id.clone(),
                status: "already_pending".to_string(),
            });
            continue;
        }

        match extract_container_blocks_for_uids(depload_source, std::slice::from_ref(uid)) {
            Ok(blocks) => {
                new_blocks.extend(blocks);
                uid_results.push(DeploadContainerInsertResult {
                    uid: uid.clone(),
                    container_id: depload_id.clone(),
                    status: "inserted".to_string(),
                });
            }
            Err(message) => {
                uid_results.push(DeploadContainerInsertResult {
                    uid: uid.clone(),
                    container_id: depload_id.clone(),
                    status: "missing_reference".to_string(),
                });
                warnings.push(format!(
                    "No Depload reference container for entity UID {uid} (expected id {depload_id}): {message}"
                ));
            }
        }
    }

    let existing_virtual_blocks = if file_pending.is_empty() {
        Vec::new()
    } else {
        extract_virtual_depload_insert_blocks(&disk_source, &validation_source)
    };

    let mut all_blocks = existing_virtual_blocks;
    all_blocks.extend(
        new_blocks
            .iter()
            .map(|block| normalize_depload_container_block_for_workspace(block)),
    );

    if all_blocks.is_empty() {
        return Ok((Vec::new(), uid_results, warnings));
    }

    if validation_source.trim().is_empty() {
        let content = build_workspace_depload_xml(&all_blocks);
        return Ok((
            vec![TextPatch {
                file_path: file_path_display,
                label: format!("insert depload container(s) ({})", all_blocks.len()),
                value_start: 0,
                value_end: 0,
                old_text: String::new(),
                new_text: content,
            }],
            uid_results,
            warnings,
        ));
    }

    let insert_position = find_depload_append_position(&disk_source)?;
    let separator = depload_insert_separator(&disk_source, insert_position);
    let new_text = format!("{separator}{}\n", all_blocks.join("\n\n"));

    Ok((
        vec![TextPatch {
            file_path: file_path_display,
            label: format!("insert depload container(s) ({})", all_blocks.len()),
            value_start: insert_position,
            value_end: insert_position,
            old_text: String::new(),
            new_text,
        }],
        uid_results,
        warnings,
    ))
}

pub fn prepare_depload_container_inserts(
    workspace_depload_path: &Path,
    uids: &[String],
    pending_depload_patches: &[TextPatch],
) -> Result<Vec<TextPatch>, String> {
    prepare_depload_container_inserts_with_source(
        workspace_depload_path,
        uids,
        pending_depload_patches,
        ENTITY_DEPLOAD_SOURCE_XML,
    )
    .map(|(patches, _, _)| patches)
}

/// Phase 2 workspace depload sync: reads only the workspace companion file, never
/// `ENTITY_DEPLOAD_SOURCE_XML`. The new attribute value is never used as a lookup key.
pub fn prepare_entity_depload_sync(
    workspace_depload_path: &Path,
    entity_uid: &str,
    attr_name: &str,
    old_value: &str,
    new_value: &str,
    pending_depload_patches: &[TextPatch],
) -> PrepareEntityDepLoadSyncReport {
    let trimmed_new = new_value.trim();
    let trimmed_old = old_value.trim();
    let syncable = is_syncable_depload_attribute(attr_name);

    if trimmed_new == trimmed_old {
        return skipped_no_change_report();
    }

    if !syncable {
        return no_mapping_report(attr_name);
    }

    if !workspace_depload_path.exists() {
        return skipped_workspace_report(format!(
            "Workspace Depload is missing ({}); Depload sync for {attr_name} skipped.",
            workspace_depload_path.display()
        ));
    }

    let file_path_display = normalize_path(workspace_depload_path);
    let disk_source = match fs::read_to_string(workspace_depload_path) {
        Ok(content) => content,
        Err(err) => {
            let error = format!("Could not read workspace Depload: {err}");
            return blocking_report(error, Vec::new());
        }
    };

    let file_pending: Vec<TextPatch> = pending_depload_patches
        .iter()
        .filter(|patch| paths_refer_to_same_file(&patch.file_path, &file_path_display))
        .cloned()
        .collect();

    let virtual_source = if file_pending.is_empty() {
        disk_source.clone()
    } else {
        match apply_patches(&disk_source, &file_pending) {
            Ok(content) => content,
            Err(err) => {
                let error = format!("Could not apply pending Depload patches: {err}");
                return blocking_report(error, Vec::new());
            }
        }
    };

    let disk_index = index_entity_depload(&disk_source);
    let virtual_index = index_entity_depload(&virtual_source);
    let depload_id = match spaced_uid_to_depload_id(entity_uid.trim()) {
        Some(id) => id,
        None => {
            let error = format!("Invalid entity UID for Depload sync: {entity_uid}");
            return blocking_report(error, Vec::new());
        }
    };

    let container = match resolve_sync_container(&disk_index, &virtual_index, &depload_id) {
        Some(entry) => entry,
        None => {
            return skipped_workspace_report(format!(
                "No workspace Depload container for entity UID {entity_uid} (id {depload_id}); Depload sync skipped."
            ));
        }
    };

    if attr_name == "UID" {
        let new_id = match spaced_uid_to_depload_id(trimmed_new) {
            Some(id) => id,
            None => {
                let error = format!("Invalid new UID for Depload sync: {trimmed_new}");
                return blocking_report(error, Vec::new());
            }
        };
        let old_unknown = format_depload_unknown_id(&depload_id);
        let new_unknown = format_depload_unknown_id(&new_id);
        return build_span_sync_report(
            file_path_display,
            format!("depload container id {depload_id} -> {new_id}"),
            &disk_source,
            &virtual_source,
            container.id_value_start,
            container.id_value_end,
            &old_unknown,
            new_unknown,
            &file_pending,
            "Container ID span does not match expected Depload ID",
        );
    }

    let resource_type = match map_entity_attr_to_resource_type(attr_name) {
        Some(value) => value,
        None => return no_mapping_report(attr_name),
    };

    let is_sound = is_entity_sound_spk_id_attribute(attr_name);
    let (old_resource_id, new_resource_id, old_spk_id, new_spk_id) =
        if is_sound {
            let old_spk = match spaced_bytes_to_depload_id(trimmed_old) {
                Some(id) => id,
                None => {
                    let error = format!("Invalid old value for {attr_name}: {trimmed_old}");
                    return blocking_report(error, Vec::new());
                }
            };
            let new_spk = match spaced_bytes_to_depload_id(trimmed_new) {
                Some(id) => id,
                None => {
                    let error = format!("Invalid new value for {attr_name}: {trimmed_new}");
                    return blocking_report(error, Vec::new());
                }
            };
            let old_hash = match entity_sound_bytes_to_resource_hash(trimmed_old) {
                Ok(hash) => hash,
                Err(error) => return blocking_report(error, Vec::new()),
            };
            let new_hash = match entity_sound_bytes_to_resource_hash(trimmed_new) {
                Ok(hash) => hash,
                Err(error) => return blocking_report(error, Vec::new()),
            };
            (old_hash, new_hash, old_spk, new_spk)
        } else {
            let old_id = match spaced_bytes_to_depload_id(trimmed_old) {
                Some(id) => id,
                None => {
                    let error = format!("Invalid old value for {attr_name}: {trimmed_old}");
                    return blocking_report(error, Vec::new());
                }
            };
            let new_id = match spaced_bytes_to_depload_id(trimmed_new) {
                Some(id) => id,
                None => {
                    let error = format!("Invalid new value for {attr_name}: {trimmed_new}");
                    return blocking_report(error, Vec::new());
                }
            };
            (old_id.clone(), new_id.clone(), old_id, new_id)
        };

    let disk_container = match find_disk_container(&disk_index, container) {
        Some(entry) => entry,
        None => container,
    };

    let sound_sync_context = if is_sound {
        Some((attr_name, old_spk_id.as_str(), depload_id.as_str()))
    } else {
        None
    };

    let resolved_child = match resolve_resource_child_for_sync(
        disk_container,
        container,
        resource_type,
        &old_resource_id,
        &new_resource_id,
        &virtual_source,
        sound_sync_context,
    ) {
        Ok(Some((disk_child, _virtual_child))) => disk_child,
        Ok(None) => return success_report(Vec::new(), Vec::new()),
        Err(error) => return blocking_report(error, Vec::new()),
    };

    if old_resource_id != new_resource_id
        && container_has_other_resource_id(
            container,
            resource_type,
            &new_resource_id,
            resolved_child.tag_start,
        )
    {
        return build_child_deletion_sync_report(
            file_path_display,
            format!(
                "depload {resource_type} remove {old_resource_id} (target {new_resource_id} already present)"
            ),
            &disk_source,
            &virtual_source,
            resolved_child.tag_start,
            resolved_child.tag_end,
            &file_pending,
        );
    }

    let old_unknown = format_depload_unknown_id(&old_resource_id);
    let new_unknown = format_depload_unknown_id(&new_resource_id);
    build_span_sync_report(
        file_path_display,
        format!(
            "depload {resource_type} {old_spk_id} -> {new_spk_id} (hash {old_resource_id} -> {new_resource_id})"
        ),
        &disk_source,
        &virtual_source,
        resolved_child.id_value_start,
        resolved_child.id_value_end,
        &old_unknown,
        new_unknown,
        &file_pending,
        "Child resource span does not match expected ID",
    )
}

pub fn collect_uids_from_templates(
    template_index: &crate::models::EntityLibraryIndex,
    template_ids: &[String],
) -> Result<Vec<String>, String> {
    let mut uids = Vec::new();
    for template_id in template_ids {
        let entry_index = parse_template_entry_index(template_id)?;
        let entry = template_index
            .entries
            .get(entry_index)
            .ok_or_else(|| format!("unknown template id: {template_id}"))?;
        let uid = entry
            .uid
            .as_ref()
            .map(|span| span.value.trim().to_string())
            .ok_or_else(|| format!("template {template_id} has no UID"))?;
        uids.push(uid);
    }
    Ok(uids)
}

pub fn collect_uids_from_template_entries(entries: &[EntityReferenceEntry]) -> Vec<String> {
    entries
        .iter()
        .filter_map(|entry| entry.uid.as_ref().map(|span| span.value.trim().to_string()))
        .collect()
}

fn parse_template_entry_index(template_id: &str) -> Result<usize, String> {
    let prefix = "entity:";
    template_id
        .strip_prefix(prefix)
        .ok_or_else(|| format!("invalid template id: {template_id}"))
        .and_then(|value| {
            value
                .parse::<usize>()
                .map_err(|_| format!("invalid template id: {template_id}"))
        })
}

const ENTITY_SOUND_SPK_ID_ATTRIBUTE_NAMES: &[&str] = &[
    "sndFireSound",
    "sndFireAutomaticModeStartSound",
    "sndFireAutomaticModeStopSound",
    "sndFireBulletAdrenalineSound",
    "sndFireNoAmmoSound",
    "sndLaserLoopStartSoundId",
    "sndLaserLoopStopSoundId",
    "sndOnReloadCurvePushedSound",
    "sndPickupSound",
    "sndPressTriggerSound",
    "sndReloadSound",
];

pub fn is_entity_sound_spk_id_attribute(attr_name: &str) -> bool {
    ENTITY_SOUND_SPK_ID_ATTRIBUTE_NAMES.contains(&attr_name)
}

fn entity_sound_bytes_to_resource_hash(spaced: &str) -> Result<String, String> {
    let spk_id = spaced_bytes_to_depload_id(spaced.trim())
        .ok_or_else(|| format!("Invalid sound bytes: {}", spaced.trim()))?;
    hash_soundbinary_spk_path(&spk_id)
}

fn map_entity_attr_to_resource_type(attr_name: &str) -> Option<&'static str> {
    if is_entity_sound_spk_id_attribute(attr_name) {
        return Some("CSoundResource");
    }

    match attr_name {
        "hidResourceId" => Some("CPhysResource"),
        "fileModel" => Some("CGeometryResource"),
        "fileSkeleton" => Some("CSkeletonResource"),
        "psMuzzleFlashParticleId" | "psMuzzleFlashParticleNonPlayerId" | "psBulletCaseParticleId" => {
            Some("CParticlesSystemParamResource")
        }
        "fileBulletTraceTexture" => Some("CTextureResource"),
        _ => None,
    }
}

fn container_has_other_resource_id(
    container: &DepLoadContainerEntry,
    resource_type: &str,
    resource_id: &str,
    exclude_tag_start: usize,
) -> bool {
    container.child_resources.iter().any(|child| {
        child.tag_start != exclude_tag_start
            && child.resource_type == resource_type
            && child
                .resource_id
                .eq_ignore_ascii_case(resource_id)
    })
}

fn expand_child_deletion_span(source: &str, tag_start: usize, tag_end: usize) -> (usize, usize) {
    let mut end = tag_end;
    if source[end..].starts_with("\r\n") {
        end += 2;
    } else if source.get(end..end + 1) == Some("\n") {
        end += 1;
    }

    let mut start = tag_start;
    while start > 0 && source.as_bytes()[start - 1] != b'\n' {
        start -= 1;
    }
    (start, end)
}

fn build_child_deletion_sync_report(
    file_path_display: String,
    label: String,
    disk_source: &str,
    virtual_source: &str,
    tag_start: usize,
    tag_end: usize,
    file_pending: &[TextPatch],
) -> PrepareEntityDepLoadSyncReport {
    let (delete_start, delete_end) = expand_child_deletion_span(disk_source, tag_start, tag_end);
    let disk_span = &disk_source[delete_start..delete_end];
    let virtual_span = &virtual_source[delete_start..delete_end];

    if virtual_span.is_empty() {
        return success_report(Vec::new(), Vec::new());
    }

    if virtual_span == disk_span
        || span_explained_by_pending_patch(virtual_span, delete_start, delete_end, file_pending)
    {
        return success_report(
            vec![TextPatch {
                file_path: file_path_display,
                label,
                value_start: delete_start,
                value_end: delete_end,
                old_text: disk_span.to_string(),
                new_text: String::new(),
            }],
            Vec::new(),
        );
    }

    blocking_report(
        "Child resource deletion span does not match expected tag".to_string(),
        Vec::new(),
    )
}

struct RawContainerEntry {
    container_id: String,
    id_value_start: usize,
    id_value_end: usize,
    block_start: usize,
    block_end: usize,
}

fn index_binary_resource_containers(source: &str) -> Vec<RawContainerEntry> {
    let mut entries = Vec::new();
    let mut cursor = 0usize;

    while let Some(rel) = source[cursor..].find(CONTAINER_OPEN_PREFIX) {
        let open = cursor + rel;
        if !is_tag_start(source, open) {
            cursor = open + 1;
            continue;
        }

        let Some((container_id, id_value_start, id_value_end)) =
            parse_container_id_span_at_open_tag(source, open)
        else {
            cursor = open + 1;
            continue;
        };

        let mut depth = 0i32;
        let mut scan = open;
        let block_start = open;

        while scan < source.len() {
            let Some(tag_rel) = source[scan..].find('<') else {
                break;
            };
            let tag_start = scan + tag_rel;
            let Some(tag_end) = find_tag_close_angle(source, tag_start) else {
                break;
            };
            let tag_body = source[tag_start + 1..tag_end].trim();

            if tag_body.starts_with("CBinaryResourceContainer") && !tag_body.starts_with('/') {
                depth += 1;
            } else if tag_body.starts_with("/CBinaryResourceContainer") {
                depth -= 1;
                if depth == 0 {
                    entries.push(RawContainerEntry {
                        container_id,
                        id_value_start,
                        id_value_end,
                        block_start,
                        block_end: tag_end,
                    });
                    cursor = tag_end;
                    break;
                }
            }
            scan = tag_end;
        }

        if scan >= source.len() {
            break;
        }
    }

    entries
}

fn parse_child_resources(source: &str, block_start: usize, block_end: usize) -> Vec<DepLoadChildResource> {
    let block = &source[block_start..block_end];
    let mut children = Vec::new();
    let mut cursor = 0usize;

    while let Some(rel) = block[cursor..].find('<') {
        let tag_start = block_start + cursor + rel;
        let Some(tag_end) = find_tag_close_angle(source, tag_start) else {
            break;
        };
        let tag_body = source[tag_start + 1..tag_end].trim();
        if tag_body.starts_with('/')
            || tag_body.starts_with("CBinaryResourceContainer")
            || tag_body.starts_with('?')
        {
            cursor += rel + 1;
            continue;
        }

        if let Some(space_rel) = tag_body.find(' ') {
            let resource_type = tag_body[..space_rel].trim();
            if resource_type.is_empty() {
                cursor = tag_start + 1 - block_start;
                continue;
            }
            if let Some((id_value_start, id_value_end, resource_id)) =
                parse_resource_id_span(source, tag_start, tag_end)
            {
                children.push(DepLoadChildResource {
                    resource_type: resource_type.to_string(),
                    resource_id,
                    tag_start,
                    tag_end,
                    id_value_start,
                    id_value_end,
                });
            }
        }

        cursor = tag_start + 1 - block_start;
    }

    children
}

fn parse_resource_id_span(
    source: &str,
    tag_start: usize,
    tag_end: usize,
) -> Option<(usize, usize, String)> {
    let tag = &source[tag_start..tag_end];
    let marker = "ID=\"";
    let rel = tag.find(marker)? + marker.len();
    let abs_start = tag_start + rel;
    let rest = &source[abs_start..tag_end];
    let end = rest.find('"')?;
    let value = rest[..end].trim();
    let hex = value.strip_prefix("__Unknown\\")?;
    if hex.len() != 8 || !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    Some((abs_start, abs_start + end, hex.to_uppercase()))
}

fn parse_container_id_span_at_open_tag(
    source: &str,
    open: usize,
) -> Option<(String, usize, usize)> {
    let tag_end = find_tag_close_angle(source, open)?;
    let tag = &source[open..tag_end];
    let marker = "ID=\"";
    let rel = tag.find(marker)? + marker.len();
    let abs_start = open + rel;
    let rest = &source[abs_start..tag_end];
    let end = rest.find('"')?;
    let value = rest[..end].trim();
    let hex = value.strip_prefix("__Unknown\\")?;
    if hex.len() != 8 || !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    Some((hex.to_uppercase(), abs_start, abs_start + end))
}

fn is_tag_start(source: &str, index: usize) -> bool {
    if index == 0 {
        return true;
    }
    let before = source.as_bytes().get(index.wrapping_sub(1)).copied();
    !matches!(before, Some(b'/' | b'-'))
}

fn find_tag_close_angle(source: &str, start: usize) -> Option<usize> {
    if source.get(start..start + 1) != Some("<") {
        return None;
    }
    let mut in_quotes = false;
    let mut quote_char = '"';
    let mut i = start + 1;
    while i < source.len() {
        let ch = source[i..].chars().next()?;
        let ch_len = ch.len_utf8();
        if in_quotes {
            if ch == quote_char {
                in_quotes = false;
            }
        } else if ch == '"' || ch == '\'' {
            in_quotes = true;
            quote_char = ch;
        } else if ch == '>' {
            return Some(i + ch_len);
        }
        i += ch_len;
    }
    None
}

fn normalize_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_start_matches("//?/")
        .to_string()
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

#[cfg(test)]
mod tests {
    use super::*;

    const P9MM_FIXTURE: &str = r#"<?xml version="1.0" encoding="utf-8" standalone="yes"?>
<root>
  <CBinaryResourceContainer ID="__Unknown\8106BD9F">
    <CPhysResource ID="__Unknown\39019A94" />
    <CGeometryResource ID="__Unknown\38D29E40" />
    <CParticlesSystemParamResource ID="__Unknown\8E1F119E" />
    <CParticlesSystemParamResource ID="__Unknown\9C13207A" />
    <CParticlesSystemParamResource ID="__Unknown\71BB8387" />
    <CTextureResource ID="__Unknown\41D0D413" />
    <CResourceContainer ID="__Unknown\4AEFCFD1" />
    <CSoundResource ID="__Unknown\AE429E85" />
    <CSoundResource ID="__Unknown\D7EE0587" />
    <CSoundResource ID="__Unknown\8DA14749" />
    <CSoundResource ID="__Unknown\BF609A2A" />
    <CSoundResource ID="__Unknown\447D3A14" />
    <CSkeletonResource ID="__Unknown\EA508500" />
    <CResourceContainer ID="__Unknown\A1B64300" />
  </CBinaryResourceContainer>
</root>"#;

    #[test]
    fn indexer_finds_container_not_archetype_elsewhere() {
        let source = format!(
            r#"<root>
<CArchetypeResource ID="__Unknown\8106BD9F" />
{P9MM_FIXTURE}
</root>"#
        );
        let index = index_entity_depload(&source);
        assert_eq!(index.container_count, 1);
        assert_eq!(index.containers[0].container_id, "8106BD9F");
    }

    #[test]
    fn p9mm_fixture_has_fourteen_child_resources() {
        let index = index_entity_depload(P9MM_FIXTURE);
        let container = &index.containers[0];
        assert_eq!(container.child_resources.len(), 14);
    }

    #[test]
    fn uid_change_produces_container_id_patch() {
        let temp_dir = std::env::temp_dir().join(format!(
            "entity_depload_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).expect("mkdir");
        let path = temp_dir.join("depload.xml");
        fs::write(&path, P9MM_FIXTURE).expect("write");
        let report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "UID",
            "9F BD 06 81",
            "AA BB CC DD",
            &[],
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(!report.skipped);
        assert_eq!(report.patches.len(), 1);
        assert_eq!(report.patches[0].new_text, "__Unknown\\DDCCBBAA");
    }

    #[test]
    fn file_skeleton_change_produces_skeleton_resource_patch() {
        let temp_dir = std::env::temp_dir().join(format!(
            "entity_depload_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).expect("mkdir");
        let path = temp_dir.join("depload.xml");
        fs::write(&path, P9MM_FIXTURE).expect("write");
        let report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "fileSkeleton",
            "00 85 50 EA",
            "11 22 33 44",
            &[],
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(!report.skipped);
        assert_eq!(report.patches.len(), 1);
        assert_eq!(report.patches[0].new_text, "__Unknown\\44332211");
    }

    #[test]
    fn unknown_mapping_produces_no_patch() {
        let temp_dir = std::env::temp_dir().join(format!(
            "entity_depload_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).expect("mkdir");
        let path = temp_dir.join("depload.xml");
        fs::write(&path, P9MM_FIXTURE).expect("write");
        let report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "unknownCustomField",
            "64 EA 04 00",
            "00 00 00 00",
            &[],
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(report.skipped);
        assert!(report.no_mapping);
        assert!(report.blocking_error.is_none());
        assert!(report.patches.is_empty());
    }

    const SOUND_SYNC_FIXTURE: &str = r#"<?xml version="1.0" encoding="utf-8" standalone="yes"?>
<root>
  <CBinaryResourceContainer ID="__Unknown\8106BD9F">
    <CSoundResource ID="__Unknown\AE429E85" />
    <CSoundResource ID="__Unknown\D7EE0587" />
    <CSoundResource ID="__Unknown\D36ADF75" />
  </CBinaryResourceContainer>
  <CBinaryResourceContainer ID="__Unknown\99999999">
    <CSoundResource ID="__Unknown\AE429E85" />
  </CBinaryResourceContainer>
</root>"#;

    fn sound_sync_temp_path() -> (std::path::PathBuf, std::path::PathBuf) {
        let temp_dir = std::env::temp_dir().join(format!(
            "entity_depload_sound_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).expect("mkdir");
        let path = temp_dir.join("depload.xml");
        fs::write(&path, SOUND_SYNC_FIXTURE).expect("write");
        (temp_dir, path)
    }

    #[test]
    fn snd_fire_sound_reconcile_after_pending_id_update_is_idempotent() {
        let temp_dir = std::env::temp_dir().join(format!(
            "entity_depload_sound_reconcile_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).expect("mkdir");
        let path = temp_dir.join("depload.xml");
        let fixture = r#"<?xml version="1.0" encoding="utf-8" standalone="yes"?>
<root>
  <CBinaryResourceContainer ID="__Unknown\8106BD9F">
    <CSoundResource ID="__Unknown\AFB0CED0" />
  </CBinaryResourceContainer>
</root>"#;
        fs::write(&path, fixture).expect("write");

        let first = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "sndFireSound",
            "86 C6 04 00",
            "64 EA 04 00",
            &[],
        );
        assert!(first.blocking_error.is_none(), "{:?}", first.blocking_error);
        assert_eq!(first.patches.len(), 1);
        assert_eq!(first.patches[0].new_text, "__Unknown\\AE429E85");

        let second = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "sndFireSound",
            "86 C6 04 00",
            "64 EA 04 00",
            &first.patches,
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(
            second.blocking_error.is_none(),
            "{:?}",
            second.blocking_error
        );
        assert!(second.patches.is_empty());
    }

    #[test]
    fn snd_fire_sound_change_produces_sound_resource_patch() {
        let (temp_dir, path) = sound_sync_temp_path();
        let report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "sndFireSound",
            "64 EA 04 00",
            "14 97 3A 00",
            &[],
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(!report.skipped);
        assert!(report.blocking_error.is_none());
        assert_eq!(report.patches.len(), 1);
        assert_eq!(report.patches[0].new_text, "__Unknown\\CA825D3E");
    }

    #[test]
    fn snd_fire_sound_no_op_produces_no_patch() {
        let (temp_dir, path) = sound_sync_temp_path();
        let report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "sndFireSound",
            "64 EA 04 00",
            "64 EA 04 00",
            &[],
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(report.skipped);
        assert!(report.patches.is_empty());
    }

    #[test]
    fn snd_fire_sound_reedit_chain_supersedes_pending_patch() {
        let (temp_dir, path) = sound_sync_temp_path();

        let first = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "sndFireSound",
            "64 EA 04 00",
            "14 97 3A 00",
            &[],
        );
        assert_eq!(first.patches.len(), 1);
        assert_eq!(first.patches[0].new_text, "__Unknown\\CA825D3E");

        let second = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "sndFireSound",
            "64 EA 04 00",
            "56 34 12 00",
            &first.patches,
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(second.blocking_error.is_none());
        assert_eq!(second.patches.len(), 1);
        assert_eq!(second.patches[0].new_text, "__Unknown\\178DA180");
    }

    #[test]
    fn snd_fire_sound_target_already_present_removes_old_entry() {
        let (temp_dir, path) = sound_sync_temp_path();
        let duplicate_fixture = r#"<?xml version="1.0" encoding="utf-8" standalone="yes"?>
<root>
  <CBinaryResourceContainer ID="__Unknown\8106BD9F">
    <CSoundResource ID="__Unknown\AE429E85" />
    <CSoundResource ID="__Unknown\CA825D3E" />
  </CBinaryResourceContainer>
</root>"#;
        fs::write(&path, duplicate_fixture).expect("write");

        let report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "sndFireSound",
            "64 EA 04 00",
            "14 97 3A 00",
            &[],
        );
        let patched = apply_patches(duplicate_fixture, &report.patches).expect("apply");
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(report.blocking_error.is_none());
        assert_eq!(report.patches.len(), 1);
        assert_eq!(report.patches[0].new_text, "");
        assert_eq!(patched.matches("CA825D3E").count(), 1);
        assert!(!patched.contains("AE429E85"));
    }

    #[test]
    fn snd_fire_sound_missing_old_entry_blocks() {
        let (temp_dir, path) = sound_sync_temp_path();
        let report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "sndFireSound",
            "AA BB CC DD",
            "14 97 3A 00",
            &[],
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(report.blocking_error.as_ref().is_some_and(|error| {
            error.contains("DDCCBBAA") && error.contains("8106BD9F")
        }));
        assert!(report.patches.is_empty());
    }

    #[test]
    fn snd_fire_sound_does_not_touch_other_weapon_container() {
        let (temp_dir, path) = sound_sync_temp_path();
        let disk_before = fs::read_to_string(&path).expect("read");
        let report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "sndFireSound",
            "FF FF FF FF",
            "14 97 3A 00",
            &[],
        );
        let disk_after = fs::read_to_string(&path).expect("read");
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(report.blocking_error.is_some());
        assert_eq!(disk_before, disk_after);
        assert!(disk_after.contains("__Unknown\\99999999"));
    }

    #[test]
    fn two_sound_fields_sync_independently() {
        let (temp_dir, path) = sound_sync_temp_path();
        let fire_report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "sndFireSound",
            "64 EA 04 00",
            "14 97 3A 00",
            &[],
        );
        assert_eq!(fire_report.patches.len(), 1);

        let reload_report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "sndReloadSound",
            "78 56 34 12",
            "AA BB CC DD",
            &fire_report.patches,
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(reload_report.blocking_error.is_none());
        assert_eq!(reload_report.patches.len(), 1);
        assert_eq!(reload_report.patches[0].new_text, "__Unknown\\0AD708ED");
    }

    #[test]
    fn snd_fire_sound_sync_against_p9mm_fixture() {
        let temp_dir = std::env::temp_dir().join(format!(
            "entity_depload_p9mm_sound_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).expect("mkdir");
        let path = temp_dir.join("depload.xml");
        fs::write(&path, P9MM_FIXTURE).expect("write");

        let report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "sndFireSound",
            "64 EA 04 00",
            "14 97 3A 00",
            &[],
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(report.blocking_error.is_none());
        assert_eq!(report.patches.len(), 1);
        assert_eq!(report.patches[0].new_text, "__Unknown\\CA825D3E");
    }

    #[test]
    fn snd_fire_sound_ambiguous_old_hash_blocks() {
        let (temp_dir, path) = sound_sync_temp_path();
        let ambiguous_fixture = r#"<?xml version="1.0" encoding="utf-8" standalone="yes"?>
<root>
  <CBinaryResourceContainer ID="__Unknown\8106BD9F">
    <CSoundResource ID="__Unknown\AE429E85" />
    <CSoundResource ID="__Unknown\AE429E85" />
    <CSoundResource ID="__Unknown\D7EE0587" />
  </CBinaryResourceContainer>
</root>"#;
        fs::write(&path, ambiguous_fixture).expect("write");

        let report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "sndFireSound",
            "64 EA 04 00",
            "14 97 3A 00",
            &[],
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(report.blocking_error.as_ref().is_some_and(|error| {
            error.contains("Found 2 CSoundResource entries matching old sndFireSound 0004EA64")
        }));
    }

    #[test]
    fn snd_fire_sound_reedit_chain_with_hash_ids() {
        let (temp_dir, path) = sound_sync_temp_path();

        let first = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "sndFireSound",
            "64 EA 04 00",
            "14 97 3A 00",
            &[],
        );
        assert_eq!(first.patches[0].new_text, "__Unknown\\CA825D3E");

        let second = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "sndFireSound",
            "64 EA 04 00",
            "C8 06 00 00",
            &first.patches,
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(second.blocking_error.is_none());
        assert_eq!(second.patches.len(), 1);
        assert_eq!(second.patches[0].new_text, "__Unknown\\3D9893A6");
    }

    #[test]
    fn mixed_resources_only_matching_sound_changed() {
        let temp_dir = std::env::temp_dir().join(format!(
            "entity_depload_mixed_resources_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).expect("mkdir");
        let path = temp_dir.join("depload.xml");
        fs::write(&path, P9MM_FIXTURE).expect("write");
        let disk_before = fs::read_to_string(&path).expect("read");

        let report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "sndFireSound",
            "64 EA 04 00",
            "14 97 3A 00",
            &[],
        );
        let patched = apply_patches(&disk_before, &report.patches).expect("apply");
        let _ = fs::remove_dir_all(&temp_dir);

        assert_eq!(report.patches.len(), 1);
        assert_eq!(patched.matches("CA825D3E").count(), 1);
        assert_eq!(patched.matches("AE429E85").count(), 0);
        assert_eq!(patched.matches("38D29E40").count(), 1);
        assert_eq!(patched.matches("EA508500").count(), 1);
    }

    #[test]
    fn template_pending_container_allows_sound_sync() {
        let workspace = std::env::temp_dir().join(format!(
            "entity_depload_template_sync_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&workspace).expect("mkdir");
        let depload_path = workspace.join("windy_city_depload.dat.converted.xml");
        fs::write(
            &depload_path,
            r#"<?xml version="1.0" encoding="utf-8" standalone="yes"?><root></root>"#,
        )
        .expect("write");

        let (insert_patches, _, _) = prepare_depload_container_inserts_with_source(
            &depload_path,
            &["9F BD 06 81".to_string()],
            &[],
            SOUND_SYNC_FIXTURE,
        )
        .expect("prepare insert");
        assert_eq!(insert_patches.len(), 1);

        let report = prepare_entity_depload_sync(
            &depload_path,
            "9F BD 06 81",
            "sndFireSound",
            "64 EA 04 00",
            "14 97 3A 00",
            &insert_patches,
        );
        let _ = fs::remove_dir_all(workspace);
        assert!(
            !report
                .warnings
                .iter()
                .any(|warning| warning.contains("No workspace Depload container"))
        );
        assert!(report.blocking_error.is_none());
        assert_eq!(report.patches.len(), 1);
        assert_eq!(report.patches[0].new_text, "__Unknown\\CA825D3E");
    }

    #[test]
    fn prepare_depload_container_insert_marks_already_pending() {
        let temp_dir = std::env::temp_dir().join(format!(
            "entity_depload_pending_status_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).expect("mkdir");
        let path = temp_dir.join("depload.xml");
        fs::write(
            &path,
            r#"<?xml version="1.0" encoding="utf-8" standalone="yes"?><root></root>"#,
        )
        .expect("write");

        let (first_patches, first_results, _) = prepare_depload_container_inserts_with_source(
            &path,
            &["9F BD 06 81".to_string()],
            &[],
            SOUND_SYNC_FIXTURE,
        )
        .expect("first insert");
        assert_eq!(first_results[0].status, "inserted");

        let (_, second_results, _) = prepare_depload_container_inserts_with_source(
            &path,
            &["9F BD 06 81".to_string()],
            &first_patches,
            SOUND_SYNC_FIXTURE,
        )
        .expect("second insert");
        let _ = fs::remove_dir_all(temp_dir);
        assert_eq!(second_results[0].status, "already_pending");
    }

    #[test]
    fn file_model_change_produces_geometry_resource_patch() {
        let temp_dir = std::env::temp_dir().join(format!(
            "entity_depload_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).expect("mkdir");
        let path = temp_dir.join("depload.xml");
        fs::write(&path, P9MM_FIXTURE).expect("write");
        let report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "fileModel",
            "40 9E D2 38",
            "AA BB CC DD",
            &[],
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(!report.skipped);
        assert!(report.blocking_error.is_none());
        assert_eq!(report.patches.len(), 1);
        assert_eq!(report.patches[0].new_text, "__Unknown\\DDCCBBAA");
    }

    #[test]
    fn hid_resource_id_change_produces_phys_resource_patch() {
        let temp_dir = std::env::temp_dir().join(format!(
            "entity_depload_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).expect("mkdir");
        let path = temp_dir.join("depload.xml");
        fs::write(&path, P9MM_FIXTURE).expect("write");
        let report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "hidResourceId",
            "94 9A 01 39",
            "AA BB CC DD",
            &[],
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(!report.skipped);
        assert_eq!(report.patches.len(), 1);
        assert_eq!(report.patches[0].new_text, "__Unknown\\DDCCBBAA");
    }

    #[test]
    fn particle_field_change_produces_particle_resource_patch() {
        let temp_dir = std::env::temp_dir().join(format!(
            "entity_depload_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).expect("mkdir");
        let path = temp_dir.join("depload.xml");
        fs::write(&path, P9MM_FIXTURE).expect("write");
        let report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "psMuzzleFlashParticleId",
            "9E 11 1F 8E",
            "AA BB CC DD",
            &[],
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(!report.skipped);
        assert_eq!(report.patches.len(), 1);
        assert_eq!(report.patches[0].new_text, "__Unknown\\DDCCBBAA");
    }

    #[test]
    fn texture_field_change_produces_texture_resource_patch() {
        let temp_dir = std::env::temp_dir().join(format!(
            "entity_depload_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).expect("mkdir");
        let path = temp_dir.join("depload.xml");
        fs::write(&path, P9MM_FIXTURE).expect("write");
        let report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "fileBulletTraceTexture",
            "13 D4 D0 41",
            "AA BB CC DD",
            &[],
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(!report.skipped);
        assert_eq!(report.patches.len(), 1);
        assert_eq!(report.patches[0].new_text, "__Unknown\\DDCCBBAA");
    }

    #[test]
    fn uid_and_file_model_in_same_pending_session() {
        let temp_dir = std::env::temp_dir().join(format!(
            "entity_depload_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).expect("mkdir");
        let path = temp_dir.join("depload.xml");
        fs::write(&path, P9MM_FIXTURE).expect("write");

        let uid_report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "UID",
            "9F BD 06 81",
            "11 22 33 44",
            &[],
        );
        assert!(!uid_report.skipped);
        assert_eq!(uid_report.patches.len(), 1);

        let model_report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "fileModel",
            "40 9E D2 38",
            "AA BB CC DD",
            &uid_report.patches,
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(!model_report.skipped);
        assert!(model_report.blocking_error.is_none());
        assert_eq!(model_report.patches.len(), 1);
        assert_eq!(model_report.patches[0].new_text, "__Unknown\\DDCCBBAA");
    }

    #[test]
    fn uid_sync_with_pending_container_patch_succeeds_on_reconcile() {
        let temp_dir = std::env::temp_dir().join(format!(
            "entity_depload_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).expect("mkdir");
        let path = temp_dir.join("depload.xml");
        fs::write(&path, P9MM_FIXTURE).expect("write");

        let first_report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "UID",
            "9F BD 06 81",
            "9F BD 06 82",
            &[],
        );
        assert!(!first_report.skipped);
        assert_eq!(first_report.patches.len(), 1);
        assert_eq!(first_report.patches[0].new_text, "__Unknown\\8206BD9F");

        let reconcile_report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "UID",
            "9F BD 06 81",
            "9F BD 06 82",
            &first_report.patches,
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(reconcile_report.blocking_error.is_none());
        assert!(!reconcile_report.skipped);
        assert!(reconcile_report.patches.is_empty());
    }

    #[test]
    fn uid_reedit_supersedes_pending_container_patch() {
        let temp_dir = std::env::temp_dir().join(format!(
            "entity_depload_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).expect("mkdir");
        let path = temp_dir.join("depload.xml");
        fs::write(&path, P9MM_FIXTURE).expect("write");

        let first_report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "UID",
            "9F BD 06 81",
            "9F BD 06 82",
            &[],
        );
        assert!(!first_report.skipped);
        assert_eq!(first_report.patches.len(), 1);

        let second_report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "UID",
            "9F BD 06 81",
            "9F BD 06 83",
            &first_report.patches,
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(second_report.blocking_error.is_none());
        assert!(!second_report.skipped);
        assert_eq!(second_report.patches.len(), 1);
        assert_eq!(second_report.patches[0].new_text, "__Unknown\\8306BD9F");
        assert_eq!(second_report.patches[0].old_text, "__Unknown\\8106BD9F");
    }

    #[test]
    fn file_model_reedit_supersedes_pending_resource_patch() {
        let temp_dir = std::env::temp_dir().join(format!(
            "entity_depload_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).expect("mkdir");
        let path = temp_dir.join("depload.xml");
        fs::write(&path, P9MM_FIXTURE).expect("write");

        let first_report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "fileModel",
            "40 9E D2 38",
            "AA BB CC DD",
            &[],
        );
        assert!(!first_report.skipped);
        assert_eq!(first_report.patches.len(), 1);
        assert_eq!(first_report.patches[0].new_text, "__Unknown\\DDCCBBAA");

        let second_report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "fileModel",
            "AA BB CC DD",
            "11 22 33 44",
            &first_report.patches,
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(second_report.blocking_error.is_none());
        assert!(!second_report.skipped);
        assert_eq!(second_report.patches.len(), 1);
        assert_eq!(second_report.patches[0].new_text, "__Unknown\\44332211");
        assert_eq!(second_report.patches[0].old_text, "__Unknown\\38D29E40");
    }

    const TWO_CONTAINER_FIXTURE: &str = r#"<?xml version="1.0" encoding="utf-8" standalone="yes"?>
<root>
  <CBinaryResourceContainer ID="__Unknown\8106BD9F">
    <CPhysResource ID="__Unknown\39019A94" />
    <CGeometryResource ID="__Unknown\38D29E40" />
    <CSkeletonResource ID="__Unknown\EA508500" />
  </CBinaryResourceContainer>
  <CBinaryResourceContainer ID="__Unknown\DDCCBBAA">
    <CGeometryResource ID="__Unknown\38D29E40" />
  </CBinaryResourceContainer>
</root>"#;

    #[test]
    fn other_container_unchanged_when_syncing_file_model() {
        let temp_dir = std::env::temp_dir().join(format!(
            "entity_depload_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).expect("mkdir");
        let path = temp_dir.join("depload.xml");
        fs::write(&path, TWO_CONTAINER_FIXTURE).expect("write");
        let report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "fileModel",
            "40 9E D2 38",
            "AA BB CC DD",
            &[],
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(!report.skipped);
        assert_eq!(report.patches.len(), 1);
        let index = index_entity_depload(TWO_CONTAINER_FIXTURE);
        let second_geometry = index.containers[1].child_resources[0].id_value_start;
        assert_ne!(report.patches[0].value_start, second_geometry);
    }

    #[test]
    fn uid_change_to_custom_id_without_original_reference() {
        let temp_dir = std::env::temp_dir().join(format!(
            "entity_depload_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).expect("mkdir");
        let path = temp_dir.join("depload.xml");
        fs::write(&path, P9MM_FIXTURE).expect("write");
        let report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "UID",
            "9F BD 06 81",
            "AA BB CC DD",
            &[],
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(!report.skipped);
        assert!(report.blocking_error.is_none());
        assert_eq!(report.patches.len(), 1);
        assert_eq!(report.patches[0].new_text, "__Unknown\\DDCCBBAA");
    }

    #[test]
    fn file_skeleton_change_to_custom_hash_without_original_reference() {
        let temp_dir = std::env::temp_dir().join(format!(
            "entity_depload_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).expect("mkdir");
        let path = temp_dir.join("depload.xml");
        fs::write(&path, P9MM_FIXTURE).expect("write");
        let report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "fileSkeleton",
            "00 85 50 EA",
            "AA BB CC DD",
            &[],
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(!report.skipped);
        assert_eq!(report.patches.len(), 1);
        assert_eq!(report.patches[0].new_text, "__Unknown\\DDCCBBAA");
    }

    #[test]
    fn missing_workspace_depload_file_skips_without_blocking() {
        let temp_dir = std::env::temp_dir().join(format!(
            "entity_depload_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        let path = temp_dir.join("missing_depload.xml");
        let report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "fileModel",
            "40 9E D2 38",
            "AA BB CC DD",
            &[],
        );
        assert!(report.skipped);
        assert!(report.blocking_error.is_none());
        assert!(report.patches.is_empty());
    }

    #[test]
    fn missing_workspace_container_skips_without_blocking() {
        let temp_dir = std::env::temp_dir().join(format!(
            "entity_depload_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).expect("mkdir");
        let path = temp_dir.join("depload.xml");
        fs::write(&path, P9MM_FIXTURE).expect("write");
        let report = prepare_entity_depload_sync(
            &path,
            "FF FF FF FF",
            "fileModel",
            "40 9E D2 38",
            "AA BB CC DD",
            &[],
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(report.skipped);
        assert!(report.blocking_error.is_none());
        assert!(report.patches.is_empty());
    }

    #[test]
    fn container_exists_but_resource_not_found_blocks() {
        let temp_dir = std::env::temp_dir().join(format!(
            "entity_depload_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).expect("mkdir");
        let path = temp_dir.join("depload.xml");
        fs::write(&path, P9MM_FIXTURE).expect("write");
        let report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "fileModel",
            "FF FF FF FF",
            "AA BB CC DD",
            &[],
        );
        let _ = fs::remove_dir_all(&temp_dir);
        assert!(report.skipped);
        assert!(report.blocking_error.is_some());
        assert!(report.patches.is_empty());
    }

    #[test]
    fn save_changes_writes_depload_patch_to_disk() {
        use crate::patcher::save_changes;

        let temp_dir = std::env::temp_dir().join(format!(
            "entity_depload_save_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        fs::create_dir_all(&temp_dir).expect("mkdir");
        let path = temp_dir.join("depload.xml");
        fs::write(&path, P9MM_FIXTURE).expect("write");
        let sync_report = prepare_entity_depload_sync(
            &path,
            "9F BD 06 81",
            "fileModel",
            "40 9E D2 38",
            "AA BB CC DD",
            &[],
        );
        assert!(!sync_report.skipped);
        let save_report = save_changes(sync_report.patches, Vec::new()).expect("save");
        assert_eq!(save_report.changed_files.len(), 1);
        let updated = fs::read_to_string(&path).expect("read updated depload");
        assert!(updated.contains("__Unknown\\DDCCBBAA"));
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn extract_p9mm_block_by_uid() {
        let blocks =
            extract_container_blocks_for_uids(P9MM_FIXTURE, &["9F BD 06 81".to_string()])
                .expect("extract");
        assert_eq!(blocks.len(), 1);
        assert!(blocks[0].contains("8106BD9F"));
    }

    #[test]
    fn depload_id_roundtrip_helpers() {
        use crate::entity_depload_format::{depload_id_to_spaced_uid, parse_depload_unknown_id};

        assert_eq!(
            depload_id_to_spaced_uid("8106BD9F").as_deref(),
            Some("9F BD 06 81")
        );
        assert_eq!(
            parse_depload_unknown_id("__Unknown\\8106BD9F").as_deref(),
            Some("8106BD9F")
        );
    }

    const REFERENCE_STYLE_CONTAINER_BLOCK: &str = r#"<CBinaryResourceContainer ID="__Unknown\8106BD9F">
    <CPhysResource ID="__Unknown\39019A94" />
    <CGeometryResource ID="__Unknown\38D29E40" />
  </CBinaryResourceContainer>"#;

    #[test]
    fn normalize_depload_container_block_indents_reference_style_block() {
        let normalized =
            normalize_depload_container_block_for_workspace(REFERENCE_STYLE_CONTAINER_BLOCK);
        assert!(
            normalized.starts_with("  <CBinaryResourceContainer"),
            "opening tag must be indented under <root>"
        );
        assert!(
            normalized.contains("\n    <CPhysResource"),
            "child resources must keep inner indent"
        );
        assert!(
            normalized.ends_with("  </CBinaryResourceContainer>"),
            "closing tag must align with opening container indent"
        );
    }

    #[test]
    fn build_workspace_depload_xml_indents_opening_container() {
        let content = build_workspace_depload_xml(&[REFERENCE_STYLE_CONTAINER_BLOCK.to_string()]);
        assert!(content.contains("<root>\n  <CBinaryResourceContainer"));
        assert!(
            !content.contains("<root>\n<CBinaryResourceContainer"),
            "opening container must not start at column 0"
        );
        assert!(content.ends_with("</root>\n"));
    }

    #[test]
    fn normalize_depload_container_block_idempotent() {
        let once =
            normalize_depload_container_block_for_workspace(REFERENCE_STYLE_CONTAINER_BLOCK);
        let twice = normalize_depload_container_block_for_workspace(&once);
        assert_eq!(once, twice);
    }
}
