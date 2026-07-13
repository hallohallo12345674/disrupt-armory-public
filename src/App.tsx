import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import {
  createWorkspaceEntityLibraryFromTemplates,
  findNextFreeLocalizationLineId,
  importTemplate,
  indexXmlFile,
  listAssignmentTemplates,
  listEntityTemplates,
  listTemplates,
  loadAppSettings,
  loadLocalizationIndex,
  loadWorkspaceCustomEntries,
  packItemLibraries,
  packEntityLibrary,
  packWeaponLibrary,
  prepareEntityDepLoadSync,
  prepareEntityTemplateInsert,
  prepareItemsItemInsert,
  renameWorkspaceXmlFile,
  renameWorkspaceSpkXmlFile,
  saveAppSettings,
  savePatches,
  saveWorkspaceCustomEntries,
  scanWorkspace,
  stageAssignmentTemplate,
  startWorkspaceWatch,
  stopWorkspaceWatch,
  validateItemPackSources,
  exportSpkFromSavedXml,
  inspectSpkWorkspaceDepload,
  prepareSpkWorkspaceDeploadBasis,
  prepareSpkSoundDepload,
  reconcileSpkSoundDeploadForSave,
} from "./api";
import {
  formatCompactHexToSpacedBytes,
  formatSpkIdToEntitySoundBytes,
  getCompactU32HexValidationError,
  getEntityAttributeValidationError,
  parseSpkIdFromFileName,
} from "./entityHexFormat";
import { AppShell } from "./components/AppShell";
import type { GunShopDraftSelection } from "./components/ItemGunShopPickerModal";
import {
  buildItemLocalizationFieldRows,
  collectReservedLocalizationLineIds,
  DEFAULT_LOCALIZATION_ID_START,
  findItemLocalizationField,
  getLocalizationPendingKey,
  mergeCustomEntriesForSave,
  savedCustomEntriesToMap,
  upsertLocalizationPendingEntry,
  type ItemLocalizationObjectName,
} from "./itemLocalization";
import { getSpkFieldValidationError, normalizeSpkFieldCommitValue } from "./spkXmlFormat";
import { calculateFnv32Wd1BigEndian, calculateXmlBinHex } from "./hashService";
import {
  clearEntityDepLoadInsertPatchesForFile,
  clearEntityTemplateInsertPatchesForFile,
  clearPatchesForFile,
  clearPatchesReferencingPath,
  dedupePatchesBySpan,
  filterPatchesByFile,
  filterPatchesReferencingPath,
  getEntityAttributeDisplayValue,
  getFieldDisplayValue,
  isEntityTemplateInsertPatch,
  mergePatches,
  patchKey,
  patchesToArray,
  pathsReferToSameFile,
  remapPatchFilePaths,
  remapPatchesForFile,
  upsertEntityAttributePatch,
  upsertPatch,
  upsertSpkXmlFieldPatch,
  upsertSpkDescriptorIdCoupledPatches,
  isSpkDescriptorIdField,
  getSpkObjectIndexFromFieldPath,
  clearSpkDeploadPreparePatchesForFile,
} from "./patches";
import type {
  AppSettings,
  CustomLocalizationEntry,
  ItemAssignmentSelection,
  ItemAssignmentState,
  LocalizationIndex,
  LocalizationPendingEntry,
  ItemPackReport,
  ItemPackSourceValidation,
  EntityPackReport,
  ItemToolState,
  EntityToolState,
  SpkToolState,
  EntityTemplateEntry,
  EntityAttributeSpan,
  LogEntry,
  PrepareItemsItemReport,
  SaveReport,
  StagedListTemplateReport,
  TemplateEntry,
  SpkXmlFieldEntry,
  SpkExportFileReport,
  SpkWorkspaceDeploadStatusReport,
  PrepareSpkSoundDeploadReport,
  SpkCombinedExportResult,
  SpkSoundDeploadInput,
  TextPatch,
  ToolId,
  ValidationEntry,
  WeaponPackReport,
  WorkspaceFile,
  WorkspaceFileRenameHint,
  WorkspaceFilesChangedEvent,
  WorkspaceScan,
  XmlDocumentIndex,
  XmlField,
} from "./types";
import {
  toValidationEntries,
  isItemWorkspaceFile,
  isWeaponWorkspaceFile,
  isEntityWorkspaceFile,
  isSpkWorkspaceFile,
  findItemArchetypeFields,
  findItemWeaponParamField,
  generateArchetypeUuidV4,
  getAssignmentSavedHidKeyMismatches,
  getEffectiveItemHidKey,
  getEntityDepLoadWorkspacePath,
  getEntityWorkspaceSavePath,
  getItemWorkspaceSavePath,
  getSpkWorkspaceSavePath,
  getSpkDeploadWorkspacePath,
  hasOpenSpkXmlPatchesForFile,
  hasOpenSpkDeploadPatchesForFile,
  spkSourceMatchesWorkspaceXml,
  extractSpkIdFromFileName,
  findSpkObjectIdFields,
  hexSpkIdToDecimal,
  resolvePendingSpkDescriptorRenameId,
  getEntityEntries,
  isValidItemHidKey,
  resolveEntitySelectionAfterReload,
  resolveSpkObjectSelectionAfterReload,
  type EntityInspectorFieldRow,
  type EntityLinkSourceKind,
  ENTITY_LINK_SOURCE_FIELD_NAMES,
  extractGraphicsGamePath,
  findEntityEntryByIndex,
  isItemEntityLinkSource,
  isModelFileEntityLinkSource,
  isSpkFileEntityLinkSource,
  isSyncableDeploadAttribute,
  buildOpenEntityDeploadPatchesBlockMessage,
  buildOpenSpkDeploadPatchesBlockMessage,
  hasOpenEntityDeploadPatchesForFile,
  resolveEntityContainerLookupUid,
  resolveEntityPatchSyncContext,
  validateEntityPackContext,
  validateEntitySaveContext,
  validateItemSaveContext,
  normalizeDeploadNamePrefix,
  applyEntityUidPatchWithAutoDisEntityId,
  type AutoDisEntityIdResult,
  collectWorkspacePatchPathsWithMissingSources,
  countTemplatesByGroup,
  isPathUnderWorkspaceRoot,
  remapSelectionPathForRenames,
  resolveWorkspaceFileIdByPath,
} from "./viewModel";

interface AssignmentStagingMeta {
  templateId: string;
  fileName: string;
  workingPath: string;
  group: string;
}

interface RefreshWorkspaceInPlaceOptions {
  preferredPath?: string;
  activateTool?: ToolId;
  renameHints?: WorkspaceFileRenameHint[];
}

function applyAssignmentInsertReport(
  currentPatches: Map<string, TextPatch>,
  previousWorkingPath: string | undefined,
  stagedMeta: AssignmentStagingMeta,
  report: PrepareItemsItemReport,
  hidKey: string,
): { patches: Map<string, TextPatch>; selection: ItemAssignmentSelection } {
  let next = currentPatches;
  if (previousWorkingPath) {
    next = clearPatchesForFile(next, previousWorkingPath);
  }
  if (!report.already_present) {
    next = clearPatchesForFile(next, stagedMeta.workingPath);
    next = mergePatches(next, report.patches);
  }
  return {
    patches: next,
    selection: {
      templateId: stagedMeta.templateId,
      fileName: stagedMeta.fileName,
      workingPath: stagedMeta.workingPath,
      group: stagedMeta.group,
      insertIndex: report.insert_index,
      status: report.already_present ? "already_present" : "ready",
      message: report.message,
      preparedHidKey: hidKey,
    },
  };
}

const initialItemAssignmentState: ItemAssignmentState = {
  category: null,
  shops: [],
};

const initialLogs: LogEntry[] = [
  { level: "info", message: "Tauri shell initialized." },
  { level: "info", message: "Weapon XML Tool registered." },
  { level: "info", message: "Item XML Tool registered." },
];

const initialValidations: ValidationEntry[] = [
  { status: "warning", message: "Open a project folder to scan XML files." },
];

