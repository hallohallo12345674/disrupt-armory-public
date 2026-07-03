import { invoke } from "@tauri-apps/api/core";
import type {
  AppSettings,
  CreateWorkspaceEntityLibraryReport,
  EntityTemplateEntry,
  PrepareEntityDepLoadSyncReport,
  PrepareEntityTemplateInsertReport,
  PrepareItemsItemReport,
  RenameXmlFileReport,
  SaveReport,
  StagedListTemplateReport,
  TemplateEntry,
  TemplateImportReport,
  TextPatch,
  WatchDogsHashResult,
  WeaponPackReport,
  ItemPackReport,
  ItemPackSourceValidation,
  EntityPackReport,
  WorkspaceScan,
  XmlDocumentIndex,
} from "./types";

export function scanWorkspace(path: string, includeAi: boolean): Promise<WorkspaceScan> {
  return invoke("scan_workspace", { path, includeAi });
}

export function indexXmlFile(path: string): Promise<XmlDocumentIndex> {
  return invoke("index_xml_file", { path });
}

export function savePatches(patches: TextPatch[]): Promise<SaveReport> {
  return invoke("save_patches", { patches });
}

export function listTemplates(): Promise<TemplateEntry[]> {
  return invoke("list_templates");
}

export function listEntityTemplates(): Promise<EntityTemplateEntry[]> {
  return invoke("list_entity_templates");
}

export function createWorkspaceEntityLibraryFromTemplates(
  workspaceRoot: string,
  templateIds: string[],
): Promise<CreateWorkspaceEntityLibraryReport> {
  return invoke("create_workspace_entity_library_from_templates", {
    workspaceRoot,
    templateIds,
  });
}

export function prepareEntityTemplateInsert(
  workspaceEntityPath: string,
  templateIds: string[],
  pendingPatches: TextPatch[] = [],
  pendingDeploadPatches: TextPatch[] = [],
): Promise<PrepareEntityTemplateInsertReport> {
  return invoke("prepare_entity_template_insert", {
    workspaceEntityPath,
    templateIds,
    pendingPatches,
    pendingDeploadPatches,
  });
}

export function prepareEntityDepLoadSync(
  workspaceRoot: string,
  entityUid: string,
  attrName: string,
  oldValue: string,
  newValue: string,
  pendingDeploadPatches: TextPatch[] = [],
): Promise<PrepareEntityDepLoadSyncReport> {
  return invoke("prepare_entity_depload_sync", {
    workspaceRoot,
    entityUid,
    attrName,
    oldValue,
    newValue,
    pendingDeploadPatches,
  });
}

export function importTemplate(templateId: string, workspaceRoot: string): Promise<TemplateImportReport> {
  return invoke("import_template", { templateId, workspaceRoot });
}

export function renameWorkspaceXmlFile(
  workspaceRoot: string,
  currentPath: string,
  newTextHidName: string,
): Promise<RenameXmlFileReport> {
  return invoke("rename_workspace_xml_file", { workspaceRoot, currentPath, newTextHidName });
}

export function hashWatchDogs1(input: string): Promise<WatchDogsHashResult> {
  return invoke("hash_watch_dogs_1", { input });
}

export function loadAppSettings(): Promise<AppSettings> {
  return invoke("load_app_settings");
}

export function saveAppSettings(settings: AppSettings): Promise<void> {
  return invoke("save_app_settings", { settings });
}

export function packWeaponLibrary(
  workspaceRoot: string,
  selectedFilePaths: string[],
): Promise<WeaponPackReport> {
  return invoke("pack_weapon_library", { workspaceRoot, selectedFilePaths });
}

export function validateItemPackSources(originalsRoot: string): Promise<ItemPackSourceValidation> {
  return invoke("validate_item_pack_sources", { originalsRoot });
}

export function packItemLibraries(
  workspaceRoot: string,
  workspaceItemPath: string,
  stagingFilePaths: string[],
): Promise<ItemPackReport> {
  return invoke("pack_item_libraries", {
    workspaceRoot,
    workspaceItemPath,
    stagingFilePaths,
  });
}

export function packEntityLibrary(
  workspaceRoot: string,
  deploadNamePrefix: string,
): Promise<EntityPackReport> {
  return invoke("pack_entity_library", { workspaceRoot, deploadNamePrefix });
}

export function listAssignmentTemplates(listKind: "category" | "gunshop"): Promise<TemplateEntry[]> {
  return invoke("list_assignment_templates", { listKind });
}

export function stageAssignmentTemplate(templateId: string): Promise<StagedListTemplateReport> {
  return invoke("stage_assignment_template", { templateId });
}

export function prepareItemsItemInsert(
  workingPath: string,
  hidKey: string,
  insertIndex: number,
): Promise<PrepareItemsItemReport> {
  return invoke("prepare_items_item_insert", { workingPath, hidKey, insertIndex });
}
