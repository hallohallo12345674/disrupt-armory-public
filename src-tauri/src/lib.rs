mod entity_depload;
mod entity_depload_format;
mod entity_hex_format;
mod entity_library;
mod entity_library_manifest;
mod entity_packing;
mod entity_templates;
mod hash;
mod item_list_assignment;
mod item_localization;
mod item_packing;
mod models;
mod packing;
mod patcher;
mod settings;
mod spk_container;
mod spk_corpus_scan;
mod spk_coverage_aggregate;
mod spk_coverage_export;
mod spk_decode;
mod spk_object;
mod spk_xml;
mod spk_crc;
mod spk_depload;
mod spk_encode;
mod spk_id_harden;
mod spk_preservation;
mod spk_source_match;
mod spk_write;
mod spk_xml_import;
mod spk_xml_index;
mod spk_xml_field_index;
mod templates;
mod workspace;
mod workspace_watch;
mod xml_indexer;

use models::{
    AppSettings, ChangeSet, CreateWorkspaceEntityLibraryReport, CustomLocalizationEntry,
    CustomLocalizationSaveReport, EntityPackReport, EntityTemplateEntry, ItemPackReport,
    ItemPackSourceValidation, LocalizationIndex, LocalizationSourceValidation,
    PrepareEntityDepLoadSyncReport, PrepareEntityTemplateInsertReport, PrepareItemsItemReport,
    RenameXmlFileReport, SaveReport, SpkConvertReport, SpkCoverageExportResult,
    SpkCoverageScanReport, SpkExportFileReport, SpkXmlSaveReport,
    SpkWorkspaceDeploadStatusReport, PrepareSpkWorkspaceDeploadBasisReport, PrepareSpkSoundDeploadReport,
    ReconcileSpkSoundDeploadReport,
    StagedListTemplateReport, TemplateEntry, TemplateImportReport, TextPatch, WatchDogsHashResult,
    WeaponPackReport, WorkspaceCustomLocalizationState, WorkspaceScan, XmlDocumentIndex,
};
use spk_corpus_scan::{parse_scan_mode, run_spk_corpus_scan};
use spk_coverage_export::{export_spk_coverage_report, SpkCoverageExportOptions};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager, State};

#[tauri::command]
fn ping() -> &'static str {
    "pong"
}

#[tauri::command]
fn scan_workspace(path: String, include_ai: bool) -> Result<WorkspaceScan, String> {
    workspace::scan_workspace(std::path::Path::new(&path), include_ai)
}

#[tauri::command]
fn index_xml_file(path: String) -> Result<XmlDocumentIndex, String> {
    let source =
        std::fs::read_to_string(&path).map_err(|err| format!("failed to read {path}: {err}"))?;
    Ok(xml_indexer::index_xml(std::path::Path::new(&path), &source))
}

#[tauri::command]
fn save_patches(patches: Vec<TextPatch>) -> Result<SaveReport, String> {
    patcher::save_changes(patches, Vec::new())
}

#[tauri::command]
fn preview_pistol_template(
    template_param_path: String,
    new_internal_name: String,
) -> Result<ChangeSet, String> {
    templates::preview_pistol_template(
        std::path::Path::new(&template_param_path),
        &new_internal_name,
    )
}

#[tauri::command]
fn list_templates() -> Vec<TemplateEntry> {
    templates::list_templates()
}

#[tauri::command]
fn list_entity_templates() -> Result<Vec<EntityTemplateEntry>, String> {
    entity_templates::list_entity_templates()
}

#[tauri::command]
fn create_workspace_entity_library_from_templates(
    workspace_root: String,
    template_ids: Vec<String>,
) -> Result<CreateWorkspaceEntityLibraryReport, String> {
    entity_templates::create_workspace_entity_library_from_templates(
        std::path::Path::new(&workspace_root),
        &template_ids,
    )
}

#[tauri::command]
fn prepare_entity_template_insert(
    workspace_entity_path: String,
    template_ids: Vec<String>,
    pending_patches: Vec<TextPatch>,
    pending_depload_patches: Vec<TextPatch>,
) -> Result<PrepareEntityTemplateInsertReport, String> {
    entity_templates::prepare_entity_template_insert(
        std::path::Path::new(&workspace_entity_path),
        &template_ids,
        &pending_patches,
        &pending_depload_patches,
    )
}

