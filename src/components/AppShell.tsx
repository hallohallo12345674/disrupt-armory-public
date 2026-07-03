import { useMemo, useState } from "react";
import type {
  EntityAttributeSpan,
  EntityTemplateEntry,
  ItemAssignmentState,
  EntityPackReport,
  ItemPackReport,
  ItemPackSourceValidation,
  LogEntry,
  StagedListTemplateReport,
  TemplateEntry,
  TextPatch,
  ToolId,
  ValidationEntry,
  WeaponPackReport,
  WorkspaceFile,
  XmlDocumentIndex,
  XmlField,
} from "../types";
import { isItemWorkspaceFile, isWeaponWorkspaceFile, isEntityWorkspaceFile, type EntityInspectorFieldRow, type EntityLinkSourceKind } from "../viewModel";
import { collectPendingPatchFilePaths } from "../patches";
import { BottomDock } from "./BottomDock";
import { EntityLibraryTool } from "./EntityLibraryTool";
import { EntityPropertyInspector } from "./EntityPropertyInspector";
import { HasherWindow } from "./HasherWindow";
import { UuidGeneratorWindow } from "./UuidGeneratorWindow";
import { ItemCategoryPickerModal } from "./ItemCategoryPickerModal";
import type { GunShopDraftSelection } from "./ItemGunShopPickerModal";
import { ItemGunShopPickerModal } from "./ItemGunShopPickerModal";
import { ItemPropertyInspector } from "./ItemPropertyInspector";
import { ItemXmlTool } from "./ItemXmlTool";
import { ProjectExplorer } from "./ProjectExplorer";
import { PropertyInspector } from "./PropertyInspector";
import { ToolRail } from "./ToolRail";
import { WeaponXmlTool } from "./WeaponXmlTool";

