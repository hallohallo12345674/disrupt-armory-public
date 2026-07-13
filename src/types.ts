export type ToolId = "weapon-xml" | "item-xml" | "entity-library" | "spk-xml" | "spk-coverage";

export interface ItemToolState {
  selectedFileId: string | null;
  document: XmlDocumentIndex | null;
  isLoadingIndex: boolean;
  indexError: string | null;
}

export interface EntityToolState {
  selectedFileId: string | null;
  selectedEntityIndex: number | null;
  document: XmlDocumentIndex | null;
  isLoadingIndex: boolean;
  indexError: string | null;
}

export interface SpkToolState {
  selectedFileId: string | null;
  selectedObjectIndex: number | null;
  document: XmlDocumentIndex | null;
  isLoadingIndex: boolean;
  indexError: string | null;
}

export type XmlFileKind =
  | "WeaponItem"
  | "WeaponParam"
  | "Pistol"
  | "Category"
  | "GunShop"
  | "EntityLibrary"
  | "SpkXml"
  | "UnknownXml";

export interface ToolDefinition {
  id: ToolId;
  label: string;
  description: string;
}

export interface WorkspaceFile {
  id: string;
  path: string;
  name: string;
  kind: XmlFileKind;
  text_hid_name: string | null;
  hid_name: string | null;
  hid_key: string | null;
  field_count: number;
  curve_count: number;
  hash_count: number;
}

export interface TemplateEntry {
  id: string;
  group: string;
  name: string;
  file_name: string;
  kind: XmlFileKind;
}

export interface TemplateImportReport {
  imported_file_path: string;
  template_id: string;
}

export interface CreateWorkspaceEntityLibraryReport {
  created_file_path: string;
  created_depload_path: string | null;
  depload_patches: TextPatch[];
  depload_message: string | null;
  depload_statuses: EntityTemplateDeploadStatus[];
  template_ids: string[];
  entity_count: number;
}

export interface EntityTemplateDeploadStatus {
  template_id: string;
  template_name: string;
  entity_uid: string;
  container_id: string;
  status: string;
}

export interface PrepareEntityTemplateInsertReport {
  blocked: boolean;
  patches: TextPatch[];
  depload_patches: TextPatch[];
  depload_blocked: boolean;
  depload_message: string | null;
  depload_statuses: EntityTemplateDeploadStatus[];
  template_ids: string[];
  message: string;
}

export interface PrepareEntityDepLoadSyncReport {
  patches: TextPatch[];
  warnings: string[];
  skipped: boolean;
  blocking_error: string | null;
  no_mapping: boolean;
}

export interface EntityTemplateEntry {
  template_id: string;
  entry_index: number;
  hid_name: string | null;
  uid: string | null;
  dis_entity_id: string | null;
  weapon_weapon_player: string | null;
  interaction_pickup_items_item: string | null;
  hid_name_prefix: string | null;
}

export interface RenameXmlFileReport {
  old_file_path: string;
  new_file_path: string;
  file_name: string;
  renamed: boolean;
}

export interface LogEntry {
  level: "info" | "warn" | "error";
  message: string;
}

export interface ValidationEntry {
  status: "ok" | "warning" | "error";
  message: string;
}

export interface BackendValidationMessage {
  file_path: string;
  severity: "Ok" | "Warning" | "Error";
  message: string;
}

export interface HashReference {
  file_path: string;
  field_path: string;
  field_name: string;
  value: string;
}

export interface XmlField {
  object_path: string;
  path: string;
  name: string;
  field_type: string;
  value: string;
  value_start: number;
  value_end: number;
}

export interface CurveSummary {
  path: string;
  name: string;
  hid_num_knots: number | null;
  actual_knots: number;
  knots: CurveKnot[];
}

export interface CurveKnot {
  index: number;
  object_path: string;
  value_field: XmlField | null;
  info_field: XmlField | null;
  type_field: XmlField | null;
  value_components: number[] | null;
  info_components: number[] | null;
  knot_type: number | null;
}

export interface EntityAttributeSpan {
  value: string;
  value_start: number;
  value_end: number;
}

export interface EntityWeaponLinks {
  weapon_weapon_player: EntityAttributeSpan | null;
  weapon_weapon_ai: EntityAttributeSpan | null;
}

export interface EntityPickupLinks {
  trigger_pickup_items_item: EntityAttributeSpan | null;
  interaction_pickup_items_item: EntityAttributeSpan | null;
}

export interface EntityFileModelEntry {
  file_model: EntityAttributeSpan;
  hid_index: string | null;
  hid_node_name: string | null;
}

export interface EntityResourceLinks {
  file_name: EntityAttributeSpan | null;
  hid_resource_id: EntityAttributeSpan | null;
  file_models: EntityFileModelEntry[];
  file_skeleton: EntityAttributeSpan | null;
}