#[tauri::command]
fn prepare_entity_depload_sync(
    workspace_root: String,
    entity_uid: String,
    attr_name: String,
    old_value: String,
    new_value: String,
    pending_depload_patches: Vec<TextPatch>,
) -> PrepareEntityDepLoadSyncReport {
    let workspace_path = std::path::Path::new(&workspace_root);
    let depload_path = entity_depload::workspace_depload_path(workspace_path);
    entity_depload::prepare_entity_depload_sync(
        &depload_path,
        &entity_uid,
        &attr_name,
        &old_value,
        &new_value,
        &pending_depload_patches,
    )
}

#[tauri::command]
fn import_template(
    template_id: String,
    workspace_root: String,
) -> Result<TemplateImportReport, String> {
    templates::import_template(&template_id, std::path::Path::new(&workspace_root))
}

#[tauri::command]
fn rename_workspace_xml_file(
    workspace_root: String,
    current_path: String,
    new_text_hid_name: String,
) -> Result<RenameXmlFileReport, String> {
    workspace::rename_workspace_xml_file(
        std::path::Path::new(&workspace_root),
        std::path::Path::new(&current_path),
        &new_text_hid_name,
    )
}

#[tauri::command]
fn rename_workspace_spk_xml_file(
    workspace_root: String,
    current_path: String,
    new_spk_id: String,
) -> Result<RenameXmlFileReport, String> {
    workspace::rename_workspace_spk_xml_file(
        std::path::Path::new(&workspace_root),
        std::path::Path::new(&current_path),
        &new_spk_id,
    )
}

#[tauri::command]
fn fnv1a32_hex(input: String) -> String {
    hash::fnv1a32_hex(&input)
}

#[tauri::command]
fn hash_watch_dogs_1(input: String) -> WatchDogsHashResult {
    WatchDogsHashResult {
        crc32_big_endian: hash::hash_crc32_big_endian(&input),
        crc32_little_endian: hash::hash_crc32_little_endian(&input),
        fnv32_wd1_big_endian: hash::hash_fnv32_wd1_big_endian(&input),
        fnv32_wd1_little_endian: hash::hash_fnv32_wd1_little_endian(&input),
        xml_bin_hex: hash::hash_xml_bin_hex(&input),
        input,
    }
}

#[tauri::command]
fn load_app_settings(app: tauri::AppHandle) -> Result<AppSettings, String> {
    settings::load_app_settings(&app)
}

#[tauri::command]
fn save_app_settings(app: tauri::AppHandle, settings: AppSettings) -> Result<(), String> {
    settings::save_app_settings(&app, &settings)
}

#[tauri::command]
fn pack_weapon_library(
    app: tauri::AppHandle,
    workspace_root: String,
    selected_file_paths: Vec<String>,
) -> Result<WeaponPackReport, String> {
    let app_settings = settings::load_app_settings(&app)?;
    let packing_tool_path = settings::resolve_packing_tool_path(&app_settings)?;
    let workspace_path = std::path::Path::new(&workspace_root);
    let output_folder = settings::resolve_pack_output_folder(workspace_path, &app_settings)?;
    packing::pack_weapon_library(
        workspace_path,
        &selected_file_paths,
        &packing_tool_path,
        &output_folder,
    )
}

#[tauri::command]
fn validate_item_pack_sources(originals_root: String) -> Result<ItemPackSourceValidation, String> {
    item_packing::validate_item_pack_sources(std::path::Path::new(&originals_root))
}

#[tauri::command]
fn pack_item_libraries(
    app: tauri::AppHandle,
    workspace_root: String,
    workspace_item_path: String,
    staging_file_paths: Vec<String>,
) -> Result<ItemPackReport, String> {
    let app_settings = settings::load_app_settings(&app)?;
    let packing_tool_path = settings::resolve_packing_tool_path(&app_settings)?;
    let originals_root = settings::resolve_item_originals_root(&app_settings)?;
    let workspace_path = std::path::Path::new(&workspace_root);
    let output_folder = settings::resolve_pack_output_folder(workspace_path, &app_settings)?;
    let localization_original_path =
        settings::resolve_localization_original_file(&app_settings).ok();
    let localization_pack_tool_path =
        settings::resolve_localization_pack_tool_path(&app_settings).ok();
    item_packing::pack_item_libraries(
        workspace_path,
        &originals_root,
        &workspace_item_path,
        &staging_file_paths,
        &packing_tool_path,
        &output_folder,
        localization_original_path.as_deref(),
        localization_pack_tool_path.as_deref(),
    )
}