interface AppShellProps {
  activeTool: ToolId;
  workspaceRoot: string | null;
  files: WorkspaceFile[];
  logs: LogEntry[];
  validations: ValidationEntry[];
  templates: TemplateEntry[];
  selectedTemplateId: string;
  isTemplatePickerOpen: boolean;
  templateImportStatus: ValidationEntry | null;
  patches: Map<string, TextPatch>;
  itemPatches: Map<string, TextPatch>;
  itemListPatches: Map<string, TextPatch>;
  entityPatches: Map<string, TextPatch>;
  entityDeploadPatches?: Map<string, TextPatch>;
  itemAssignmentState: ItemAssignmentState;
  canAssignLists: boolean;
  itemHidKey: string | null;
  isCategoryPickerOpen: boolean;
  categoryTemplates: TemplateEntry[];
  selectedCategoryTemplateId: string;
  categoryStagedReport: StagedListTemplateReport | null;
  categoryInsertIndex: number;
  isCategoryLoading: boolean;
  isCategoryConfirming: boolean;
  isGunShopPickerOpen: boolean;
  gunShopTemplates: TemplateEntry[];
  selectedGunShopTemplateIds: string[];
  gunShopDrafts: Record<string, GunShopDraftSelection>;
  loadingGunShopTemplateId: string | null;
  isGunShopConfirming: boolean;
  isScanning: boolean;
  isImportingTemplate: boolean;
  isSaving: boolean;
  isPacking: boolean;
  isSettingsOpen: boolean;
  isPackPickerOpen: boolean;
  settingsDraft: string;
  outputFolderDraft: string;
  itemOriginalsRootDraft: string;
  entityLibraryPackToolDraft: string;
  deploadPackToolDraft: string;
  settingsStatus: ValidationEntry | null;
  isSavingSettings: boolean;
  packStatus: ValidationEntry | null;
  packReport: WeaponPackReport | null;
  weaponSelectedFileId: string | null;
  itemSelectedFileId: string | null;
  weaponDocument: XmlDocumentIndex | null;
  weaponIsLoadingIndex: boolean;
  weaponIndexError: string | null;
  itemDocument: XmlDocumentIndex | null;
  itemIsLoadingIndex: boolean;
  itemIndexError: string | null;
  entitySelectedFileId: string | null;
  entityDocument: XmlDocumentIndex | null;
  entitySelectedEntityIndex: number | null;
  entityIsLoadingIndex: boolean;
  entityIndexError: string | null;
  entityWorkspaceFiles: WorkspaceFile[];
  onSelectEntity: (entryIndex: number) => void;
  onEntityAttributeCommit: (
    row: EntityInspectorFieldRow,
    span: EntityAttributeSpan,
    newValue: string,
  ) => void;
  onEntityLink: (
    linkSource: EntityLinkSourceKind,
    row: EntityInspectorFieldRow,
    span: EntityAttributeSpan,
  ) => void;
  entityLinkedItemFileName: string | null;
  entityLinkedWeaponParamFileName: string | null;
  entityLinkedModelFileName: string | null;
  entityTemplates: EntityTemplateEntry[];
  selectedEntityTemplateIds: string[];
  isEntityTemplatePickerOpen: boolean;
  isLoadingEntityTemplates: boolean;
  entityTemplateLoadError: string | null;
  isCreatingEntityLibrary: boolean;
  hasExistingWeaponsXml: boolean;
  entityLibraryPath: string | null;
  onOpenEntityTemplatePicker: () => void;
  onCloseEntityTemplatePicker: () => void;
  onConfirmEntityTemplateSelection: () => void;
  onToggleEntityTemplate: (templateId: string, selected: boolean) => void;
  canSaveEntity: boolean;
  canPackEntity: boolean;
  entityPackValidationMessage: string | null;
  entityDeploadNamePrefix: string;
  onEntityDeploadNamePrefixChange: (value: string) => void;
  isEntityPackModalOpen: boolean;
  isEntityPacking: boolean;
  entityPackReport: EntityPackReport | null;
  entityPackStatus: ValidationEntry | null;
  onOpenEntityPackModal: () => void;
  onCloseEntityPackModal: () => void;
  onPackEntityLibrary: () => void;
  onSaveEntityLibraryXml: () => void;
  onSelectTool: (toolId: ToolId) => void;
  onSelectFile: (fileId: string) => void;
  onOpenWorkspace: () => void;
  onSelectTemplate: (templateId: string) => void;
  onOpenTemplatePicker: () => void;
  onCloseTemplatePicker: () => void;
  onImportTemplate: () => void;
  itemTemplates: TemplateEntry[];
  selectedItemTemplateId: string;
  isItemTemplatePickerOpen: boolean;
  itemTemplateImportStatus: ValidationEntry | null;
  isLoadingTemplateCatalog: boolean;
  onSelectItemTemplate: (templateId: string) => void;
  onOpenItemTemplatePicker: () => void;
  onCloseItemTemplatePicker: () => void;
  onImportItemTemplate: () => void;
  onOpenSettings: () => void;
  onCloseSettings: () => void;
  onSettingsDraftChange: (value: string) => void;
  onOutputFolderDraftChange: (value: string) => void;
  onItemOriginalsRootDraftChange: (value: string) => void;
  onBrowseItemOriginalsRootPath: () => void;
  onEntityLibraryPackToolDraftChange: (value: string) => void;
  onDeploadPackToolDraftChange: (value: string) => void;
  onBrowsePackingToolPath: () => void;
  onBrowseEntityLibraryPackToolPath: () => void;
  onBrowseDeploadPackToolPath: () => void;
  onBrowseOutputFolderPath: () => void;
  onSaveSettings: () => void;
  onOpenPackPicker: () => void;
  onClosePackPicker: () => void;
  onPackWeaponLibrary: (selectedFilePaths: string[]) => void;
  onFieldChange: (field: XmlField, newValue: string) => void;
  onItemFieldChange: (field: XmlField, newValue: string) => void;
  onItemFieldCommit: (field: XmlField, newValue: string) => void;
  onGenerateArchetypeUuid: () => void;
  onLinkWeaponParam: () => void;
  linkedWeaponParamFileName: string | null;
  onOpenCategoryPicker: () => void;
  onCloseCategoryPicker: () => void;
  onSelectCategoryTemplate: (templateId: string) => void;
  onCategoryInsertIndexChange: (insertIndex: number) => void;
  onConfirmCategoryAssignment: () => void;
  onOpenGunShopPicker: () => void;
  onCloseGunShopPicker: () => void;
  onToggleGunShopTemplate: (templateId: string, selected: boolean) => void;
  onGunShopInsertIndexChange: (templateId: string, insertIndex: number) => void;
  onConfirmGunShopAssignments: () => void;
  onFieldCommit: (field: XmlField, newValue: string) => void;
  onSavePatches: () => void;
  canSaveItem: boolean;
  onSaveItemXml: () => void;
  isItemPackPickerOpen: boolean;
  isItemPacking: boolean;
  itemPackReport: ItemPackReport | null;
  itemPackStatus: ValidationEntry | null;
  itemPackValidation: ItemPackSourceValidation | null;
  isValidatingItemPackSources: boolean;
  hasOpenItemPatches: boolean;
  canPackItem: boolean;
  itemWorkspaceFiles: WorkspaceFile[];
  itemPackSelectedFilePath: string | null;
  onSelectItemPackFile: (filePath: string) => void;
  onOpenItemPackPicker: () => void;
  onCloseItemPackPicker: () => void;
  onPackItemLibraries: () => void;
}