export interface EntityBlockAttribute {
  attr_name: string;
  tag_name: string;
  span: EntityAttributeSpan;
  hid_index: string | null;
  hid_node_name: string | null;
}

export interface EntityReferenceEntry {
  entry_index: number;
  uid: EntityAttributeSpan | null;
  entity_hid_name: EntityAttributeSpan | null;
  dis_entity_id: EntityAttributeSpan | null;
  block_start: number;
  block_end: number;
  weapon_links: EntityWeaponLinks;
  pickup_links: EntityPickupLinks;
  resource_links: EntityResourceLinks;
  all_attributes: EntityBlockAttribute[];
}

export interface EntityLibraryIndex {
  entity_count: number;
  entries: EntityReferenceEntry[];
}

export interface SpkXmlObjectSummary {
  index: number;
  recognized_type: string;
  object_id: string;
  nested_resource_type: string | null;
  exportability_status: string;
  preservation_class: string;
  is_source_preserved: boolean;
  read_only_status: string;
}

export interface SpkXmlIndex {
  overall_status: string;
  object_count: number;
  fully_writable_count: number;
  source_preservation_required_count: number;
  blocked_count: number;
  parse_error: string | null;
  objects: SpkXmlObjectSummary[];
  field_index: SpkXmlFieldIndex | null;
}

export interface SpkXmlFieldEntry {
  field_path: string;
  field_name: string;
  group: string;
  value: string;
  value_start: number;
  value_end: number;
  editability: string;
  validation_kind: string;
  is_linkable: boolean;
}

export interface SpkXmlObjectFieldIndex {
  index: number;
  recognized_type: string;
  nested_resource_type: string | null;
  object_id: string;
  fields: SpkXmlFieldEntry[];
}

export interface SpkXmlFieldIndex {
  objects: SpkXmlObjectFieldIndex[];
}

export interface XmlDocumentIndex {
  path: string;
  kind: XmlFileKind;
  root_object: string | null;
  fields: XmlField[];
  curves: CurveSummary[];
  hashes: HashReference[];
  validations: BackendValidationMessage[];
  entity_library_index: EntityLibraryIndex | null;
  spk_xml_index: SpkXmlIndex | null;
}

export interface TextPatch {
  file_path: string;
  label: string;
  value_start: number;
  value_end: number;
  old_text: string;
  new_text: string;
}

export interface WorkspaceScan {
  root: string;
  files: WorkspaceFile[];
  references: HashReference[];
  validations: BackendValidationMessage[];
}

export interface WorkspaceFileRenameHint {
  old_path: string;
  new_path: string;
}

export interface WorkspaceFilesChangedEvent {
  watch_generation: number;
  workspace_root: string;
  renames: WorkspaceFileRenameHint[];
}

export interface SaveReport {
  changed_files: string[];
  backups: string[];
  validations: BackendValidationMessage[];
}

export interface SpkConvertDiagnostic {
  code: string;
  severity: string;
  message: string;
  object_index: number | null;
  object_id: number | null;
  file_offset: number | null;
  discriminator: number | null;
  consumed_bytes: number | null;
  remaining_bytes: number | null;
}

export interface SpkConvertReport {
  source_path: string;
  source_file_name: string;
  suggested_output_file_name: string;
  overall_status: string;
  container_object_count: number;
  serialized_object_count: number;
  object_count: number;
  xml: string;
  warnings: string[];
  diagnostics: SpkConvertDiagnostic[];
}

export interface SpkXmlSaveReport {
  output_path: string;
  bytes_written: number;
  xml_valid: boolean;
  validation_error: string | null;
}

export interface SpkSemanticValidation {
  passed: boolean;
  association_status: string;
  unchanged_object_count: number;
  changed_object_count: number;
  diagnostics: string[];
}

export interface SpkExportObjectResult {
  xml_index: number;
  source_index: number;
  write_strategy: string;
  object_id: number;
  object_size: number;
  crc_rebuilt: boolean | null;
}

export interface SpkExportReport {
  overall_status: string;
  association_status: string;
  source_preserved_count: number;
  re_encoded_count: number;
  crc_rebuilt_count: number;
  blocked_reason: string | null;
  objects: SpkExportObjectResult[];
  binary_identical_to_source: boolean;
  diagnostics: string[];
}

export interface SpkExportFlowReport {
  export: SpkExportReport;
  semantic_validation: SpkSemanticValidation | null;
}

export interface SpkExportFileReport {
  source_spk_path: string;
  output_path: string;
  bytes_written: number;
  output_written: boolean;
  flow: SpkExportFlowReport;
}

export interface SpkDeploadDuplicateStatusReport {
  container_exists: boolean;
  skipped_existing_resource_hashes: string[];
}

