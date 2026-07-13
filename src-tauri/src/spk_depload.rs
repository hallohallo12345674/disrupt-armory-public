//! SPK Inspector sound depload preparation (Steps 6–8).
//!
//! Reuses entity depload indexing, workspace path helpers, and WD1-FNV32 hashing.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::entity_depload::{
    build_workspace_depload_xml, find_container_by_depload_id, index_entity_depload,
    is_entity_depload_insert_patch, normalize_depload_container_block_for_workspace,
    workspace_depload_path,
};
use crate::entity_depload_format::{format_depload_unknown_id, parse_depload_unknown_id};
use crate::models::{
    DepLoadContainerEntry, DepLoadIndex, TextPatch, ValidationMessage, ValidationSeverity,
};
use crate::patcher::apply_patches;
use crate::spk_xml_field_index::resolve_spk_descriptor_id_for_object;
use crate::spk_xml_index::index_spk_xml;

const DEPLOAD_ROOT_CLOSE_TAG: &str = "</root>";
const CONTAINER_CLOSE_TAG: &str = "</CBinaryResourceContainer>";

pub const SPK_DEPLOAD_PREPARE_LABEL_PREFIX: &str = "SPK sound depload prepare";

pub use crate::hash::{hash_soundbinary_spk_path, normalize_spk_id, soundbinary_spk_path};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpkDeploadDuplicateStatus {
    pub container_exists: bool,
    pub skipped_existing_resource_hashes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpkWorkspaceDeploadStatus {
    pub depload_path: String,
    pub exists: bool,
    pub container_count: usize,
}

#[derive(Debug, Clone)]
pub struct PrepareSpkWorkspaceDeploadBasisReport {
    pub depload_path: String,
    pub status: SpkWorkspaceDeploadStatus,
    pub patches: Vec<TextPatch>,
    pub warnings: Vec<String>,
    pub blocked: bool,
    pub blocking_error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PrepareSpkSoundDeploadReport {
    pub depload_path: String,
    pub patches: Vec<TextPatch>,
    pub warnings: Vec<String>,
    pub blocked: bool,
    pub blocking_error: Option<String>,
    pub exported_spk_id: String,
    pub exported_spk_path: String,
    pub container_hash: String,
    pub default_event_ids: Vec<String>,
    pub event_ref_ids: Vec<String>,
    pub unique_sound_spk_ids: Vec<String>,
    pub unique_sound_spk_paths: Vec<String>,
    pub sound_resource_hashes: Vec<String>,
    pub duplicates: SpkDeploadDuplicateStatus,
}

#[derive(Debug, Clone)]
pub struct ReconcileSpkSoundDeploadReport {
    pub depload_path: String,
    pub patches: Vec<TextPatch>,
    pub warnings: Vec<String>,
    pub blocked: bool,
    pub blocking_error: Option<String>,
    pub exported_spk_id: String,
    pub exported_spk_path: String,
    pub container_hash: String,
    pub default_event_ids: Vec<String>,
    pub event_ref_ids: Vec<String>,
    pub unique_sound_spk_ids: Vec<String>,
    pub unique_sound_spk_paths: Vec<String>,
    pub sound_resource_hashes: Vec<String>,
    pub duplicates: SpkDeploadDuplicateStatus,
    pub disk_spk_id: String,
    pub previous_container_hash: Option<String>,
    pub id_changed: bool,
    pub references_changed: bool,
}

pub fn is_spk_depload_prepare_patch(patch: &TextPatch) -> bool {
    patch
        .label
        .to_ascii_lowercase()
        .starts_with(SPK_DEPLOAD_PREPARE_LABEL_PREFIX)
}

fn normalize_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn read_virtual_depload_source(
    depload_path: &Path,
    pending_patches: &[TextPatch],
) -> Result<String, String> {
    let file_path_display = normalize_path(depload_path);
    let disk_source = if depload_path.exists() {
        fs::read_to_string(depload_path).map_err(|err| {
            format!(
                "failed to read workspace depload {}: {err}",
                depload_path.display()
            )
        })?
    } else {
        String::new()
    };

    let file_pending: Vec<TextPatch> = pending_patches
        .iter()
        .filter(|patch| paths_refer_to_same_file(&patch.file_path, &file_path_display))
        .cloned()
        .collect();

    if file_pending.is_empty() {
        return Ok(disk_source);
    }

    if disk_source.is_empty() {
        apply_patches("", &file_pending).map_err(|err| {
            format!("failed to apply pending depload patches on empty file: {err}")
        })
    } else {
        apply_patches(&disk_source, &file_pending).map_err(|err| {
            format!("failed to apply pending depload patches: {err}")
        })
    }
}

fn paths_refer_to_same_file(left: &str, right: &str) -> bool {
    left.replace('\\', "/")
        .eq_ignore_ascii_case(&right.replace('\\', "/"))
}

fn collect_tag_values(source: &str, tag_name: &str) -> Vec<String> {
    let open_tag = format!("<{tag_name}>");
    let close_tag = format!("</{tag_name}>");
    let mut values = Vec::new();
    let mut cursor = 0usize;

    while let Some(rel_start) = source[cursor..].find(&open_tag) {
        let abs_start = cursor + rel_start + open_tag.len();
        let Some(rel_end) = source[abs_start..].find(&close_tag) else {
            break;
        };
        values.push(source[abs_start..abs_start + rel_end].trim().to_string());
        cursor = abs_start + rel_end + close_tag.len();
    }

    values
}

pub fn collect_sound_spk_references_from_xml(
    source: &str,
    exported_spk_id: &str,
) -> Result<(Vec<String>, Vec<String>, Vec<String>), String> {
    let default_event_ids: Vec<String> = collect_tag_values(source, "defaultEvent")
        .into_iter()
        .filter_map(|value| normalize_spk_id(&value))
        .collect();
    let event_ref_ids: Vec<String> = collect_tag_values(source, "eventRef")
        .into_iter()
        .filter_map(|value| normalize_spk_id(&value))
        .collect();

    let exported = normalize_spk_id(exported_spk_id)
        .ok_or_else(|| format!("invalid exported SPK id: {exported_spk_id}"))?;

    let mut seen = HashSet::new();
    let mut unique_sound_spk_ids = Vec::new();
    seen.insert(exported.clone());
    unique_sound_spk_ids.push(exported);

    for id in default_event_ids
        .iter()
        .chain(event_ref_ids.iter())
        .cloned()
    {
        if seen.insert(id.clone()) {
            unique_sound_spk_ids.push(id);
        }
    }

    Ok((default_event_ids, event_ref_ids, unique_sound_spk_ids))
}

pub fn ensure_spk_workspace_depload_file(workspace_root: &Path) -> Result<SpkWorkspaceDeploadStatus, String> {
    let depload_path = workspace_depload_path(workspace_root);
    if !depload_path.exists() {
        let content = build_workspace_depload_xml(&[]);
        if let Some(parent) = depload_path.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                format!(
                    "failed to create workspace directory {}: {err}",
                    parent.display()
                )
            })?;
        }
        fs::write(&depload_path, content).map_err(|err| {
            format!(
                "failed to write workspace depload {}: {err}",
                depload_path.display()
            )
        })?;
    }
    inspect_spk_workspace_depload(workspace_root)
}