#[tauri::command]
fn pack_entity_library(
    app: tauri::AppHandle,
    workspace_root: String,
    depload_name_prefix: String,
) -> Result<EntityPackReport, String> {
    let app_settings = settings::load_app_settings(&app)?;
    let entity_library_tool_path = settings::resolve_entity_library_pack_tool_path(&app_settings)?;
    let depload_tool_path = settings::resolve_depload_pack_tool_path(&app_settings)?;
    let workspace_path = std::path::Path::new(&workspace_root);
    let output_folder = settings::resolve_pack_output_folder(workspace_path, &app_settings)?;
    entity_packing::pack_entity_library(
        workspace_path,
        &entity_library_tool_path,
        &depload_tool_path,
        &output_folder,
        &depload_name_prefix,
    )
}

#[tauri::command]
fn validate_localization_source(path: String) -> LocalizationSourceValidation {
    item_localization::validate_localization_source(std::path::Path::new(&path))
}

#[tauri::command]
fn load_localization_index(path: String) -> Result<LocalizationIndex, String> {
    item_localization::load_localization_index(std::path::Path::new(&path))
}

#[tauri::command]
fn find_next_free_localization_line_id(
    original_path: String,
    start: u64,
    reserved_ids: Vec<u64>,
) -> Result<u64, String> {
    let index = item_localization::load_localization_index(std::path::Path::new(&original_path))?;
    let mut used = item_localization::collect_used_line_ids_from_original(&index);
    used.extend(reserved_ids);
    item_localization::find_next_free_localization_line_id(start, &used)
        .ok_or_else(|| format!("no free localization LineId found starting at {start}"))
}

#[tauri::command]
fn load_workspace_custom_entries(workspace_root: String) -> WorkspaceCustomLocalizationState {
    item_localization::load_workspace_custom_entries(std::path::Path::new(&workspace_root))
}

#[tauri::command]
fn save_workspace_custom_entries(
    workspace_root: String,
    entries: Vec<CustomLocalizationEntry>,
) -> Result<CustomLocalizationSaveReport, String> {
    item_localization::save_workspace_custom_entries(std::path::Path::new(&workspace_root), entries)
}

#[tauri::command]
fn list_assignment_templates(list_kind: String) -> Result<Vec<TemplateEntry>, String> {
    item_list_assignment::list_assignment_templates(&list_kind)
}

#[tauri::command]
fn stage_assignment_template(
    app: tauri::AppHandle,
    template_id: String,
) -> Result<StagedListTemplateReport, String> {
    item_list_assignment::stage_assignment_template(&template_id, &app)
}

#[tauri::command]
fn prepare_items_item_insert(
    working_path: String,
    hid_key: String,
    insert_index: usize,
) -> Result<PrepareItemsItemReport, String> {
    item_list_assignment::prepare_items_item_insert(&working_path, &hid_key, insert_index)
}

fn spk_file_name_from_path(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("output.spk")
        .to_string()
}

fn spk_suggested_output_file_name(spk_file_name: &str) -> String {
    format!("{spk_file_name}.xml")
}

#[tauri::command]
fn convert_spk_to_xml(spk_path: String) -> Result<SpkConvertReport, String> {
    let data = std::fs::read(&spk_path)
        .map_err(|err| format!("failed to read SPK file {spk_path}: {err}"))?;
    let conversion = spk_xml::convert_spk_bytes_to_xml_with_meta(&data)
        .map_err(|err| format!("SPK to XML conversion failed for {spk_path}: {err}"))?;
    let source_file_name = spk_file_name_from_path(&spk_path);
    Ok(SpkConvertReport {
        source_path: spk_path,
        suggested_output_file_name: spk_suggested_output_file_name(&source_file_name),
        source_file_name,
        overall_status: conversion.overall_status,
        container_object_count: conversion.container_object_count,
        serialized_object_count: conversion.serialized_object_count,
        object_count: conversion.serialized_object_count,
        xml: conversion.xml,
        warnings: conversion.warnings,
        diagnostics: conversion.diagnostics,
    })
}

