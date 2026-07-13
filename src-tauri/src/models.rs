use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize, Default, PartialEq, Eq)]
pub struct AppSettings {
    pub gibbed_packing_tool_path: Option<String>,
    pub custom_pack_output_folder: Option<String>,
    pub entity_library_pack_tool_path: Option<String>,
    pub depload_pack_tool_path: Option<String>,
    pub entity_depload_name_prefix: Option<String>,
    pub item_originals_root: Option<String>,
    pub localization_original_file: Option<String>,
    pub localization_id_start: Option<u64>,
    pub localization_pack_tool_path: Option<String>,
    pub enable_spk_coverage_testing_tool: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LocalizationEntry {
    pub line_id: u64,
    pub value: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LocalizationIndex {
    pub path: String,
    pub entry_count: usize,
    pub entries: Vec<LocalizationEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LocalizationSourceValidation {
    pub path: String,
    pub valid: bool,
    pub entry_count: usize,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemLocalizationFieldSummary {
    pub object_name: String,
    pub label: String,
    pub localization_field: Option<XmlField>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomLocalizationEntry {
    pub line_id: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceCustomLocalizationState {
    pub file_path: String,
    pub valid: bool,
    pub entries: Vec<CustomLocalizationEntry>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CustomLocalizationSaveReport {
    pub file_path: String,
    pub backup_path: Option<String>,
    pub entry_count: usize,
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
pub struct ItemLocalizationMergeStep {
    pub skipped: bool,
    pub success: bool,
    pub original_path: String,
    pub output_path: String,
    pub original_entry_count: usize,
    pub custom_entry_count: usize,
    pub merged_entry_count: usize,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemLocalizationPackStep {
    pub skipped: bool,
    pub tool_path: String,
    pub input_file: String,
    pub working_directory: String,
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub output_files: Vec<String>,
    pub copied_output_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemPackReport {
    pub temp_folder: String,
    pub output_folder: String,
    pub output_files: Vec<String>,
    pub lib_steps: Vec<ItemLibPackStep>,
    pub localization_merge_step: Option<ItemLocalizationMergeStep>,
    pub localization_pack_step: Option<ItemLocalizationPackStep>,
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
    SpkXml,
    UnknownXml,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SpkXmlObjectSummary {
    pub index: usize,
    pub recognized_type: String,
    pub object_id: String,
    pub nested_resource_type: Option<String>,
    pub exportability_status: String,
    pub preservation_class: String,
    pub is_source_preserved: bool,
    pub read_only_status: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SpkXmlIndex {
    pub overall_status: String,
    pub object_count: usize,
    pub fully_writable_count: usize,
    pub source_preservation_required_count: usize,
    pub blocked_count: usize,
    pub parse_error: Option<String>,
    pub objects: Vec<SpkXmlObjectSummary>,
    pub field_index: Option<SpkXmlFieldIndex>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SpkXmlFieldEntry {
    pub field_path: String,
    pub field_name: String,
    pub group: String,
    pub value: String,
    pub value_start: usize,
    pub value_end: usize,
    pub editability: String,
    pub validation_kind: String,
    pub is_linkable: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SpkXmlObjectFieldIndex {
    pub index: usize,
    pub recognized_type: String,
    pub nested_resource_type: Option<String>,
    pub object_id: String,
    pub fields: Vec<SpkXmlFieldEntry>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SpkXmlFieldIndex {
    pub objects: Vec<SpkXmlObjectFieldIndex>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct WorkspaceFileRenameHint {
    pub old_path: String,
    pub new_path: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct WorkspaceFilesChangedEvent {
    pub watch_generation: u64,
    pub workspace_root: String,
    pub renames: Vec<WorkspaceFileRenameHint>,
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
    pub depload_patches: Vec<TextPatch>,
    pub depload_message: Option<String>,
    pub depload_statuses: Vec<EntityTemplateDeploadStatus>,
    pub template_ids: Vec<String>,
    pub entity_count: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DepLoadChildResource {
    pub resource_type: String,
    pub resource_id: String,
    pub tag_start: usize,
    pub tag_end: usize,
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
    pub spk_xml_index: Option<SpkXmlIndex>,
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

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DeploadContainerInsertResult {
    pub uid: String,
    pub container_id: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct EntityTemplateDeploadStatus {
    pub template_id: String,
    pub template_name: String,
    pub entity_uid: String,
    pub container_id: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PrepareEntityTemplateInsertReport {
    pub blocked: bool,
    pub patches: Vec<TextPatch>,
    pub depload_patches: Vec<TextPatch>,
    pub depload_blocked: bool,
    pub depload_message: Option<String>,
    pub depload_statuses: Vec<EntityTemplateDeploadStatus>,
    pub template_ids: Vec<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpkConvertDiagnostic {
    pub code: String,
    pub severity: String,
    pub message: String,
    pub object_index: Option<u32>,
    pub object_id: Option<u32>,
    pub file_offset: Option<usize>,
    pub discriminator: Option<u32>,
    pub consumed_bytes: Option<usize>,
    pub remaining_bytes: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpkConvertReport {
    pub source_path: String,
    pub source_file_name: String,
    pub suggested_output_file_name: String,
    pub overall_status: String,
    pub container_object_count: usize,
    pub serialized_object_count: usize,
    /// Kept for backward-compatible log output.
    pub object_count: usize,
    pub xml: String,
    pub warnings: Vec<String>,
    pub diagnostics: Vec<SpkConvertDiagnostic>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpkXmlSaveReport {
    pub output_path: String,
    pub bytes_written: usize,
    pub xml_valid: bool,
    pub validation_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpkExportFileReport {
    pub source_spk_path: String,
    pub output_path: String,
    pub bytes_written: usize,
    pub output_written: bool,
    pub flow: crate::spk_write::SpkExportFlowReport,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpkDeploadDuplicateStatusReport {
    pub container_exists: bool,
    pub skipped_existing_resource_hashes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpkWorkspaceDeploadStatusReport {
    pub depload_path: String,
    pub exists: bool,
    pub container_count: usize,
}

impl From<crate::spk_depload::SpkWorkspaceDeploadStatus> for SpkWorkspaceDeploadStatusReport {
    fn from(value: crate::spk_depload::SpkWorkspaceDeploadStatus) -> Self {
        Self {
            depload_path: value.depload_path,
            exists: value.exists,
            container_count: value.container_count,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrepareSpkWorkspaceDeploadBasisReport {
    pub depload_path: String,
    pub status: SpkWorkspaceDeploadStatusReport,
    pub patches: Vec<TextPatch>,
    pub warnings: Vec<String>,
    pub blocked: bool,
    pub blocking_error: Option<String>,
}

impl From<crate::spk_depload::PrepareSpkWorkspaceDeploadBasisReport>
    for PrepareSpkWorkspaceDeploadBasisReport
{
    fn from(value: crate::spk_depload::PrepareSpkWorkspaceDeploadBasisReport) -> Self {
        Self {
            depload_path: value.depload_path,
            status: value.status.into(),
            patches: value.patches,
            warnings: value.warnings,
            blocked: value.blocked,
            blocking_error: value.blocking_error,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    pub duplicates: SpkDeploadDuplicateStatusReport,
}

impl From<crate::spk_depload::PrepareSpkSoundDeploadReport> for PrepareSpkSoundDeploadReport {
    fn from(value: crate::spk_depload::PrepareSpkSoundDeploadReport) -> Self {
        Self {
            depload_path: value.depload_path,
            patches: value.patches,
            warnings: value.warnings,
            blocked: value.blocked,
            blocking_error: value.blocking_error,
            exported_spk_id: value.exported_spk_id,
            exported_spk_path: value.exported_spk_path,
            container_hash: value.container_hash,
            default_event_ids: value.default_event_ids,
            event_ref_ids: value.event_ref_ids,
            unique_sound_spk_ids: value.unique_sound_spk_ids,
            unique_sound_spk_paths: value.unique_sound_spk_paths,
            sound_resource_hashes: value.sound_resource_hashes,
            duplicates: SpkDeploadDuplicateStatusReport {
                container_exists: value.duplicates.container_exists,
                skipped_existing_resource_hashes: value
                    .duplicates
                    .skipped_existing_resource_hashes,
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    pub duplicates: SpkDeploadDuplicateStatusReport,
    pub disk_spk_id: String,
    pub previous_container_hash: Option<String>,
    pub id_changed: bool,
    pub references_changed: bool,
}

impl From<crate::spk_depload::ReconcileSpkSoundDeploadReport> for ReconcileSpkSoundDeploadReport {
    fn from(value: crate::spk_depload::ReconcileSpkSoundDeploadReport) -> Self {
        Self {
            depload_path: value.depload_path,
            patches: value.patches,
            warnings: value.warnings,
            blocked: value.blocked,
            blocking_error: value.blocking_error,
            exported_spk_id: value.exported_spk_id,
            exported_spk_path: value.exported_spk_path,
            container_hash: value.container_hash,
            default_event_ids: value.default_event_ids,
            event_ref_ids: value.event_ref_ids,
            unique_sound_spk_ids: value.unique_sound_spk_ids,
            unique_sound_spk_paths: value.unique_sound_spk_paths,
            sound_resource_hashes: value.sound_resource_hashes,
            duplicates: SpkDeploadDuplicateStatusReport {
                container_exists: value.duplicates.container_exists,
                skipped_existing_resource_hashes: value
                    .duplicates
                    .skipped_existing_resource_hashes,
            },
            disk_spk_id: value.disk_spk_id,
            previous_container_hash: value.previous_container_hash,
            id_changed: value.id_changed,
            references_changed: value.references_changed,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpkCoverageScanMode {
    Analysis,
    FullConversion,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpkCoverageScanProgress {
    pub files_discovered: usize,
    pub files_processed: usize,
    pub success_count: usize,
    pub warning_partial_count: usize,
    pub unsupported_count: usize,
    pub error_count: usize,
    pub current_file: Option<String>,
    pub cancelled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpkCoverageFileResult {
    pub file_path: String,
    pub file_name: String,
    pub relative_path: String,
    pub file_size: u64,
    pub magic_valid: bool,
    pub scan_status: String,
    pub error_category: Option<String>,
    pub error_message: Option<String>,
    pub container_parse_ok: bool,
    pub object_count: Option<usize>,
    pub analysis_status: Option<String>,
    pub xml_conversion_status: Option<String>,
    pub warning_count: usize,
    pub problematic_object_index: Option<u32>,
    pub object_id: Option<u32>,
    pub object_offset: Option<usize>,
    pub object_size: Option<u32>,
    pub top_level_type: Option<String>,
    pub type_discriminator: Option<u32>,
    pub nested_resource_discriminator: Option<u32>,
    pub nested_resource_type: Option<String>,
    pub consumed_bytes: Option<usize>,
    pub remaining_bytes: Option<usize>,
    pub diagnostics: Vec<SpkConvertDiagnostic>,
    pub coverage_status: String,
    pub object_snapshots: Vec<SpkCoverageObjectSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpkCoverageObjectSnapshot {
    pub top_level_type: String,
    pub type_discriminator: Option<u32>,
    pub nested_resource_type: Option<String>,
    pub nested_discriminator: Option<u32>,
    pub object_coverage: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpkCoverageTypeExample {
    pub file_path: String,
    pub file_name: String,
    pub relative_path: String,
    pub file_size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpkCoverageTypeAggregate {
    pub type_key: String,
    pub discriminator: Option<u32>,
    pub occurrence_count: usize,
    pub affected_file_count: usize,
    pub support_status: String,
    pub first_example: SpkCoverageTypeExample,
    pub smallest_example: Option<SpkCoverageTypeExample>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpkCoverageDiagnosticAggregate {
    pub code: String,
    pub occurrence_count: usize,
    pub affected_file_count: usize,
    pub total_remaining_bytes: Option<usize>,
    pub common_remaining_bytes: Option<usize>,
    pub first_example: SpkCoverageTypeExample,
    pub smallest_example: Option<SpkCoverageTypeExample>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct SpkCoverageSummary {
    pub total_files_scanned: usize,
    pub fully_supported_files: usize,
    pub supported_with_warnings_files: usize,
    pub partial_files: usize,
    pub unsupported_files: usize,
    pub error_files: usize,
    pub full_support_coverage_percent: Option<f64>,
    pub total_objects: Option<usize>,
    pub fully_decoded_objects: Option<usize>,
    pub partial_objects: Option<usize>,
    pub unsupported_objects: Option<usize>,
    pub error_objects: Option<usize>,
    pub top_level_types: Vec<SpkCoverageTypeAggregate>,
    pub nested_resource_types: Vec<SpkCoverageTypeAggregate>,
    pub unconsumed_diagnostics: Vec<SpkCoverageDiagnosticAggregate>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SpkCoverageScanReport {
    pub scan_root: String,
    pub mode: String,
    pub files_discovered: usize,
    pub files_processed: usize,
    pub success_count: usize,
    pub warning_partial_count: usize,
    pub unsupported_count: usize,
    pub error_count: usize,
    pub cancelled: bool,
    pub global_error: Option<String>,
    pub coverage_summary: SpkCoverageSummary,
    pub file_results: Vec<SpkCoverageFileResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpkCoverageExportResult {
    pub output_dir: String,
    pub files_written: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub enum ValidationSeverity {
    Ok,
    Warning,
    Error,
}