export function AppShell({
  activeTool,
  workspaceRoot,
  files,
  logs,
  validations,
  templates,
  selectedTemplateId,
  isTemplatePickerOpen,
  templateImportStatus,
  patches,
  itemPatches,
  itemListPatches,
  entityPatches,
  entityDeploadPatches,
  itemAssignmentState,
  canAssignLists,
  itemHidKey,
  isCategoryPickerOpen,
  categoryTemplates,
  selectedCategoryTemplateId,
  categoryStagedReport,
  categoryInsertIndex,
  isCategoryLoading,
  isCategoryConfirming,
  isGunShopPickerOpen,
  gunShopTemplates,
  selectedGunShopTemplateIds,
  gunShopDrafts,
  loadingGunShopTemplateId,
  isGunShopConfirming,
  isScanning,
  isImportingTemplate,
  isSaving,
  isPacking,
  isSettingsOpen,
  isPackPickerOpen,
  settingsDraft,
  outputFolderDraft,
  itemOriginalsRootDraft,
  entityLibraryPackToolDraft,
  deploadPackToolDraft,
  settingsStatus,
  isSavingSettings,
  packStatus,
  packReport,
  weaponSelectedFileId,
  itemSelectedFileId,
  weaponDocument,
  weaponIsLoadingIndex,
  weaponIndexError,
  itemDocument,
  itemIsLoadingIndex,
  itemIndexError,
  entitySelectedFileId,
  entityDocument,
  entitySelectedEntityIndex,
  entityIsLoadingIndex,
  entityIndexError,
  entityWorkspaceFiles,
  onSelectEntity,
  onEntityAttributeCommit,
  onEntityLink,
  entityLinkedItemFileName,
  entityLinkedWeaponParamFileName,
  entityLinkedModelFileName,
  entityTemplates,
  selectedEntityTemplateIds,
  isEntityTemplatePickerOpen,
  isLoadingEntityTemplates,
  entityTemplateLoadError,
  isCreatingEntityLibrary,
  hasExistingWeaponsXml,
  entityLibraryPath,
  onOpenEntityTemplatePicker,
  onCloseEntityTemplatePicker,
  onConfirmEntityTemplateSelection,
  onToggleEntityTemplate,
  canSaveEntity,
  canPackEntity,
  entityPackValidationMessage,
  entityDeploadNamePrefix,
  onEntityDeploadNamePrefixChange,
  isEntityPackModalOpen,
  isEntityPacking,
  entityPackReport,
  entityPackStatus,
  onOpenEntityPackModal,
  onCloseEntityPackModal,
  onPackEntityLibrary,
  onSaveEntityLibraryXml,
  onSelectTool,
  onSelectFile,
  onOpenWorkspace,
  onSelectTemplate,
  onOpenTemplatePicker,
  onCloseTemplatePicker,
  onImportTemplate,
  itemTemplates,
  selectedItemTemplateId,
  isItemTemplatePickerOpen,
  itemTemplateImportStatus,
  isLoadingTemplateCatalog,
  onSelectItemTemplate,
  onOpenItemTemplatePicker,
  onCloseItemTemplatePicker,
  onImportItemTemplate,
  onOpenSettings,
  onCloseSettings,
  onSettingsDraftChange,
  onOutputFolderDraftChange,
  onItemOriginalsRootDraftChange,
  onBrowseItemOriginalsRootPath,
  onEntityLibraryPackToolDraftChange,
  onDeploadPackToolDraftChange,
  onBrowsePackingToolPath,
  onBrowseEntityLibraryPackToolPath,
  onBrowseDeploadPackToolPath,
  onBrowseOutputFolderPath,
  onSaveSettings,
  onOpenPackPicker,
  onClosePackPicker,
  onPackWeaponLibrary,
  onFieldChange,
  onItemFieldChange,
  onItemFieldCommit,
  onGenerateArchetypeUuid,
  onLinkWeaponParam,
  linkedWeaponParamFileName,
  onOpenCategoryPicker,
  onCloseCategoryPicker,
  onSelectCategoryTemplate,
  onCategoryInsertIndexChange,
  onConfirmCategoryAssignment,
  onOpenGunShopPicker,
  onCloseGunShopPicker,
  onToggleGunShopTemplate,
  onGunShopInsertIndexChange,
  onConfirmGunShopAssignments,
  onFieldCommit,
  onSavePatches,
  canSaveItem,
  onSaveItemXml,
  isItemPackPickerOpen,
  isItemPacking,
  itemPackReport,
  itemPackStatus,
  itemPackValidation,
  isValidatingItemPackSources,
  hasOpenItemPatches,
  canPackItem,
  itemWorkspaceFiles,
  itemPackSelectedFilePath,
  onSelectItemPackFile,
  onOpenItemPackPicker,
  onCloseItemPackPicker,
  onPackItemLibraries,
}: AppShellProps) {
  const activeSelectedFileId =
    activeTool === "weapon-xml"
      ? weaponSelectedFileId
      : activeTool === "entity-library"
        ? entitySelectedFileId
        : itemSelectedFileId;
  const weaponSelectedFile = files.find((file) => file.id === weaponSelectedFileId) ?? null;
  const itemSelectedFile = files.find((file) => file.id === itemSelectedFileId) ?? null;
  const entitySelectedFile = files.find((file) => file.id === entitySelectedFileId) ?? null;
  const explorerFiles = useMemo(() => {
    if (activeTool === "item-xml") {
      return files.filter(isItemWorkspaceFile);
    }
    if (activeTool === "entity-library") {
      return files.filter(isEntityWorkspaceFile);
    }
    if (activeTool === "weapon-xml") {
      return files.filter(isWeaponWorkspaceFile);
    }
    return files;
  }, [activeTool, files]);
  const unsavedFilePaths = useMemo(
    () => collectPendingPatchFilePaths(patches, itemPatches, entityPatches),
    [patches, itemPatches, entityPatches],
  );
  const itemFileCount = useMemo(() => files.filter(isItemWorkspaceFile).length, [files]);
  const entityFileCount = entityWorkspaceFiles.length;
  const activeFilePath =
    activeTool === "item-xml"
      ? (itemDocument?.path ?? itemSelectedFile?.path ?? null)
      : activeTool === "entity-library"
        ? (entityDocument?.path ?? entitySelectedFile?.path ?? null)
        : (weaponDocument?.path ?? weaponSelectedFile?.path ?? null);
  const explorerEmptyMessage =
    activeTool === "item-xml"
      ? "No item XML files in workspace"
      : activeTool === "entity-library"
        ? "No Entity Library files in workspace"
        : activeTool === "weapon-xml"
          ? "No weapon parameter XML files in workspace"
          : undefined;
  const [isToolsMenuOpen, setIsToolsMenuOpen] = useState(false);
  const [isHasherOpen, setIsHasherOpen] = useState(false);
  const [isUuidGeneratorOpen, setIsUuidGeneratorOpen] = useState(false);

  return (
    <div className="app-shell">
      <header className="topbar">
        <div className="brand">DisruptArmory</div>
        <nav className="menu">
          <button onClick={onOpenWorkspace}>{isScanning ? "Scanning..." : "Open Project"}</button>
          <div className="menu-group">
            <button onClick={() => setIsToolsMenuOpen((current) => !current)}>Tools</button>
            {isToolsMenuOpen ? (
              <div className="menu-dropdown">
                <button
                  onClick={() => {
                    setIsHasherOpen(true);
                    setIsToolsMenuOpen(false);
                  }}
                >
                  Hasher
                </button>
                <button
                  onClick={() => {
                    setIsUuidGeneratorOpen(true);
                    setIsToolsMenuOpen(false);
                  }}
                >
                  UUID Generator
                </button>
              </div>
            ) : null}
          </div>
          <button>View</button>
          <button onClick={onOpenSettings}>Settings</button>
        </nav>
      </header>

      <main
        className={
          activeTool === "item-xml"
            ? "workspace workspace-item-tool"
            : activeTool === "entity-library"
              ? "workspace workspace-entity-tool"
              : "workspace"
        }
      >
        <aside className="left-rail">
          <ToolRail activeTool={activeTool} onSelectTool={onSelectTool} />
          <ProjectExplorer
            workspaceRoot={workspaceRoot}
            files={explorerFiles}
            selectedFileId={activeSelectedFileId}
            isScanning={isScanning}
            emptyListMessage={explorerEmptyMessage}
            unsavedFilePaths={unsavedFilePaths}
            onOpenWorkspace={onOpenWorkspace}
            onSelectFile={onSelectFile}
          />
        </aside>

        <div className={activeTool === "weapon-xml" ? undefined : "tool-panel-hidden"}>
          <WeaponXmlTool
            selectedFile={weaponSelectedFile}
            document={weaponDocument}
            files={files}
            templates={templates}
            selectedTemplateId={selectedTemplateId}
            isTemplatePickerOpen={isTemplatePickerOpen}
            templateImportStatus={templateImportStatus}
            isPackPickerOpen={isPackPickerOpen}
            packStatus={packStatus}
            packReport={packReport}
            patches={patches}
            isImportingTemplate={isImportingTemplate}
            isSaving={isSaving}
            isPacking={isPacking}
            onSelectTemplate={onSelectTemplate}
            onOpenTemplatePicker={onOpenTemplatePicker}
            onCloseTemplatePicker={onCloseTemplatePicker}
            onImportTemplate={onImportTemplate}
            onOpenPackPicker={onOpenPackPicker}
            onClosePackPicker={onClosePackPicker}
            onPackWeaponLibrary={onPackWeaponLibrary}
            onFieldChange={onFieldChange}
            onSavePatches={onSavePatches}
          />
        </div>

        {activeTool === "item-xml" ? (
          <ItemXmlTool
            workspaceRoot={workspaceRoot}
            workspaceFiles={files}
            hasItemFiles={itemFileCount > 0}
            selectedFile={itemSelectedFile}
            document={itemDocument}
            itemPatches={itemPatches}
            assignmentState={itemAssignmentState}
            isLoadingIndex={itemIsLoadingIndex}
            indexError={itemIndexError}
            canAssignLists={canAssignLists}
            isSaving={isSaving}
            canSaveItem={canSaveItem}
            onOpenCategoryPicker={onOpenCategoryPicker}
            onOpenGunShopPicker={onOpenGunShopPicker}
            onSaveItemXml={onSaveItemXml}
            itemTemplates={itemTemplates}
            selectedItemTemplateId={selectedItemTemplateId}
            isItemTemplatePickerOpen={isItemTemplatePickerOpen}
            itemTemplateImportStatus={itemTemplateImportStatus}
            isLoadingTemplateCatalog={isLoadingTemplateCatalog}
            isImportingTemplate={isImportingTemplate}
            onSelectItemTemplate={onSelectItemTemplate}
            onOpenItemTemplatePicker={onOpenItemTemplatePicker}
            onCloseItemTemplatePicker={onCloseItemTemplatePicker}
            onImportItemTemplate={onImportItemTemplate}
            isItemPackPickerOpen={isItemPackPickerOpen}
            isItemPacking={isItemPacking}
            itemPackReport={itemPackReport}
            itemPackStatus={itemPackStatus}
            itemPackValidation={itemPackValidation}
            isValidatingItemPackSources={isValidatingItemPackSources}
            hasOpenItemPatches={hasOpenItemPatches}
            canPackItem={canPackItem}
            itemWorkspaceFiles={itemWorkspaceFiles}
            itemPackSelectedFilePath={itemPackSelectedFilePath}
            onSelectItemPackFile={onSelectItemPackFile}
            onOpenItemPackPicker={onOpenItemPackPicker}
            onCloseItemPackPicker={onCloseItemPackPicker}
            onPackItemLibraries={onPackItemLibraries}
          />
        ) : null}

        {activeTool === "entity-library" ? (
          <EntityLibraryTool
            workspaceRoot={workspaceRoot}
            hasEntityFiles={entityFileCount > 0}
            selectedFile={entitySelectedFile}
            document={entityDocument}
            selectedEntityIndex={entitySelectedEntityIndex}
            isLoadingIndex={entityIsLoadingIndex}
            indexError={entityIndexError}
            entityTemplates={entityTemplates}
            selectedEntityTemplateIds={selectedEntityTemplateIds}
            isEntityTemplatePickerOpen={isEntityTemplatePickerOpen}
            isLoadingEntityTemplates={isLoadingEntityTemplates}
            entityTemplateLoadError={entityTemplateLoadError}
            isCreatingEntityLibrary={isCreatingEntityLibrary}
            hasExistingWeaponsXml={hasExistingWeaponsXml}
            entityLibraryPath={entityLibraryPath}
            onSelectEntity={onSelectEntity}
            onOpenEntityTemplatePicker={onOpenEntityTemplatePicker}
            onCloseEntityTemplatePicker={onCloseEntityTemplatePicker}
            onConfirmEntityTemplateSelection={onConfirmEntityTemplateSelection}
            onToggleEntityTemplate={onToggleEntityTemplate}
            isSaving={isSaving}
            canSaveEntity={canSaveEntity}
            canPackEntity={canPackEntity}
            entityPackValidationMessage={entityPackValidationMessage}
            entityDeploadNamePrefix={entityDeploadNamePrefix}
            onEntityDeploadNamePrefixChange={onEntityDeploadNamePrefixChange}
            isEntityPackModalOpen={isEntityPackModalOpen}
            isEntityPacking={isEntityPacking}
            entityPackReport={entityPackReport}
            entityPackStatus={entityPackStatus}
            onOpenEntityPackModal={onOpenEntityPackModal}
            onCloseEntityPackModal={onCloseEntityPackModal}
            onPackEntityLibrary={onPackEntityLibrary}
            onSaveEntityLibraryXml={onSaveEntityLibraryXml}
          />
        ) : null}

        <aside
          className={
            activeTool === "item-xml"
              ? "right-rail panel right-rail-item-tool"
              : activeTool === "entity-library"
                ? "right-rail panel right-rail-entity-tool"
                : "right-rail panel"
          }
        >
          <h2>Inspector</h2>
          {activeTool === "weapon-xml" ? (
            <PropertyInspector
              selectedFile={weaponSelectedFile}
              document={weaponDocument}
              patches={patches}
              isLoadingIndex={weaponIsLoadingIndex}
              indexError={weaponIndexError}
              onFieldChange={onFieldChange}
              onFieldCommit={onFieldCommit}
            />
          ) : activeTool === "item-xml" ? (
            <ItemPropertyInspector
              selectedFile={itemSelectedFile}
              document={itemDocument}
              patches={itemPatches}
              isLoadingIndex={itemIsLoadingIndex}
              indexError={itemIndexError}
              onFieldChange={onItemFieldChange}
              onFieldCommit={onItemFieldCommit}
              onGenerateArchetypeUuid={onGenerateArchetypeUuid}
              onLinkWeaponParam={onLinkWeaponParam}
              linkedWeaponParamFileName={linkedWeaponParamFileName}
            />
          ) : (
            <EntityPropertyInspector
              selectedFile={entitySelectedFile}
              document={entityDocument}
              selectedEntityIndex={entitySelectedEntityIndex}
              isLoadingIndex={entityIsLoadingIndex}
              indexError={entityIndexError}
              entityPatches={entityPatches}
              filePath={entityLibraryPath}
              entityLinkedItemFileName={entityLinkedItemFileName}
              entityLinkedWeaponParamFileName={entityLinkedWeaponParamFileName}
              entityLinkedModelFileName={entityLinkedModelFileName}
              onSelectEntity={onSelectEntity}
              onAttributeCommit={onEntityAttributeCommit}
              onEntityLink={onEntityLink}
            />
          )}
        </aside>
      </main>

      <BottomDock
        logs={logs}
        validations={validations}
        patches={
          activeTool === "item-xml"
            ? itemPatches
            : activeTool === "entity-library"
              ? entityPatches
              : patches
        }
        assignmentPatches={activeTool === "item-xml" ? itemListPatches : undefined}
        entityDeploadPatches={
          activeTool === "entity-library" ? entityDeploadPatches : undefined
        }
        activeFilePath={activeFilePath}
        diffTitle={
          activeTool === "item-xml"
            ? "Item Diff"
            : activeTool === "entity-library"
              ? "Entity Diff"
              : "Diff"
        }
      />
      <ItemCategoryPickerModal
        isOpen={isCategoryPickerOpen}
        hidKey={itemHidKey}
        templates={categoryTemplates}
        selectedTemplateId={selectedCategoryTemplateId}
        stagedReport={categoryStagedReport}
        insertIndex={categoryInsertIndex}
        isLoading={isCategoryLoading}
        isConfirming={isCategoryConfirming}
        onSelectTemplate={onSelectCategoryTemplate}
        onInsertIndexChange={onCategoryInsertIndexChange}
        onClose={onCloseCategoryPicker}
        onConfirm={onConfirmCategoryAssignment}
      />
      <ItemGunShopPickerModal
        isOpen={isGunShopPickerOpen}
        hidKey={itemHidKey}
        templates={gunShopTemplates}
        selectedTemplateIds={selectedGunShopTemplateIds}
        drafts={gunShopDrafts}
        loadingTemplateId={loadingGunShopTemplateId}
        isConfirming={isGunShopConfirming}
        onToggleTemplate={onToggleGunShopTemplate}
        onInsertIndexChange={onGunShopInsertIndexChange}
        onClose={onCloseGunShopPicker}
        onConfirm={onConfirmGunShopAssignments}
      />
      {isHasherOpen ? <HasherWindow onClose={() => setIsHasherOpen(false)} /> : null}
      {isUuidGeneratorOpen ? (
        <UuidGeneratorWindow onClose={() => setIsUuidGeneratorOpen(false)} />
      ) : null}
      {isSettingsOpen ? (
        <div className="template-modal-backdrop" role="presentation">
          <div className="settings-modal" role="dialog" aria-modal="true" aria-labelledby="settings-modal-title">
            <div className="template-modal-header">
              <div>
                <h2 id="settings-modal-title">Settings</h2>
                <span>Packing tools, item original folder, and pack output</span>
              </div>
              <button onClick={onCloseSettings} disabled={isSavingSettings}>
                Close
              </button>
            </div>

            <div className="settings-modal-body">
              <label className="settings-field">
                <span>Gibbed Packing Tool</span>
                <div className="settings-path-row">
                  <input
                    className="settings-path-input"
                    value={settingsDraft}
                    onChange={(event) => onSettingsDraftChange(event.target.value)}
                    placeholder="E:\\Tools\\Gibbed.Disrupt.ConvertBinaryObject.exe"
                    spellCheck={false}
                    disabled={isSavingSettings}
                  />
                  <button onClick={onBrowsePackingToolPath} disabled={isSavingSettings}>
                    Browse
                  </button>
                </div>
              </label>
              <label className="settings-field">
                <span>Entity Library Pack Tool</span>
                <div className="settings-path-row">
                  <input
                    className="settings-path-input"
                    value={entityLibraryPackToolDraft}
                    onChange={(event) => onEntityLibraryPackToolDraftChange(event.target.value)}
                    placeholder="E:\\Tools\\FCBastard\\FCBastard.exe"
                    spellCheck={false}
                    disabled={isSavingSettings}
                  />
                  <button onClick={onBrowseEntityLibraryPackToolPath} disabled={isSavingSettings}>
                    Browse
                  </button>
                </div>
              </label>
              <label className="settings-field">
                <span>Depload Pack Tool</span>
                <div className="settings-path-row">
                  <input
                    className="settings-path-input"
                    value={deploadPackToolDraft}
                    onChange={(event) => onDeploadPackToolDraftChange(event.target.value)}
                    placeholder="E:\\Tools\\Deploadify\\WDDepload.exe"
                    spellCheck={false}
                    disabled={isSavingSettings}
                  />
                  <button onClick={onBrowseDeploadPackToolPath} disabled={isSavingSettings}>
                    Browse
                  </button>
                </div>
              </label>
              <label className="settings-field">
                <span>Item Original Game Folder</span>
                <div className="settings-path-row">
                  <input
                    className="settings-path-input"
                    value={itemOriginalsRootDraft}
                    onChange={(event) => onItemOriginalsRootDraftChange(event.target.value)}
                    placeholder="Folder with items.lib.xml, iteminventorylists.lib.xml, shopsettings.lib.xml"
                    spellCheck={false}
                    disabled={isSavingSettings}
                  />
                  <button onClick={onBrowseItemOriginalsRootPath} disabled={isSavingSettings}>
                    Browse
                  </button>
                </div>
              </label>
              <label className="settings-field">
                <span>Custom Pack Output Folder (optional)</span>
                <div className="settings-path-row">
                  <input
                    className="settings-path-input"
                    value={outputFolderDraft}
                    onChange={(event) => onOutputFolderDraftChange(event.target.value)}
                    placeholder="Leave empty for <workspace>/Packed/"
                    spellCheck={false}
                    disabled={isSavingSettings}
                  />
                  <button onClick={onBrowseOutputFolderPath} disabled={isSavingSettings}>
                    Browse
                  </button>
                </div>
              </label>
              {settingsStatus ? (
                <div className={`template-status ${settingsStatus.status}`}>{settingsStatus.message}</div>
              ) : null}
            </div>

            <div className="template-modal-footer">
              <button onClick={onCloseSettings} disabled={isSavingSettings}>
                Cancel
              </button>
              <button onClick={onSaveSettings} disabled={isSavingSettings}>
                {isSavingSettings ? "Saving..." : "Save Settings"}
              </button>
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}