export interface SpkWorkspaceDeploadStatusReport {
  depload_path: string;
  exists: boolean;
  container_count: number;
}

export interface PrepareSpkWorkspaceDeploadBasisReport {
  depload_path: string;
  status: SpkWorkspaceDeploadStatusReport;
  patches: TextPatch[];
  warnings: string[];
  blocked: boolean;
  blocking_error: string | null;
}

export interface PrepareSpkSoundDeploadReport {
  depload_path: string;
  patches: TextPatch[];
  warnings: string[];
  blocked: boolean;
  blocking_error: string | null;
  exported_spk_id: string;
  exported_spk_path: string;
  container_hash: string;
  default_event_ids: string[];
  event_ref_ids: string[];
  unique_sound_spk_ids: string[];
  unique_sound_spk_paths: string[];
  sound_resource_hashes: string[];
  duplicates: SpkDeploadDuplicateStatusReport;
}

export interface ReconcileSpkSoundDeploadReport extends PrepareSpkSoundDeploadReport {
  disk_spk_id: string;
  previous_container_hash: string | null;
  id_changed: boolean;
  references_changed: boolean;
}

export interface SpkSoundDeploadInput {
  exportedSpkId: string;
  spkXmlPath: string;
}

export interface SpkCombinedExportResult {
  exportReport: SpkExportFileReport | null;
  deploadReport: PrepareSpkSoundDeploadReport | null;
}

export type SpkCoverageScanMode = "analysis" | "full_conversion";

export interface SpkCoverageScanProgress {
  files_discovered: number;
  files_processed: number;
  success_count: number;
  warning_partial_count: number;
  unsupported_count: number;
  error_count: number;
  current_file: string | null;
  cancelled: boolean;
}

export interface SpkCoverageFileResult {
  file_path: string;
  file_name: string;
  relative_path: string;
  file_size: number;
  magic_valid: boolean;
  scan_status: string;
  error_category: string | null;
  error_message: string | null;
  container_parse_ok: boolean;
  object_count: number | null;
  analysis_status: string | null;
  xml_conversion_status: string | null;
  warning_count: number;
  problematic_object_index: number | null;
  object_id: number | null;
  object_offset: number | null;
  object_size: number | null;
  top_level_type: string | null;
  type_discriminator: number | null;
  nested_resource_discriminator: number | null;
  nested_resource_type: string | null;
  consumed_bytes: number | null;
  remaining_bytes: number | null;
  diagnostics: SpkConvertDiagnostic[];
  coverage_status: string;
  object_snapshots: SpkCoverageObjectSnapshot[];
}

export interface SpkCoverageObjectSnapshot {
  top_level_type: string;
  type_discriminator: number | null;
  nested_resource_type: string | null;
  nested_discriminator: number | null;
  object_coverage: string;
}

export interface SpkCoverageTypeExample {
  file_path: string;
  file_name: string;
  relative_path: string;
  file_size: number;
}

export interface SpkCoverageTypeAggregate {
  type_key: string;
  discriminator: number | null;
  occurrence_count: number;
  affected_file_count: number;
  support_status: string;
  first_example: SpkCoverageTypeExample;
  smallest_example: SpkCoverageTypeExample | null;
}

export interface SpkCoverageDiagnosticAggregate {
  code: string;
  occurrence_count: number;
  affected_file_count: number;
  total_remaining_bytes: number | null;
  common_remaining_bytes: number | null;
  first_example: SpkCoverageTypeExample;
  smallest_example: SpkCoverageTypeExample | null;
}

export interface SpkCoverageSummary {
  total_files_scanned: number;
  fully_supported_files: number;
  supported_with_warnings_files: number;
  partial_files: number;
  unsupported_files: number;
  error_files: number;
  full_support_coverage_percent: number | null;
  total_objects: number | null;
  fully_decoded_objects: number | null;
  partial_objects: number | null;
  unsupported_objects: number | null;
  error_objects: number | null;
  top_level_types: SpkCoverageTypeAggregate[];
  nested_resource_types: SpkCoverageTypeAggregate[];
  unconsumed_diagnostics: SpkCoverageDiagnosticAggregate[];
}

export interface SpkCoverageScanReport {
  scan_root: string;
  mode: string;
  files_discovered: number;
  files_processed: number;
  success_count: number;
  warning_partial_count: number;
  unsupported_count: number;
  error_count: number;
  cancelled: boolean;
  global_error: string | null;
  coverage_summary: SpkCoverageSummary;
  file_results: SpkCoverageFileResult[];
}

export interface SpkCoverageExportResult {
  output_dir: string;
  files_written: string[];
}

export interface WatchDogsHashResult {
  input: string;
  crc32_big_endian: string;
  crc32_little_endian: string;
  fnv32_wd1_big_endian: string;
  fnv32_wd1_little_endian: string;
  xml_bin_hex: string;
}

