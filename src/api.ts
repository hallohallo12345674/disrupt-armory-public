import { invoke } from "@tauri-apps/api/core";
import type {
  AppSettings,
  CreateWorkspaceEntityLibraryReport,
  CustomLocalizationEntry,
  CustomLocalizationSaveReport,
  EntityTemplateEntry,
  LocalizationIndex,
  LocalizationSourceValidation,
  PrepareEntityDepLoadSyncReport,
  PrepareEntityTemplateInsertReport,
  PrepareItemsItemReport,
  RenameXmlFileReport,
  SaveReport,
  SpkConvertReport,
  SpkCoverageScanMode,
  SpkCoverageScanReport,
  SpkCoverageExportResult,
  SpkExportFileReport,
  SpkWorkspaceDeploadStatusReport,
  PrepareSpkWorkspaceDeploadBasisReport,
  PrepareSpkSoundDeploadReport,
  ReconcileSpkSoundDeploadReport,
  SpkXmlSaveReport,
  StagedListTemplateReport,
  TemplateEntry,
  TemplateImportReport,
  TextPatch,
  WatchDogsHashResult,
  WeaponPackReport,
  ItemPackReport,
  ItemPackSourceValidation,
  EntityPackReport,
  WorkspaceCustomLocalizationState,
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

export function renameWorkspaceSpkXmlFile(
  workspaceRoot: string,
  currentPath: string,
  newSpkId: string,
): Promise<RenameXmlFileReport> {
  return invoke("rename_workspace_spk_xml_file", { workspaceRoot, currentPath, newSpkId });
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

export function validateLocalizationSource(path: string): Promise<LocalizationSourceValidation> {
  return invoke("validate_localization_source", { path });
}

export function loadLocalizationIndex(path: string): Promise<LocalizationIndex> {
  return invoke("load_localization_index", { path });
}

export function findNextFreeLocalizationLineId(
  originalPath: string,
  start: number,
  reservedIds: number[],
): Promise<number> {
  return invoke("find_next_free_localization_line_id", {
    originalPath,
    start,
    reservedIds,
  });
}

export function loadWorkspaceCustomEntries(
  workspaceRoot: string,
): Promise<WorkspaceCustomLocalizationState> {
  return invoke("load_workspace_custom_entries", { workspaceRoot });
}

export function saveWorkspaceCustomEntries(
  workspaceRoot: string,
  entries: CustomLocalizationEntry[],
): Promise<CustomLocalizationSaveReport> {
  return invoke("save_workspace_custom_entries", { workspaceRoot, entries });
}

export function convertSpkToXml(spkPath: string): Promise<SpkConvertReport> {
  return invoke("convert_spk_to_xml", { spkPath });
}

export function saveSpkConvertedXml(
  outputPath: string,
  xmlContent: string,
): Promise<SpkXmlSaveReport> {
  return invoke("save_spk_converted_xml", { outputPath, xmlContent });
}

export function exportSpkFromXml(
  xmlContent: string,
  sourceSpkPath: string,
  outputPath: string,
  unchangedOnly: boolean,
): Promise<SpkExportFileReport> {
  return invoke("export_spk_from_xml", {
    xmlContent,
    sourceSpkPath,
    outputPath,
    unchangedOnly,
  });
}

export function exportSpkFromSavedXml(
  xmlPath: string,
  sourceSpkPath: string,
  outputPath: string,
): Promise<SpkExportFileReport> {
  return invoke("export_spk_from_saved_xml", {
    xmlPath,
    sourceSpkPath,
    outputPath,
  });
}

export function inspectSpkWorkspaceDepload(
  workspaceRoot: string,
): Promise<SpkWorkspaceDeploadStatusReport> {
  return invoke("inspect_spk_workspace_depload_command", { workspaceRoot });
}

export function prepareSpkWorkspaceDeploadBasis(
  workspaceRoot: string,
  pendingDeploadPatches: TextPatch[],
): Promise<PrepareSpkWorkspaceDeploadBasisReport> {
  return invoke("prepare_spk_workspace_depload_basis_command", {
    workspaceRoot,
    pendingDeploadPatches,
  });
}

export function prepareSpkSoundDepload(
  workspaceRoot: string,
  exportedSpkId: string,
  spkXmlPath: string,
  pendingDeploadPatches: TextPatch[],
): Promise<PrepareSpkSoundDeploadReport> {
  return invoke("prepare_spk_sound_depload_command", {
    workspaceRoot,
    exportedSpkId,
    spkXmlPath,
    pendingDeploadPatches,
  });
}

export function reconcileSpkSoundDeploadForSave(
  workspaceRoot: string,
  spkXmlPath: string,
  spkXmlPatches: TextPatch[],
  pendingDeploadPatches: TextPatch[],
): Promise<ReconcileSpkSoundDeploadReport> {
  return invoke("reconcile_spk_sound_depload_for_save_command", {
    workspaceRoot,
    spkXmlPath,
    spkXmlPatches,
    pendingDeploadPatches,
  });
}

export function scanSpkCorpus(
  rootPath: string,
  mode: SpkCoverageScanMode,
): Promise<SpkCoverageScanReport> {
  return invoke("scan_spk_corpus", { rootPath, mode });
}

export function cancelSpkCorpusScan(): Promise<void> {
  return invoke("cancel_spk_corpus_scan");
}

export function exportSpkCoverageReport(
  report: SpkCoverageScanReport,
  outputParentDir: string,
  scanCompletedAt?: string | null,
): Promise<SpkCoverageExportResult> {
  return invoke("export_spk_coverage_report_command", {
    report,
    outputParentDir,
    scanCompletedAt: scanCompletedAt ?? null,
  });
}

export function startWorkspaceWatch(workspaceRoot: string): Promise<number> {
  return invoke("start_workspace_watch", { workspaceRoot });
}

export function stopWorkspaceWatch(): Promise<void> {
  return invoke("stop_workspace_watch");
}
