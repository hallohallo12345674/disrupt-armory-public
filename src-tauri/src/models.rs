use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize, Default, PartialEq, Eq)]
pub struct AppSettings {
    pub gibbed_packing_tool_path: Option<String>,
    pub custom_pack_output_folder: Option<String>,
    pub entity_library_pack_tool_path: Option<String>,
    pub depload_pack_tool_path: Option<String>,
    pub entity_depload_name_prefix: Option<String>,
    pub item_originals_root: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WeaponPackReport {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub temp_folder: String,
    pub weapon_lib_xml_path: String,
    pub working_directory: String,
    pub output_folder: String,
    pub output_files: Vec<String>,
    pub selected_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemLibSectionValidation {
    pub manifest_name: String,
    pub manifest_found: bool,
    pub folder_found: bool,
    pub referenced_count: usize,
    pub missing_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemPackSourceValidation {
    pub originals_root: String,
    pub items: ItemLibSectionValidation,
    pub iteminventorylists: ItemLibSectionValidation,
    pub shopsettings: ItemLibSectionValidation,
    pub ready: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemLibPackStep {
    pub lib_file_name: String,
    pub manifest_path: String,
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub output_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemPackReport {
    pub temp_folder: String,
    pub output_folder: String,
    pub output_files: Vec<String>,
    pub lib_steps: Vec<ItemLibPackStep>,
    pub overlaid_workspace_files: Vec<String>,
    pub overlaid_staging_files: Vec<String>,
    pub exit_code: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct EntityPackStep {
    pub step_name: String,
    pub tool_path: String,
    pub input_file: String,
    pub working_directory: String,
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub output_files: Vec<String>,
    pub copied_output_files: Vec<String>,
    pub depload_source_file: Option<String>,
    pub depload_pack_file_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EntityPackReport {
    pub temp_folder: String,
    pub output_folder: String,
    pub overall_status: String,
    pub exit_code: i32,
    pub entity_library_step: Option<EntityPackStep>,
    pub depload_step: Option<EntityPackStep>,
    pub output_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub enum XmlFileKind {
    WeaponItem,
    WeaponParam,
    Pistol,
    Category,
    GunShop,
    EntityLibrary,
    UnknownXml,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceScan {
    pub root: String,
    pub files: Vec<XmlFileSummary>,
    pub references: Vec<HashReference>,
    pub validations: Vec<ValidationMessage>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChangeSet {
    pub title: String,
    pub patches: Vec<TextPatch>,
    pub created_files: Vec<CreatedFile>,
    pub validations: Vec<ValidationMessage>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TemplateEntry {
    pub id: String,
    pub group: String,
    pub name: String,
    pub file_name: String,
    pub kind: XmlFileKind,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct EntityTemplateEntry {
    pub template_id: String,
    pub entry_index: usize,
    pub hid_name: Option<String>,
    pub uid: Option<String>,
    pub dis_entity_id: Option<String>,
    pub weapon_weapon_player: Option<String>,
    pub interaction_pickup_items_item: Option<String>,
    pub hid_name_prefix: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TemplateImportReport {
    pub imported_file_path: String,
    pub template_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CreateWorkspaceEntityLibraryReport {
    pub created_file_path: String,
    pub created_depload_path: Option<String>,
    pub template_ids: Vec<String>,
    pub entity_count: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DepLoadChildResource {
    pub resource_type: String,
    pub resource_id: String,
    pub id_value_start: usize,
    pub id_value_end: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DepLoadContainerEntry {
    pub container_id: String,
    pub id_value_start: usize,
    pub id_value_end: usize,
    pub block_start: usize,
    pub block_end: usize,
    pub child_resources: Vec<DepLoadChildResource>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DepLoadIndex {
    pub container_count: usize,
    pub containers: Vec<DepLoadContainerEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PrepareEntityDepLoadSyncReport {
    pub patches: Vec<TextPatch>,
    pub warnings: Vec<String>,
    pub skipped: bool,
    pub blocking_error: Option<String>,
    pub no_mapping: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct RenameXmlFileReport {
    pub old_file_path: String,
    pub new_file_path: String,
    pub file_name: String,
    pub renamed: bool,
}

#[derive(Debug, Clone, serde::Deserialize, Serialize)]
pub struct TextPatch {
    pub file_path: String,
    pub label: String,
    pub value_start: usize,
    pub value_end: usize,
    pub old_text: String,
    pub new_text: String,
}

#[derive(Debug, Clone, serde::Deserialize, Serialize)]
pub struct CreatedFile {
    pub file_path: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SaveReport {
    pub changed_files: Vec<String>,
    pub backups: Vec<String>,
    pub validations: Vec<ValidationMessage>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WatchDogsHashResult {
    pub input: String,
    pub crc32_big_endian: String,
    pub crc32_little_endian: String,
    pub fnv32_wd1_big_endian: String,
    pub fnv32_wd1_little_endian: String,
    pub xml_bin_hex: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct XmlFileSummary {
    pub id: String,
    pub path: String,
    pub name: String,
    pub kind: XmlFileKind,
    pub text_hid_name: Option<String>,
    pub hid_name: Option<String>,
    pub hid_key: Option<String>,
    pub field_count: usize,
    pub curve_count: usize,
    pub hash_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct EntityAttributeSpan {
    pub value: String,
    pub value_start: usize,
    pub value_end: usize,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct EntityWeaponLinks {
    pub weapon_weapon_player: Option<EntityAttributeSpan>,
    pub weapon_weapon_ai: Option<EntityAttributeSpan>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct EntityPickupLinks {
    pub trigger_pickup_items_item: Option<EntityAttributeSpan>,
    pub interaction_pickup_items_item: Option<EntityAttributeSpan>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EntityFileModelEntry {
    pub file_model: EntityAttributeSpan,
    pub hid_index: Option<String>,
    pub hid_node_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct EntityResourceLinks {
    pub file_name: Option<EntityAttributeSpan>,
    pub hid_resource_id: Option<EntityAttributeSpan>,
    pub file_models: Vec<EntityFileModelEntry>,
    pub file_skeleton: Option<EntityAttributeSpan>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EntityBlockAttribute {
    pub attr_name: String,
    pub tag_name: String,
    pub span: EntityAttributeSpan,
    pub hid_index: Option<String>,
    pub hid_node_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EntityReferenceEntry {
    pub entry_index: usize,
    pub uid: Option<EntityAttributeSpan>,
    pub entity_hid_name: Option<EntityAttributeSpan>,
    pub dis_entity_id: Option<EntityAttributeSpan>,
    pub block_start: usize,
    pub block_end: usize,
    pub weapon_links: EntityWeaponLinks,
    pub pickup_links: EntityPickupLinks,
    pub resource_links: EntityResourceLinks,
    pub all_attributes: Vec<EntityBlockAttribute>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EntityLibraryIndex {
    pub entity_count: usize,
    pub entries: Vec<EntityReferenceEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct XmlDocumentIndex {
    pub path: String,
    pub kind: XmlFileKind,
    pub root_object: Option<String>,
    pub fields: Vec<XmlField>,
    pub curves: Vec<CurveSummary>,
    pub hashes: Vec<HashReference>,
    pub validations: Vec<ValidationMessage>,
    pub entity_library_index: Option<EntityLibraryIndex>,
}

#[derive(Debug, Clone, Serialize)]
pub struct XmlField {
    pub object_path: String,
    pub path: String,
    pub name: String,
    pub field_type: String,
    pub value: String,
    pub value_start: usize,
    pub value_end: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct CurveSummary {
    pub path: String,
    pub name: String,
    pub hid_num_knots: Option<usize>,
    pub actual_knots: usize,
    pub knots: Vec<CurveKnot>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CurveKnot {
    pub index: usize,
    pub object_path: String,
    pub value_field: Option<XmlField>,
    pub info_field: Option<XmlField>,
    pub type_field: Option<XmlField>,
    pub value_components: Option<Vec<f64>>,
    pub info_components: Option<Vec<f64>>,
    pub knot_type: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HashReference {
    pub file_path: String,
    pub field_path: String,
    pub field_name: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ValidationMessage {
    pub file_path: String,
    pub severity: ValidationSeverity,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemsItemEntrySummary {
    pub index: usize,
    pub value: String,
    pub is_terminator: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct StagedListTemplateReport {
    pub template_id: String,
    pub file_name: String,
    pub group: String,
    pub working_path: String,
    pub list_container: String,
    pub entries: Vec<ItemsItemEntrySummary>,
    pub default_insert_index: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct PrepareItemsItemReport {
    pub already_present: bool,
    pub patches: Vec<TextPatch>,
    pub insert_index: usize,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PrepareEntityTemplateInsertReport {
    pub blocked: bool,
    pub patches: Vec<TextPatch>,
    pub depload_patches: Vec<TextPatch>,
    pub depload_blocked: bool,
    pub depload_message: Option<String>,
    pub template_ids: Vec<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub enum ValidationSeverity {
    Ok,
    Warning,
    Error,
}