pub fn inspect_spk_workspace_depload(workspace_root: &Path) -> Result<SpkWorkspaceDeploadStatus, String> {
    let depload_path = workspace_depload_path(workspace_root);
    let exists = depload_path.exists();
    let container_count = if exists {
        let source = fs::read_to_string(&depload_path).map_err(|err| {
            format!(
                "failed to read workspace depload {}: {err}",
                depload_path.display()
            )
        })?;
        index_entity_depload(&source).container_count
    } else {
        0
    };
    Ok(SpkWorkspaceDeploadStatus {
        depload_path: normalize_path(&depload_path),
        exists,
        container_count,
    })
}

pub fn prepare_spk_workspace_depload_basis(
    workspace_root: &Path,
    _pending_depload_patches: &[TextPatch],
) -> Result<PrepareSpkWorkspaceDeploadBasisReport, String> {
    let before = inspect_spk_workspace_depload(workspace_root)?;
    let status = ensure_spk_workspace_depload_file(workspace_root)?;
    let mut warnings = Vec::new();
    if !before.exists && status.exists {
        warnings.push("Created minimal workspace depload file.".to_string());
    } else if status.exists {
        warnings.push(format!(
            "Workspace depload ready ({} container(s)).",
            status.container_count
        ));
    }
    Ok(PrepareSpkWorkspaceDeploadBasisReport {
        depload_path: status.depload_path.clone(),
        status,
        patches: Vec::new(),
        warnings,
        blocked: false,
        blocking_error: None,
    })
}