#[tauri::command]
fn save_spk_converted_xml(output_path: String, xml_content: String) -> Result<SpkXmlSaveReport, String> {
    let path = std::path::Path::new(&output_path);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|err| {
                format!("failed to create output directory {}: {err}", parent.display())
            })?;
        }
    }
    std::fs::write(path, xml_content.as_bytes()).map_err(|err| {
        format!("failed to write SPK XML output {output_path}: {err}")
    })?;
    let bytes_written = xml_content.len();
    let written = std::fs::read_to_string(path).map_err(|err| {
        format!("failed to read back saved SPK XML {output_path}: {err}")
    })?;
    spk_xml::validate_spk_xml_well_formed(&written).map_err(|err| {
        format!("saved SPK XML failed well-formedness check for {output_path}: {err}")
    })?;
    Ok(SpkXmlSaveReport {
        output_path,
        bytes_written,
        xml_valid: true,
        validation_error: None,
    })
}

#[tauri::command]
fn export_spk_from_xml(
    xml_content: String,
    source_spk_path: String,
    output_path: String,
    unchanged_only: bool,
) -> Result<SpkExportFileReport, String> {
    if xml_content.trim().is_empty() {
        return Err("XML content is empty".to_string());
    }
    spk_xml::validate_spk_xml_well_formed(&xml_content).map_err(|err| {
        format!("SPK XML failed well-formedness check before export: {err}")
    })?;

    let source_spk = std::fs::read(&source_spk_path).map_err(|err| {
        format!("failed to read source SPK file {source_spk_path}: {err}")
    })?;

    let output = std::path::Path::new(&output_path);
    let source = std::path::Path::new(&source_spk_path);
    if output == source {
        return Err("output path must not be the source SPK file".to_string());
    }

    let flow = spk_write::export_source_backed_spk_with_validation(
        &xml_content,
        &source_spk,
        unchanged_only,
    );

    let mut bytes_written = 0usize;
    let mut output_written = false;
    if flow.export.overall_status == spk_write::SpkExportOverallStatus::Success {
        let Some(bytes) = flow.export.output.as_ref() else {
            return Err("export succeeded but produced no output bytes".to_string());
        };
        if output.exists() {
            return Err(format!("output file already exists: {output_path}"));
        }
        if let Some(parent) = output.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|err| {
                    format!("failed to create output directory {}: {err}", parent.display())
                })?;
            }
        }
        std::fs::write(output, bytes).map_err(|err| {
            format!("failed to write exported SPK {output_path}: {err}")
        })?;
        bytes_written = bytes.len();
        output_written = true;
    }

    Ok(SpkExportFileReport {
        source_spk_path,
        output_path,
        bytes_written,
        output_written,
        flow,
    })
}

#[tauri::command]
fn export_spk_from_saved_xml(
    xml_path: String,
    source_spk_path: String,
    output_path: String,
) -> Result<SpkExportFileReport, String> {
    let xml_content = std::fs::read_to_string(&xml_path).map_err(|err| {
        format!("failed to read saved SPK XML {xml_path}: {err}")
    })?;
    export_spk_from_xml(xml_content, source_spk_path, output_path, false)
}

#[tauri::command]
fn inspect_spk_workspace_depload_command(
    workspace_root: String,
) -> Result<SpkWorkspaceDeploadStatusReport, String> {
    let status = spk_depload::inspect_spk_workspace_depload(Path::new(&workspace_root))?;
    Ok(SpkWorkspaceDeploadStatusReport::from(status))
}

#[tauri::command]
fn prepare_spk_workspace_depload_basis_command(
    workspace_root: String,
    pending_depload_patches: Vec<TextPatch>,
) -> Result<PrepareSpkWorkspaceDeploadBasisReport, String> {
    let report = spk_depload::prepare_spk_workspace_depload_basis(
        Path::new(&workspace_root),
        &pending_depload_patches,
    )?;
    Ok(PrepareSpkWorkspaceDeploadBasisReport::from(report))
}

#[tauri::command]
fn prepare_spk_sound_depload_command(
    workspace_root: String,
    exported_spk_id: String,
    spk_xml_path: String,
    pending_depload_patches: Vec<TextPatch>,
) -> Result<PrepareSpkSoundDeploadReport, String> {
    let report = spk_depload::prepare_spk_sound_depload(
        Path::new(&workspace_root),
        &exported_spk_id,
        Path::new(&spk_xml_path),
        &pending_depload_patches,
    )?;
    Ok(PrepareSpkSoundDeploadReport::from(report))
}

#[tauri::command]
fn reconcile_spk_sound_depload_for_save_command(
    workspace_root: String,
    spk_xml_path: String,
    spk_xml_patches: Vec<TextPatch>,
    pending_depload_patches: Vec<TextPatch>,
) -> Result<ReconcileSpkSoundDeploadReport, String> {
    let report = spk_depload::reconcile_spk_sound_depload_for_save(
        Path::new(&workspace_root),
        Path::new(&spk_xml_path),
        &spk_xml_patches,
        &pending_depload_patches,
    )?;
    Ok(ReconcileSpkSoundDeploadReport::from(report))
}

