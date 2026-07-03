export type ToolId = "weapon-xml" | "item-xml" | "entity-library";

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

export type XmlFileKind =
  | "WeaponItem"
  | "WeaponParam"
  | "Pistol"
  | "Category"
  | "GunShop"
  | "EntityLibrary"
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
  template_ids: string[];
  entity_count: number;
}

export interface PrepareEntityTemplateInsertReport {
  blocked: boolean;
  patches: TextPatch[];
  depload_patches: TextPatch[];
  depload_blocked: boolean;
  depload_message: string | null;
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

export interface XmlDocumentIndex {
  path: string;
  kind: XmlFileKind;
  root_object: string | null;
  fields: XmlField[];
  curves: CurveSummary[];
  hashes: HashReference[];
  validations: BackendValidationMessage[];
  entity_library_index: EntityLibraryIndex | null;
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

export interface SaveReport {
  changed_files: string[];
  backups: string[];
  validations: BackendValidationMessage[];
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

export interface ItemPackReport {
  temp_folder: string;
  output_folder: string;
  output_files: string[];
  lib_steps: ItemLibPackStep[];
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