fn build_sound_container_block(container_hash: &str, resource_hashes: &[String]) -> String {
    let children = resource_hashes
        .iter()
        .map(|hash| {
            format!(
                "    <CSoundResource ID=\"{}\" />",
                format_depload_unknown_id(hash)
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "<CBinaryResourceContainer ID=\"{}\">\n{}\n  </CBinaryResourceContainer>",
        format_depload_unknown_id(container_hash),
        children
    )
}

fn find_depload_append_position(source: &str) -> Result<usize, String> {
    source
        .rfind(DEPLOAD_ROOT_CLOSE_TAG)
        .ok_or_else(|| "failed to locate closing </root> tag in depload file".to_string())
}

fn depload_resource_id_matches(stored_id: &str, raw_hash: &str) -> bool {
    let normalized = raw_hash.trim().to_uppercase();
    if stored_id.eq_ignore_ascii_case(&normalized) {
        return true;
    }
    parse_depload_unknown_id(stored_id)
        .map(|id| id.eq_ignore_ascii_case(&normalized))
        .unwrap_or(false)
}

fn global_sound_resource_exists(index: &DepLoadIndex, resource_hash: &str) -> bool {
    index.containers.iter().any(|container| {
        container.child_resources.iter().any(|child| {
            child.resource_type == "CSoundResource"
                && depload_resource_id_matches(&child.resource_id, resource_hash)
        })
    })
}

fn container_has_sound_resource(container: &DepLoadContainerEntry, resource_hash: &str) -> bool {
    container.child_resources.iter().any(|child| {
        child.resource_type == "CSoundResource"
            && depload_resource_id_matches(&child.resource_id, resource_hash)
    })
}

fn prepare_extend_container_patch(
    depload_path: &Path,
    container: &DepLoadContainerEntry,
    new_resource_hashes: &[String],
    virtual_source: &str,
) -> Result<Option<TextPatch>, String> {
    if new_resource_hashes.is_empty() {
        return Ok(None);
    }

    let block = &virtual_source[container.block_start..container.block_end];
    let close_rel = block
        .rfind(CONTAINER_CLOSE_TAG)
        .ok_or_else(|| "failed to locate closing CBinaryResourceContainer tag".to_string())?;
    let insert_pos = container.block_start + close_rel;
    let insert_text: String = new_resource_hashes
        .iter()
        .map(|hash| {
            format!(
                "\n    <CSoundResource ID=\"{}\" />",
                format_depload_unknown_id(hash)
            )
        })
        .collect();

    Ok(Some(TextPatch {
        file_path: normalize_path(depload_path),
        label: format!("{SPK_DEPLOAD_PREPARE_LABEL_PREFIX}: extend sound container"),
        value_start: insert_pos,
        value_end: insert_pos,
        old_text: String::new(),
        new_text: insert_text,
    }))
}

fn filter_non_spk_prepare_deplog_patches(
    pending_depload_patches: &[TextPatch],
    file_path_display: &str,
) -> Vec<TextPatch> {
    pending_depload_patches
        .iter()
        .filter(|patch| {
            paths_refer_to_same_file(&patch.file_path, file_path_display)
                && !is_spk_depload_prepare_patch(patch)
                && !is_entity_depload_insert_patch(patch)
        })
        .cloned()
        .collect()
}

fn spk_id_from_xml_path(spk_xml_path: &Path) -> Option<String> {
    let name = spk_xml_path.file_name()?.to_str()?;
    let lower = name.to_ascii_lowercase();
    let base = lower.strip_suffix(".spk.xml")?;
    normalize_spk_id(base)
}

fn filter_spk_xml_patches_for_file(
    spk_xml_patches: &[TextPatch],
    spk_xml_path: &Path,
) -> Vec<TextPatch> {
    let file_path_display = normalize_path(spk_xml_path);
    spk_xml_patches
        .iter()
        .filter(|patch| paths_refer_to_same_file(&patch.file_path, &file_path_display))
        .cloned()
        .collect()
}

fn read_effective_spk_xml_source(
    spk_xml_path: &Path,
    spk_xml_patches: &[TextPatch],
) -> Result<String, String> {
    let disk_source = fs::read_to_string(spk_xml_path).map_err(|err| {
        format!(
            "failed to read SPK XML {}: {err}",
            spk_xml_path.display()
        )
    })?;
    let file_pending = filter_spk_xml_patches_for_file(spk_xml_patches, spk_xml_path);
    if file_pending.is_empty() {
        return Ok(disk_source);
    }
    apply_patches(&disk_source, &file_pending)
        .map_err(|err| format!("failed to apply pending SPK XML patches: {err}"))
}

pub fn resolve_effective_spk_id_for_object(
    disk_xml: &str,
    effective_xml: &str,
    disk_spk_id: &str,
) -> Result<String, String> {
    let object_index = find_spk_object_index_for_disk_file(disk_xml, disk_spk_id)?;
    resolve_spk_descriptor_id_for_object(effective_xml, object_index)
}

fn find_spk_object_index_for_disk_file(disk_xml: &str, disk_spk_id: &str) -> Result<usize, String> {
    let disk_index = index_spk_xml(disk_xml);
    if let Some(entry) = disk_index
        .objects
        .iter()
        .find(|entry| entry.object_id.eq_ignore_ascii_case(disk_spk_id))
    {
        return Ok(entry.index);
    }

    let root_start = disk_xml
        .find("<Root>")
        .ok_or_else(|| "missing Root element".to_string())?;
    let root_end = disk_xml
        .find("</Root>")
        .ok_or_else(|| "missing closing Root element".to_string())?;
    let root_body_start = root_start + "<Root>".len();
    let object_blocks = collect_top_level_elem_blocks(disk_xml, root_body_start, root_end);
    for (object_index, (block_start, block_end)) in object_blocks.into_iter().enumerate() {
        let block = &disk_xml[block_start..block_end];
        if read_object_id_hex(block)
            .is_some_and(|descriptor_id| descriptor_id.eq_ignore_ascii_case(disk_spk_id))
        {
            return Ok(object_index);
        }
    }

    if disk_index.objects.len() == 1 {
        return Ok(0);
    }

    Err(format!(
        "no SPK XML object matches workspace file id {disk_spk_id}"
    ))
}

fn collect_top_level_elem_blocks(source: &str, start: usize, end: usize) -> Vec<(usize, usize)> {
    let mut blocks = Vec::new();
    let slice = &source[start..end];
    let mut cursor = 0usize;
    while cursor < slice.len() {
        let Some(rel_open) = slice[cursor..].find("<Elem>") else {
            break;
        };
        let open = cursor + rel_open;
        let body_start = open + "<Elem>".len();
        let Some(body_end) = find_matching_close_tag(slice, body_start, "Elem") else {
            break;
        };
        let block_end = body_end + "</Elem>".len();
        blocks.push((start + open, start + block_end));
        cursor = block_end;
    }
    blocks
}

fn find_matching_close_tag(source: &str, body_start: usize, tag_name: &str) -> Option<usize> {
    let open_tag = format!("<{tag_name}>");
    let close_tag = format!("</{tag_name}>");
    let mut depth = 0i32;
    let mut cursor = body_start;
    while cursor < source.len() {
        let rel = source[cursor..].find('<')?;
        let tag_start = cursor + rel;
        let tag_end = find_tag_close_angle(source, tag_start)?;
        let tag_body = source[tag_start + 1..tag_end].trim();
        if tag_body.starts_with(&open_tag[1..open_tag.len() - 1])
            && !tag_body.starts_with('/')
            && !tag_body.ends_with('/')
        {
            depth += 1;
        } else if source[tag_start..].starts_with(&close_tag) {
            depth -= 1;
            if depth == 0 {
                return Some(tag_start);
            }
        }
        cursor = tag_end;
    }
    None
}

fn find_tag_close_angle(source: &str, tag_start: usize) -> Option<usize> {
    source[tag_start..].find('>').map(|rel| tag_start + rel + 1)
}

fn read_object_id_hex(block: &str) -> Option<String> {
    let type_pos = block.find("<type>")?;
    let before_type = &block[..type_pos];
    let mut last_id = None;
    let mut cursor = 0usize;
    while let Some(open) = before_type[cursor..].find("<Id>") {
        let value_start = cursor + open + "<Id>".len();
        let close = before_type[value_start..].find("</Id>")?;
        let value = before_type[value_start..value_start + close].trim();
        if value.len() == 8 && value.chars().all(|ch| ch.is_ascii_hexdigit()) {
            last_id = Some(value.to_ascii_lowercase());
        }
        cursor = value_start + close + "</Id>".len();
    }
    let after_type = &block[type_pos..];
    let mut cursor = 0usize;
    while let Some(open) = after_type[cursor..].find("<Id>") {
        let value_start = cursor + open + "<Id>".len();
        let close = after_type[value_start..].find("</Id>")?;
        let value = after_type[value_start..value_start + close].trim();
        if value.len() == 8 && value.chars().all(|ch| ch.is_ascii_hexdigit()) {
            last_id = Some(value.to_ascii_lowercase());
        }
        cursor = value_start + close + "</Id>".len();
    }
    last_id
}

fn normalize_resource_hash(raw: &str) -> Option<String> {
    if let Some(parsed) = parse_depload_unknown_id(raw) {
        return Some(parsed);
    }
    let trimmed = raw.trim().to_uppercase();
    if trimmed.len() == 8 && trimmed.chars().all(|ch| ch.is_ascii_hexdigit()) {
        Some(trimmed)
    } else {
        None
    }
}

fn collect_container_sound_hashes(container: &DepLoadContainerEntry) -> HashSet<String> {
    container
        .child_resources
        .iter()
        .filter(|child| child.resource_type == "CSoundResource")
        .filter_map(|child| normalize_resource_hash(&child.resource_id))
        .collect()
}

fn desired_hash_set(desired_hashes: &[String]) -> HashSet<String> {
    desired_hashes
        .iter()
        .map(|hash| hash.trim().to_ascii_uppercase())
        .collect()
}

fn container_matches_desired_hashes(
    container: &DepLoadContainerEntry,
    desired_hashes: &[String],
) -> bool {
    collect_container_sound_hashes(container) == desired_hash_set(desired_hashes)
}

fn container_block_patch_span(container: &DepLoadContainerEntry, source: &str) -> (usize, usize) {
    let span_start = source[..container.block_start]
        .rfind('\n')
        .map(|index| index + 1)
        .unwrap_or(0);
    (span_start, container.block_end)
}

fn prepare_remove_container_patch(
    depload_path: &Path,
    container: &DepLoadContainerEntry,
    virtual_source: &str,
) -> TextPatch {
    let (value_start, value_end) = container_block_patch_span(container, virtual_source);
    TextPatch {
        file_path: normalize_path(depload_path),
        label: format!("{SPK_DEPLOAD_PREPARE_LABEL_PREFIX}: remove migrated container"),
        value_start,
        value_end,
        old_text: virtual_source[value_start..value_end].to_string(),
        new_text: String::new(),
    }
}

fn prepare_replace_container_patch(
    depload_path: &Path,
    container: &DepLoadContainerEntry,
    container_hash: &str,
    desired_hashes: &[String],
    virtual_source: &str,
) -> TextPatch {
    let block = normalize_depload_container_block_for_workspace(&build_sound_container_block(
        container_hash,
        desired_hashes,
    ));
    let (value_start, value_end) = container_block_patch_span(container, virtual_source);
    TextPatch {
        file_path: normalize_path(depload_path),
        label: format!("{SPK_DEPLOAD_PREPARE_LABEL_PREFIX}: sync sound container"),
        value_start,
        value_end,
        old_text: virtual_source[value_start..value_end].to_string(),
        new_text: block,
    }
}

fn prepare_append_container_patch(
    file_path_display: &str,
    container_hash: &str,
    desired_hashes: &[String],
    virtual_source: &str,
) -> Result<TextPatch, String> {
    let block = normalize_depload_container_block_for_workspace(&build_sound_container_block(
        container_hash,
        desired_hashes,
    ));
    let insert_position = find_depload_append_position(virtual_source)?;
    Ok(TextPatch {
        file_path: file_path_display.to_string(),
        label: format!("{SPK_DEPLOAD_PREPARE_LABEL_PREFIX}: append sound container"),
        value_start: insert_position,
        value_end: insert_position,
        old_text: String::new(),
        new_text: format!("\n{block}\n"),
    })
}

fn sync_sound_container_to_desired_hashes(
    depload_path: &Path,
    file_path_display: &str,
    disk_source: &str,
    virtual_source: &str,
    container_hash: &str,
    desired_hashes: &[String],
    previous_container_hash: Option<&str>,
    id_changed: bool,
) -> Result<(Vec<TextPatch>, Vec<String>, bool), String> {
    let mut patches = Vec::new();
    let mut warnings = Vec::new();
    let virtual_index = index_entity_depload(virtual_source);
    let target_on_virtual = find_container_by_depload_id(&virtual_index, container_hash);

    if id_changed && target_on_virtual.is_none() {
        if let Some(previous_hash) = previous_container_hash {
            if find_container_by_depload_id(&virtual_index, previous_hash).is_some() {
                let disk_index = index_entity_depload(disk_source);
                if let Some(old_disk) =
                    find_container_by_depload_id(&disk_index, previous_hash)
                {
                    if desired_hashes.is_empty() {
                        patches.push(prepare_remove_container_patch(
                            depload_path,
                            old_disk,
                            disk_source,
                        ));
                        warnings.push(format!(
                            "Removed migrated sound container {previous_hash}."
                        ));
                        return Ok((patches, warnings, true));
                    }

                    let patch = prepare_replace_container_patch(
                        depload_path,
                        old_disk,
                        container_hash,
                        desired_hashes,
                        disk_source,
                    );
                    patches.push(patch);
                    warnings.push(format!(
                        "Migrated sound container {previous_hash} -> {container_hash}."
                    ));
                    return Ok((patches, warnings, true));
                }
            }
        }
    }

    let references_changed = if let Some(existing) = target_on_virtual {
        let changed = !container_matches_desired_hashes(existing, desired_hashes);
        if changed {
            let disk_index = index_entity_depload(disk_source);
            let disk_container = find_container_by_depload_id(&disk_index, container_hash)
                .ok_or_else(|| {
                    format!(
                        "sound container {container_hash} missing on disk during reconcile"
                    )
                })?;
            let patch = prepare_replace_container_patch(
                depload_path,
                disk_container,
                container_hash,
                desired_hashes,
                disk_source,
            );
            patches.push(patch);
            warnings.push(format!(
                "Synchronized sound container {container_hash} to effective SPK XML references."
            ));
        } else {
            warnings.push(format!(
                "Container {container_hash} already matches effective SPK XML references."
            ));
        }
        changed
    } else if desired_hashes.is_empty() {
        false
    } else {
        let append_patch = prepare_append_container_patch(
            file_path_display,
            container_hash,
            desired_hashes,
            disk_source,
        )?;
        patches.push(append_patch);
        warnings.push(format!(
            "Prepared sound container {container_hash} with {} CSoundResource entr(y/ies).",
            desired_hashes.len()
        ));
        true
    };

    Ok((patches, warnings, references_changed))
}

fn prepare_spk_sound_depload_from_source(
    workspace_root: &Path,
    exported_spk_id: &str,
    xml_source: &str,
    pending_depload_patches: &[TextPatch],
) -> Result<PrepareSpkSoundDeploadReport, String> {
    let exported_id = normalize_spk_id(exported_spk_id)
        .ok_or_else(|| format!("invalid exported SPK id: {exported_spk_id}"))?;

    let (default_event_ids, event_ref_ids, unique_sound_spk_ids) =
        collect_sound_spk_references_from_xml(xml_source, &exported_id)?;

    let exported_spk_path = soundbinary_spk_path(&exported_id);
    let container_hash = hash_soundbinary_spk_path(&exported_id)?;

    let unique_sound_spk_paths: Vec<String> = unique_sound_spk_ids
        .iter()
        .map(|id| soundbinary_spk_path(id))
        .collect();

    let sound_resource_hashes: Vec<String> = unique_sound_spk_ids
        .iter()
        .map(|id| hash_soundbinary_spk_path(id))
        .collect::<Result<Vec<_>, _>>()?;

    let depload_path = workspace_depload_path(workspace_root);
    let file_path_display = normalize_path(&depload_path);

    let filtered_pending = filter_non_spk_prepare_deplog_patches(pending_depload_patches, &file_path_display);

    ensure_spk_workspace_depload_file(workspace_root)?;
    let virtual_source = read_virtual_depload_source(&depload_path, &filtered_pending)?;

    if virtual_source.trim().is_empty() {
        return Err("workspace depload file is empty after ensure".to_string());
    }

    let index = index_entity_depload(&virtual_source);
    let container_exists = find_container_by_depload_id(&index, &container_hash).is_some();

    let mut skipped_existing_resource_hashes = Vec::new();
    let mut hashes_to_add = Vec::new();

    for hash in &sound_resource_hashes {
        if global_sound_resource_exists(&index, hash) {
            skipped_existing_resource_hashes.push(hash.clone());
        } else {
            hashes_to_add.push(hash.clone());
        }
    }

    let mut patches = Vec::new();
    let mut warnings = Vec::new();

    if let Some(existing_container) = find_container_by_depload_id(&index, &container_hash) {
        let extend_hashes: Vec<String> = hashes_to_add
            .iter()
            .filter(|hash| !container_has_sound_resource(existing_container, hash))
            .cloned()
            .collect();

        if extend_hashes.is_empty() {
            warnings.push(format!(
                "Container {container_hash} already exists with required sound resources; skipped extend."
            ));
        } else if let Some(patch) = prepare_extend_container_patch(
            &depload_path,
            existing_container,
            &extend_hashes,
            &virtual_source,
        )? {
            patches.push(patch);
            warnings.push(format!(
                "Extended container {container_hash} with {} CSoundResource entr(y/ies).",
                extend_hashes.len()
            ));
        }
    } else if hashes_to_add.is_empty() {
        warnings.push(format!(
            "All sound resources for container {container_hash} already exist in workspace depload; skipped container insert."
        ));
    } else {
        let block = normalize_depload_container_block_for_workspace(&build_sound_container_block(
            &container_hash,
            &hashes_to_add,
        ));
        let insert_position = find_depload_append_position(&virtual_source)?;
        patches.push(TextPatch {
            file_path: file_path_display.clone(),
            label: format!("{SPK_DEPLOAD_PREPARE_LABEL_PREFIX}: append sound container"),
            value_start: insert_position,
            value_end: insert_position,
            old_text: String::new(),
            new_text: format!("\n{block}\n"),
        });
        warnings.push(format!(
            "Prepared sound container {container_hash} with {} CSoundResource entr(y/ies).",
            hashes_to_add.len()
        ));
    }

    for hash in &skipped_existing_resource_hashes {
        warnings.push(format!(
            "Sound resource {hash} already exists in workspace depload; skipped duplicate."
        ));
    }

    Ok(PrepareSpkSoundDeploadReport {
        depload_path: file_path_display,
        patches,
        warnings,
        blocked: false,
        blocking_error: None,
        exported_spk_id: exported_id,
        exported_spk_path,
        container_hash,
        default_event_ids,
        event_ref_ids,
        unique_sound_spk_ids,
        unique_sound_spk_paths,
        sound_resource_hashes,
        duplicates: SpkDeploadDuplicateStatus {
            container_exists,
            skipped_existing_resource_hashes,
        },
    })
}

pub fn reconcile_spk_sound_depload_for_save(
    workspace_root: &Path,
    spk_xml_path: &Path,
    spk_xml_patches: &[TextPatch],
    pending_depload_patches: &[TextPatch],
) -> Result<ReconcileSpkSoundDeploadReport, String> {
    let disk_spk_id = spk_id_from_xml_path(spk_xml_path).ok_or_else(|| {
        format!(
            "could not determine SPK id from workspace file name {}",
            spk_xml_path.display()
        )
    })?;

    let disk_xml = fs::read_to_string(spk_xml_path).map_err(|err| {
        format!(
            "failed to read SPK XML {}: {err}",
            spk_xml_path.display()
        )
    })?;
    let effective_xml = read_effective_spk_xml_source(spk_xml_path, spk_xml_patches)?;
    let new_spk_id = resolve_effective_spk_id_for_object(&disk_xml, &effective_xml, &disk_spk_id)?;

    let (default_event_ids, event_ref_ids, unique_sound_spk_ids) =
        collect_sound_spk_references_from_xml(&effective_xml, &new_spk_id)?;

    let sound_resource_hashes: Vec<String> = unique_sound_spk_ids
        .iter()
        .map(|id| hash_soundbinary_spk_path(id))
        .collect::<Result<Vec<_>, _>>()?;

    let exported_spk_path = soundbinary_spk_path(&new_spk_id);
    let container_hash = hash_soundbinary_spk_path(&new_spk_id)?;
    let unique_sound_spk_paths: Vec<String> = unique_sound_spk_ids
        .iter()
        .map(|id| soundbinary_spk_path(id))
        .collect();

    let id_changed = !disk_spk_id.eq_ignore_ascii_case(&new_spk_id);
    let previous_container_hash = if id_changed {
        Some(hash_soundbinary_spk_path(&disk_spk_id)?)
    } else {
        None
    };

    let depload_path = workspace_depload_path(workspace_root);
    let file_path_display = normalize_path(&depload_path);
    let filtered_pending =
        filter_non_spk_prepare_deplog_patches(pending_depload_patches, &file_path_display);

    ensure_spk_workspace_depload_file(workspace_root)?;
    let disk_deplog_source = fs::read_to_string(&depload_path).map_err(|err| {
        format!(
            "failed to read workspace depload {}: {err}",
            depload_path.display()
        )
    })?;
    let virtual_source = read_virtual_depload_source(&depload_path, &filtered_pending)?;
    if virtual_source.trim().is_empty() {
        return Err("workspace depload file is empty after ensure".to_string());
    }

    let index = index_entity_depload(&virtual_source);
    let container_exists = find_container_by_depload_id(&index, &container_hash).is_some();

    let (patches, warnings, references_changed) = sync_sound_container_to_desired_hashes(
        &depload_path,
        &file_path_display,
        &disk_deplog_source,
        &virtual_source,
        &container_hash,
        &sound_resource_hashes,
        previous_container_hash.as_deref(),
        id_changed,
    )?;

    let duplicates = SpkDeploadDuplicateStatus {
        container_exists,
        skipped_existing_resource_hashes: Vec::new(),
    };

    Ok(ReconcileSpkSoundDeploadReport {
        depload_path: file_path_display,
        patches,
        warnings,
        blocked: false,
        blocking_error: None,
        exported_spk_id: new_spk_id,
        exported_spk_path,
        container_hash,
        default_event_ids,
        event_ref_ids,
        unique_sound_spk_ids,
        unique_sound_spk_paths,
        sound_resource_hashes,
        duplicates,
        disk_spk_id,
        previous_container_hash,
        id_changed,
        references_changed,
    })
}

pub fn prepare_spk_sound_depload(
    workspace_root: &Path,
    exported_spk_id: &str,
    spk_xml_path: &Path,
    pending_depload_patches: &[TextPatch],
) -> Result<PrepareSpkSoundDeploadReport, String> {
    let xml_source = fs::read_to_string(spk_xml_path).map_err(|err| {
        format!(
            "failed to read SPK XML {}: {err}",
            spk_xml_path.display()
        )
    })?;
    prepare_spk_sound_depload_from_source(
        workspace_root,
        exported_spk_id,
        &xml_source,
        pending_depload_patches,
    )
}

pub fn validate_spk_depload_for_save(source: &str, file_path: &str) -> Vec<ValidationMessage> {
    let mut validations = Vec::new();
    if source.trim().is_empty() {
        validations.push(ValidationMessage {
            file_path: file_path.to_string(),
            severity: ValidationSeverity::Error,
            message: "SPK depload file is empty".to_string(),
        });
        return validations;
    }

    if !source.contains("<root") || !source.contains(DEPLOAD_ROOT_CLOSE_TAG) {
        validations.push(ValidationMessage {
            file_path: file_path.to_string(),
            severity: ValidationSeverity::Error,
            message: "SPK depload file is missing <root> structure".to_string(),
        });
        return validations;
    }

    let index = index_entity_depload(source);
    validations.push(ValidationMessage {
        file_path: file_path.to_string(),
        severity: ValidationSeverity::Ok,
        message: format!(
            "SPK depload save validation OK ({} container(s))",
            index.container_count
        ),
    });
    validations
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_workspace() -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("spk_depload_test_{nanos}"));
        fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    const ISSUE_97_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Root>
  <Elem>
    <Id>322148</Id>
    <type>SwitchEventDescriptor</type>
    <Id>0004ea64</Id>
    <defaultEvent>0004eaa6</defaultEvent>
    <m_elements>
      <Elem><eventRef>00110bc7</eventRef></Elem>
      <Elem><eventRef>0004eaa6</eventRef></Elem>
      <Elem><eventRef>0004eaa6</eventRef></Elem>
      <Elem><eventRef>0004eaa6</eventRef></Elem>
    </m_elements>
  </Elem>
</Root>"#;

    #[test]
    fn collect_sound_spk_references_deduplicates_event_refs() {
        let (default_events, event_refs, unique_ids) =
            collect_sound_spk_references_from_xml(ISSUE_97_XML, "0004ea64").expect("collect");
        assert_eq!(default_events, vec!["0004EAA6".to_string()]);
        assert_eq!(
            event_refs,
            vec![
                "00110BC7".to_string(),
                "0004EAA6".to_string(),
                "0004EAA6".to_string(),
                "0004EAA6".to_string(),
            ]
        );
        assert_eq!(
            unique_ids,
            vec![
                "0004EA64".to_string(),
                "0004EAA6".to_string(),
                "00110BC7".to_string(),
            ]
        );
    }

    #[test]
    fn hash_soundbinary_spk_path_matches_p9mm_fire_sound() {
        let hash = hash_soundbinary_spk_path("0004EA64").expect("hash");
        assert_eq!(hash, "AE429E85");
    }

    #[test]
    fn inspect_missing_workspace_depload_reports_not_exists() {
        let workspace = temp_workspace();
        let status = inspect_spk_workspace_depload(&workspace).expect("inspect");
        assert!(!status.exists);
        assert_eq!(status.container_count, 0);
        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_basis_creates_missing_depload_file() {
        let workspace = temp_workspace();
        let report = prepare_spk_workspace_depload_basis(&workspace, &[]).expect("basis");
        assert!(report.patches.is_empty());
        assert!(report.status.exists);
        assert_eq!(report.status.container_count, 0);
        let status = inspect_spk_workspace_depload(&workspace).expect("inspect");
        assert!(status.exists);
        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_sound_depload_builds_container_for_issue_97_fixture() {
        let workspace = temp_workspace();
        let xml_path = workspace.join("0004ea64.spk.xml");
        fs::write(&xml_path, ISSUE_97_XML).expect("write xml");

        let report = prepare_spk_sound_depload(&workspace, "0004EA64", &xml_path, &[])
            .expect("prepare");

        assert!(!report.blocked);
        assert_eq!(report.exported_spk_id, "0004EA64");
        assert_eq!(report.unique_sound_spk_ids.len(), 3);
        assert_eq!(report.sound_resource_hashes.len(), 3);
        assert!(!report.duplicates.container_exists);
        assert_eq!(report.duplicates.skipped_existing_resource_hashes.len(), 0);
        assert!(
            report
                .patches
                .iter()
                .any(|patch| patch.label.contains("append sound container")),
            "expected sound container insert"
        );

        let depload_path = workspace_depload_path(&workspace);
        let disk_source = fs::read_to_string(&depload_path).expect("read depload");
        let virtual_source =
            apply_patches(&disk_source, &report.patches).expect("apply all prepare patches");
        let index = index_entity_depload(&virtual_source);
        let container =
            find_container_by_depload_id(&index, &report.container_hash).expect("container");
        let sound_children: Vec<_> = container
            .child_resources
            .iter()
            .filter(|child| child.resource_type == "CSoundResource")
            .collect();
        assert_eq!(sound_children.len(), 3);

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_sound_depload_extends_existing_container_without_duplicates() {
        let workspace = temp_workspace();
        let xml_path = workspace.join("0004ea64.spk.xml");
        fs::write(&xml_path, ISSUE_97_XML).expect("write xml");

        let first = prepare_spk_sound_depload(&workspace, "0004EA64", &xml_path, &[])
            .expect("first prepare");
        let depload_path = workspace_depload_path(&workspace);
        let disk_source = fs::read_to_string(&depload_path).expect("read depload");
        let after_first =
            apply_patches(&disk_source, &first.patches).expect("apply first patches");
        fs::write(&depload_path, after_first).expect("write patched depload");

        let second = prepare_spk_sound_depload(&workspace, "0004EA64", &xml_path, &[])
            .expect("second prepare");

        assert!(second.duplicates.container_exists);
        assert!(second.patches.is_empty());
        assert!(
            second
                .warnings
                .iter()
                .any(|warning| warning.contains("already exists with required sound resources")),
            "expected skip warning on re-prepare"
        );

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn prepare_sound_depload_skips_globally_existing_sound_resources() {
        let workspace = temp_workspace();
        let xml_path = workspace.join("0004ea64.spk.xml");
        fs::write(&xml_path, ISSUE_97_XML).expect("write xml");

        let existing_hash = hash_soundbinary_spk_path("0004EA64").expect("hash");
        let seed = format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<root>
  <CBinaryResourceContainer ID="__Unknown\DEADBEEF">
    <CSoundResource ID="__Unknown\{existing_hash}" />
  </CBinaryResourceContainer>
</root>"#
        );
        fs::write(workspace_depload_path(&workspace), seed).expect("seed depload");

        let report = prepare_spk_sound_depload(&workspace, "0004EA64", &xml_path, &[])
            .expect("prepare");

        assert!(
            report
                .duplicates
                .skipped_existing_resource_hashes
                .contains(&existing_hash)
        );
        let patch_text = report
            .patches
            .iter()
            .map(|patch| patch.new_text.as_str())
            .collect::<String>();
        assert!(
            !patch_text.contains(&format!(
                "<CSoundResource ID=\"__Unknown\\{existing_hash}\""
            )),
            "should not duplicate globally existing CSoundResource"
        );

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn parse_depload_unknown_id_roundtrip_for_resource_ids() {
        let formatted = format_depload_unknown_id("AE429E85");
        assert_eq!(parse_depload_unknown_id(&formatted).as_deref(), Some("AE429E85"));
    }

    fn tag_value_patch(
        xml_path: &Path,
        tag_name: &str,
        label: &str,
        new_value: &str,
    ) -> TextPatch {
        let source = fs::read_to_string(xml_path).expect("read xml");
        let open_tag = format!("<{tag_name}>");
        let close_tag = format!("</{tag_name}>");
        let open = source.find(&open_tag).expect("open tag");
        let value_start = open + open_tag.len();
        let close_rel = source[value_start..]
            .find(&close_tag)
            .expect("close tag");
        let value_end = value_start + close_rel;
        TextPatch {
            file_path: normalize_path(xml_path),
            label: label.to_string(),
            value_start,
            value_end,
            old_text: source[value_start..value_end].to_string(),
            new_text: new_value.to_string(),
        }
    }

    fn descriptor_id_patch(xml_path: &Path, new_id: &str) -> TextPatch {
        let source = fs::read_to_string(xml_path).expect("read xml");
        let type_pos = source.find("<type>").expect("type tag");
        let after_type = &source[type_pos..];
        let open_rel = after_type.find("<Id>").expect("descriptor Id after type");
        let value_start = type_pos + open_rel + "<Id>".len();
        let close_rel = source[value_start..]
            .find("</Id>")
            .expect("descriptor Id close");
        let value_end = value_start + close_rel;
        TextPatch {
            file_path: normalize_path(xml_path),
            label: "Object[0].SwitchEventDescriptor.Id.descriptor".to_string(),
            value_start,
            value_end,
            old_text: source[value_start..value_end].to_string(),
            new_text: new_id.to_string(),
        }
    }

    fn default_event_patch(xml_path: &Path, new_event_id: &str) -> TextPatch {
        tag_value_patch(
            xml_path,
            "defaultEvent",
            "Object[0].SwitchEventDescriptor.defaultEvent",
            new_event_id,
        )
    }

    fn seed_sound_container(workspace: &Path, spk_id: &str, resource_spk_ids: &[&str]) {
        ensure_spk_workspace_depload_file(workspace).expect("ensure depload");
        let container_hash = hash_soundbinary_spk_path(spk_id).expect("container hash");
        let resource_hashes: Vec<String> = resource_spk_ids
            .iter()
            .map(|id| hash_soundbinary_spk_path(id).expect("resource hash"))
            .collect();
        let block = normalize_depload_container_block_for_workspace(&build_sound_container_block(
            &container_hash,
            &resource_hashes,
        ));
        let depload_path = workspace_depload_path(workspace);
        let source = fs::read_to_string(&depload_path).expect("read depload");
        let insert_position = find_depload_append_position(&source).expect("append position");
        let patch = TextPatch {
            file_path: normalize_path(&depload_path),
            label: format!("{SPK_DEPLOAD_PREPARE_LABEL_PREFIX}: test seed"),
            value_start: insert_position,
            value_end: insert_position,
            old_text: String::new(),
            new_text: format!("\n{block}\n"),
        };
        let updated = apply_patches(&source, &[patch]).expect("apply seed");
        fs::write(&depload_path, updated).expect("write seed");
    }

    fn container_sound_hashes(container: &DepLoadContainerEntry) -> Vec<String> {
        let mut hashes: Vec<String> = collect_container_sound_hashes(container).into_iter().collect();
        hashes.sort();
        hashes
    }

    fn assert_virtual_container_matches_report(
        workspace: &Path,
        report: &ReconcileSpkSoundDeploadReport,
    ) {
        let depload_path = workspace_depload_path(workspace);
        let disk_source = fs::read_to_string(&depload_path).expect("read depload");
        let virtual_source =
            apply_patches(&disk_source, &report.patches).expect("apply reconcile patches");
        let index = index_entity_depload(&virtual_source);
        let container =
            find_container_by_depload_id(&index, &report.container_hash).expect("target container");
        let mut expected = report.sound_resource_hashes.clone();
        expected.sort();
        assert_eq!(container_sound_hashes(container), expected);
    }

    fn find_line_start(source: &str, offset: usize) -> usize {
        source[..offset]
            .rfind('\n')
            .map(|index| index + 1)
            .unwrap_or(0)
    }

    fn assert_workspace_container_indent(source: &str, container_hash: &str) {
        let index = index_entity_depload(source);
        let container = find_container_by_depload_id(&index, container_hash)
            .expect("container for indent assertion");

        let line_start = find_line_start(source, container.block_start);
        let line_end = source[container.block_start..]
            .find('\n')
            .map(|rel| container.block_start + rel)
            .unwrap_or(source.len());
        let opening_line = &source[line_start..line_end];
        assert!(
            opening_line.starts_with("  <CBinaryResourceContainer"),
            "opening tag must have exactly 2 spaces, got: {opening_line:?}"
        );
        assert!(
            !opening_line.starts_with("   <"),
            "opening tag must not have more than 2 spaces: {opening_line:?}"
        );

        let block_end_line_start = find_line_start(source, container.block_end);
        let block_end_line_end = source[container.block_end..]
            .find('\n')
            .map(|rel| container.block_end + rel)
            .unwrap_or(source.len());
        let closing_line = &source[block_end_line_start..block_end_line_end];
        assert!(
            closing_line.starts_with("  </CBinaryResourceContainer>"),
            "closing tag must have exactly 2 spaces, got: {closing_line:?}"
        );

        let block = &source[container.block_start..container.block_end];
        for line in block.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("<CSoundResource") {
                assert!(
                    line.starts_with("    <CSoundResource"),
                    "CSoundResource child must have 4 spaces, got: {line:?}"
                );
                assert!(
                    !line.starts_with("     <"),
                    "CSoundResource child must not have more than 4 spaces: {line:?}"
                );
            }
        }
    }

    #[test]
    fn reconcile_replace_preserves_workspace_container_indent() {
        let workspace = temp_workspace();
        let xml_path = workspace.join("0004ea64.spk.xml");
        fs::write(&xml_path, ISSUE_97_XML).expect("write xml");
        seed_sound_container(
            &workspace,
            "0004EA64",
            &["0004EA64", "0004EAA6", "00110BC7", "DEADBEEF"],
        );

        let xml_patch = default_event_patch(&xml_path, "0004eaa7");
        let report = reconcile_spk_sound_depload_for_save(
            &workspace,
            &xml_path,
            &[xml_patch],
            &[],
        )
        .expect("reconcile");
        assert!(report.references_changed);

        let depload_path = workspace_depload_path(&workspace);
        let virtual_source = apply_patches(
            &fs::read_to_string(&depload_path).expect("read depload"),
            &report.patches,
        )
        .expect("apply reconcile");
        assert_workspace_container_indent(&virtual_source, &report.container_hash);

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn reconcile_replace_indent_idempotent_on_repeat() {
        let workspace = temp_workspace();
        let xml_path = workspace.join("0004ea64.spk.xml");
        fs::write(&xml_path, ISSUE_97_XML).expect("write xml");
        seed_sound_container(
            &workspace,
            "0004EA64",
            &["0004EA64", "0004EAA6", "00110BC7", "DEADBEEF"],
        );

        let xml_patch = default_event_patch(&xml_path, "0004eaa7");
        let first_report = reconcile_spk_sound_depload_for_save(
            &workspace,
            &xml_path,
            &[xml_patch.clone()],
            &[],
        )
        .expect("first reconcile");

        let depload_path = workspace_depload_path(&workspace);
        let after_first = apply_patches(
            &fs::read_to_string(&depload_path).expect("read depload"),
            &first_report.patches,
        )
        .expect("apply first reconcile");
        fs::write(&depload_path, &after_first).expect("write first reconcile");
        assert_workspace_container_indent(&after_first, &first_report.container_hash);

        let second_report = reconcile_spk_sound_depload_for_save(
            &workspace,
            &xml_path,
            &[xml_patch],
            &[],
        )
        .expect("second reconcile");
        assert!(
            second_report.patches.is_empty(),
            "second reconcile without further changes must not emit patches"
        );
        assert_workspace_container_indent(&after_first, &second_report.container_hash);

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn reconcile_replace_repairs_over_indented_opening_line() {
        let workspace = temp_workspace();
        let xml_path = workspace.join("0004ea64.spk.xml");
        fs::write(&xml_path, ISSUE_97_XML).expect("write xml");

        let container_hash = hash_soundbinary_spk_path("0004EA64").expect("container hash");
        let resource_hashes: Vec<String> = ["0004EA64", "0004EAA6", "00110BC7", "DEADBEEF"]
            .iter()
            .map(|id| hash_soundbinary_spk_path(id).expect("resource hash"))
            .collect();
        let children = resource_hashes
            .iter()
            .map(|hash| format!("    <CSoundResource ID=\"{}\" />", format_depload_unknown_id(hash)))
            .collect::<Vec<_>>()
            .join("\n");
        let buggy_block = format!(
            "          <CBinaryResourceContainer ID=\"{}\">\n{children}\n  </CBinaryResourceContainer>",
            format_depload_unknown_id(&container_hash)
        );
        let seed = format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<root>
{buggy_block}
</root>"#
        );
        fs::write(workspace_depload_path(&workspace), seed).expect("seed buggy depload");

        let xml_patch = default_event_patch(&xml_path, "0004eaa7");
        let report = reconcile_spk_sound_depload_for_save(
            &workspace,
            &xml_path,
            &[xml_patch],
            &[],
        )
        .expect("reconcile");

        let depload_path = workspace_depload_path(&workspace);
        let virtual_source = apply_patches(
            &fs::read_to_string(&depload_path).expect("read depload"),
            &report.patches,
        )
        .expect("apply reconcile");
        assert_workspace_container_indent(&virtual_source, &report.container_hash);

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn reconcile_id_change_without_prior_export() {
        let workspace = temp_workspace();
        let xml_path = workspace.join("0004ea64.spk.xml");
        fs::write(&xml_path, ISSUE_97_XML).expect("write xml");
        seed_sound_container(
            &workspace,
            "0004EA64",
            &["0004EA64", "0004EAA6", "00110BC7"],
        );

        let xml_patch = descriptor_id_patch(&xml_path, "0004ea65");
        let report = reconcile_spk_sound_depload_for_save(
            &workspace,
            &xml_path,
            &[xml_patch],
            &[],
        )
        .expect("reconcile");

        assert!(report.id_changed);
        assert_eq!(report.disk_spk_id, "0004EA64");
        assert_eq!(report.exported_spk_id, "0004EA65");
        assert!(
            report
                .patches
                .iter()
                .any(|patch| patch.label.contains("sync sound container")
                    || patch.label.contains("Migrated sound container")),
            "expected old container migration or sync"
        );
        assert_virtual_container_matches_report(&workspace, &report);

        let old_hash = hash_soundbinary_spk_path("0004EA64").expect("old hash");
        let depload_path = workspace_depload_path(&workspace);
        let virtual_source = apply_patches(
            &fs::read_to_string(&depload_path).expect("read depload"),
            &report.patches,
        )
        .expect("apply");
        let index = index_entity_depload(&virtual_source);
        assert!(find_container_by_depload_id(&index, &old_hash).is_none());

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn reconcile_id_chain_supersedes_intermediate_prepare() {
        let workspace = temp_workspace();
        let xml_path = workspace.join("0004ea64.spk.xml");
        fs::write(&xml_path, ISSUE_97_XML).expect("write xml");
        seed_sound_container(
            &workspace,
            "0004EA64",
            &["0004EA64", "0004EAA6", "00110BC7"],
        );

        let intermediate_prepare = prepare_spk_sound_depload(&workspace, "0004EA65", &xml_path, &[])
            .expect("intermediate prepare");
        let xml_patch = descriptor_id_patch(&xml_path, "0004ea66");
        let report = reconcile_spk_sound_depload_for_save(
            &workspace,
            &xml_path,
            &[xml_patch],
            &intermediate_prepare.patches,
        )
        .expect("reconcile");

        assert_eq!(report.exported_spk_id, "0004EA66");
        assert_virtual_container_matches_report(&workspace, &report);

        let intermediate_hash = hash_soundbinary_spk_path("0004EA65").expect("intermediate hash");
        let depload_path = workspace_depload_path(&workspace);
        let virtual_source = apply_patches(
            &fs::read_to_string(&depload_path).expect("read depload"),
            &report.patches,
        )
        .expect("apply");
        let index = index_entity_depload(&virtual_source);
        assert!(find_container_by_depload_id(&index, &intermediate_hash).is_none());

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn reconcile_reference_only_change_syncs_container() {
        let workspace = temp_workspace();
        let xml_path = workspace.join("0004ea64.spk.xml");
        fs::write(&xml_path, ISSUE_97_XML).expect("write xml");
        seed_sound_container(
            &workspace,
            "0004EA64",
            &["0004EA64", "0004EAA6", "00110BC7", "DEADBEEF"],
        );

        let xml_patch = default_event_patch(&xml_path, "0004eaa7");
        let report = reconcile_spk_sound_depload_for_save(
            &workspace,
            &xml_path,
            &[xml_patch],
            &[],
        )
        .expect("reconcile");

        assert!(!report.id_changed);
        assert!(report.references_changed);
        assert!(report.default_event_ids.contains(&"0004EAA7".to_string()));
        assert_virtual_container_matches_report(&workspace, &report);

        let depload_path = workspace_depload_path(&workspace);
        let virtual_source = apply_patches(
            &fs::read_to_string(&depload_path).expect("read depload"),
            &report.patches,
        )
        .expect("apply");
        let index = index_entity_depload(&virtual_source);
        let container = find_container_by_depload_id(&index, &report.container_hash).expect("container");
        let orphan_hash = hash_soundbinary_spk_path("DEADBEEF").expect("orphan");
        assert!(
            !container_has_sound_resource(container, &orphan_hash),
            "stale reference hash should be removed"
        );

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn reconcile_combined_id_and_reference_change() {
        let workspace = temp_workspace();
        let xml_path = workspace.join("0004ea64.spk.xml");
        fs::write(&xml_path, ISSUE_97_XML).expect("write xml");
        seed_sound_container(
            &workspace,
            "0004EA64",
            &["0004EA64", "0004EAA6", "00110BC7"],
        );

        let mut patches = vec![descriptor_id_patch(&xml_path, "0004ea65")];
        patches.push(default_event_patch(&xml_path, "0004eaa7"));
        let report = reconcile_spk_sound_depload_for_save(
            &workspace,
            &xml_path,
            &patches,
            &[],
        )
        .expect("reconcile");

        assert!(report.id_changed);
        assert!(report.references_changed);
        assert_eq!(report.exported_spk_id, "0004EA65");
        assert_virtual_container_matches_report(&workspace, &report);

        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn reconcile_preserves_unrelated_entity_container() {
        let workspace = temp_workspace();
        let xml_path = workspace.join("0004ea64.spk.xml");
        fs::write(&xml_path, ISSUE_97_XML).expect("write xml");

        let foreign_block = r#"  <CBinaryResourceContainer ID="__Unknown\DEADBEEF">
    <CWeaponResource ID="__Unknown\CAFEBABE" />
  </CBinaryResourceContainer>"#;
        let seed = format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<root>
{foreign_block}
</root>"#
        );
        fs::write(workspace_depload_path(&workspace), seed).expect("seed foreign container");
        seed_sound_container(
            &workspace,
            "0004EA64",
            &["0004EA64", "0004EAA6", "00110BC7"],
        );

        let before = fs::read_to_string(workspace_depload_path(&workspace)).expect("read before");
        let report = reconcile_spk_sound_depload_for_save(
            &workspace,
            &xml_path,
            &[descriptor_id_patch(&xml_path, "0004ea65")],
            &[],
        )
        .expect("reconcile");
        let after = apply_patches(&before, &report.patches).expect("apply reconcile");
        assert!(after.contains(foreign_block));

        let _ = fs::remove_dir_all(workspace);
    }
}