export default function App() {
  const [activeTool, setActiveTool] = useState<ToolId>("weapon-xml");
  const [workspaceRoot, setWorkspaceRoot] = useState<string | null>(null);
  const [files, setFiles] = useState<WorkspaceFile[]>([]);
  const [weaponSelectedFileId, setWeaponSelectedFileId] = useState<string | null>(null);
  const [weaponDocument, setWeaponDocument] = useState<XmlDocumentIndex | null>(null);
  const [itemToolState, setItemToolState] = useState<ItemToolState>({
    selectedFileId: null,
    document: null,
    isLoadingIndex: false,
    indexError: null,
  });
  const [entityToolState, setEntityToolState] = useState<EntityToolState>({
    selectedFileId: null,
    selectedEntityIndex: null,
    document: null,
    isLoadingIndex: false,
    indexError: null,
  });
  const [spkToolState, setSpkToolState] = useState<SpkToolState>({
    selectedFileId: null,
    selectedObjectIndex: null,
    document: null,
    isLoadingIndex: false,
    indexError: null,
  });
  const [patches, setPatches] = useState<Map<string, TextPatch>>(() => new Map());
  const [itemPatches, setItemPatches] = useState<Map<string, TextPatch>>(() => new Map());
  const [itemListPatches, setItemListPatches] = useState<Map<string, TextPatch>>(() => new Map());
  const [entityPatches, setEntityPatches] = useState<Map<string, TextPatch>>(() => new Map());
  const [entityDeploadPatches, setEntityDeploadPatches] = useState<Map<string, TextPatch>>(
    () => new Map(),
  );
  const [spkXmlPatches, setSpkXmlPatches] = useState<Map<string, TextPatch>>(() => new Map());
  const [spkDeploadPatches, setSpkDeploadPatches] = useState<Map<string, TextPatch>>(() => new Map());
  const [spkWorkspaceSourceSpkPath, setSpkWorkspaceSourceSpkPath] = useState<string | null>(null);
  const [spkDeploadStatus, setSpkDeploadStatus] = useState<SpkWorkspaceDeploadStatusReport | null>(null);
  const [spkLastPrepareSoundReport, setSpkLastPrepareSoundReport] =
    useState<PrepareSpkSoundDeploadReport | null>(null);
  const [itemAssignmentState, setItemAssignmentState] = useState<ItemAssignmentState>(
    initialItemAssignmentState,
  );
  const [itemLinkedWeaponParamFileName, setItemLinkedWeaponParamFileName] = useState<string | null>(null);
  const [entityLinkedItemPath, setEntityLinkedItemPath] = useState<string | null>(null);
  const [entityLinkedItemFileName, setEntityLinkedItemFileName] = useState<string | null>(null);
  const [entityLinkedWeaponParamPath, setEntityLinkedWeaponParamPath] = useState<string | null>(null);
  const [entityLinkedWeaponParamFileName, setEntityLinkedWeaponParamFileName] = useState<string | null>(
    null,
  );
  const [entityLinkedModelPath, setEntityLinkedModelPath] = useState<string | null>(null);
  const [entityLinkedModelFileName, setEntityLinkedModelFileName] = useState<string | null>(null);
  const [entityLinkedSpkPath, setEntityLinkedSpkPath] = useState<string | null>(null);
  const [entityLinkedSpkFileName, setEntityLinkedSpkFileName] = useState<string | null>(null);
  const [isCategoryPickerOpen, setIsCategoryPickerOpen] = useState(false);
  const [categoryTemplates, setCategoryTemplates] = useState<TemplateEntry[]>([]);
  const [selectedCategoryTemplateId, setSelectedCategoryTemplateId] = useState("");
  const [categoryStagedReport, setCategoryStagedReport] = useState<StagedListTemplateReport | null>(null);
  const [categoryInsertIndex, setCategoryInsertIndex] = useState(0);
  const [isCategoryLoading, setIsCategoryLoading] = useState(false);
  const [isCategoryConfirming, setIsCategoryConfirming] = useState(false);
  const [isGunShopPickerOpen, setIsGunShopPickerOpen] = useState(false);
  const [gunShopTemplates, setGunShopTemplates] = useState<TemplateEntry[]>([]);
  const [selectedGunShopTemplateIds, setSelectedGunShopTemplateIds] = useState<string[]>([]);
  const [gunShopDrafts, setGunShopDrafts] = useState<Record<string, GunShopDraftSelection>>({});
  const [loadingGunShopTemplateId, setLoadingGunShopTemplateId] = useState<string | null>(null);
  const [isGunShopConfirming, setIsGunShopConfirming] = useState(false);
  const [logs, setLogs] = useState<LogEntry[]>(initialLogs);
  const [validations, setValidations] = useState<ValidationEntry[]>(initialValidations);
  const [templates, setTemplates] = useState<TemplateEntry[]>([]);
  const [selectedTemplateId, setSelectedTemplateId] = useState("");
  const [isTemplatePickerOpen, setIsTemplatePickerOpen] = useState(false);
  const [templateImportStatus, setTemplateImportStatus] = useState<ValidationEntry | null>(null);
  const [isItemTemplatePickerOpen, setIsItemTemplatePickerOpen] = useState(false);
  const [selectedItemTemplateId, setSelectedItemTemplateId] = useState("");
  const [itemTemplateImportStatus, setItemTemplateImportStatus] = useState<ValidationEntry | null>(null);
  const [isLoadingTemplateCatalog, setIsLoadingTemplateCatalog] = useState(false);
  const [entityTemplates, setEntityTemplates] = useState<EntityTemplateEntry[]>([]);
  const [selectedEntityTemplateIds, setSelectedEntityTemplateIds] = useState<string[]>([]);
  const [isEntityTemplatePickerOpen, setIsEntityTemplatePickerOpen] = useState(false);
  const [isLoadingEntityTemplates, setIsLoadingEntityTemplates] = useState(false);
  const [entityTemplateLoadError, setEntityTemplateLoadError] = useState<string | null>(null);
  const [isCreatingEntityLibrary, setIsCreatingEntityLibrary] = useState(false);
  const [isScanning, setIsScanning] = useState(false);
  const [weaponIsLoadingIndex, setWeaponIsLoadingIndex] = useState(false);
  const [isSaving, setIsSaving] = useState(false);
  const [isImportingTemplate, setIsImportingTemplate] = useState(false);
  const [isPacking, setIsPacking] = useState(false);
  const [isSettingsOpen, setIsSettingsOpen] = useState(false);
  const [isPackPickerOpen, setIsPackPickerOpen] = useState(false);
  const [appSettings, setAppSettings] = useState<AppSettings>({
    gibbed_packing_tool_path: null,
    custom_pack_output_folder: null,
    entity_library_pack_tool_path: null,
    depload_pack_tool_path: null,
    entity_depload_name_prefix: null,
    item_originals_root: null,
    localization_original_file: null,
    localization_id_start: null,
    localization_pack_tool_path: null,
    enable_spk_coverage_testing_tool: null,
  });
  const [settingsDraft, setSettingsDraft] = useState("");
  const [outputFolderDraft, setOutputFolderDraft] = useState("");
  const [itemOriginalsRootDraft, setItemOriginalsRootDraft] = useState("");
  const [localizationOriginalFileDraft, setLocalizationOriginalFileDraft] = useState("");
  const [localizationIdStartDraft, setLocalizationIdStartDraft] = useState(
    String(DEFAULT_LOCALIZATION_ID_START),
  );
  const [localizationPackToolDraft, setLocalizationPackToolDraft] = useState("");
  const [enableSpkCoverageToolDraft, setEnableSpkCoverageToolDraft] = useState(false);
  const [localizationIndex, setLocalizationIndex] = useState<LocalizationIndex | null>(null);
  const [localizationIndexError, setLocalizationIndexError] = useState<string | null>(null);
  const [savedCustomEntries, setSavedCustomEntries] = useState<Map<string, CustomLocalizationEntry>>(
    () => new Map(),
  );
  const [customEntriesLoadError, setCustomEntriesLoadError] = useState<string | null>(null);
  const [localizationPendingEntries, setLocalizationPendingEntries] = useState<
    Map<string, LocalizationPendingEntry>
  >(() => new Map());
  const [entityLibraryPackToolDraft, setEntityLibraryPackToolDraft] = useState("");
  const [deploadPackToolDraft, setDeploadPackToolDraft] = useState("");
  const [settingsStatus, setSettingsStatus] = useState<ValidationEntry | null>(null);
  const [isSavingSettings, setIsSavingSettings] = useState(false);
  const [packStatus, setPackStatus] = useState<ValidationEntry | null>(null);
  const [packReport, setPackReport] = useState<WeaponPackReport | null>(null);
  const [isItemPackPickerOpen, setIsItemPackPickerOpen] = useState(false);
  const [isItemPacking, setIsItemPacking] = useState(false);
  const [itemPackReport, setItemPackReport] = useState<ItemPackReport | null>(null);
  const [itemPackStatus, setItemPackStatus] = useState<ValidationEntry | null>(null);
  const [itemPackValidation, setItemPackValidation] =
    useState<ItemPackSourceValidation | null>(null);
  const [itemPackSelectedFilePath, setItemPackSelectedFilePath] = useState<string | null>(null);
  const [isValidatingItemPackSources, setIsValidatingItemPackSources] = useState(false);
  const [isEntityPackModalOpen, setIsEntityPackModalOpen] = useState(false);
  const [isEntityPacking, setIsEntityPacking] = useState(false);
  const [entityPackReport, setEntityPackReport] = useState<EntityPackReport | null>(null);
  const [entityPackStatus, setEntityPackStatus] = useState<ValidationEntry | null>(null);
  const [entityDeploadNamePrefix, setEntityDeploadNamePrefix] = useState("");
  const [weaponIndexError, setWeaponIndexError] = useState<string | null>(null);
  const hashRequestId = useRef(0);
  const itemHashRequestId = useRef(0);
  const itemAssignmentStateRef = useRef(itemAssignmentState);
  const itemListPatchesRef = useRef(itemListPatches);
  const templateCatalogLoadId = useRef(0);
  const templateCatalogLoggedRef = useRef(false);
  const entityTemplateCatalogLoadId = useRef(0);
  const entityTemplateCatalogLoggedRef = useRef(false);
  const workspaceRootRef = useRef<string | null>(null);
  const workspaceWatchGenerationRef = useRef(0);
  const autoRefreshInProgressRef = useRef(false);
  const autoRefreshQueuedRef = useRef<WorkspaceFileRenameHint[] | null>(null);
  const filesRef = useRef(files);
  const weaponSelectedFileIdRef = useRef(weaponSelectedFileId);
  const itemToolStateRef = useRef(itemToolState);
  const entityToolStateRef = useRef(entityToolState);
  const spkToolStateRef = useRef(spkToolState);
  const patchesRef = useRef(patches);
  const itemPatchesRef = useRef(itemPatches);
  const entityPatchesRef = useRef(entityPatches);
  const entityDeploadPatchesRef = useRef(entityDeploadPatches);
  const spkXmlPatchesRef = useRef(spkXmlPatches);
  const spkDeploadPatchesRef = useRef(spkDeploadPatches);
  const refreshWorkspaceInPlaceRef = useRef<
    (root: string, options?: RefreshWorkspaceInPlaceOptions) => Promise<WorkspaceScan | null>
  >(() => Promise.resolve(null));
  workspaceRootRef.current = workspaceRoot;
  filesRef.current = files;
  weaponSelectedFileIdRef.current = weaponSelectedFileId;
  itemToolStateRef.current = itemToolState;
  entityToolStateRef.current = entityToolState;
  spkToolStateRef.current = spkToolState;
  patchesRef.current = patches;
  itemPatchesRef.current = itemPatches;
  entityPatchesRef.current = entityPatches;
  entityDeploadPatchesRef.current = entityDeploadPatches;
  spkXmlPatchesRef.current = spkXmlPatches;
  spkDeploadPatchesRef.current = spkDeploadPatches;
  itemAssignmentStateRef.current = itemAssignmentState;
  itemListPatchesRef.current = itemListPatches;

  const refreshLocalizationIndex = useCallback(async (path: string | null | undefined) => {
    const trimmed = path?.trim();
    if (!trimmed) {
      setLocalizationIndex(null);
      setLocalizationIndexError("Localization Original File is not configured in Settings.");
      return;
    }

    try {
      const index = await loadLocalizationIndex(trimmed);
      setLocalizationIndex(index);
      setLocalizationIndexError(null);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setLocalizationIndex(null);
      setLocalizationIndexError(message);
    }
  }, []);

  const refreshWorkspaceCustomEntries = useCallback(async (root: string | null | undefined) => {
    if (!root) {
      setSavedCustomEntries(new Map());
      setCustomEntriesLoadError(null);
      return;
    }

    try {
      const state = await loadWorkspaceCustomEntries(root);
      if (!state.valid) {
        setSavedCustomEntries(new Map());
        setCustomEntriesLoadError(state.errors.join("; "));
        setLogs((current) => [
          {
            level: "warn",
            message: `Custom localization file invalid: ${state.errors.join("; ")}`,
          },
          ...current,
        ]);
        return;
      }

      setSavedCustomEntries(savedCustomEntriesToMap(state.entries));
      setCustomEntriesLoadError(null);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setSavedCustomEntries(new Map());
      setCustomEntriesLoadError(message);
    }
  }, []);

  const loadTemplateCatalog = useCallback(async (options?: { logCounts?: boolean }) => {
    const loadId = ++templateCatalogLoadId.current;
    setIsLoadingTemplateCatalog(true);

    try {
      const entries = await listTemplates();
      if (loadId !== templateCatalogLoadId.current) {
        return;
      }

      setTemplates(entries);
      setSelectedTemplateId((current) => {
        const weaponEntries = entries.filter((entry) => entry.group === "weapon");
        if (current && weaponEntries.some((entry) => entry.id === current)) {
          return current;
        }
        return weaponEntries[0]?.id ?? "";
      });
      setSelectedItemTemplateId((current) => {
        const itemEntries = entries.filter((entry) => entry.group === "item");
        if (current && itemEntries.some((entry) => entry.id === current)) {
          return current;
        }
        return itemEntries[0]?.id ?? "";
      });

      const shouldLogCounts = options?.logCounts ?? !templateCatalogLoggedRef.current;
      if (shouldLogCounts) {
        templateCatalogLoggedRef.current = true;
        const counts = countTemplatesByGroup(entries);
        const countLogs: LogEntry[] = [
          { level: "info", message: `Weapon Templates: ${counts.weapon}` },
          { level: "info", message: `Item Templates: ${counts.item}` },
          {
            level: "info",
            message: `ItemInventoryList Templates: ${counts.iteminventorylists}`,
          },
          { level: "info", message: `ShopSettings Templates: ${counts.shopsettings}` },
        ];
        if (counts.item === 0) {
          countLogs.unshift({
            level: "warn",
            message:
              "Item Templates: 0 — embedded item catalog is empty. Check template_library/item/ and build.",
          });
        }
        setLogs((current) => [...countLogs, ...current]);
      }
    } catch (error) {
      if (loadId !== templateCatalogLoadId.current) {
        return;
      }
      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [
        { level: "error", message: `Template library failed: ${message}` },
        ...current,
      ]);
      setValidations((current) => [
        { status: "warning", message: `Template library failed: ${message}` },
        ...current.filter((entry) => !entry.message.startsWith("Template library failed:")),
      ]);
    } finally {
      if (loadId === templateCatalogLoadId.current) {
        setIsLoadingTemplateCatalog(false);
      }
    }
  }, []);

  const loadEntityTemplateCatalog = useCallback(async (options?: { logCounts?: boolean }) => {
    const loadId = ++entityTemplateCatalogLoadId.current;
    setIsLoadingEntityTemplates(true);

    try {
      const entries = await listEntityTemplates();
      if (loadId !== entityTemplateCatalogLoadId.current) {
        return;
      }

      setEntityTemplates(entries);
      setEntityTemplateLoadError(null);
      setSelectedEntityTemplateIds((current) =>
        current.filter((templateId) => entries.some((entry) => entry.template_id === templateId)),
      );

      const shouldLogCounts = options?.logCounts ?? !entityTemplateCatalogLoggedRef.current;
      if (shouldLogCounts) {
        entityTemplateCatalogLoggedRef.current = true;
        setLogs((current) => [
          { level: "info", message: `Entity Templates: ${entries.length}` },
          ...current,
        ]);
      }
    } catch (error) {
      if (loadId !== entityTemplateCatalogLoadId.current) {
        return;
      }

      const message = error instanceof Error ? error.message : String(error);
      setEntityTemplates([]);
      setEntityTemplateLoadError(message);
      setLogs((current) => [
        { level: "error", message: `Entity template source failed: ${message}` },
        ...current,
      ]);
    } finally {
      if (loadId === entityTemplateCatalogLoadId.current) {
        setIsLoadingEntityTemplates(false);
      }
    }
  }, []);

  useEffect(() => {
    void loadTemplateCatalog({ logCounts: true });
    void loadEntityTemplateCatalog({ logCounts: true });
  }, [loadTemplateCatalog, loadEntityTemplateCatalog]);

  useEffect(() => {
    let cancelled = false;

    loadAppSettings()
      .then((settings) => {
        if (!cancelled) {
          setAppSettings(settings);
          setSettingsDraft(settings.gibbed_packing_tool_path ?? "");
          setOutputFolderDraft(settings.custom_pack_output_folder ?? "");
          setItemOriginalsRootDraft(settings.item_originals_root ?? "");
          setEntityLibraryPackToolDraft(settings.entity_library_pack_tool_path ?? "");
          setDeploadPackToolDraft(settings.depload_pack_tool_path ?? "");
          setEntityDeploadNamePrefix(settings.entity_depload_name_prefix ?? "");
          setLocalizationOriginalFileDraft(settings.localization_original_file ?? "");
          setLocalizationPackToolDraft(settings.localization_pack_tool_path ?? "");
          setLocalizationIdStartDraft(
            String(settings.localization_id_start ?? DEFAULT_LOCALIZATION_ID_START),
          );
          setEnableSpkCoverageToolDraft(settings.enable_spk_coverage_testing_tool === true);
          void refreshLocalizationIndex(settings.localization_original_file);
        }
      })
      .catch((error) => {
        if (!cancelled) {
          const message = error instanceof Error ? error.message : String(error);
          setLogs((current) => [{ level: "error", message: `Settings failed: ${message}` }, ...current]);
        }
      });

    return () => {
      cancelled = true;
    };
  }, [refreshLocalizationIndex]);

  useEffect(() => {
    if (
      activeTool === "spk-coverage" &&
      appSettings.enable_spk_coverage_testing_tool !== true
    ) {
      setActiveTool("weapon-xml");
    }
  }, [activeTool, appSettings.enable_spk_coverage_testing_tool]);

  useEffect(() => {
    hashRequestId.current += 1;

    if (!weaponSelectedFileId) {
      setWeaponDocument(null);
      setWeaponIndexError(null);
      return;
    }

    const file = files.find((entry) => entry.id === weaponSelectedFileId);
    if (!file || !isWeaponWorkspaceFile(file)) {
      setWeaponSelectedFileId(null);
      setWeaponDocument(null);
      setWeaponIndexError(null);
      return;
    }

    let cancelled = false;
    setWeaponIsLoadingIndex(true);
    setWeaponIndexError(null);

    indexXmlFile(file.path)
      .then((index) => {
        if (!cancelled) {
          setWeaponDocument(index);
        }
      })
      .catch((error) => {
        if (!cancelled) {
          const message = error instanceof Error ? error.message : String(error);
          setWeaponDocument(null);
          setWeaponIndexError(message);
        }
      })
      .finally(() => {
        if (!cancelled) {
          setWeaponIsLoadingIndex(false);
        }
      });

    return () => {
      cancelled = true;
    };
  }, [weaponSelectedFileId, files]);

  useEffect(() => {
    if (!itemToolState.selectedFileId) {
      setItemToolState((current) => ({
        ...current,
        document: null,
        indexError: null,
        isLoadingIndex: false,
      }));
      return;
    }

    const file = files.find((entry) => entry.id === itemToolState.selectedFileId);
    if (!file || !isItemWorkspaceFile(file)) {
      setItemToolState((current) => ({
        ...current,
        selectedFileId: null,
        document: null,
        indexError: null,
        isLoadingIndex: false,
      }));
      return;
    }

    let cancelled = false;
    setItemToolState((current) => ({ ...current, isLoadingIndex: true, indexError: null }));

    indexXmlFile(file.path)
      .then((index) => {
        if (!cancelled) {
          setItemToolState((current) => ({
            ...current,
            document: index,
            isLoadingIndex: false,
          }));
        }
      })
      .catch((error) => {
        if (!cancelled) {
          const message = error instanceof Error ? error.message : String(error);
          setItemToolState((current) => ({
            ...current,
            document: null,
            indexError: message,
            isLoadingIndex: false,
          }));
        }
      });

    return () => {
      cancelled = true;
    };
  }, [itemToolState.selectedFileId, files]);

  useEffect(() => {
    if (!entityToolState.selectedFileId) {
      setEntityToolState((current) => ({
        ...current,
        document: null,
        indexError: null,
        isLoadingIndex: false,
        selectedEntityIndex: null,
      }));
      return;
    }

    const file = files.find((entry) => entry.id === entityToolState.selectedFileId);
    if (!file || !isEntityWorkspaceFile(file)) {
      setEntityToolState((current) => ({
        ...current,
        selectedFileId: null,
        selectedEntityIndex: null,
        document: null,
        indexError: null,
        isLoadingIndex: false,
      }));
      return;
    }

    let cancelled = false;
    setEntityToolState((current) => ({ ...current, isLoadingIndex: true, indexError: null }));

    indexXmlFile(file.path)
      .then((index) => {
        if (!cancelled) {
          const entries = index.entity_library_index?.entries ?? [];
          setEntityToolState((current) => ({
            ...current,
            document: index,
            isLoadingIndex: false,
            selectedEntityIndex: resolveEntitySelectionAfterReload(
              entries,
              current.selectedEntityIndex,
            ),
          }));
        }
      })
      .catch((error) => {
        if (!cancelled) {
          const message = error instanceof Error ? error.message : String(error);
          setEntityToolState((current) => ({
            ...current,
            document: null,
            selectedEntityIndex: null,
            indexError: message,
            isLoadingIndex: false,
          }));
        }
      });

    return () => {
      cancelled = true;
    };
  }, [entityToolState.selectedFileId, files]);

  useEffect(() => {
    if (!spkToolState.selectedFileId) {
      setSpkToolState((current) => ({
        ...current,
        document: null,
        indexError: null,
        isLoadingIndex: false,
        selectedObjectIndex: null,
      }));
      return;
    }

    const file = files.find((entry) => entry.id === spkToolState.selectedFileId);
    if (!file || !isSpkWorkspaceFile(file)) {
      setSpkToolState((current) => ({
        ...current,
        selectedFileId: null,
        selectedObjectIndex: null,
        document: null,
        indexError: null,
        isLoadingIndex: false,
      }));
      return;
    }

    let cancelled = false;
    setSpkToolState((current) => ({ ...current, isLoadingIndex: true, indexError: null }));

    indexXmlFile(file.path)
      .then((index) => {
        if (!cancelled) {
          const summaries = index.spk_xml_index?.objects ?? [];
          setSpkToolState((current) => ({
            ...current,
            document: index,
            isLoadingIndex: false,
            selectedObjectIndex: resolveSpkObjectSelectionAfterReload(
              summaries,
              current.selectedObjectIndex,
            ),
          }));
        }
      })
      .catch((error) => {
        if (!cancelled) {
          const message = error instanceof Error ? error.message : String(error);
          setSpkToolState((current) => ({
            ...current,
            document: null,
            selectedObjectIndex: null,
            indexError: message,
            isLoadingIndex: false,
          }));
        }
      });

    return () => {
      cancelled = true;
    };
  }, [spkToolState.selectedFileId, files]);

  useEffect(() => {
    void refreshSpkDeploadStatus();
  }, [workspaceRoot]);

  useEffect(() => {
    resetItemAssignmentState();
  }, [itemToolState.selectedFileId]);

  function resetItemAssignmentState() {
    setItemListPatches(new Map());
    setItemAssignmentState(initialItemAssignmentState);
    setIsCategoryPickerOpen(false);
    setSelectedCategoryTemplateId("");
    setCategoryStagedReport(null);
    setCategoryInsertIndex(0);
    setIsGunShopPickerOpen(false);
    setSelectedGunShopTemplateIds([]);
    setGunShopDrafts({});
    setLoadingGunShopTemplateId(null);
  }

  function getSelectedItemWorkspaceFile(): WorkspaceFile | null {
    return files.find((file) => file.id === itemToolState.selectedFileId) ?? null;
  }

  function getSelectedEntityWorkspaceFile(): WorkspaceFile | null {
    return files.find((file) => file.id === entityToolState.selectedFileId) ?? null;
  }

  function getItemWorkspaceFilePath(): string | null {
    return getItemWorkspaceSavePath(getSelectedItemWorkspaceFile(), files);
  }

  function getCurrentItemHidKey(): string | null {
    const currentDocument = itemToolState.document;
    const filePath = getItemWorkspaceFilePath();
    if (!currentDocument || !filePath) {
      return null;
    }
    return getEffectiveItemHidKey(currentDocument.fields, itemPatches, filePath);
  }

  async function refreshSingleAssignmentForHidKey(
    selection: ItemAssignmentSelection,
    hidKey: string,
    currentPatches: Map<string, TextPatch>,
  ): Promise<{
    patches: Map<string, TextPatch>;
    selection: ItemAssignmentSelection;
    stagingWasReset: boolean;
    logMessage: string | null;
  }> {
    const nextPatches = clearPatchesForFile(currentPatches, selection.workingPath);
    const staged = await stageAssignmentTemplate(selection.templateId);
    const workingPath = staged.working_path;

    const report = await prepareItemsItemInsert(workingPath, hidKey, selection.insertIndex);
    const result = applyAssignmentInsertReport(
      nextPatches,
      undefined,
      {
        templateId: selection.templateId,
        fileName: selection.fileName,
        workingPath,
        group: selection.group,
      },
      report,
      hidKey,
    );

    return {
      patches: result.patches,
      selection: {
        ...result.selection,
        savedToDiskHidKey: selection.savedToDiskHidKey,
      },
      stagingWasReset: true,
      logMessage: report.message,
    };
  }

  async function refreshAssignmentsForHidKey(hidKey: string) {
    const normalizedHidKey = hidKey.trim().toUpperCase();
    if (!isValidItemHidKey(normalizedHidKey)) {
      return;
    }

    const assignmentState = itemAssignmentStateRef.current;
    const hasCategory = assignmentState.category !== null;
    const hasShops = assignmentState.shops.length > 0;
    if (!hasCategory && !hasShops) {
      return;
    }

    const entries = [
      ...(assignmentState.category ? [assignmentState.category] : []),
      ...assignmentState.shops,
    ];
    if (entries.every((entry) => entry.preparedHidKey === normalizedHidKey)) {
      return;
    }

    try {
      let nextPatches = itemListPatchesRef.current;
      let nextCategory = assignmentState.category;
      const nextShops: ItemAssignmentSelection[] = [];
      let stagingWasReset = false;
      const logMessages: string[] = [];

      if (assignmentState.category) {
        const result = await refreshSingleAssignmentForHidKey(
          assignmentState.category,
          normalizedHidKey,
          nextPatches,
        );
        nextPatches = result.patches;
        nextCategory = result.selection;
        stagingWasReset = stagingWasReset || result.stagingWasReset;
        if (result.logMessage) {
          logMessages.push(result.logMessage);
        }
      }

      for (const shop of assignmentState.shops) {
        const result = await refreshSingleAssignmentForHidKey(shop, normalizedHidKey, nextPatches);
        nextPatches = result.patches;
        nextShops.push(result.selection);
        stagingWasReset = stagingWasReset || result.stagingWasReset;
        if (result.logMessage) {
          logMessages.push(result.logMessage);
        }
      }

      setItemListPatches(nextPatches);
      setItemAssignmentState({
        category: nextCategory,
        shops: nextShops,
      });

      const newLogs: LogEntry[] = [];
      if (stagingWasReset) {
        newLogs.push({
          level: "info",
          message:
            "Assignment staging was reset due to hidKey change and re-prepared with the new hidKey.",
        });
      }
      for (const message of logMessages) {
        newLogs.push({ level: "info", message });
      }
      if (newLogs.length > 0) {
        setLogs((current) => [...newLogs, ...current]);
      }
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [
        { level: "error", message: `Assignment refresh after hidKey change: ${message}` },
        ...current,
      ]);
    }
  }

  async function handleOpenCategoryPicker() {
    const hidKey = getCurrentItemHidKey();
    if (!hidKey) {
      setLogs((current) => [
        {
          level: "error",
          message: "Category assignment not possible: no valid item hidKey available.",
        },
        ...current,
      ]);
      return;
    }

    try {
      const templates =
        categoryTemplates.length > 0
          ? categoryTemplates
          : await listAssignmentTemplates("category");
      setCategoryTemplates(templates);
      const initialTemplateId = selectedCategoryTemplateId || templates[0]?.id || "";
      setSelectedCategoryTemplateId(initialTemplateId);
      setIsCategoryPickerOpen(true);
      if (initialTemplateId) {
        await handleSelectCategoryTemplate(initialTemplateId);
      }
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [{ level: "error", message: `Category-Templates: ${message}` }, ...current]);
    }
  }

  async function handleSelectCategoryTemplate(templateId: string) {
    setSelectedCategoryTemplateId(templateId);
    setIsCategoryLoading(true);
    setCategoryStagedReport(null);
    try {
      const staged = await stageAssignmentTemplate(templateId);
      setCategoryStagedReport(staged);
      setCategoryInsertIndex(staged.default_insert_index);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [{ level: "error", message: `Category-Staging: ${message}` }, ...current]);
    } finally {
      setIsCategoryLoading(false);
    }
  }

  async function handleConfirmCategoryAssignment() {
    const hidKey = getCurrentItemHidKey();
    if (!hidKey || !categoryStagedReport) {
      return;
    }

    setIsCategoryConfirming(true);
    try {
      const report = await prepareItemsItemInsert(
        categoryStagedReport.working_path,
        hidKey,
        categoryInsertIndex,
      );

      const { patches, selection } = applyAssignmentInsertReport(
        itemListPatches,
        itemAssignmentState.category?.workingPath,
        {
          templateId: categoryStagedReport.template_id,
          fileName: categoryStagedReport.file_name,
          workingPath: categoryStagedReport.working_path,
          group: categoryStagedReport.group,
        },
        report,
        hidKey,
      );

      setItemListPatches(patches);
      setItemAssignmentState((current) => ({
        ...current,
        category: selection,
      }));

      setLogs((current) => [{ level: "info", message: report.message }, ...current]);
      setIsCategoryPickerOpen(false);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [{ level: "error", message: `Category assignment: ${message}` }, ...current]);
    } finally {
      setIsCategoryConfirming(false);
    }
  }

  async function handleOpenGunShopPicker() {
    const hidKey = getCurrentItemHidKey();
    if (!hidKey) {
      setLogs((current) => [
        {
          level: "error",
          message: "GunShop assignment not possible: no valid item hidKey available.",
        },
        ...current,
      ]);
      return;
    }

    try {
      const templates =
        gunShopTemplates.length > 0 ? gunShopTemplates : await listAssignmentTemplates("gunshop");
      setGunShopTemplates(templates);
      setIsGunShopPickerOpen(true);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [{ level: "error", message: `GunShop-Templates: ${message}` }, ...current]);
    }
  }

  async function handleToggleGunShopTemplate(templateId: string, selected: boolean) {
    if (!selected) {
      setSelectedGunShopTemplateIds((current) => current.filter((id) => id !== templateId));
      setGunShopDrafts((current) => {
        const next = { ...current };
        delete next[templateId];
        return next;
      });
      return;
    }

    setSelectedGunShopTemplateIds((current) =>
      current.includes(templateId) ? current : [...current, templateId],
    );
    setLoadingGunShopTemplateId(templateId);
    try {
      const staged = await stageAssignmentTemplate(templateId);
      setGunShopDrafts((current) => ({
        ...current,
        [templateId]: {
          templateId,
          stagedReport: staged,
          insertIndex: staged.default_insert_index,
        },
      }));
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setSelectedGunShopTemplateIds((current) => current.filter((id) => id !== templateId));
      setLogs((current) => [{ level: "error", message: `GunShop-Staging: ${message}` }, ...current]);
    } finally {
      setLoadingGunShopTemplateId((current) => (current === templateId ? null : current));
    }
  }

  function handleGunShopInsertIndexChange(templateId: string, insertIndex: number) {
    setGunShopDrafts((current) => {
      const draft = current[templateId];
      if (!draft) {
        return current;
      }
      return {
        ...current,
        [templateId]: {
          ...draft,
          insertIndex,
        },
      };
    });
  }

  async function handleConfirmGunShopAssignments() {
    const hidKey = getCurrentItemHidKey();
    if (!hidKey || selectedGunShopTemplateIds.length === 0) {
      return;
    }

    setIsGunShopConfirming(true);
    try {
      const nextShops: ItemAssignmentSelection[] = [];
      let nextPatches = itemListPatches;

      for (const previousShop of itemAssignmentState.shops) {
        if (!selectedGunShopTemplateIds.includes(previousShop.templateId)) {
          nextPatches = clearPatchesForFile(nextPatches, previousShop.workingPath);
        }
      }

      for (const templateId of selectedGunShopTemplateIds) {
        const draft = gunShopDrafts[templateId];
        if (!draft) {
          continue;
        }

        const report = await prepareItemsItemInsert(
          draft.stagedReport.working_path,
          hidKey,
          draft.insertIndex,
        );

        const result = applyAssignmentInsertReport(
          nextPatches,
          undefined,
          {
            templateId,
            fileName: draft.stagedReport.file_name,
            workingPath: draft.stagedReport.working_path,
            group: draft.stagedReport.group,
          },
          report,
          hidKey,
        );
        nextPatches = result.patches;
        nextShops.push(result.selection);

        setLogs((current) => [{ level: "info", message: report.message }, ...current]);
      }

      setItemListPatches(nextPatches);
      setItemAssignmentState((current) => ({
        ...current,
        shops: nextShops,
      }));
      setIsGunShopPickerOpen(false);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [{ level: "error", message: `GunShop assignment: ${message}` }, ...current]);
    } finally {
      setIsGunShopConfirming(false);
    }
  }

  function handleSelectSpkObject(objectIndex: number) {
    setSpkToolState((current) => ({ ...current, selectedObjectIndex: objectIndex }));
  }

  function handleSpkFieldCommit(field: SpkXmlFieldEntry, newValue: string) {
    const filePath = spkToolState.document?.path;
    if (!filePath || field.editability !== "editable") {
      return;
    }
    const normalized = normalizeSpkFieldCommitValue(field.validation_kind, newValue);
    const validationError = getSpkFieldValidationError(field.validation_kind, normalized);
    if (validationError) {
      setLogs((current) => [
        { level: "warn", message: `SPK field ${field.field_path}: ${validationError}` },
        ...current,
      ]);
      return;
    }

    if (isSpkDescriptorIdField(field)) {
      const objectIndex = getSpkObjectIndexFromFieldPath(field.field_path);
      if (objectIndex == null) {
        return;
      }
      const idFields = findSpkObjectIdFields(spkToolState.document, objectIndex);
      const descriptorField = idFields.descriptor;
      const containerField = idFields.container;
      if (!descriptorField || !containerField) {
        setLogs((current) => [
          {
            level: "warn",
            message: `SPK descriptor ID change requires paired container object ID for object ${objectIndex}.`,
          },
          ...current,
        ]);
        return;
      }
      let containerDecimal: string;
      try {
        containerDecimal = hexSpkIdToDecimal(normalized);
      } catch {
        setLogs((current) => [
          { level: "warn", message: `SPK descriptor ID ${field.field_path}: invalid hex id` },
          ...current,
        ]);
        return;
      }
      setSpkXmlPatches((current) =>
        upsertSpkDescriptorIdCoupledPatches(
          current,
          descriptorField,
          containerField,
          filePath,
          normalized,
          containerDecimal,
        ),
      );
      return;
    }

    setSpkXmlPatches((current) => upsertSpkXmlFieldPatch(current, field, filePath, normalized));
  }

  function handleAppendLog(entry: LogEntry) {
    setLogs((current) => [entry, ...current]);
  }

  function handleSelectFile(fileId: string) {
    if (activeTool === "spk-coverage") {
      return;
    }

    if (activeTool === "spk-xml") {
      setSpkToolState((current) => ({
        ...current,
        selectedFileId: fileId,
        selectedObjectIndex: null,
      }));
      return;
    }

    if (activeTool === "weapon-xml") {
      setWeaponSelectedFileId(fileId);
      return;
    }

    if (activeTool === "entity-library") {
      setEntityToolState((current) => ({
        ...current,
        selectedFileId: fileId,
        selectedEntityIndex: null,
      }));
      return;
    }

    setItemToolState((current) => ({ ...current, selectedFileId: fileId }));
  }

  function handleSelectEntity(entryIndex: number) {
    setEntityToolState((current) => ({ ...current, selectedEntityIndex: entryIndex }));
  }

  async function syncEntityDeploadAfterAttributeEdit(
    row: EntityInspectorFieldRow,
    span: EntityAttributeSpan,
    oldValue: string,
    newValue: string,
  ) {
    if (!workspaceRoot) {
      return;
    }

    const deploadPath = getEntityDepLoadWorkspacePath(workspaceRoot);
    if (
      deploadPath &&
      hasOpenSpkDeploadPatchesForFile(spkDeploadPatches, deploadPath)
    ) {
      const message = buildOpenSpkDeploadPatchesBlockMessage();
      setLogs((current) => [{ level: "error", message }, ...current]);
      setValidations([{ status: "error", message }]);
      return;
    }

    const filePath = entityToolState.document?.path;
    const selectedEntityIndex = entityToolState.selectedEntityIndex;
    if (!filePath || selectedEntityIndex == null) {
      return;
    }

    const document = entityToolState.document;
    if (!document) {
      return;
    }

    const entityUid =
      resolveEntityContainerLookupUid(
        selectedEntityIndex,
        row.label,
        oldValue,
        document,
        entityPatches,
        filePath,
      ) ?? "";
    if (!entityUid) {
      return;
    }

    try {
      const report = await prepareEntityDepLoadSync(
        workspaceRoot,
        entityUid,
        row.label,
        oldValue,
        newValue,
        patchesToArray(entityDeploadPatches),
      );
      if (report.blocking_error) {
        setLogs((current) => [
          { level: "error", message: report.blocking_error ?? "Depload sync blocked." },
          ...current,
        ]);
        setValidations([{ status: "error", message: report.blocking_error ?? "Depload sync blocked." }]);
      } else if (report.no_mapping) {
        for (const warning of report.warnings) {
          setLogs((current) => [{ level: "info", message: warning }, ...current]);
        }
      } else if (report.skipped) {
        for (const warning of report.warnings) {
          setLogs((current) => [{ level: "warn", message: warning }, ...current]);
        }
      } else {
        for (const warning of report.warnings) {
          setLogs((current) => [{ level: "warn", message: warning }, ...current]);
        }
      }
      if (report.patches.length > 0) {
        setEntityDeploadPatches((current) => mergePatches(current, report.patches));
      }
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [
        { level: "warn", message: `Depload sync failed (${row.label}): ${message}` },
        ...current,
      ]);
    }
  }

  async function reconcileEntityDeploadBeforeSave(
    filePath: string,
    document: XmlDocumentIndex,
  ): Promise<{
    ok: boolean;
    errors: string[];
    mergedDeploadPatches: Map<string, TextPatch>;
    infoMessages: string[];
  }> {
    if (!workspaceRoot) {
      return {
        ok: false,
        errors: ["No workspace loaded."],
        mergedDeploadPatches: entityDeploadPatches,
        infoMessages: [],
      };
    }

    const deploadPath = getEntityDepLoadWorkspacePath(workspaceRoot);
    if (
      deploadPath &&
      hasOpenSpkDeploadPatchesForFile(spkDeploadPatches, deploadPath)
    ) {
      return {
        ok: false,
        errors: [buildOpenSpkDeploadPatchesBlockMessage()],
        mergedDeploadPatches: entityDeploadPatches,
        infoMessages: [],
      };
    }

    const attributePatches = filterPatchesReferencingPath(entityPatches, filePath).filter(
      (patch) => !isEntityTemplateInsertPatch(patch),
    );

    let mergedDepload = entityDeploadPatches;
    const errors: string[] = [];
    const infoMessages: string[] = [];

    for (const patch of attributePatches) {
      const context = resolveEntityPatchSyncContext(patch, document, entityPatches, filePath);
      if (!context || !isSyncableDeploadAttribute(context.attrName)) {
        continue;
      }

      try {
        const report = await prepareEntityDepLoadSync(
          workspaceRoot,
          context.entityUid,
          context.attrName,
          context.oldValue,
          context.newValue,
          patchesToArray(mergedDepload),
        );

        if (report.blocking_error) {
          errors.push(report.blocking_error);
        } else if (report.no_mapping) {
          infoMessages.push(...report.warnings);
        } else if (report.skipped) {
          for (const warning of report.warnings) {
            setLogs((current) => [{ level: "warn", message: warning }, ...current]);
          }
        } else {
          for (const warning of report.warnings) {
            infoMessages.push(warning);
          }
        }
        if (report.patches.length > 0) {
          mergedDepload = mergePatches(mergedDepload, report.patches);
        }
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        errors.push(`Depload sync failed (${context.attrName}): ${message}`);
      }
    }

    return { ok: errors.length === 0, errors, mergedDeploadPatches: mergedDepload, infoMessages };
  }

  async function reconcileSpkDeploadBeforeSave(
    filePath: string,
  ): Promise<{
    ok: boolean;
    errors: string[];
    mergedDeploadPatches: Map<string, TextPatch>;
    infoMessages: string[];
  }> {
    if (!workspaceRoot) {
      return {
        ok: false,
        errors: ["No workspace loaded."],
        mergedDeploadPatches: spkDeploadPatches,
        infoMessages: [],
      };
    }

    const deplogPath = getSpkDeploadWorkspacePath(workspaceRoot);
    if (!deplogPath) {
      return {
        ok: true,
        errors: [],
        mergedDeploadPatches: spkDeploadPatches,
        infoMessages: [],
      };
    }

    const xmlPatches = filterPatchesReferencingPath(spkXmlPatches, filePath);
    const pendingDeplogPatches = filterPatchesReferencingPath(spkDeploadPatches, deplogPath);

    try {
      const report = await reconcileSpkSoundDeploadForSave(
        workspaceRoot,
        filePath,
        xmlPatches,
        pendingDeplogPatches,
      );

      if (report.blocked || report.blocking_error) {
        return {
          ok: false,
          errors: [report.blocking_error ?? "SPK depload reconcile blocked."],
          mergedDeploadPatches: spkDeploadPatches,
          infoMessages: report.warnings,
        };
      }

      let mergedDepload = clearSpkDeploadPreparePatchesForFile(spkDeploadPatches, deplogPath);
      if (report.patches.length > 0) {
        mergedDepload = mergePatches(mergedDepload, report.patches);
      }

      const infoMessages = [...report.warnings];
      const previousContainer = report.previous_container_hash ?? "—";
      infoMessages.push(
        `SPK depload reconcile: id ${report.disk_spk_id} -> ${report.exported_spk_id}, container ${previousContainer} -> ${report.container_hash}, refs defaultEvent=[${report.default_event_ids.join(", ")}] eventRef=[${report.event_ref_ids.join(", ")}]`,
      );

      return { ok: true, errors: [], mergedDeploadPatches: mergedDepload, infoMessages };
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      return {
        ok: false,
        errors: [message],
        mergedDeploadPatches: spkDeploadPatches,
        infoMessages: [],
      };
    }
  }

  function buildAutoDisEntityIdLogEntries(autoDisResult: AutoDisEntityIdResult): LogEntry[] {
    const entries: LogEntry[] = [];
    switch (autoDisResult.kind) {
      case "applied":
        entries.push({
          level: "info",
          message: `New disEntityId prepared: ${autoDisResult.value}. Checked against workspace, pending patches, and weapon Entity Library.`,
        });
        if (!autoDisResult.templateCatalogChecked) {
          entries.push({
            level: "warn",
            message:
              "Entity template catalog not loaded — collision check against original weapon Entity Library skipped.",
          });
        }
        break;
      case "skipped_manual":
        entries.push({
          level: "info",
          message:
            "UID changed; disEntityId was not updated automatically because it was patched manually.",
        });
        break;
      case "missing_attribute":
        entries.push({
          level: "warn",
          message: "UID changed; disEntityId attribute is missing — no automatic disEntityId generated.",
        });
        break;
      case "no_free_value":
        entries.push({
          level: "error",
          message:
            "No free disEntityId found. UID change was not fully prepared.",
        });
        break;
      default:
        break;
    }
    return entries;
  }

  function handleEntityAttributeCommit(
    row: EntityInspectorFieldRow,
    span: EntityAttributeSpan,
    newValue: string,
  ) {
    const filePath = entityToolState.document?.path;
    const selectedEntityIndex = entityToolState.selectedEntityIndex;
    if (!filePath || selectedEntityIndex == null) {
      return;
    }

    const trimmed = newValue.trim();
    if (row.validationKind !== "missing") {
      const validationError = getEntityAttributeValidationError(row.validationKind, trimmed);
      if (validationError) {
        setValidations([{ status: "warning", message: `${row.label}: ${validationError}` }]);
        setLogs((current) => [
          { level: "warn", message: `${row.label}: ${validationError}` },
          ...current,
        ]);
        return;
      }
    }

    const effectiveOldValue = getEntityAttributeDisplayValue(entityPatches, span, filePath);
    const label = `EntityReference #${selectedEntityIndex + 1} / ${row.contextLabel ?? row.label}`;

    if (row.label === "UID") {
      const document = entityToolState.document;
      if (!document) {
        return;
      }

      const { patches: nextPatches, autoDisResult } = applyEntityUidPatchWithAutoDisEntityId(
        entityPatches,
        document,
        filePath,
        selectedEntityIndex,
        entityTemplates,
        span,
        effectiveOldValue,
        trimmed,
        label,
      );
      setEntityPatches(nextPatches);
      setValidations([
        {
          status: autoDisResult?.kind === "no_free_value" ? "warning" : "ok",
          message:
            autoDisResult?.kind === "applied"
              ? `Prepared pending change for UID and disEntityId.`
              : `Prepared pending change for UID.`,
        },
      ]);
      if (autoDisResult) {
        setLogs((current) => [...buildAutoDisEntityIdLogEntries(autoDisResult), ...current]);
      }
      void syncEntityDeploadAfterAttributeEdit(row, span, effectiveOldValue, trimmed);
      return;
    }

    setEntityPatches((current) =>
      upsertEntityAttributePatch(current, span, filePath, label, trimmed),
    );
    setValidations([{ status: "ok", message: `Prepared pending change for ${row.label}.` }]);
    void syncEntityDeploadAfterAttributeEdit(row, span, effectiveOldValue, trimmed);
  }

  function basenameFromPath(filePath: string): string {
    return filePath.split(/[/\\]/).pop() ?? filePath;
  }

  async function resolveEntityLinkSourcePath(
    linkSource: EntityLinkSourceKind,
  ): Promise<string | null> {
    const cachedPath = isItemEntityLinkSource(linkSource)
      ? entityLinkedItemPath
      : entityLinkedWeaponParamPath;

    const title = isItemEntityLinkSource(linkSource)
      ? "Select item XML for entity link"
      : "Select weapon parameter XML for entity link";

    const selected = await open({
      multiple: false,
      title,
      filters: [{ name: "XML", extensions: ["xml"] }],
      defaultPath: cachedPath ?? workspaceRoot ?? undefined,
    });
    if (typeof selected !== "string") {
      return null;
    }

    const fileName = basenameFromPath(selected);
    if (isItemEntityLinkSource(linkSource)) {
      setEntityLinkedItemPath(selected);
      setEntityLinkedItemFileName(fileName);
    } else {
      setEntityLinkedWeaponParamPath(selected);
      setEntityLinkedWeaponParamFileName(fileName);
    }
    return selected;
  }

  async function resolveEntityModelSourcePath(): Promise<string | null> {
    const selected = await open({
      multiple: false,
      title: "Select model file for fileModel link",
      filters: [{ name: "Model", extensions: ["xbg"] }],
      defaultPath: entityLinkedModelPath ?? workspaceRoot ?? undefined,
    });
    if (typeof selected !== "string") {
      return null;
    }

    const fileName = basenameFromPath(selected);
    setEntityLinkedModelPath(selected);
    setEntityLinkedModelFileName(fileName);
    return selected;
  }

  async function resolveEntitySpkSourcePath(): Promise<string | null> {
    const selected = await open({
      multiple: false,
      title: "Select SPK file for sound link",
      filters: [{ name: "SPK", extensions: ["spk"] }],
      defaultPath: entityLinkedSpkPath ?? workspaceRoot ?? undefined,
    });
    if (typeof selected !== "string") {
      return null;
    }

    const fileName = basenameFromPath(selected);
    setEntityLinkedSpkPath(selected);
    setEntityLinkedSpkFileName(fileName);
    return selected;
  }

  function buildEntityFileModelPatchLabel(
    selectedEntityIndex: number,
    row: EntityInspectorFieldRow,
  ): string {
    let label = `EntityReference #${selectedEntityIndex + 1} / fileModel`;
    if (row.hidNodeName) {
      label += ` (${row.hidNodeName}`;
      if (row.hidIndex != null && row.hidIndex.length > 0) {
        label += `, hidIndex=${row.hidIndex}`;
      }
      label += ")";
    } else if (row.hidIndex != null && row.hidIndex.length > 0) {
      label += ` (hidIndex=${row.hidIndex})`;
    }
    return label;
  }

  async function handleEntityLink(
    linkSource: EntityLinkSourceKind,
    row: EntityInspectorFieldRow,
    span: EntityAttributeSpan,
  ) {
    const filePath = entityToolState.document?.path;
    const selectedEntityIndex = entityToolState.selectedEntityIndex;
    if (!filePath || selectedEntityIndex == null) {
      setLogs((current) => [
        {
          level: "error",
          message: "Entity link not possible: no workspace Entity Library loaded or no EntityReference selected.",
        },
        ...current,
      ]);
      return;
    }

    if (isModelFileEntityLinkSource(linkSource)) {
      const sourcePath = await resolveEntityModelSourcePath();
      if (!sourcePath) {
        return;
      }

      const sourceFileName = basenameFromPath(sourcePath);
      const pathResult = extractGraphicsGamePath(sourcePath);
      if (!pathResult.ok) {
        setLogs((current) => [
          {
            level: "error",
            message: `Entity-Link failed (${row.label}): ${pathResult.error}`,
          },
          ...current,
        ]);
        setValidations([{ status: "warning", message: `${row.label}: ${pathResult.error}` }]);
        return;
      }

      try {
        const compactHash = await calculateFnv32Wd1BigEndian(pathResult.gamePath);
        let spacedValue: string;
        try {
          spacedValue = formatCompactHexToSpacedBytes(compactHash);
        } catch {
          setLogs((current) => [
            {
              level: "error",
              message: `Entity-Link failed (${row.label}): Hash ${compactHash} has invalid hex format.`,
            },
            ...current,
          ]);
          return;
        }

        if (row.validationKind !== "missing") {
          const validationError = getEntityAttributeValidationError(row.validationKind, spacedValue);
          if (validationError) {
            setLogs((current) => [
              { level: "error", message: `Entity-Link failed (${row.label}): ${validationError}` },
              ...current,
            ]);
            return;
          }
        }

        const patchLabel = buildEntityFileModelPatchLabel(selectedEntityIndex, row);
        setEntityPatches((current) =>
          upsertEntityAttributePatch(current, span, filePath, patchLabel, spacedValue),
        );
        setValidations([{ status: "ok", message: `Entity link prepared for ${row.label}.` }]);
        setLogs((current) => [
          {
            level: "info",
            message: `Entity link prepared: ${pathResult.gamePath} from ${sourceFileName} → ${patchLabel} (${spacedValue}).`,
          },
          ...current,
        ]);
        void syncEntityDeploadAfterAttributeEdit(row, span, span.value, spacedValue);
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        setLogs((current) => [
          { level: "error", message: `Entity-Link failed (${row.label}): ${message}` },
          ...current,
        ]);
      }
      return;
    }

    if (isSpkFileEntityLinkSource(linkSource)) {
      const sourcePath = await resolveEntitySpkSourcePath();
      if (!sourcePath) {
        return;
      }

      const sourceFileName = basenameFromPath(sourcePath);
      const parseResult = parseSpkIdFromFileName(sourceFileName);
      if (!parseResult.ok) {
        setLogs((current) => [
          {
            level: "error",
            message: `Entity-Link failed (${row.label}): ${parseResult.error}`,
          },
          ...current,
        ]);
        setValidations([{ status: "warning", message: `${row.label}: ${parseResult.error}` }]);
        return;
      }

      try {
        let spacedValue: string;
        try {
          spacedValue = formatSpkIdToEntitySoundBytes(parseResult.id);
        } catch {
          setLogs((current) => [
            {
              level: "error",
              message: `Entity-Link failed (${row.label}): SPK id ${parseResult.id} has invalid hex format.`,
            },
            ...current,
          ]);
          return;
        }

        if (row.validationKind !== "missing") {
          const validationError = getEntityAttributeValidationError(row.validationKind, spacedValue);
          if (validationError) {
            setLogs((current) => [
              { level: "error", message: `Entity-Link failed (${row.label}): ${validationError}` },
              ...current,
            ]);
            return;
          }
        }

        const patchLabel = `EntityReference #${selectedEntityIndex + 1} / ${row.contextLabel ?? row.label}`;
        setEntityPatches((current) =>
          upsertEntityAttributePatch(current, span, filePath, patchLabel, spacedValue),
        );
        setValidations([{ status: "ok", message: `Entity link prepared for ${row.label}.` }]);
        setLogs((current) => [
          {
            level: "info",
            message: `Entity link prepared: ${parseResult.id} from ${sourceFileName} → ${row.label} (${spacedValue}).`,
          },
          ...current,
        ]);
        void syncEntityDeploadAfterAttributeEdit(row, span, span.value, spacedValue);
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        setLogs((current) => [
          { level: "error", message: `Entity-Link failed (${row.label}): ${message}` },
          ...current,
        ]);
      }
      return;
    }

    const sourcePath = await resolveEntityLinkSourcePath(linkSource);
    if (!sourcePath) {
      return;
    }

    const sourceFileName = basenameFromPath(sourcePath);
    const sourceFieldName = ENTITY_LINK_SOURCE_FIELD_NAMES[linkSource];
    if (!sourceFieldName) {
      setLogs((current) => [
        {
          level: "error",
          message: `Entity link failed (${row.label}): Unknown link source.`,
        },
        ...current,
      ]);
      return;
    }

    try {
      const sourceIndex = await indexXmlFile(sourcePath);
      const sourceField = sourceIndex.fields.find((candidate) => candidate.name === sourceFieldName);
      const compactValue = sourceField?.value.trim() ?? "";
      const compactError = getCompactU32HexValidationError(compactValue);
      if (compactError) {
        setLogs((current) => [
          {
            level: "error",
            message: `Entity link failed (${row.label}): In ${sourceFileName}, ${sourceFieldName} is ${compactValue.length === 0 ? "not set" : `invalid (${compactError})`}.`,
          },
          ...current,
        ]);
        setValidations([
          {
            status: "warning",
            message: `${row.label}: source field ${sourceFieldName} in ${sourceFileName} is invalid or missing.`,
          },
        ]);
        return;
      }

      let spacedValue: string;
      try {
        spacedValue = formatCompactHexToSpacedBytes(compactValue);
      } catch {
        setLogs((current) => [
          {
            level: "error",
            message: `Entity-Link failed (${row.label}): ${sourceFieldName} in ${sourceFileName} has invalid hex format.`,
          },
          ...current,
        ]);
        return;
      }

      if (row.validationKind !== "missing") {
        const validationError = getEntityAttributeValidationError(row.validationKind, spacedValue);
        if (validationError) {
          setLogs((current) => [
            { level: "error", message: `Entity-Link failed (${row.label}): ${validationError}` },
            ...current,
          ]);
          return;
        }
      }

      const patchLabel = `EntityReference #${selectedEntityIndex + 1} / ${row.contextLabel ?? row.label}`;
      const effectiveOldValue = getEntityAttributeDisplayValue(entityPatches, span, filePath);

      if (row.label === "UID") {
        const document = entityToolState.document;
        if (!document) {
          return;
        }

        const { patches: nextPatches, autoDisResult } = applyEntityUidPatchWithAutoDisEntityId(
          entityPatches,
          document,
          filePath,
          selectedEntityIndex,
          entityTemplates,
          span,
          effectiveOldValue,
          spacedValue,
          patchLabel,
        );
        setEntityPatches(nextPatches);
        setValidations([
          {
            status: autoDisResult?.kind === "no_free_value" ? "warning" : "ok",
            message:
              autoDisResult?.kind === "applied"
                ? "Entity link prepared for UID and disEntityId."
                : "Entity link prepared for UID.",
          },
        ]);
        setLogs((current) => [
          {
            level: "info",
            message: `Entity link prepared: ${sourceFieldName} from ${sourceFileName} → ${row.label} (${spacedValue}).`,
          },
          ...(autoDisResult ? buildAutoDisEntityIdLogEntries(autoDisResult) : []),
          ...current,
        ]);
        void syncEntityDeploadAfterAttributeEdit(row, span, effectiveOldValue, spacedValue);
      } else {
        setEntityPatches((current) =>
          upsertEntityAttributePatch(current, span, filePath, patchLabel, spacedValue),
        );
        setValidations([{ status: "ok", message: `Entity link prepared for ${row.label}.` }]);
        setLogs((current) => [
          {
            level: "info",
            message: `Entity link prepared: ${sourceFieldName} from ${sourceFileName} → ${row.label} (${spacedValue}).`,
          },
          ...current,
        ]);
      }

      if (isItemEntityLinkSource(linkSource)) {
        const selectedEntry = findEntityEntryByIndex(entityToolState.document, selectedEntityIndex);
        const itemHidName = sourceIndex.fields.find((candidate) => candidate.name === "text_hidName")?.value;
        const entityHidName = selectedEntry?.entity_hid_name?.value;
        if (
          itemHidName &&
          entityHidName &&
          itemHidName.trim() !== entityHidName.trim()
        ) {
          setLogs((current) => [
            {
              level: "info",
              message: `Note: item text_hidName (${itemHidName}) differs from entity hidName (${entityHidName}) — hidName is not changed automatically.`,
            },
            ...current,
          ]);
        }
      }
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [
        { level: "error", message: `Entity-Link failed (${row.label}): ${message}` },
        ...current,
      ]);
    }
  }

  function handleFieldChange(field: XmlField, newValue: string) {
    const currentDocument = weaponDocument;
    const filePath =
      currentDocument?.path ?? files.find((file) => file.id === weaponSelectedFileId)?.path;
    if (!filePath) {
      return;
    }

    setPatches((current) => upsertPatch(current, field, filePath, newValue));

    if (field.name === "hidName" || field.name === "hidKey") {
      hashRequestId.current += 1;
      return;
    }

    if (field.name !== "text_hidName" || !currentDocument) {
      return;
    }

    const hashFields = currentDocument.fields.filter(
      (candidate) =>
        (candidate.name === "hidName" || candidate.name === "hidKey") && candidate.field_type === "BinHex",
    );
    if (hashFields.length === 0) {
      return;
    }

    const requestId = hashRequestId.current + 1;
    hashRequestId.current = requestId;

    calculateXmlBinHex(newValue)
      .then((hashValue) => {
        if (hashRequestId.current !== requestId) {
          return;
        }

        setPatches((current) => {
          let next = current;
          for (const hashField of hashFields) {
            next = upsertPatch(next, hashField, filePath, hashValue);
          }
          return next;
        });
      })
      .catch((error) => {
        if (hashRequestId.current !== requestId) {
          return;
        }

        const message = error instanceof Error ? error.message : String(error);
        setLogs((current) => [{ level: "error", message: `HashService failed: ${message}` }, ...current]);
      });
  }

  async function handleApplyItemLocalizationCustomText(
    objectName: ItemLocalizationObjectName,
    text: string,
  ) {
    const context = getCurrentItemFileContext();
    if (!context) {
      return;
    }

    const trimmedText = text.trim();
    if (!trimmedText) {
      return;
    }

    const localizationField = findItemLocalizationField(context.document.fields, objectName);
    if (!localizationField) {
      return;
    }

    const pendingKey = getLocalizationPendingKey(context.filePath, objectName);
    const existingPending = localizationPendingEntries.get(pendingKey) ?? null;
    const previousLineId = getFieldDisplayValue(itemPatches, localizationField, context.filePath).trim();
    const savedEntry = savedCustomEntries.get(previousLineId) ?? null;
    const row = buildItemLocalizationFieldRows(
      context.document,
      context.filePath,
      itemPatches,
      localizationIndex,
      savedCustomEntries,
      localizationPendingEntries,
    ).find((candidate) => candidate.objectName === objectName);
    const previousText = row?.resolvedText ?? null;

    let lineId = existingPending?.lineId ?? savedEntry?.line_id ?? null;
    const originalPath = appSettings.localization_original_file?.trim();
    if (!lineId) {
      if (!originalPath) {
        setLogs((current) => [
          {
            level: "error",
            message: "Cannot allocate localization LineId without Localization Original File in Settings.",
          },
          ...current,
        ]);
        return;
      }

      const start = appSettings.localization_id_start ?? DEFAULT_LOCALIZATION_ID_START;
      const reservedIds = collectReservedLocalizationLineIds(
        localizationIndex,
        savedCustomEntries,
        localizationPendingEntries,
      );
      try {
        lineId = String(
          await findNextFreeLocalizationLineId(originalPath, start, reservedIds),
        );
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        setLogs((current) => [
          { level: "error", message: `Localization LineId allocation failed: ${message}` },
          ...current,
        ]);
        return;
      }
    }

    setItemPatches((current) =>
      upsertPatch(current, localizationField, context.filePath, lineId),
    );
    setLocalizationPendingEntries((current) =>
      upsertLocalizationPendingEntry(current, {
        key: pendingKey,
        itemFilePath: context.filePath,
        objectName,
        lineId,
        text: trimmedText,
        previousLineId,
        previousText,
      }),
    );
  }

  function handleItemFieldChange(field: XmlField, newValue: string) {
    const currentDocument = itemToolState.document;
    const filePath = getItemWorkspaceFilePath();
    if (!filePath) {
      return;
    }

    setItemPatches((current) => upsertPatch(current, field, filePath, newValue));

    if (field.name === "hidName" || field.name === "hidKey") {
      itemHashRequestId.current += 1;
      return;
    }

    if (field.name !== "text_hidName" || !currentDocument) {
      return;
    }

    const hashFields = currentDocument.fields.filter(
      (candidate) =>
        (candidate.name === "hidName" || candidate.name === "hidKey") && candidate.field_type === "BinHex",
    );
    if (hashFields.length === 0) {
      return;
    }

    const requestId = itemHashRequestId.current + 1;
    itemHashRequestId.current = requestId;

    calculateXmlBinHex(newValue)
      .then((hashValue) => {
        if (itemHashRequestId.current !== requestId) {
          return;
        }

        setItemPatches((current) => {
          let next = current;
          for (const hashField of hashFields) {
            next = upsertPatch(next, hashField, filePath, hashValue);
          }
          return next;
        });
        void refreshAssignmentsForHidKey(hashValue.toUpperCase());
      })
      .catch((error) => {
        if (itemHashRequestId.current !== requestId) {
          return;
        }

        const message = error instanceof Error ? error.message : String(error);
        setLogs((current) => [{ level: "error", message: `HashService failed: ${message}` }, ...current]);
      });
  }

  async function handleGenerateArchetypeUuid() {
    const currentDocument = itemToolState.document;
    const filePath = getItemWorkspaceFilePath();
    if (!currentDocument || !filePath) {
      return;
    }

    const { uuidField, hashField } = findItemArchetypeFields(currentDocument.fields);
    const missingFields: string[] = [];
    if (!uuidField) {
      missingFields.push("text_archItemArchetype");
    }
    if (!hashField) {
      missingFields.push("archItemArchetype (BinHex)");
    }
    if (missingFields.length > 0) {
      setLogs((current) => [
        {
          level: "error",
          message: `Archetype UUID cannot be generated: missing field(s) ${missingFields.join(", ")}.`,
        },
        ...current,
      ]);
      return;
    }

    const uuid = generateArchetypeUuidV4();

    setItemPatches((current) => upsertPatch(current, uuidField!, filePath, uuid));

    const requestId = itemHashRequestId.current + 1;
    itemHashRequestId.current = requestId;

    try {
      const hashValue = await calculateFnv32Wd1BigEndian(uuid);
      if (itemHashRequestId.current !== requestId) {
        return;
      }

      setItemPatches((current) => upsertPatch(current, hashField!, filePath, hashValue));
    } catch (error) {
      if (itemHashRequestId.current !== requestId) {
        return;
      }

      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [{ level: "error", message: `HashService failed: ${message}` }, ...current]);
    }
  }

  async function handleLinkWeaponParam() {
    const currentDocument = itemToolState.document;
    const filePath = getItemWorkspaceFilePath();
    if (!currentDocument || !filePath) {
      setLogs((current) => [
        {
          level: "error",
          message: "Weapon parameter linking not possible: no item XML loaded.",
        },
        ...current,
      ]);
      return;
    }

    const weaponParamField = findItemWeaponParamField(currentDocument.fields);
    if (!weaponParamField) {
      setLogs((current) => [
        {
          level: "error",
          message: "Weapon parameter linking not possible: field weaponWeaponParam is missing in the item XML.",
        },
        ...current,
      ]);
      return;
    }

    const selected = await open({
      multiple: false,
      title: "Select weapon parameter XML",
      filters: [{ name: "XML", extensions: ["xml"] }],
      defaultPath: workspaceRoot ?? undefined,
    });
    if (typeof selected !== "string") {
      return;
    }

    try {
      const paramIndex = await indexXmlFile(selected);
      const hidKeyField = paramIndex.fields.find((candidate) => candidate.name === "hidKey");
      const hidKeyValue = hidKeyField?.value.trim();
      if (!hidKeyValue) {
        setLogs((current) => [
          {
            level: "error",
            message: `Weapon parameter linking failed: no hidKey found in ${selected.split(/[/\\]/).pop() ?? selected}.`,
          },
          ...current,
        ]);
        return;
      }

      setItemPatches((current) => upsertPatch(current, weaponParamField, filePath, hidKeyValue));
      const fileName = selected.split(/[/\\]/).pop() ?? selected;
      setItemLinkedWeaponParamFileName(fileName);
      setLogs((current) => [
        {
          level: "info",
          message: `Weapon parameter link prepared: hidKey from ${fileName} to weaponWeaponParam.`,
        },
        ...current,
      ]);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [
        { level: "error", message: `Weapon parameter linking failed: ${message}` },
        ...current,
      ]);
    }
  }

  async function handleItemFieldCommit(field: XmlField, newValue: string) {
    const currentDocument = itemToolState.document;
    if (field.name !== "text_hidName" || !workspaceRoot || !currentDocument) {
      return;
    }

    try {
      const report = await renameWorkspaceXmlFile(workspaceRoot, currentDocument.path, newValue);
      if (!report.renamed) {
        return;
      }

      setItemPatches((current) =>
        remapPatchesForFile(current, report.old_file_path, report.new_file_path),
      );

      const scan = await scanWorkspace(workspaceRoot, false);
      setWorkspaceRoot(scan.root);
      setFiles(scan.files);
      setValidations(toValidationEntries(scan.validations));

      const newFile = scan.files.find((file) => file.path === report.new_file_path);
      if (newFile) {
        setItemToolState((current) => ({ ...current, selectedFileId: newFile.id }));
      }

      setLogs((current) => [
        { level: "info", message: `Renamed XML file to ${report.file_name}.` },
        {
          level: "info",
          message: `Scanned ${scan.files.length} XML files and ${scan.references.length} hash references.`,
        },
        ...current,
      ]);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [{ level: "error", message: `Rename failed: ${message}` }, ...current]);
      setValidations([{ status: "error", message }]);
    }
  }

  async function handleFieldCommit(field: XmlField, newValue: string) {
    const currentDocument = weaponDocument;
    if (field.name !== "text_hidName" || !workspaceRoot || !currentDocument) {
      return;
    }

    const hashFields = currentDocument.fields.filter(
      (candidate) =>
        (candidate.name === "hidName" || candidate.name === "hidKey") && candidate.field_type === "BinHex",
    );

    try {
      const report = await renameWorkspaceXmlFile(workspaceRoot, currentDocument.path, newValue);
      if (!report.renamed) {
        return;
      }

      const requestId = hashRequestId.current + 1;
      hashRequestId.current = requestId;

      setPatches((current) => remapPatchesForFile(current, report.old_file_path, report.new_file_path));
      const scan = await refreshWorkspace(workspaceRoot, report.new_file_path);
      setLogs((current) => [
        { level: "info", message: `Renamed XML file to ${report.file_name}.` },
        {
          level: "info",
          message: `Scanned ${scan.files.length} XML files and ${scan.references.length} hash references.`,
        },
        ...current,
      ]);

      if (hashFields.length === 0) {
        return;
      }

      const hashValue = await calculateXmlBinHex(newValue);
      if (hashRequestId.current !== requestId) {
        return;
      }

      setPatches((current) => {
        let next = current;
        for (const hashField of hashFields) {
          next = upsertPatch(next, hashField, report.new_file_path, hashValue);
        }
        return next;
      });
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [{ level: "error", message: `Rename failed: ${message}` }, ...current]);
      setValidations([{ status: "error", message }]);
    }
  }

  async function handleSavePatches() {
    const selectedFile = files.find((file) => file.id === weaponSelectedFileId);
    const filePath = weaponDocument?.path ?? selectedFile?.path;
    if (!filePath || isSaving) {
      return;
    }

    const pendingPatches = dedupePatchesBySpan(filterPatchesReferencingPath(patches, filePath));
    if (pendingPatches.length === 0) {
      return;
    }

    setIsSaving(true);
    try {
      const report = await savePatches(remapPatchFilePaths(pendingPatches, filePath));
      setPatches((current) => clearPatchesReferencingPath(current, filePath));
      setValidations(toValidationEntries(report.validations));
      setLogs((current) => [
        {
          level: "info",
          message: `Saved ${report.changed_files.length} file(s), created ${report.backups.length} backup(s).`,
        },
        ...current,
      ]);

      if (selectedFile) {
        setWeaponDocument(await indexXmlFile(filePath));
      }
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [{ level: "error", message }, ...current]);
      setValidations([{ status: "error", message }]);
    } finally {
      setIsSaving(false);
    }
  }

  async function saveSpkXmlPatchesOnly(): Promise<SaveReport | null> {
    const selectedFile = files.find((file) => file.id === spkToolState.selectedFileId) ?? null;
    const filePath = getSpkWorkspaceSavePath(selectedFile);
    if (!filePath) {
      return null;
    }

    const pendingPatches = dedupePatchesBySpan(filterPatchesReferencingPath(spkXmlPatches, filePath));
    if (pendingPatches.length === 0) {
      return null;
    }

    const report = await savePatches(remapPatchFilePaths(pendingPatches, filePath));
    setSpkXmlPatches((current) => clearPatchesReferencingPath(current, filePath));
    setValidations(toValidationEntries(report.validations));

    const updatedDocument = await indexXmlFile(filePath);
    const summaries = updatedDocument.spk_xml_index?.objects ?? [];
    setSpkToolState((current) => ({
      ...current,
      document: updatedDocument,
      selectedObjectIndex: resolveSpkObjectSelectionAfterReload(
        summaries,
        current.selectedObjectIndex,
      ),
      indexError: null,
      isLoadingIndex: false,
    }));
    return report;
  }

  async function handleSaveSpkXml() {
    if (isSaving) {
      return;
    }
    const selectedFile = files.find((file) => file.id === spkToolState.selectedFileId) ?? null;
    const filePath = getSpkWorkspaceSavePath(selectedFile);
    const deplogPath = getSpkDeploadWorkspacePath(workspaceRoot);
    const hasXml = filePath != null && hasOpenSpkXmlPatchesForFile(spkXmlPatches, filePath);
    const hasDeplog =
      deplogPath != null && hasOpenSpkDeploadPatchesForFile(spkDeploadPatches, deplogPath);
    if (!hasXml && !hasDeplog) {
      return;
    }

    if (
      hasDeplog &&
      deplogPath &&
      hasOpenEntityDeploadPatchesForFile(entityDeploadPatches, deplogPath)
    ) {
      const message = buildOpenEntityDeploadPatchesBlockMessage();
      setLogs((current) => [{ level: "error", message }, ...current]);
      setValidations([{ status: "error", message }]);
      return;
    }

    const pendingRenameId =
      hasXml && selectedFile && spkToolState.document
        ? resolvePendingSpkDescriptorRenameId(
            spkXmlPatches,
            filePath!,
            selectedFile.name,
            spkToolState.document,
          )
        : null;

    let mergedDeplogPatches = spkDeploadPatches;
    let hasDeplogAfterReconcile = hasDeplog;
    if (filePath && (hasXml || hasDeplog)) {
      const reconcile = await reconcileSpkDeploadBeforeSave(filePath);
      for (const message of reconcile.infoMessages) {
        setLogs((current) => [{ level: "info", message }, ...current]);
      }
      if (!reconcile.ok) {
        const abortMessage = `SPK save aborted: ${reconcile.errors.join(" ")}`;
        setLogs((current) => [{ level: "error", message: abortMessage }, ...current]);
        setValidations(reconcile.errors.map((message) => ({ status: "error" as const, message })));
        return;
      }
      mergedDeplogPatches = reconcile.mergedDeploadPatches;
      setSpkDeploadPatches(mergedDeplogPatches);
      hasDeplogAfterReconcile =
        deplogPath != null &&
        filterPatchesReferencingPath(mergedDeplogPatches, deplogPath).length > 0;
    }

    setIsSaving(true);
    let xmlSaved = false;
    try {
      if (hasXml) {
        const xmlReport = await saveSpkXmlPatchesOnly();
        if (xmlReport) {
          xmlSaved = true;
          setLogs((current) => [
            {
              level: "info",
              message: `Saved SPK XML ${xmlReport.changed_files.length} file(s), created ${xmlReport.backups.length} backup(s).`,
            },
            ...current,
          ]);
        }

        if (pendingRenameId && workspaceRoot && filePath) {
          try {
            const renameReport = await renameWorkspaceSpkXmlFile(
              workspaceRoot,
              filePath,
              pendingRenameId,
            );
            if (renameReport.renamed) {
              await refreshWorkspaceInPlace(workspaceRoot, {
                preferredPath: renameReport.new_file_path,
                activateTool: "spk-xml",
              });
              setLogs((current) => [
                { level: "info", message: `Renamed SPK XML file to ${renameReport.file_name}.` },
                ...current,
              ]);
            }
          } catch (error) {
            const message = error instanceof Error ? error.message : String(error);
            setLogs((current) => [
              { level: "error", message: `SPK XML rename after save failed: ${message}` },
              ...current,
            ]);
            setValidations([{ status: "error", message }]);
          }
        }
      }

      if (hasDeplogAfterReconcile) {
        const deplogReport = await saveSpkDeploadPatchesOnly(mergedDeplogPatches);
        if (deplogReport) {
          setLogs((current) => [
            {
              level: "info",
              message: `Saved SPK depload (${deplogReport.changed_files.length} file(s), ${deplogReport.backups.length} backup(s)).`,
            },
            ...current,
          ]);
        }
      }
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      if (xmlSaved && hasDeplogAfterReconcile) {
        const partialMessage = `SPK XML saved, but Depload save failed: ${message}`;
        setLogs((current) => [{ level: "error", message: partialMessage }, ...current]);
        setValidations([{ status: "error", message: partialMessage }]);
      } else {
        setLogs((current) => [{ level: "error", message }, ...current]);
        setValidations([{ status: "error", message }]);
      }
    } finally {
      setIsSaving(false);
    }
  }

  async function refreshSpkDeploadStatus() {
    if (!workspaceRoot) {
      setSpkDeploadStatus(null);
      return;
    }
    try {
      const status = await inspectSpkWorkspaceDepload(workspaceRoot);
      setSpkDeploadStatus(status);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [{ level: "warn", message: `SPK depload inspect: ${message}` }, ...current]);
      setSpkDeploadStatus(null);
    }
  }

  async function handleSelectSpkWorkspaceSourceSpk() {
    const selected = await open({
      multiple: false,
      title: "Select source SPK file",
      filters: [{ name: "SPK", extensions: ["spk"] }],
    });
    if (typeof selected !== "string") {
      return;
    }
    setSpkWorkspaceSourceSpkPath(selected);
    setLogs((current) => [
      { level: "info", message: `SPK workspace source selected: ${selected}` },
      ...current,
    ]);
  }

  async function exportSpkFromWorkspaceAt(outputPath: string): Promise<SpkExportFileReport | null> {
    const selectedFile = files.find((file) => file.id === spkToolState.selectedFileId) ?? null;
    const xmlPath = getSpkWorkspaceSavePath(selectedFile);
    if (!xmlPath || !spkWorkspaceSourceSpkPath || isSaving) {
      return null;
    }
    if (hasOpenSpkXmlPatchesForFile(spkXmlPatches, xmlPath)) {
      setLogs((current) => [
        {
          level: "warn",
          message: "Save SPK XML before export — open SPK XML patches block export.",
        },
        ...current,
      ]);
      return null;
    }

    setIsSaving(true);
    try {
      const report = await exportSpkFromSavedXml(xmlPath, spkWorkspaceSourceSpkPath, outputPath);
      if (report.output_written) {
        setLogs((current) => [
          {
            level: "info",
            message: `SPK exported from saved XML: ${report.output_path} (${report.bytes_written} bytes)`,
          },
          ...current,
        ]);
      } else {
        const blocked = report.flow.export.blocked_reason ?? report.flow.export.overall_status;
        setLogs((current) => [{ level: "warn", message: `SPK export blocked: ${blocked}` }, ...current]);
      }
      setValidations(
        report.flow.semantic_validation
          ? [
              {
                status: report.flow.semantic_validation.passed ? "ok" : "warning",
                message: `Semantic validation: ${report.flow.semantic_validation.passed ? "passed" : "failed"} (${report.flow.semantic_validation.unchanged_object_count} unchanged, ${report.flow.semantic_validation.changed_object_count} changed)`,
              },
            ]
          : [],
      );
      return report;
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [{ level: "error", message: `SPK export failed: ${message}` }, ...current]);
      return null;
    } finally {
      setIsSaving(false);
    }
  }

  async function runPrepareSpkSoundDepload(
    input: SpkSoundDeploadInput,
    applyPatches: boolean,
  ): Promise<PrepareSpkSoundDeploadReport | null> {
    if (!workspaceRoot) {
      return null;
    }
    const deplogPath = getSpkDeploadWorkspacePath(workspaceRoot);
    if (!deplogPath) {
      return null;
    }
    try {
      await handlePrepareSpkDeploadBasis();
      const filteredPending = filterPatchesReferencingPath(spkDeploadPatches, deplogPath);
      const report = await prepareSpkSoundDepload(
        workspaceRoot,
        input.exportedSpkId,
        input.spkXmlPath,
        filteredPending,
      );
      if (applyPatches) {
        setSpkLastPrepareSoundReport(report);
        for (const warning of report.warnings) {
          setLogs((current) => [{ level: "info", message: `SPK sound depload: ${warning}` }, ...current]);
        }
        if (report.blocked) {
          setLogs((current) => [
            {
              level: "error",
              message: report.blocking_error ?? "Prepare sound depload blocked",
            },
            ...current,
          ]);
          return report;
        }
        setSpkDeploadPatches((current) => {
          const cleared = clearSpkDeploadPreparePatchesForFile(current, deplogPath);
          return mergePatches(cleared, report.patches);
        });
        setLogs((current) => [
          {
            level: "info",
            message: `Prepared ${report.patches.length} SPK depload patch(es) for ${deplogPath}`,
          },
          ...current,
        ]);
      }
      return report;
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      if (applyPatches) {
        setLogs((current) => [{ level: "error", message: `Prepare sound depload failed: ${message}` }, ...current]);
      }
      throw error;
    }
  }

  async function handlePreviewSpkSoundDepload(
    input: SpkSoundDeploadInput,
  ): Promise<PrepareSpkSoundDeploadReport | null> {
    return runPrepareSpkSoundDepload(input, false);
  }

  async function handleSpkWorkspaceExportConfirm(
    outputPath: string,
    deploadInput: SpkSoundDeploadInput | null,
  ): Promise<SpkCombinedExportResult> {
    const exportReport = await exportSpkFromWorkspaceAt(outputPath);
    let deploadReport: PrepareSpkSoundDeploadReport | null = null;
    if (deploadInput && exportReport?.output_written) {
      deploadReport = await runPrepareSpkSoundDepload(deploadInput, true);
    }
    return { exportReport, deploadReport };
  }

  async function handlePrepareSpkDeploadBasis() {
    if (!workspaceRoot) {
      return;
    }
    try {
      const report = await prepareSpkWorkspaceDeploadBasis(
        workspaceRoot,
        patchesToArray(spkDeploadPatches),
      );
      for (const warning of report.warnings) {
        setLogs((current) => [{ level: "info", message: `SPK depload: ${warning}` }, ...current]);
      }
      if (report.blocked) {
        setLogs((current) => [
          {
            level: "error",
            message: report.blocking_error ?? "SPK depload basis prepare blocked",
          },
          ...current,
        ]);
        return;
      }
      await refreshSpkDeploadStatus();
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [{ level: "error", message: `SPK depload basis failed: ${message}` }, ...current]);
    }
  }

  async function saveSpkDeploadPatchesOnly(
    patchesMap: Map<string, TextPatch> = spkDeploadPatches,
  ): Promise<SaveReport | null> {
    const deplogPath = getSpkDeploadWorkspacePath(workspaceRoot);
    if (!deplogPath) {
      return null;
    }
    const pendingPatches = dedupePatchesBySpan(
      filterPatchesReferencingPath(patchesMap, deplogPath),
    );
    if (pendingPatches.length === 0) {
      return null;
    }
    const report = await savePatches(remapPatchFilePaths(pendingPatches, deplogPath));
    setSpkDeploadPatches((current) => clearPatchesReferencingPath(current, deplogPath));
    setValidations(toValidationEntries(report.validations));
    await refreshSpkDeploadStatus();
    return report;
  }

  function getCurrentItemFileContext(): {
    document: XmlDocumentIndex;
    filePath: string;
    selectedFile: WorkspaceFile;
  } | null {
    const document = itemToolState.document;
    const selectedFile = getSelectedItemWorkspaceFile();
    if (!document || !selectedFile) {
      return null;
    }
    const filePath = getItemWorkspaceSavePath(selectedFile, files);
    if (!filePath) {
      return null;
    }
    return { document, filePath, selectedFile };
  }

  function showItemSaveValidationErrors(errors: string[]) {
    setValidations(errors.map((message) => ({ status: "error" as const, message })));
    setLogs((current) => [
      { level: "error", message: `Item save aborted: ${errors.join(" ")}` },
      ...current,
    ]);
  }

  async function saveItemPatchesForCurrentFile(filePath: string): Promise<SaveReport | null> {
    const pendingPatches = dedupePatchesBySpan(filterPatchesReferencingPath(itemPatches, filePath));
    if (pendingPatches.length === 0) {
      return null;
    }

    const report = await savePatches(remapPatchFilePaths(pendingPatches, filePath));
    setItemPatches((current) => clearPatchesReferencingPath(current, filePath));
    setValidations(toValidationEntries(report.validations));
    const updatedDocument = await indexXmlFile(filePath);
    setItemToolState((current) => ({
      ...current,
      document: updatedDocument,
      indexError: null,
    }));
    return report;
  }

  function getCurrentEntityFileContext(): {
    document: XmlDocumentIndex;
    filePath: string;
    selectedFile: WorkspaceFile;
  } | null {
    const document = entityToolState.document;
    const selectedFile = getSelectedEntityWorkspaceFile();
    if (!document || !selectedFile) {
      return null;
    }
    const filePath = getEntityWorkspaceSavePath(selectedFile, files);
    if (!filePath) {
      return null;
    }
    return { document, filePath, selectedFile };
  }

  function showEntitySaveValidationErrors(errors: string[]) {
    setValidations(errors.map((message) => ({ status: "error" as const, message })));
    setLogs((current) => [
      { level: "error", message: `Entity save aborted: ${errors.join(" ")}` },
      ...current,
    ]);
  }

  async function saveEntityDeploadPatches(
    deploadPath: string,
    patchesMap: Map<string, TextPatch> = entityDeploadPatches,
  ): Promise<SaveReport | null> {
    const pendingPatches = dedupePatchesBySpan(
      filterPatchesReferencingPath(patchesMap, deploadPath),
    );
    if (pendingPatches.length === 0) {
      return null;
    }

    const report = await savePatches(remapPatchFilePaths(pendingPatches, deploadPath));
    setEntityDeploadPatches((current) => clearPatchesReferencingPath(current, deploadPath));
    return report;
  }

  async function saveEntityPatchesForCurrentFile(filePath: string): Promise<SaveReport | null> {
    const pendingPatches = dedupePatchesBySpan(filterPatchesReferencingPath(entityPatches, filePath));
    if (pendingPatches.length === 0) {
      return null;
    }

    const report = await savePatches(remapPatchFilePaths(pendingPatches, filePath));
    setEntityPatches((current) => clearPatchesReferencingPath(current, filePath));
    setValidations(toValidationEntries(report.validations));
    const updatedDocument = await indexXmlFile(filePath);
    const entries = updatedDocument.entity_library_index?.entries ?? [];
    setEntityToolState((current) => ({
      ...current,
      document: updatedDocument,
      indexError: null,
      selectedEntityIndex: resolveEntitySelectionAfterReload(entries, current.selectedEntityIndex),
    }));
    return report;
  }

  async function handleSaveEntityLibraryXml() {
    if (isSaving) {
      return;
    }

    const context = getCurrentEntityFileContext();
    if (!context) {
      showEntitySaveValidationErrors(["No Entity Library loaded."]);
      return;
    }

    const deploadPath = getEntityDepLoadWorkspacePath(workspaceRoot);
    const hasEntityPatches =
      filterPatchesReferencingPath(entityPatches, context.filePath).length > 0;
    const hasDeploadPatches =
      deploadPath != null &&
      filterPatchesReferencingPath(entityDeploadPatches, deploadPath).length > 0;
    if (!hasEntityPatches && !hasDeploadPatches) {
      setLogs((current) => [
        { level: "warn", message: "No entity or Depload patches to save." },
        ...current,
      ]);
      return;
    }

    const validation = validateEntitySaveContext(
      context.document,
      context.selectedFile,
      workspaceRoot,
      files,
      entityPatches,
      entityDeploadPatches,
    );
    if (!validation.ok) {
      showEntitySaveValidationErrors(validation.errors);
      return;
    }

    const reconcile = await reconcileEntityDeploadBeforeSave(context.filePath, context.document);
    for (const message of reconcile.infoMessages) {
      setLogs((current) => [{ level: "info", message }, ...current]);
    }
    if (!reconcile.ok) {
      showEntitySaveValidationErrors(reconcile.errors);
      setValidations(reconcile.errors.map((message) => ({ status: "error" as const, message })));
      return;
    }

    setEntityDeploadPatches(reconcile.mergedDeploadPatches);
    const mergedDeploadPatches = reconcile.mergedDeploadPatches;
    const hasDeploadPatchesAfterReconcile =
      deploadPath != null &&
      filterPatchesReferencingPath(mergedDeploadPatches, deploadPath).length > 0;

    setIsSaving(true);
    try {
      const savedParts: string[] = [];
      let backupCount = 0;

      if (hasEntityPatches) {
        const entityReport = await saveEntityPatchesForCurrentFile(context.filePath);
        if (entityReport) {
          savedParts.push(`Entity-Library: ${context.filePath}`);
          backupCount += entityReport.backups.length;
          setValidations(toValidationEntries(entityReport.validations));
        }
      }

      if (hasDeploadPatchesAfterReconcile && deploadPath) {
        const deploadReport = await saveEntityDeploadPatches(deploadPath, mergedDeploadPatches);
        if (deploadReport) {
          savedParts.push(`Depload: ${deploadPath}`);
          backupCount += deploadReport.backups.length;
        }
      }

      if (savedParts.length > 0) {
        setLogs((current) => [
          {
            level: "info",
            message: `Entity bundle saved (${backupCount} backup(s)): ${savedParts.join("; ")}`,
          },
          ...current,
        ]);
      }
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [{ level: "error", message: `Entity save failed: ${message}` }, ...current]);
      setValidations([{ status: "error", message }]);
    } finally {
      setIsSaving(false);
    }
  }

  async function handleSaveItemXml() {
    if (isSaving) {
      return;
    }

    const context = getCurrentItemFileContext();
    if (!context) {
      showItemSaveValidationErrors(["No item XML loaded."]);
      return;
    }

    const hasItemPatches = filterPatchesReferencingPath(itemPatches, context.filePath).length > 0;
    const hasAssignmentPatches = itemListPatches.size > 0;
    const hasLocalizationPending = localizationPendingEntries.size > 0;

    if (!hasItemPatches && !hasAssignmentPatches && !hasLocalizationPending) {
      setLogs((current) => [
        { level: "warn", message: "No item, assignment, or localization changes to save." },
        ...current,
      ]);
      return;
    }

    const validation = validateItemSaveContext(
      context.document,
      context.selectedFile,
      workspaceRoot,
      files,
      itemPatches,
      itemListPatches,
      itemAssignmentState,
      {
        includeAssignment: hasAssignmentPatches,
        includeLocalization: hasLocalizationPending,
      },
      savedCustomEntries,
      localizationPendingEntries,
      customEntriesLoadError,
    );
    if (!validation.ok) {
      showItemSaveValidationErrors(validation.errors);
      return;
    }

    setIsSaving(true);
    let itemSaved = false;
    let localizationSaved = false;
    let itemBackupCount = 0;
    try {
      if (hasItemPatches) {
        const itemReport = await saveItemPatchesForCurrentFile(context.filePath);
        if (itemReport) {
          itemSaved = true;
          itemBackupCount = itemReport.backups.length;
        }
      }

      const savedFiles: string[] = [];
      if (itemSaved) {
        savedFiles.push(`Item-XML: ${context.filePath}`);
      }

      if (hasAssignmentPatches) {
        const assignmentReport = await savePatches(patchesToArray(itemListPatches));
        const savedStagingPaths = new Set(assignmentReport.changed_files);
        setItemListPatches(new Map());
        setItemAssignmentState((current) => ({
          ...current,
          category:
            current.category && savedStagingPaths.has(current.category.workingPath)
              ? {
                  ...current.category,
                  savedToDiskHidKey: current.category.preparedHidKey,
                }
              : current.category,
          shops: current.shops.map((shop) =>
            savedStagingPaths.has(shop.workingPath)
              ? { ...shop, savedToDiskHidKey: shop.preparedHidKey }
              : shop,
          ),
        }));
        setValidations(toValidationEntries(assignmentReport.validations));

        for (const changedPath of assignmentReport.changed_files) {
          if (itemAssignmentState.category?.workingPath === changedPath) {
            savedFiles.push(`Category-Staging: ${changedPath}`);
          } else {
            savedFiles.push(`GunShop-Staging: ${changedPath}`);
          }
        }

        const backupCount = itemBackupCount + assignmentReport.backups.length;
        setLogs((current) => [
          {
            level: "info",
            message: `Saved (${backupCount} backup(s)): ${savedFiles.join("; ")}`,
          },
          ...current,
        ]);
      } else if (itemSaved) {
        setLogs((current) => [
          {
            level: "info",
            message: `Item XML saved (${itemBackupCount} backup(s)): ${context.filePath}`,
          },
          ...current,
        ]);
      }

      if (hasLocalizationPending && workspaceRoot) {
        const entries = mergeCustomEntriesForSave(savedCustomEntries, localizationPendingEntries);
        const localizationReport = await saveWorkspaceCustomEntries(workspaceRoot, entries);
        localizationSaved = true;
        setLocalizationPendingEntries(new Map());
        await refreshWorkspaceCustomEntries(workspaceRoot);
        setLogs((current) => [
          {
            level: "info",
            message: `Custom localization saved (${localizationReport.entry_count} entries): ${localizationReport.file_path}`,
          },
          ...current,
        ]);
      }
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      if (itemSaved && hasAssignmentPatches) {
        setLogs((current) => [
          {
            level: "error",
            message: `Item XML saved, category/shop update failed: ${message}`,
          },
          ...current,
        ]);
      } else if (itemSaved && hasLocalizationPending && !localizationSaved) {
        setLogs((current) => [
          {
            level: "error",
            message: `Item XML saved, custom localization save failed: ${message}`,
          },
          ...current,
        ]);
      } else if ((itemSaved || localizationSaved) && hasLocalizationPending && !localizationSaved) {
        setLogs((current) => [
          {
            level: "error",
            message: `Partial save succeeded, custom localization save failed: ${message}`,
          },
          ...current,
        ]);
      } else {
        setLogs((current) => [{ level: "error", message: `Item save failed: ${message}` }, ...current]);
      }
      setValidations([{ status: "error", message }]);
    } finally {
      setIsSaving(false);
    }
  }

  async function refreshWorkspace(root: string, preferredPath?: string) {
    const scan = await scanWorkspace(root, false);
    setWorkspaceRoot(scan.root);
    setFiles(scan.files);
    setWeaponSelectedFileId(
      preferredPath
        ? scan.files.find((file) => file.path === preferredPath)?.id ??
            scan.files.find(isWeaponWorkspaceFile)?.id ??
            null
        : scan.files.find(isWeaponWorkspaceFile)?.id ?? null,
    );
    setWeaponDocument(null);
    setWeaponIndexError(null);
    setValidations(toValidationEntries(scan.validations));
    return scan;
  }

  function applySafeWorkspaceRenames(renameHints: WorkspaceFileRenameHint[]) {
    if (renameHints.length === 0) {
      return;
    }
    setPatches((current) => {
      let next = current;
      for (const hint of renameHints) {
        next = remapPatchesForFile(next, hint.old_path, hint.new_path);
      }
      return next;
    });
    setItemPatches((current) => {
      let next = current;
      for (const hint of renameHints) {
        next = remapPatchesForFile(next, hint.old_path, hint.new_path);
      }
      return next;
    });
    setEntityPatches((current) => {
      let next = current;
      for (const hint of renameHints) {
        next = remapPatchesForFile(next, hint.old_path, hint.new_path);
      }
      return next;
    });
    setEntityDeploadPatches((current) => {
      let next = current;
      for (const hint of renameHints) {
        next = remapPatchesForFile(next, hint.old_path, hint.new_path);
      }
      return next;
    });
    setSpkXmlPatches((current) => {
      let next = current;
      for (const hint of renameHints) {
        next = remapPatchesForFile(next, hint.old_path, hint.new_path);
      }
      return next;
    });
    setSpkDeploadPatches((current) => {
      let next = current;
      for (const hint of renameHints) {
        next = remapPatchesForFile(next, hint.old_path, hint.new_path);
      }
      return next;
    });
  }

  function logMissingPatchSourceWarnings(
    root: string,
    workspaceFiles: WorkspaceFile[],
    patchMaps: Map<string, TextPatch>[],
  ) {
    const missingPaths = collectWorkspacePatchPathsWithMissingSources(root, workspaceFiles, patchMaps);
    if (missingPaths.length === 0) {
      return;
    }
    setLogs((current) => [
      ...missingPaths.map((path) => ({
        level: "warn" as const,
        message: `Pending patches reference missing file: ${path}`,
      })),
      ...current,
    ]);
  }

  async function refreshWorkspaceInPlace(
    root: string,
    options: RefreshWorkspaceInPlaceOptions = {},
  ) {
    const renameHints = options.renameHints ?? [];
    if (renameHints.length > 0) {
      applySafeWorkspaceRenames(renameHints);
    }

    const currentFiles = filesRef.current;
    let weaponPath =
      currentFiles.find((file) => file.id === weaponSelectedFileIdRef.current)?.path ?? null;
    let itemPath =
      currentFiles.find((file) => file.id === itemToolStateRef.current.selectedFileId)?.path ??
      null;
    let entityPath =
      currentFiles.find((file) => file.id === entityToolStateRef.current.selectedFileId)?.path ??
      null;
    let spkPath =
      currentFiles.find((file) => file.id === spkToolStateRef.current.selectedFileId)?.path ??
      null;

    weaponPath = remapSelectionPathForRenames(weaponPath, renameHints);
    itemPath = remapSelectionPathForRenames(itemPath, renameHints);
    entityPath = remapSelectionPathForRenames(entityPath, renameHints);
    spkPath = remapSelectionPathForRenames(spkPath, renameHints);

    const preferredPath = options.preferredPath ?? null;

    try {
      const scan = await scanWorkspace(root, false);
      setWorkspaceRoot(scan.root);
      setFiles(scan.files);
      setValidations(toValidationEntries(scan.validations));

      if (preferredPath) {
        const preferredFile = scan.files.find((file) =>
          pathsReferToSameFile(file.path, preferredPath),
        );
        if (preferredFile && isSpkWorkspaceFile(preferredFile)) {
          setSpkToolState((current) => ({
            ...current,
            selectedFileId: preferredFile.id,
            selectedObjectIndex: null,
            document: null,
            indexError: null,
            isLoadingIndex: false,
          }));
        }
      } else {
        setWeaponSelectedFileId(resolveWorkspaceFileIdByPath(scan.files, weaponPath));
        setItemToolState((current) => ({
          ...current,
          selectedFileId: resolveWorkspaceFileIdByPath(scan.files, itemPath),
        }));
        setEntityToolState((current) => ({
          ...current,
          selectedFileId: resolveWorkspaceFileIdByPath(scan.files, entityPath),
        }));
        setSpkToolState((current) => ({
          ...current,
          selectedFileId: resolveWorkspaceFileIdByPath(scan.files, spkPath),
        }));
      }

      if (options.activateTool) {
        setActiveTool(options.activateTool);
      }

      logMissingPatchSourceWarnings(root, scan.files, [
        patchesRef.current,
        itemPatchesRef.current,
        entityPatchesRef.current,
        entityDeploadPatchesRef.current,
        spkXmlPatchesRef.current,
        spkDeploadPatchesRef.current,
      ]);

      return scan;
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [
        { level: "error", message: `Workspace auto-refresh failed: ${message}` },
        ...current,
      ]);
      return null;
    }
  }

  refreshWorkspaceInPlaceRef.current = refreshWorkspaceInPlace;

  const runAutoWorkspaceRefresh = useCallback(async (renameHints: WorkspaceFileRenameHint[] = []) => {
    const root = workspaceRootRef.current;
    if (!root) {
      return;
    }

    if (autoRefreshInProgressRef.current) {
      autoRefreshQueuedRef.current = renameHints;
      return;
    }

    autoRefreshInProgressRef.current = true;
    try {
      await refreshWorkspaceInPlaceRef.current(root, { renameHints });
    } finally {
      autoRefreshInProgressRef.current = false;
      const queued = autoRefreshQueuedRef.current;
      autoRefreshQueuedRef.current = null;
      if (queued) {
        await runAutoWorkspaceRefresh(queued);
      }
    }
  }, []);

  function handleSpkConverterXmlSaved(savedPath: string) {
    if (!workspaceRoot || !isPathUnderWorkspaceRoot(savedPath, workspaceRoot)) {
      return;
    }
    void refreshWorkspaceInPlace(workspaceRoot, {
      preferredPath: savedPath,
      activateTool: "spk-xml",
    });
  }

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;

    void listen<WorkspaceFilesChangedEvent>("workspace-files-changed", (event) => {
      if (cancelled) {
        return;
      }
      const payload = event.payload;
      if (payload.watch_generation !== workspaceWatchGenerationRef.current) {
        return;
      }
      const root = workspaceRootRef.current;
      if (!root || !pathsReferToSameFile(payload.workspace_root, root)) {
        return;
      }
      void runAutoWorkspaceRefresh(payload.renames);
    }).then((dispose) => {
      if (!cancelled) {
        unlisten = dispose;
      } else {
        dispose();
      }
    });

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [runAutoWorkspaceRefresh]);

  useEffect(() => {
    return () => {
      void stopWorkspaceWatch().catch(() => {});
    };
  }, []);

  async function openWorkspace() {
    const selected = await open({
      directory: true,
      multiple: false,
      title: "Open XML project folder",
    });
    if (typeof selected !== "string") {
      return;
    }

    setIsScanning(true);
    try {
      await stopWorkspaceWatch().catch(() => {});
      const scan = await refreshWorkspace(selected);
      await refreshWorkspaceCustomEntries(scan.root);
      const generation = await startWorkspaceWatch(scan.root);
      workspaceWatchGenerationRef.current = generation;
      setPatches(new Map());
      setItemPatches(new Map());
      setLocalizationPendingEntries(new Map());
      setSavedCustomEntries(new Map());
      setCustomEntriesLoadError(null);
      setEntityPatches(new Map());
      setEntityDeploadPatches(new Map());
      setSpkXmlPatches(new Map());
      setSpkDeploadPatches(new Map());
      setSpkWorkspaceSourceSpkPath(null);
      setSpkDeploadStatus(null);
      setSpkLastPrepareSoundReport(null);
      resetItemAssignmentState();
      setItemLinkedWeaponParamFileName(null);
      setItemToolState({
        selectedFileId: null,
        document: null,
        isLoadingIndex: false,
        indexError: null,
      });
      setEntityToolState({
        selectedFileId: null,
        selectedEntityIndex: null,
        document: null,
        isLoadingIndex: false,
        indexError: null,
      });
      setSpkToolState({
        selectedFileId: null,
        selectedObjectIndex: null,
        document: null,
        isLoadingIndex: false,
        indexError: null,
      });
      setLogs((current) => [
        {
          level: "info",
          message: `Scanned ${scan.files.length} XML files and ${scan.references.length} hash references.`,
        },
        { level: "info", message: `Workspace: ${scan.root}` },
        ...current,
      ]);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [{ level: "error", message }, ...current]);
      setValidations([{ status: "error", message }]);
    } finally {
      setIsScanning(false);
    }
  }

  async function handleImportTemplate() {
    if (!workspaceRoot) {
      const message = "Open a workspace before importing a template.";
      setLogs((current) => [{ level: "warn", message }, ...current]);
      setValidations([{ status: "warning", message }]);
      setTemplateImportStatus({ status: "warning", message });
      return;
    }
    if (!selectedTemplateId || isImportingTemplate) {
      return;
    }

    const selectedTemplate = templates.find((template) => template.id === selectedTemplateId);
    setIsImportingTemplate(true);
    setTemplateImportStatus(null);
    try {
      const report = await importTemplate(selectedTemplateId, workspaceRoot);
      const scan = await refreshWorkspace(workspaceRoot, report.imported_file_path);
      setIsTemplatePickerOpen(false);
      setLogs((current) => [
        {
          level: "info",
          message: `Imported template ${selectedTemplate?.file_name ?? report.template_id}.`,
        },
        {
          level: "info",
          message: `Scanned ${scan.files.length} XML files and ${scan.references.length} hash references.`,
        },
        ...current,
      ]);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [{ level: "error", message }, ...current]);
      setValidations([{ status: "error", message }]);
      setTemplateImportStatus({ status: "error", message });
    } finally {
      setIsImportingTemplate(false);
    }
  }

  function openTemplatePicker() {
    setTemplateImportStatus(null);
    setIsTemplatePickerOpen(true);
    void loadTemplateCatalog({ logCounts: false });
  }

  function closeTemplatePicker() {
    if (!isImportingTemplate) {
      setIsTemplatePickerOpen(false);
    }
  }

  async function refreshWorkspaceForItemImport(root: string, importedPath: string) {
    const scan = await scanWorkspace(root, false);
    setWorkspaceRoot(scan.root);
    setFiles(scan.files);
    setValidations(toValidationEntries(scan.validations));

    const importedFile =
      scan.files.find((file) => file.path === importedPath) ??
      scan.files.find((file) => file.name === importedPath.split("/").pop());

    if (importedFile && isItemWorkspaceFile(importedFile)) {
      setItemToolState({
        selectedFileId: importedFile.id,
        document: null,
        isLoadingIndex: false,
        indexError: null,
      });
    }

    return scan;
  }

  async function handleItemImportTemplate() {
    if (!workspaceRoot) {
      const message = "Open a workspace before importing an item template.";
      setLogs((current) => [{ level: "warn", message }, ...current]);
      setValidations([{ status: "warning", message }]);
      setItemTemplateImportStatus({ status: "warning", message });
      return;
    }
    if (!selectedItemTemplateId || isImportingTemplate) {
      return;
    }

    const selectedTemplate = itemTemplates.find((template) => template.id === selectedItemTemplateId);
    setIsImportingTemplate(true);
    setItemTemplateImportStatus(null);
    try {
      const report = await importTemplate(selectedItemTemplateId, workspaceRoot);
      const scan = await refreshWorkspaceForItemImport(workspaceRoot, report.imported_file_path);
      setIsItemTemplatePickerOpen(false);
      setLogs((current) => [
        {
          level: "info",
          message: `Item template imported: ${selectedTemplate?.file_name ?? report.template_id}.`,
        },
        {
          level: "info",
          message: `Scanned ${scan.files.length} XML files and ${scan.references.length} hash references.`,
        },
        ...current,
      ]);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [{ level: "error", message }, ...current]);
      setValidations([{ status: "error", message }]);
      setItemTemplateImportStatus({ status: "error", message });
    } finally {
      setIsImportingTemplate(false);
    }
  }

  function openItemTemplatePicker() {
    setItemTemplateImportStatus(null);
    setIsItemTemplatePickerOpen(true);
    void loadTemplateCatalog({ logCounts: false });
  }

  function closeItemTemplatePicker() {
    if (!isImportingTemplate) {
      setIsItemTemplatePickerOpen(false);
    }
  }

  async function refreshWorkspaceForEntityLibraryCreate(root: string, createdPath: string) {
    const scan = await scanWorkspace(root, false);
    setWorkspaceRoot(scan.root);
    setFiles(scan.files);
    setValidations(toValidationEntries(scan.validations));

    const normalizedCreatedPath = createdPath.replace(/\\/g, "/");
    const createdFile =
      scan.files.find((file) => file.path.replace(/\\/g, "/") === normalizedCreatedPath) ??
      scan.files.find(
        (file) =>
          file.path.replace(/\\/g, "/").endsWith("libraries/Weapons.xml") ||
          file.name === "Weapons.xml",
      );

    if (createdFile && isEntityWorkspaceFile(createdFile)) {
      setEntityToolState({
        selectedFileId: createdFile.id,
        selectedEntityIndex: 0,
        document: null,
        isLoadingIndex: false,
        indexError: null,
      });
    }

    return scan;
  }

  async function handlePrepareEntityTemplateInsert() {
    if (!workspaceRoot) {
      const message =
        "Open a workspace before appending entity templates.";
      setLogs((current) => [{ level: "warn", message }, ...current]);
      setValidations([{ status: "warning", message }]);
      return;
    }
    if (selectedEntityTemplateIds.length === 0) {
      const message = "Select at least one entity template.";
      setLogs((current) => [{ level: "warn", message }, ...current]);
      setValidations([{ status: "warning", message }]);
      return;
    }
    const entityPath = entityToolState.document?.path ?? null;
    if (!entityPath) {
      const message =
        "Select the workspace Entity Library in the Project Explorer before appending templates.";
      setLogs((current) => [{ level: "warn", message }, ...current]);
      setValidations([{ status: "warning", message }]);
      return;
    }
    if (isCreatingEntityLibrary) {
      return;
    }

    setIsCreatingEntityLibrary(true);
    try {
      const pendingForFile = filterPatchesReferencingPath(entityPatches, entityPath);
      const deploadPath = getEntityDepLoadWorkspacePath(workspaceRoot);
      const pendingDeploadForFile = deploadPath
        ? patchesToArray(entityDeploadPatches).filter((patch) =>
            pathsReferToSameFile(patch.file_path, deploadPath),
          )
        : [];
      const report = await prepareEntityTemplateInsert(
        entityPath,
        selectedEntityTemplateIds,
        pendingForFile,
        pendingDeploadForFile,
      );
      if (report.blocked) {
        setLogs((current) => [{ level: "warn", message: report.message }, ...current]);
        setValidations([{ status: "warning", message: report.message }]);
        if (report.depload_message) {
          setLogs((current) => [
            { level: "warn", message: report.depload_message ?? "" },
            ...current,
          ]);
        }
        return;
      }

      setEntityPatches((current) => {
        let next = clearEntityTemplateInsertPatchesForFile(current, entityPath);
        next = mergePatches(next, report.patches);
        return next;
      });
      if (report.depload_patches.length > 0 && deploadPath) {
        setEntityDeploadPatches((current) => {
          let next = clearEntityDepLoadInsertPatchesForFile(current, deploadPath);
          next = mergePatches(next, report.depload_patches);
          return next;
        });
      }
      setIsEntityTemplatePickerOpen(false);
      setSelectedEntityTemplateIds([]);
      const logEntries: { level: "info" | "warn" | "error"; message: string }[] = [
        {
          level: "info",
          message: `${report.message} The change is visible in the Entity Diff. Save it with Save Entity Library XML.`,
        },
      ];
      if (report.depload_message) {
        logEntries.push({ level: "warn", message: report.depload_message });
      }
      for (const status of report.depload_statuses) {
        logEntries.push({
          level: status.status === "missing_reference" ? "warn" : "info",
          message: `Depload container ${status.container_id} (${status.template_name}): ${status.status}`,
        });
      }
      setLogs((current) => [...logEntries, ...current]);
      setValidations([{ status: "ok", message: report.message }]);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [{ level: "error", message }, ...current]);
      setValidations([{ status: "error", message }]);
    } finally {
      setIsCreatingEntityLibrary(false);
    }
  }

  async function handleConfirmEntityTemplateSelection() {
    if (hasExistingWeaponsXml) {
      await handlePrepareEntityTemplateInsert();
      return;
    }
    await handleCreateWorkspaceEntityLibrary();
  }

  async function handleCreateWorkspaceEntityLibrary() {
    if (!workspaceRoot) {
      const message =
        "Open a workspace before creating a workspace Entity Library.";
      setLogs((current) => [{ level: "warn", message }, ...current]);
      setValidations([{ status: "warning", message }]);
      return;
    }
    if (selectedEntityTemplateIds.length === 0) {
      const message = "Select at least one entity template.";
      setLogs((current) => [{ level: "warn", message }, ...current]);
      setValidations([{ status: "warning", message }]);
      return;
    }
    if (isCreatingEntityLibrary) {
      return;
    }

    setIsCreatingEntityLibrary(true);
    try {
      const report = await createWorkspaceEntityLibraryFromTemplates(
        workspaceRoot,
        selectedEntityTemplateIds,
      );
      const scan = await refreshWorkspaceForEntityLibraryCreate(
        workspaceRoot,
        report.created_file_path,
      );
      const deploadPath = getEntityDepLoadWorkspacePath(workspaceRoot);
      if (report.depload_patches.length > 0 && deploadPath) {
        setEntityDeploadPatches((current) => {
          let next = clearEntityDepLoadInsertPatchesForFile(current, deploadPath);
          next = mergePatches(next, report.depload_patches);
          return next;
        });
      }
      setIsEntityTemplatePickerOpen(false);
      setSelectedEntityTemplateIds([]);
      const logEntries: { level: "info" | "warn" | "error"; message: string }[] = [
        {
          level: "info",
          message: `Workspace Entity Library created: libraries/Weapons.xml (${report.entity_count} EntityReference(s)).`,
        },
      ];
      if (report.created_depload_path) {
        logEntries.push({
          level: "info",
          message: `Workspace Depload created: ${report.created_depload_path}`,
        });
      } else if (report.depload_patches.length > 0) {
        logEntries.push({
          level: "info",
          message:
            "Prepared Depload container insert(s) for the new EntityReference(s). The change is visible in the Entity Depload Diff. Save it with Save Entity Library XML.",
        });
      }
      if (report.depload_message) {
        logEntries.push({ level: "warn", message: report.depload_message });
      }
      for (const status of report.depload_statuses) {
        logEntries.push({
          level: status.status === "missing_reference" ? "warn" : "info",
          message: `Depload container ${status.container_id} (${status.template_name}): ${status.status}`,
        });
      }
      logEntries.push({
        level: "info",
        message: `Scanned ${scan.files.length} XML files and ${scan.references.length} hash references.`,
      });
      setLogs((current) => [...logEntries, ...current]);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setLogs((current) => [{ level: "error", message }, ...current]);
      setValidations([{ status: "error", message }]);
    } finally {
      setIsCreatingEntityLibrary(false);
    }
  }

  function openEntityTemplatePicker() {
    setIsEntityTemplatePickerOpen(true);
    void loadEntityTemplateCatalog({ logCounts: false });
  }

  function closeEntityTemplatePicker() {
    if (!isCreatingEntityLibrary) {
      setIsEntityTemplatePickerOpen(false);
    }
  }

  function toggleEntityTemplateSelection(templateId: string, selected: boolean) {
    setSelectedEntityTemplateIds((current) => {
      if (selected) {
        if (current.includes(templateId)) {
          return current;
        }
        return [...current, templateId];
      }
      return current.filter((id) => id !== templateId);
    });
  }

  function openSettings() {
    setSettingsStatus(null);
    setSettingsDraft(appSettings.gibbed_packing_tool_path ?? "");
    setOutputFolderDraft(appSettings.custom_pack_output_folder ?? "");
    setItemOriginalsRootDraft(appSettings.item_originals_root ?? "");
    setEntityLibraryPackToolDraft(appSettings.entity_library_pack_tool_path ?? "");
    setDeploadPackToolDraft(appSettings.depload_pack_tool_path ?? "");
    setLocalizationOriginalFileDraft(appSettings.localization_original_file ?? "");
    setLocalizationPackToolDraft(appSettings.localization_pack_tool_path ?? "");
    setLocalizationIdStartDraft(
      String(appSettings.localization_id_start ?? DEFAULT_LOCALIZATION_ID_START),
    );
    setEnableSpkCoverageToolDraft(appSettings.enable_spk_coverage_testing_tool === true);
    setIsSettingsOpen(true);
  }

  function closeSettings() {
    if (!isSavingSettings) {
      setIsSettingsOpen(false);
    }
  }

  async function browsePackingToolPath() {
    const selected = await open({
      multiple: false,
      title: "Select Gibbed packing tool",
      filters: [{ name: "Executable", extensions: ["exe"] }],
    });
    if (typeof selected === "string") {
      setSettingsDraft(selected);
    }
  }

  async function browseDeploadPackToolPath() {
    const selected = await open({
      multiple: false,
      title: "Select Depload pack tool",
      filters: [{ name: "Executable", extensions: ["exe"] }],
    });
    if (typeof selected === "string") {
      setDeploadPackToolDraft(selected);
    }
  }

  async function browseEntityLibraryPackToolPath() {
    const selected = await open({
      multiple: false,
      title: "Select Entity Library pack tool",
      filters: [{ name: "Executable", extensions: ["exe"] }],
    });
    if (typeof selected === "string") {
      setEntityLibraryPackToolDraft(selected);
    }
  }

  async function browseOutputFolderPath() {
    const selected = await open({
      directory: true,
      multiple: false,
      title: "Select custom pack output folder",
    });
    if (typeof selected === "string") {
      setOutputFolderDraft(selected);
    }
  }

  async function browseItemOriginalsRootPath() {
    const selected = await open({
      directory: true,
      multiple: false,
      title: "Select Item Original Game Folder",
    });
    if (typeof selected === "string") {
      setItemOriginalsRootDraft(selected);
    }
  }

  async function browseLocalizationOriginalFilePath() {
    const selected = await open({
      multiple: false,
      title: "Select localization original file",
      filters: [{ name: "XML", extensions: ["xml"] }],
    });
    if (typeof selected === "string") {
      setLocalizationOriginalFileDraft(selected);
    }
  }

  async function browseLocalizationPackToolPath() {
    const selected = await open({
      multiple: false,
      title: "Select localization pack batch file",
      filters: [
        { name: "Batch", extensions: ["bat", "cmd"] },
        { name: "Executable", extensions: ["exe"] },
      ],
    });
    if (typeof selected === "string") {
      setLocalizationPackToolDraft(selected);
    }
  }

  async function handleSaveSettings() {
    if (isSavingSettings) {
      return;
    }

    setIsSavingSettings(true);
    setSettingsStatus(null);
    const parsedLocalizationIdStart = Number.parseInt(localizationIdStartDraft.trim(), 10);
    const nextSettings: AppSettings = {
      gibbed_packing_tool_path: settingsDraft.trim() || null,
      custom_pack_output_folder: outputFolderDraft.trim() || null,
      entity_library_pack_tool_path: entityLibraryPackToolDraft.trim() || null,
      depload_pack_tool_path: deploadPackToolDraft.trim() || null,
      entity_depload_name_prefix: appSettings.entity_depload_name_prefix,
      item_originals_root: itemOriginalsRootDraft.trim() || null,
      localization_original_file: localizationOriginalFileDraft.trim() || null,
      localization_pack_tool_path: localizationPackToolDraft.trim() || null,
      localization_id_start: Number.isNaN(parsedLocalizationIdStart)
        ? DEFAULT_LOCALIZATION_ID_START
        : parsedLocalizationIdStart,
      enable_spk_coverage_testing_tool: enableSpkCoverageToolDraft,
    };

    try {
      await saveAppSettings(nextSettings);
      setAppSettings(nextSettings);
      if (!enableSpkCoverageToolDraft && activeTool === "spk-coverage") {
        setActiveTool("weapon-xml");
      }
      setSettingsStatus({ status: "ok", message: "Settings saved." });
      setIsSettingsOpen(false);
      setLogs((current) => [{ level: "info", message: "App settings saved." }, ...current]);
      void refreshLocalizationIndex(nextSettings.localization_original_file);
      if (isItemPackPickerOpen && nextSettings.item_originals_root?.trim()) {
        void refreshItemPackValidation(nextSettings.item_originals_root);
      } else if (isItemPackPickerOpen) {
        setItemPackValidation(null);
      }
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setSettingsStatus({ status: "error", message });
      setLogs((current) => [{ level: "error", message: `Settings save failed: ${message}` }, ...current]);
    } finally {
      setIsSavingSettings(false);
    }
  }

  function openPackPicker() {
    setPackStatus(null);
    setPackReport(null);
    setIsPackPickerOpen(true);
  }

  function closePackPicker() {
    if (!isPacking) {
      setIsPackPickerOpen(false);
    }
  }

  async function refreshItemPackValidation(originalsRoot: string) {
    setIsValidatingItemPackSources(true);
    try {
      const validation = await validateItemPackSources(originalsRoot);
      setItemPackValidation(validation);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setItemPackValidation(null);
      setItemPackStatus({ status: "error", message });
      setLogs((current) => [{ level: "error", message }, ...current]);
    } finally {
      setIsValidatingItemPackSources(false);
    }
  }

  function openItemPackPicker() {
    setIsItemPackPickerOpen(true);
    setItemPackStatus(null);
    setItemPackReport(null);
    const defaultItemPath = getItemWorkspaceFilePath();
    const itemFiles = files.filter(isItemWorkspaceFile);
    setItemPackSelectedFilePath((current) => {
      if (current && itemFiles.some((file) => file.path === current)) {
        return current;
      }
      if (defaultItemPath && itemFiles.some((file) => file.path === defaultItemPath)) {
        return defaultItemPath;
      }
      return itemFiles[0]?.path ?? null;
    });
    const itemOriginalsRoot = appSettings.item_originals_root?.trim();
    if (itemOriginalsRoot) {
      void refreshItemPackValidation(itemOriginalsRoot);
    } else {
      setItemPackValidation(null);
    }
  }

  function closeItemPackPicker() {
    if (!isItemPacking) {
      setIsItemPackPickerOpen(false);
    }
  }

  function collectSavedStagingPaths(): string[] {
    const paths: string[] = [];
    const { category, shops } = itemAssignmentState;
    if (category?.savedToDiskHidKey && category.workingPath) {
      paths.push(category.workingPath);
    }
    for (const shop of shops) {
      if (shop.savedToDiskHidKey && shop.workingPath) {
        paths.push(shop.workingPath);
      }
    }
    return paths;
  }

  async function handlePackItemLibraries() {
    if (!workspaceRoot || isItemPacking) {
      return;
    }

    if (itemPatches.size > 0 || itemListPatches.size > 0) {
      const message =
        "Item pack blocked: open item or assignment patches. Run Save Item XML first.";
      setItemPackStatus({ status: "error", message });
      setValidations([{ status: "error", message }]);
      setLogs((current) => [{ level: "error", message }, ...current]);
      return;
    }

    const itemFilePath = getItemWorkspaceFilePath();
    const effectiveHidKey =
      itemToolState.document && itemFilePath
        ? getEffectiveItemHidKey(itemToolState.document.fields, itemPatches, itemFilePath)
        : null;
    const savedHidKeyMismatch = getAssignmentSavedHidKeyMismatches(
      effectiveHidKey,
      itemAssignmentState,
    );
    if (savedHidKeyMismatch.mismatched) {
      const message =
        "Item pack blocked: saved assignment hidKeys differ from the current item hidKey. Run Save Item XML first.";
      setItemPackStatus({ status: "error", message });
      setValidations([{ status: "warning", message }]);
      setLogs((current) => [{ level: "warn", message }, ...current]);
      return;
    }

    if (!appSettings.gibbed_packing_tool_path?.trim()) {
      const message =
        "No external packing tool configured. Set the path to Gibbed.Disrupt.ConvertBinaryObject.exe in Settings.";
      setItemPackStatus({ status: "error", message });
      setValidations([{ status: "warning", message }]);
      setLogs((current) => [{ level: "warn", message }, ...current]);
      return;
    }

    if (!appSettings.item_originals_root?.trim()) {
      const message =
        "Item Original Game Folder is missing in settings. Set the unpacked original game folder there.";
      setItemPackStatus({ status: "error", message });
      return;
    }

    if (!itemPackValidation?.ready) {
      const message = "Original sources are incomplete. Packing is only allowed after successful validation.";
      setItemPackStatus({ status: "error", message });
      return;
    }

    if (!itemPackSelectedFilePath?.trim()) {
      const message = "Select exactly one item XML for packing.";
      setItemPackStatus({ status: "error", message });
      return;
    }

    if (savedCustomEntries.size > 0) {
      if (!appSettings.localization_original_file?.trim()) {
        const message =
          "Item pack blocked: saved custom localization entries require Localization Original File in Settings.";
        setItemPackStatus({ status: "error", message });
        setValidations([{ status: "warning", message }]);
        setLogs((current) => [{ level: "warn", message }, ...current]);
        return;
      }
      if (!appSettings.localization_pack_tool_path?.trim()) {
        const message =
          "Item pack blocked: saved custom localization entries require Localization Pack Tool in Settings.";
        setItemPackStatus({ status: "error", message });
        setValidations([{ status: "warning", message }]);
        setLogs((current) => [{ level: "warn", message }, ...current]);
        return;
      }
    }

    const stagingFilePaths = collectSavedStagingPaths();

    setIsItemPacking(true);
    setItemPackStatus(null);
    setItemPackReport(null);
    try {
      const report = await packItemLibraries(
        workspaceRoot,
        itemPackSelectedFilePath,
        stagingFilePaths,
      );
      setItemPackReport(report);
      const libSuccess = report.lib_steps.every((step) => step.exit_code === 0);
      const mergeStep = report.localization_merge_step;
      const packStep = report.localization_pack_step;
      const localizationSkipped = Boolean(mergeStep?.skipped && packStep?.skipped);
      const localizationSuccess =
        localizationSkipped ||
        Boolean(
          mergeStep?.success &&
            packStep &&
            !packStep.skipped &&
            packStep.exit_code === 0,
        );
      const localizationPartial =
        !localizationSkipped &&
        Boolean(mergeStep?.success && packStep && !packStep.skipped && packStep.exit_code !== 0);
      const success = report.exit_code === 0 && libSuccess && localizationSuccess;
      const outputHint =
        report.output_files.length > 0
          ? ` Files: ${report.output_files.join(", ")}`
          : "";
      let message = success
        ? `Item pack completed (exit code ${report.exit_code}). Output folder: ${report.output_folder}.${outputHint}`
        : `Item pack failed (exit code ${report.exit_code}).`;
      if (localizationPartial) {
        message = `Item pack partially completed: localization merge succeeded, but the external localization pack tool failed (exit code ${packStep?.exit_code ?? report.exit_code}). Merged file kept in ${report.output_folder}.${outputHint}`;
      }
      setItemPackStatus({
        status: localizationPartial ? "warning" : success ? "ok" : "error",
        message,
      });
      setValidations([
        {
          status: localizationPartial ? "warning" : success ? "ok" : "error",
          message,
        },
      ]);
      setLogs((current) => [
        {
          level: localizationPartial ? "warn" : success ? "info" : "error",
          message,
        },
        ...current,
      ]);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setItemPackStatus({ status: "error", message });
      setValidations([{ status: "error", message }]);
      setLogs((current) => [{ level: "error", message }, ...current]);
    } finally {
      setIsItemPacking(false);
    }
  }

  async function handlePackWeaponLibrary(selectedFilePaths: string[]) {
    if (!workspaceRoot || isPacking) {
      return;
    }

    const blockedFiles = filesWithPendingPatches(selectedFilePaths, patches);
    if (blockedFiles.length > 0) {
      const names = blockedFiles.map((path) => path.split(/[/\\]/).pop() ?? path).join(", ");
      const message = `Pack blocked: open patches in ${names}. Save or discard them first.`;
      setPackStatus({ status: "error", message });
      setValidations([{ status: "error", message }]);
      setLogs((current) => [{ level: "error", message }, ...current]);
      return;
    }

    if (!appSettings.gibbed_packing_tool_path?.trim()) {
      const message =
        "No external packing tool configured. Set the path to Gibbed.Disrupt.ConvertBinaryObject.exe in Settings.";
      setPackStatus({ status: "error", message });
      setValidations([{ status: "warning", message }]);
      setLogs((current) => [{ level: "warn", message }, ...current]);
      return;
    }

    setIsPacking(true);
    setPackStatus(null);
    setPackReport(null);
    try {
      const report = await packWeaponLibrary(workspaceRoot, selectedFilePaths);
      setPackReport(report);
      const success = report.exit_code === 0;
      const outputHint =
        report.output_files.length > 0
          ? ` Files: ${report.output_files.join(", ")}`
          : "";
      const message = success
        ? `Pack completed (exit code ${report.exit_code}). Output folder: ${report.output_folder}.${outputHint}`
        : `Pack failed (exit code ${report.exit_code}).`;
      setPackStatus({ status: success ? "ok" : "error", message });
      setValidations([{ status: success ? "ok" : "error", message }]);
      setLogs((current) => [{ level: success ? "info" : "error", message }, ...current]);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setPackStatus({ status: "error", message });
      setValidations([{ status: "error", message }]);
      setLogs((current) => [{ level: "error", message }, ...current]);
    } finally {
      setIsPacking(false);
    }
  }

  function openEntityPackModal() {
    setEntityDeploadNamePrefix(appSettings.entity_depload_name_prefix ?? "");
    setIsEntityPackModalOpen(true);
    setEntityPackStatus(null);
    setEntityPackReport(null);
  }

  function closeEntityPackModal() {
    if (!isEntityPacking) {
      setIsEntityPackModalOpen(false);
    }
  }

  async function handlePackEntityLibrary() {
    if (!workspaceRoot || isEntityPacking) {
      return;
    }

    const validation = validateEntityPackContext(
      workspaceRoot,
      hasExistingWeaponsXml,
      entityPatches,
      entityDeploadPatches,
      appSettings,
      entityDeploadNamePrefix,
    );
    if (!validation.ok) {
      const message = validation.errors[0] ?? "Entity pack blocked.";
      setEntityPackStatus({ status: "error", message });
      setValidations([{ status: "error", message }]);
      setLogs((current) => [{ level: "error", message }, ...current]);
      return;
    }

    const normalized = normalizeDeploadNamePrefix(entityDeploadNamePrefix);
    const normalizedPrefix = normalized.prefix ?? entityDeploadNamePrefix.trim();
    setEntityDeploadNamePrefix(normalizedPrefix);

    const nextSettings: AppSettings = {
      ...appSettings,
      entity_depload_name_prefix: normalizedPrefix,
    };

    setIsEntityPacking(true);
    setEntityPackStatus(null);
    setEntityPackReport(null);
    try {
      await saveAppSettings(nextSettings);
      setAppSettings(nextSettings);
      const report = await packEntityLibrary(workspaceRoot, normalizedPrefix);
      setEntityPackReport(report);
      const success = report.overall_status === "success";
      const partial = report.overall_status === "partial";
      const outputHint =
        report.output_files.length > 0
          ? ` Files: ${report.output_files.join(", ")}`
          : "";
      const message = success
        ? `Entity pack succeeded (exit code ${report.exit_code}). Output folder: ${report.output_folder}.${outputHint}`
        : partial
          ? `Entity pack partially succeeded (exit code ${report.exit_code}). Entity Library pack OK, Depload pack failed. Output folder: ${report.output_folder}.${outputHint}`
          : `Entity pack failed (exit code ${report.exit_code}).`;
      setEntityPackStatus({ status: success ? "ok" : partial ? "warning" : "error", message });
      setValidations([{ status: success ? "ok" : partial ? "warning" : "error", message }]);
      setLogs((current) => [
        { level: success ? "info" : partial ? "warn" : "error", message },
        ...current,
      ]);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setEntityPackStatus({ status: "error", message });
      setValidations([{ status: "error", message }]);
      setLogs((current) => [{ level: "error", message }, ...current]);
    } finally {
      setIsEntityPacking(false);
    }
  }

  const itemHidKey = getCurrentItemHidKey();
  const canAssignLists = itemHidKey != null && itemToolState.document != null;
  const itemFilePath = getItemWorkspaceFilePath();
  const hasItemPatchesForCurrentFile = filterPatchesReferencingPath(itemPatches, itemFilePath).length > 0;
  const hasAssignmentPatches = itemListPatches.size > 0;
  const hasLocalizationPending = localizationPendingEntries.size > 0;
  const canSaveItem = hasItemPatchesForCurrentFile || hasAssignmentPatches || hasLocalizationPending;
  const hasOpenItemPatches =
    itemPatches.size > 0 || itemListPatches.size > 0 || localizationPendingEntries.size > 0;
  const itemWorkspaceFiles = useMemo(() => files.filter(isItemWorkspaceFile), [files]);
  const entityWorkspaceFiles = useMemo(() => files.filter(isEntityWorkspaceFile), [files]);
  const entitySelectedFile = getSelectedEntityWorkspaceFile();
  const entityFilePath = getEntityWorkspaceSavePath(entitySelectedFile, files);
  const hasEntityPatchesForCurrentFile =
    filterPatchesReferencingPath(entityPatches, entityFilePath).length > 0;
  const entityDeploadPath = getEntityDepLoadWorkspacePath(workspaceRoot);
  const hasEntityDeploadPatches =
    entityDeploadPath != null &&
    filterPatchesReferencingPath(entityDeploadPatches, entityDeploadPath).length > 0;
  const canSaveEntity = hasEntityPatchesForCurrentFile || hasEntityDeploadPatches;
  const spkSelectedFile = files.find((file) => file.id === spkToolState.selectedFileId) ?? null;
  const spkFilePath = getSpkWorkspaceSavePath(spkSelectedFile);
  const spkDeploadPath = getSpkDeploadWorkspacePath(workspaceRoot);
  const canSaveSpk =
    hasOpenSpkXmlPatchesForFile(spkXmlPatches, spkFilePath) ||
    hasOpenSpkDeploadPatchesForFile(spkDeploadPatches, spkDeploadPath);
  const hasOpenSpkXmlPatchesForExport = hasOpenSpkXmlPatchesForFile(spkXmlPatches, spkFilePath);
  const pendingSpkXmlPatchCount = filterPatchesReferencingPath(spkXmlPatches, spkFilePath).length;
  const spkSourceMatchesSelected =
    spkFilePath != null &&
    spkWorkspaceSourceSpkPath != null &&
    spkSourceMatchesWorkspaceXml(spkWorkspaceSourceSpkPath, spkFilePath);
  const hasExistingWeaponsXml = useMemo(
    () =>
      files.some((file) => file.path.replace(/\\/g, "/").endsWith("libraries/Weapons.xml")),
    [files],
  );
  const canPackItem =
    workspaceRoot != null &&
    !hasOpenItemPatches &&
    itemPackSelectedFilePath != null &&
    (itemPackValidation?.ready ?? false) &&
    Boolean(appSettings.gibbed_packing_tool_path?.trim()) &&
    (savedCustomEntries.size === 0 ||
      (Boolean(appSettings.localization_original_file?.trim()) &&
        Boolean(appSettings.localization_pack_tool_path?.trim())));
  const itemPackLocalizationHint =
    savedCustomEntries.size === 0
      ? null
      : !appSettings.localization_pack_tool_path?.trim()
        ? "Saved custom localization entries require Localization Pack Tool (DRAG&DROP_ANY_ON_ME.bat) in Settings."
        : "Localization pack uses the drag-and-drop batch file from Settings — not the .exe directly.";
  const entityPackValidation = useMemo(
    () =>
      validateEntityPackContext(
        workspaceRoot,
        hasExistingWeaponsXml,
        entityPatches,
        entityDeploadPatches,
        appSettings,
        entityDeploadNamePrefix,
      ),
    [
      workspaceRoot,
      hasExistingWeaponsXml,
      entityPatches,
      entityDeploadPatches,
      appSettings,
      entityDeploadNamePrefix,
    ],
  );
  const canPackEntity = entityPackValidation.ok;
  const itemTemplates = useMemo(
    () => templates.filter((template) => template.group === "item"),
    [templates],
  );

  return (
    <AppShell
      activeTool={activeTool}
      workspaceRoot={workspaceRoot}
      files={files}
      logs={logs}
      validations={validations}
      templates={templates}
      selectedTemplateId={selectedTemplateId}
      isTemplatePickerOpen={isTemplatePickerOpen}
      templateImportStatus={templateImportStatus}
      patches={patches}
      itemPatches={itemPatches}
      itemListPatches={itemListPatches}
      entityPatches={entityPatches}
      entityDeploadPatches={entityDeploadPatches}
      spkXmlPatches={spkXmlPatches}
      spkDeploadPatches={spkDeploadPatches}
      spkWorkspaceSourceSpkPath={spkWorkspaceSourceSpkPath}
      spkDeploadStatus={spkDeploadStatus}
      hasOpenSpkXmlPatchesForExport={hasOpenSpkXmlPatchesForExport}
      pendingSpkXmlPatchCount={pendingSpkXmlPatchCount}
      spkSourceMatchesSelected={spkSourceMatchesSelected}
      onSelectSpkWorkspaceSourceSpk={handleSelectSpkWorkspaceSourceSpk}
      onSpkWorkspaceSourceSpkPathChange={setSpkWorkspaceSourceSpkPath}
      onConfirmSpkWorkspaceExport={handleSpkWorkspaceExportConfirm}
      onPreviewSpkSoundDepload={handlePreviewSpkSoundDepload}
      itemAssignmentState={itemAssignmentState}
      canAssignLists={canAssignLists}
      itemHidKey={itemHidKey}
      isCategoryPickerOpen={isCategoryPickerOpen}
      categoryTemplates={categoryTemplates}
      selectedCategoryTemplateId={selectedCategoryTemplateId}
      categoryStagedReport={categoryStagedReport}
      categoryInsertIndex={categoryInsertIndex}
      isCategoryLoading={isCategoryLoading}
      isCategoryConfirming={isCategoryConfirming}
      isGunShopPickerOpen={isGunShopPickerOpen}
      gunShopTemplates={gunShopTemplates}
      selectedGunShopTemplateIds={selectedGunShopTemplateIds}
      gunShopDrafts={gunShopDrafts}
      loadingGunShopTemplateId={loadingGunShopTemplateId}
      isGunShopConfirming={isGunShopConfirming}
      isScanning={isScanning}
      isImportingTemplate={isImportingTemplate}
      isSaving={isSaving}
      isPacking={isPacking}
      isSettingsOpen={isSettingsOpen}
      isPackPickerOpen={isPackPickerOpen}
      settingsDraft={settingsDraft}
      outputFolderDraft={outputFolderDraft}
      itemOriginalsRootDraft={itemOriginalsRootDraft}
      localizationOriginalFileDraft={localizationOriginalFileDraft}
      localizationPackToolDraft={localizationPackToolDraft}
      localizationIdStartDraft={localizationIdStartDraft}
      enableSpkCoverageToolDraft={enableSpkCoverageToolDraft}
      showSpkCoverageTool={appSettings.enable_spk_coverage_testing_tool === true}
      onLocalizationOriginalFileDraftChange={setLocalizationOriginalFileDraft}
      onLocalizationPackToolDraftChange={setLocalizationPackToolDraft}
      onLocalizationIdStartDraftChange={setLocalizationIdStartDraft}
      onEnableSpkCoverageToolDraftChange={setEnableSpkCoverageToolDraft}
      onBrowseLocalizationOriginalFilePath={browseLocalizationOriginalFilePath}
      onBrowseLocalizationPackToolPath={browseLocalizationPackToolPath}
      localizationIndexError={localizationIndexError}
      customEntriesLoadError={customEntriesLoadError}
      localizationPendingEntries={localizationPendingEntries}
      savedCustomEntries={savedCustomEntries}
      localizationIndex={localizationIndex}
      onApplyItemLocalizationCustomText={handleApplyItemLocalizationCustomText}
      onItemOriginalsRootDraftChange={setItemOriginalsRootDraft}
      onBrowseItemOriginalsRootPath={browseItemOriginalsRootPath}
      entityLibraryPackToolDraft={entityLibraryPackToolDraft}
      deploadPackToolDraft={deploadPackToolDraft}
      settingsStatus={settingsStatus}
      isSavingSettings={isSavingSettings}
      packStatus={packStatus}
      packReport={packReport}
      weaponSelectedFileId={weaponSelectedFileId}
      itemSelectedFileId={itemToolState.selectedFileId}
      itemDocument={itemToolState.document}
      itemIsLoadingIndex={itemToolState.isLoadingIndex}
      itemIndexError={itemToolState.indexError}
      entitySelectedFileId={entityToolState.selectedFileId}
      entityDocument={entityToolState.document}
      entitySelectedEntityIndex={entityToolState.selectedEntityIndex}
      entityIsLoadingIndex={entityToolState.isLoadingIndex}
      entityIndexError={entityToolState.indexError}
      spkSelectedFileId={spkToolState.selectedFileId}
      spkSelectedObjectIndex={spkToolState.selectedObjectIndex}
      spkDocument={spkToolState.document}
      spkIsLoadingIndex={spkToolState.isLoadingIndex}
      spkIndexError={spkToolState.indexError}
      onSelectSpkObject={handleSelectSpkObject}
      onSpkFieldCommit={handleSpkFieldCommit}
      canSaveSpk={canSaveSpk}
      onSaveSpkXml={handleSaveSpkXml}
      onSpkConverterXmlSaved={handleSpkConverterXmlSaved}
      entityWorkspaceFiles={entityWorkspaceFiles}
      onSelectEntity={handleSelectEntity}
      onEntityAttributeCommit={handleEntityAttributeCommit}
      onEntityLink={handleEntityLink}
      entityLinkedItemFileName={entityLinkedItemFileName}
      entityLinkedWeaponParamFileName={entityLinkedWeaponParamFileName}
      entityLinkedModelFileName={entityLinkedModelFileName}
      entityLinkedSpkFileName={entityLinkedSpkFileName}
      entityTemplates={entityTemplates}
      selectedEntityTemplateIds={selectedEntityTemplateIds}
      isEntityTemplatePickerOpen={isEntityTemplatePickerOpen}
      isLoadingEntityTemplates={isLoadingEntityTemplates}
      entityTemplateLoadError={entityTemplateLoadError}
      isCreatingEntityLibrary={isCreatingEntityLibrary}
      hasExistingWeaponsXml={hasExistingWeaponsXml}
      entityLibraryPath={entityToolState.document?.path ?? null}
      onOpenEntityTemplatePicker={openEntityTemplatePicker}
      onCloseEntityTemplatePicker={closeEntityTemplatePicker}
      onConfirmEntityTemplateSelection={handleConfirmEntityTemplateSelection}
      onToggleEntityTemplate={toggleEntityTemplateSelection}
      canSaveEntity={canSaveEntity}
      canPackEntity={canPackEntity}
      entityPackValidationMessage={entityPackValidation.errors[0] ?? null}
      entityDeploadNamePrefix={entityDeploadNamePrefix}
      onEntityDeploadNamePrefixChange={setEntityDeploadNamePrefix}
      isEntityPackModalOpen={isEntityPackModalOpen}
      isEntityPacking={isEntityPacking}
      entityPackReport={entityPackReport}
      entityPackStatus={entityPackStatus}
      onOpenEntityPackModal={openEntityPackModal}
      onCloseEntityPackModal={closeEntityPackModal}
      onPackEntityLibrary={handlePackEntityLibrary}
      onSaveEntityLibraryXml={handleSaveEntityLibraryXml}
      weaponDocument={weaponDocument}
      weaponIsLoadingIndex={weaponIsLoadingIndex}
      weaponIndexError={weaponIndexError}
      onSelectTool={setActiveTool}
      onSelectFile={handleSelectFile}
      onOpenWorkspace={openWorkspace}
      onSelectTemplate={setSelectedTemplateId}
      onOpenTemplatePicker={openTemplatePicker}
      onCloseTemplatePicker={closeTemplatePicker}
      onImportTemplate={handleImportTemplate}
      itemTemplates={itemTemplates}
      selectedItemTemplateId={selectedItemTemplateId}
      isItemTemplatePickerOpen={isItemTemplatePickerOpen}
      itemTemplateImportStatus={itemTemplateImportStatus}
      isLoadingTemplateCatalog={isLoadingTemplateCatalog}
      onSelectItemTemplate={setSelectedItemTemplateId}
      onOpenItemTemplatePicker={openItemTemplatePicker}
      onCloseItemTemplatePicker={closeItemTemplatePicker}
      onImportItemTemplate={handleItemImportTemplate}
      onOpenSettings={openSettings}
      onCloseSettings={closeSettings}
      onSettingsDraftChange={setSettingsDraft}
      onOutputFolderDraftChange={setOutputFolderDraft}
      onEntityLibraryPackToolDraftChange={setEntityLibraryPackToolDraft}
      onDeploadPackToolDraftChange={setDeploadPackToolDraft}
      onBrowsePackingToolPath={browsePackingToolPath}
      onBrowseEntityLibraryPackToolPath={browseEntityLibraryPackToolPath}
      onBrowseDeploadPackToolPath={browseDeploadPackToolPath}
      onBrowseOutputFolderPath={browseOutputFolderPath}
      onSaveSettings={handleSaveSettings}
      onOpenPackPicker={openPackPicker}
      onClosePackPicker={closePackPicker}
      onPackWeaponLibrary={handlePackWeaponLibrary}
      onFieldChange={handleFieldChange}
      onItemFieldChange={handleItemFieldChange}
      onItemFieldCommit={handleItemFieldCommit}
      onGenerateArchetypeUuid={handleGenerateArchetypeUuid}
      onLinkWeaponParam={handleLinkWeaponParam}
      linkedWeaponParamFileName={itemLinkedWeaponParamFileName}
      onOpenCategoryPicker={handleOpenCategoryPicker}
      onCloseCategoryPicker={() => setIsCategoryPickerOpen(false)}
      onSelectCategoryTemplate={handleSelectCategoryTemplate}
      onCategoryInsertIndexChange={setCategoryInsertIndex}
      onConfirmCategoryAssignment={handleConfirmCategoryAssignment}
      onOpenGunShopPicker={handleOpenGunShopPicker}
      onCloseGunShopPicker={() => setIsGunShopPickerOpen(false)}
      onToggleGunShopTemplate={handleToggleGunShopTemplate}
      onGunShopInsertIndexChange={handleGunShopInsertIndexChange}
      onConfirmGunShopAssignments={handleConfirmGunShopAssignments}
      onFieldCommit={handleFieldCommit}
      onSavePatches={handleSavePatches}
      canSaveItem={canSaveItem}
      isItemPackPickerOpen={isItemPackPickerOpen}
      isItemPacking={isItemPacking}
      itemPackReport={itemPackReport}
      itemPackStatus={itemPackStatus}
      itemPackValidation={itemPackValidation}
      isValidatingItemPackSources={isValidatingItemPackSources}
      hasOpenItemPatches={hasOpenItemPatches}
      canPackItem={canPackItem}
      itemPackLocalizationHint={itemPackLocalizationHint}
      itemWorkspaceFiles={itemWorkspaceFiles}
      itemPackSelectedFilePath={itemPackSelectedFilePath}
      onSelectItemPackFile={setItemPackSelectedFilePath}
      onOpenItemPackPicker={openItemPackPicker}
      onCloseItemPackPicker={closeItemPackPicker}
      onPackItemLibraries={handlePackItemLibraries}
      onSaveItemXml={handleSaveItemXml}
      onAppendLog={handleAppendLog}
    />
  );
}

function filesWithPendingPatches(
  selectedFilePaths: string[],
  patches: Map<string, TextPatch>,
): string[] {
  const patchedFiles = new Set(Array.from(patches.values(), (patch) => patch.file_path));
  return selectedFilePaths.filter((path) => patchedFiles.has(path));
}