struct SpkCoverageScanControl {
    cancel_requested: AtomicBool,
    scan_running: AtomicBool,
}

impl SpkCoverageScanControl {
    fn new() -> Self {
        Self {
            cancel_requested: AtomicBool::new(false),
            scan_running: AtomicBool::new(false),
        }
    }
}

#[tauri::command]
fn scan_spk_corpus(
    app: AppHandle,
    state: State<'_, SpkCoverageScanControl>,
    root_path: String,
    mode: String,
) -> Result<SpkCoverageScanReport, String> {
    if state
        .scan_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("an SPK coverage scan is already running".to_string());
    }

    state.cancel_requested.store(false, Ordering::SeqCst);
    let scan_mode = parse_scan_mode(&mode)?;
    let root = Path::new(&root_path);

    let result = run_spk_corpus_scan(root, scan_mode, &state.cancel_requested, |progress| {
        let _ = app.emit("spk-coverage-progress", progress);
    });

    state.scan_running.store(false, Ordering::SeqCst);
    state.cancel_requested.store(false, Ordering::SeqCst);
    result
}

#[tauri::command]
fn cancel_spk_corpus_scan(state: State<'_, SpkCoverageScanControl>) -> Result<(), String> {
    if !state.scan_running.load(Ordering::SeqCst) {
        return Err("no SPK coverage scan is running".to_string());
    }
    state.cancel_requested.store(true, Ordering::SeqCst);
    Ok(())
}

#[tauri::command]
fn export_spk_coverage_report_command(
    report: SpkCoverageScanReport,
    output_parent_dir: String,
    scan_completed_at: Option<String>,
) -> Result<SpkCoverageExportResult, String> {
    export_spk_coverage_report(
        &report,
        Path::new(&output_parent_dir),
        SpkCoverageExportOptions {
            scan_completed_at,
        },
    )
}

#[tauri::command]
fn start_workspace_watch(
    app: AppHandle,
    state: State<'_, workspace_watch::WorkspaceWatchControl>,
    workspace_root: String,
) -> Result<u64, String> {
    state.start(app, workspace_root)
}

#[tauri::command]
fn stop_workspace_watch(
    state: State<'_, workspace_watch::WorkspaceWatchControl>,
) -> Result<(), String> {
    state.stop()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            app.manage(SpkCoverageScanControl::new());
            app.manage(workspace_watch::WorkspaceWatchControl::new());
            let counts = templates::template_group_counts();
            let entity_template_count = entity_templates::list_entity_templates()
                .map(|entries| entries.len())
                .unwrap_or(0);
            eprintln!(
                "Template catalog: weapon={}, item={}, iteminventorylists={}, shopsettings={}, entity={}",
                counts.weapon, counts.item, counts.iteminventorylists, counts.shopsettings, entity_template_count
            );
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            ping,
            scan_workspace,
            index_xml_file,
            save_patches,
            preview_pistol_template,
            list_templates,
            list_entity_templates,
            create_workspace_entity_library_from_templates,
            prepare_entity_template_insert,
            prepare_entity_depload_sync,
            import_template,
            rename_workspace_xml_file,
            rename_workspace_spk_xml_file,
            fnv1a32_hex,
            hash_watch_dogs_1,
            load_app_settings,
            save_app_settings,
            pack_weapon_library,
            validate_item_pack_sources,
            pack_item_libraries,
            pack_entity_library,
            validate_localization_source,
            load_localization_index,
            find_next_free_localization_line_id,
            load_workspace_custom_entries,
            save_workspace_custom_entries,
            list_assignment_templates,
            stage_assignment_template,
            prepare_items_item_insert,
            convert_spk_to_xml,
            save_spk_converted_xml,
            export_spk_from_xml,
            export_spk_from_saved_xml,
            inspect_spk_workspace_depload_command,
            prepare_spk_workspace_depload_basis_command,
            prepare_spk_sound_depload_command,
            reconcile_spk_sound_depload_for_save_command,
            scan_spk_corpus,
            cancel_spk_corpus_scan,
            export_spk_coverage_report_command,
            start_workspace_watch,
            stop_workspace_watch
        ])
        .run(tauri::generate_context!())
        .expect("failed to run tauri app");
}
