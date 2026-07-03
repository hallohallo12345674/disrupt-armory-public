mod entity_depload;
mod entity_depload_format;
mod entity_hex_format;
mod entity_library;
mod entity_library_manifest;
mod entity_packing;
mod entity_templates;
mod hash;
mod item_list_assignment;
mod item_packing;
mod models;
mod packing;
mod patcher;
mod settings;
mod templates;
mod workspace;
mod xml_indexer;

use models::{
    AppSettings, ChangeSet, CreateWorkspaceEntityLibraryReport, EntityPackReport,
    EntityTemplateEntry, ItemPackReport, ItemPackSourceValidation, PrepareEntityDepLoadSyncReport,
    PrepareEntityTemplateInsertReport, PrepareItemsItemReport, RenameXmlFileReport, SaveReport,
    StagedListTemplateReport, TemplateEntry, TemplateImportReport, TextPatch, WatchDogsHashResult,
    WeaponPackReport, WorkspaceScan, XmlDocumentIndex,
};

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
    item_packing::pack_item_libraries(
        workspace_path,
        &originals_root,
        &workspace_item_path,
        &staging_file_paths,
        &packing_tool_path,
        &output_folder,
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|_| {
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
            fnv1a32_hex,
            hash_watch_dogs_1,
            load_app_settings,
            save_app_settings,
            pack_weapon_library,
            validate_item_pack_sources,
            pack_item_libraries,
            pack_entity_library,
            list_assignment_templates,
            stage_assignment_template,
            prepare_items_item_insert
        ])
        .run(tauri::generate_context!())
        .expect("failed to run tauri app");
}