export interface AppSettings {
  gibbed_packing_tool_path: string | null;
  custom_pack_output_folder: string | null;
  entity_library_pack_tool_path: string | null;
  depload_pack_tool_path: string | null;
  entity_depload_name_prefix: string | null;
  item_originals_root: string | null;
  localization_original_file: string | null;
  localization_id_start: number | null;
  localization_pack_tool_path: string | null;
  enable_spk_coverage_testing_tool: boolean | null;
}

export interface LocalizationEntry {
  line_id: number;
  value: string;
}

export interface LocalizationIndex {
  path: string;
  entry_count: number;
  entries: LocalizationEntry[];
}

export interface LocalizationSourceValidation {
  path: string;
  valid: boolean;
  entry_count: number;
  errors: string[];
}

export interface CustomLocalizationEntry {
  line_id: string;
  value: string;
}

export interface WorkspaceCustomLocalizationState {
  file_path: string;
  valid: boolean;
  entries: CustomLocalizationEntry[];
  errors: string[];
}

export interface CustomLocalizationSaveReport {
  file_path: string;
  backup_path: string | null;
  entry_count: number;
}

export type ItemLocalizationObjectName =
  | "locstridItemNameId"
  | "locstridItemDescriptionId"
  | "locstridItemLongDescriptionId";

export interface LocalizationPendingEntry {
  key: string;
  itemFilePath: string;
  objectName: ItemLocalizationObjectName;
  lineId: string;
  text: string;
  previousLineId: string;
  previousText: string | null;
}

export interface WeaponPackReport {
  exit_code: number;
  stdout: string;
  stderr: string;
  temp_folder: string;
  weapon_lib_xml_path: string;
  working_directory: string;
  output_folder: string;
  output_files: string[];
  selected_files: string[];
}

export interface ItemLibSectionValidation {
  manifest_name: string;
  manifest_found: boolean;
  folder_found: boolean;
  referenced_count: number;
  missing_files: string[];
}

export interface ItemPackSourceValidation {
  originals_root: string;
  items: ItemLibSectionValidation;
  iteminventorylists: ItemLibSectionValidation;
  shopsettings: ItemLibSectionValidation;
  ready: boolean;
}

export interface ItemLibPackStep {
  lib_file_name: string;
  manifest_path: string;
  exit_code: number;
  stdout: string;
  stderr: string;
  output_files: string[];
}

export interface ItemLocalizationMergeStep {
  skipped: boolean;
  success: boolean;
  original_path: string;
  output_path: string;
  original_entry_count: number;
  custom_entry_count: number;
  merged_entry_count: number;
  errors: string[];
}

export interface ItemLocalizationPackStep {
  skipped: boolean;
  tool_path: string;
  input_file: string;
  working_directory: string;
  exit_code: number;
  stdout: string;
  stderr: string;
  output_files: string[];
  copied_output_files: string[];
}

export interface ItemPackReport {
  temp_folder: string;
  output_folder: string;
  output_files: string[];
  lib_steps: ItemLibPackStep[];
  localization_merge_step: ItemLocalizationMergeStep | null;
  localization_pack_step: ItemLocalizationPackStep | null;
  overlaid_workspace_files: string[];
  overlaid_staging_files: string[];
  exit_code: number;
}

export interface EntityPackStep {
  step_name: string;
  tool_path: string;
  input_file: string;
  working_directory: string;
  exit_code: number;
  stdout: string;
  stderr: string;
  output_files: string[];
  copied_output_files: string[];
  depload_source_file: string | null;
  depload_pack_file_name: string | null;
}

export interface EntityPackReport {
  temp_folder: string;
  output_folder: string;
  overall_status: string;
  exit_code: number;
  entity_library_step: EntityPackStep | null;
  depload_step: EntityPackStep | null;
  output_files: string[];
}

export interface ItemsItemEntrySummary {
  index: number;
  value: string;
  is_terminator: boolean;
}

export interface StagedListTemplateReport {
  template_id: string;
  file_name: string;
  group: string;
  working_path: string;
  list_container: string;
  entries: ItemsItemEntrySummary[];
  default_insert_index: number;
}

export interface PrepareItemsItemReport {
  already_present: boolean;
  patches: TextPatch[];
  insert_index: number;
  message: string;
}

export type ItemAssignmentStatus = "ready" | "already_present";

export interface ItemAssignmentSelection {
  templateId: string;
  fileName: string;
  workingPath: string;
  group: string;
  insertIndex: number;
  status: ItemAssignmentStatus;
  message: string;
  preparedHidKey?: string;
  savedToDiskHidKey?: string;
}

export interface ItemAssignmentState {
  category: ItemAssignmentSelection | null;
  shops: ItemAssignmentSelection[];
}
