import { useMemo, useState } from "react";
import type {
  ItemAssignmentState,
  ItemLibSectionValidation,
  ItemPackReport,
  ItemPackSourceValidation,
  TemplateEntry,
  TextPatch,
  ValidationEntry,
  WorkspaceFile,
  XmlDocumentIndex,
} from "../types";
import {
  getEffectiveItemHidKey,
  getAssignmentSavedHidKeyMismatches,
  getItemWorkspaceSavePath,
  itemHidHashesDiffer,
} from "../viewModel";

interface ItemXmlToolProps {
  workspaceRoot: string | null;
  workspaceFiles: WorkspaceFile[];
  hasItemFiles: boolean;
  selectedFile: WorkspaceFile | null;
  document: XmlDocumentIndex | null;
  itemPatches: Map<string, TextPatch>;
  assignmentState: ItemAssignmentState;
  isLoadingIndex: boolean;
  indexError: string | null;
  canAssignLists: boolean;
  isSaving: boolean;
  canSaveItem: boolean;
  itemTemplates: TemplateEntry[];
  selectedItemTemplateId: string;
  isItemTemplatePickerOpen: boolean;
  itemTemplateImportStatus: ValidationEntry | null;
  isLoadingTemplateCatalog: boolean;
  isImportingTemplate: boolean;
  isItemPackPickerOpen: boolean;
  isItemPacking: boolean;
  itemPackReport: ItemPackReport | null;
  itemPackStatus: ValidationEntry | null;
  itemPackValidation: ItemPackSourceValidation | null;
  isValidatingItemPackSources: boolean;
  hasOpenItemPatches: boolean;
  canPackItem: boolean;
  itemPackLocalizationHint: string | null;
  itemWorkspaceFiles: WorkspaceFile[];
  itemPackSelectedFilePath: string | null;
  onSelectItemPackFile: (filePath: string) => void;
  onOpenCategoryPicker: () => void;
  onOpenGunShopPicker: () => void;
  onSaveItemXml: () => void;
  onSelectItemTemplate: (templateId: string) => void;
  onOpenItemTemplatePicker: () => void;
  onCloseItemTemplatePicker: () => void;
  onImportItemTemplate: () => void;
  onOpenItemPackPicker: () => void;
  onCloseItemPackPicker: () => void;
  onPackItemLibraries: () => void;
}

function ItemLibValidationSection({
  title,
  folderName,
  section,
}: {
  title: string;
  folderName: string;
  section: ItemLibSectionValidation;
}) {
  const statusClass =
    section.manifest_found && section.folder_found && section.missing_files.length === 0
      ? "ok"
      : "error";

  return (
    <div className={`item-pack-validation-section ${statusClass}`}>
      <h3>{title}</h3>
      <div className="item-pack-validation-meta">
        <span className={section.manifest_found ? "ok" : "error"}>
          Manifest {section.manifest_name}: {section.manifest_found ? "found" : "missing"}
        </span>
        <span className={section.folder_found ? "ok" : "error"}>
          Folder {folderName}/: {section.folder_found ? "found" : "missing"}
        </span>
        <span>Referenced XML files: {section.referenced_count}</span>
      </div>
      {section.missing_files.length > 0 ? (
        <div className="item-pack-missing-files">
          <strong>Missing files</strong>
          <ul>
            {section.missing_files.map((file) => (
              <li key={file}>{file}</li>
            ))}
          </ul>
        </div>
      ) : (
        <span className="item-pack-validation-ok">All referenced files present</span>
      )}
    </div>
  );
}

function ItemLocalizationMergeReportSection({
  step,
}: {
  step: NonNullable<ItemPackReport["localization_merge_step"]>;
}) {
  return (
    <div className="item-pack-lib-report">
      <h3>Localization Merge</h3>
      <div className="pack-report-meta">
        <span className={step.skipped ? "ok" : step.success ? "ok" : "error"}>
          Status {step.skipped ? "skipped" : step.success ? "success" : "error"}
        </span>
        {step.original_path ? <span>Original {step.original_path}</span> : null}
        {step.output_path ? <span>Output {step.output_path}</span> : null}
        {!step.skipped ? (
          <>
            <span>Original entries {step.original_entry_count}</span>
            <span>Custom entries {step.custom_entry_count}</span>
            <span>Merged entries {step.merged_entry_count}</span>
          </>
        ) : null}
      </div>
      {step.errors.length > 0 ? (
        <div className="item-pack-missing-files">
          <strong>Errors</strong>
          <ul>
            {step.errors.map((error) => (
              <li key={error}>{error}</li>
            ))}
          </ul>
        </div>
      ) : null}
    </div>
  );
}

function ItemLocalizationPackReportSection({
  step,
}: {
  step: NonNullable<ItemPackReport["localization_pack_step"]>;
}) {
  return (
    <div className="item-pack-lib-report">
      <h3>Localization Pack</h3>
      <div className="pack-report-meta">
        <span className={step.skipped ? "ok" : step.exit_code === 0 ? "ok" : "error"}>
          Status {step.skipped ? "skipped" : step.exit_code === 0 ? "success" : "error"}
        </span>
        {!step.skipped ? (
          <>
            <span>Exit-Code {step.exit_code}</span>
            <span>Tool {step.tool_path}</span>
            <span>Input {step.input_file}</span>
            {step.copied_output_files.length > 0 ? (
              <span>Output {step.copied_output_files.join(", ")}</span>
            ) : step.output_files.length > 0 ? (
              <>
                <span>Detected {step.output_files.join(", ")}</span>
                <span className="item-inspector-hint">
                  Pack output was found in the tool folder but was not copied to Packed/.
                </span>
              </>
            ) : (
              <span>Output (no new files detected)</span>
            )}
          </>
        ) : null}
      </div>
      {!step.skipped ? (
        <>
          <label>
            <span>stdout</span>
            <textarea className="pack-report-output" readOnly value={step.stdout || "(empty)"} />
          </label>
          <label>
            <span>stderr</span>
            <textarea className="pack-report-output" readOnly value={step.stderr || "(empty)"} />
          </label>
        </>
      ) : null}
    </div>
  );
}

function ItemLibPackReportSection({
  step,
}: {
  step: ItemPackReport["lib_steps"][number];
}) {
  return (
    <div className="item-pack-lib-report">
      <h3>{step.lib_file_name}</h3>
      <div className="pack-report-meta">
        <span>Exit-Code {step.exit_code}</span>
        <span>Manifest {step.manifest_path}</span>
        {step.output_files.length > 0 ? (
          <span>Output {step.output_files.join(", ")}</span>
        ) : (
          <span>Output (no new files detected)</span>
        )}
      </div>
      <label>
        <span>stdout</span>
        <textarea className="pack-report-output" readOnly value={step.stdout || "(empty)"} />
      </label>
      <label>
        <span>stderr</span>
        <textarea className="pack-report-output" readOnly value={step.stderr || "(empty)"} />
      </label>
    </div>
  );
}

export function ItemXmlTool({
  workspaceRoot,
  workspaceFiles,
  hasItemFiles,
  selectedFile,
  document,
  itemPatches,
  assignmentState,
  isLoadingIndex,
  indexError,
  canAssignLists,
  isSaving,
  canSaveItem,
  itemTemplates,
  selectedItemTemplateId,
  isItemTemplatePickerOpen,
  itemTemplateImportStatus,
  isLoadingTemplateCatalog,
  isImportingTemplate,
  isItemPackPickerOpen,
  isItemPacking,
  itemPackReport,
  itemPackStatus,
  itemPackValidation,
  isValidatingItemPackSources,
  hasOpenItemPatches,
  canPackItem,
  itemPackLocalizationHint,
  itemWorkspaceFiles,
  itemPackSelectedFilePath,
  onSelectItemPackFile,
  onOpenCategoryPicker,
  onOpenGunShopPicker,
  onSaveItemXml,
  onSelectItemTemplate,
  onOpenItemTemplatePicker,
  onCloseItemTemplatePicker,
  onImportItemTemplate,
  onOpenItemPackPicker,
  onCloseItemPackPicker,
  onPackItemLibraries,
}: ItemXmlToolProps) {
  const [templateSearch, setTemplateSearch] = useState("");
  const hidHashesDiffer = document ? itemHidHashesDiffer(document.fields) : false;
  const itemFilePath = selectedFile ? getItemWorkspaceSavePath(selectedFile, workspaceFiles) : null;
  const effectiveHidKey =
    document && itemFilePath ? getEffectiveItemHidKey(document.fields, itemPatches, itemFilePath) : null;
  const savedHidKeyMismatch = getAssignmentSavedHidKeyMismatches(effectiveHidKey, assignmentState);
  const selectedTemplate =
    itemTemplates.find((template) => template.id === selectedItemTemplateId) ?? null;
  const visibleTemplates = useMemo(() => {
    const query = templateSearch.trim().toLowerCase();
    if (!query) {
      return itemTemplates;
    }

    return itemTemplates.filter((template) => {
      const searchable = `${template.name} ${template.file_name} ${template.group}`.toLowerCase();
      return searchable.includes(query);
    });
  }, [itemTemplates, templateSearch]);

  const templateListEmptyMessage = (() => {
    if (isLoadingTemplateCatalog) {
      return "Loading item templates…";
    }
    if (itemTemplates.length === 0) {
      return "No item templates loaded in catalog. See app log for details.";
    }
    if (templateSearch.trim()) {
      return "No search results";
    }
    return "No item templates available";
  })();

  const packOverallSuccess =
    itemPackReport != null &&
    itemPackReport.exit_code === 0 &&
    itemPackReport.lib_steps.every((step) => step.exit_code === 0) &&
    (itemPackReport.localization_merge_step?.skipped ||
      itemPackReport.localization_merge_step?.success === true) &&
    (itemPackReport.localization_pack_step?.skipped ||
      itemPackReport.localization_pack_step?.exit_code === 0);

  return (
    <section className="main-panel">
      <div className="panel-header item-tool-panel-header">
        <div className="toolbar-cluster item-tool-toolbar">
          <button type="button" onClick={onOpenItemTemplatePicker}>
            Item Template
          </button>
          <button
            type="button"
            onClick={onOpenItemPackPicker}
            disabled={!workspaceRoot || isItemPacking}
            title={
              hasOpenItemPatches
                ? "Open patches — run Save Item XML first."
                : "Pack item libs from original sources and saved workspace/staging files."
            }
          >
            {isItemPacking ? "Packing..." : "Pack Item Libs"}
          </button>
          <button
            type="button"
            onClick={onSaveItemXml}
            disabled={isSaving || !canSaveItem || !document}
            title="Saves item XML and, if present, category/shop staging patches in the app config folder."
          >
            {isSaving ? "Saving..." : "Save Item XML"}
          </button>
        </div>
      </div>

      <div className="item-tool-content">
        {!workspaceRoot ? (
          <div className="item-tool-placeholder">
            <strong>Item XML Tool</strong>
            <p>No workspace loaded</p>
            <span>Open a project folder via Open Project first.</span>
          </div>
        ) : !hasItemFiles ? (
          <div className="item-tool-placeholder">
            <strong>Item XML Tool</strong>
            <p>No item XML files found in workspace</p>
            <span>
              Import an item template via <strong>Item Template</strong> or select an existing item
              XML in the Project Explorer.
            </span>
          </div>
        ) : !selectedFile ? (
          <div className="item-tool-placeholder">
            <strong>Item XML Tool</strong>
            <p>No item XML loaded yet</p>
            <span>Select an item XML in the Project Explorer or import an item template.</span>
          </div>
        ) : isLoadingIndex ? (
          <div className="item-tool-placeholder">
            <strong>Item XML Tool</strong>
            <p>Loading item XML…</p>
            <span>{selectedFile.name}</span>
          </div>
        ) : indexError ? (
          <div className="item-tool-placeholder">
            <strong>Item XML Tool</strong>
            <p>Load error</p>
            <span>{indexError}</span>
          </div>
        ) : (
          <div className="item-field-panel">
            <div className="item-file-summary">
              <div>
                <span>File</span>
                <strong title={selectedFile.name}>{selectedFile.name}</strong>
              </div>
              <div>
                <span>Path</span>
                <strong title={selectedFile.path}>{selectedFile.path}</strong>
              </div>
            </div>

            {hidHashesDiffer ? (
              <div className="item-hid-mismatch-warning" role="status">
                <strong>hidName and hidKey differ in the loaded file.</strong>
                <span>
                  Changing text_hidName will show planned changes for hidName and hidKey in the item
                  diff below. The file is not saved in this step.
                </span>
              </div>
            ) : null}

            <section className="item-assignment-panel">
              <div className="item-assignment-panel-header">
                <h2>Category &amp; Shop Assignment</h2>
                <span>Staging in working copies only — not saved or packed yet.</span>
              </div>

              <div className="item-assignment-hidkey">
                <span>hidKey to insert</span>
                <strong>{effectiveHidKey ?? "No valid hidKey available"}</strong>
              </div>

              {savedHidKeyMismatch.mismatched ? (
                <div className="item-hid-mismatch-warning item-assignment-saved-hidkey-warning" role="status">
                  <strong>
                    Saved hidKey in category/shop staging does not match the current item hidKey.
                  </strong>
                  <span>
                    Affected: {savedHidKeyMismatch.entries.join("; ")}. Run{" "}
                    <strong>Save Item XML</strong> to update staging files with the current hidKey (
                    {effectiveHidKey}).
                  </span>
                </div>
              ) : null}

              <div className="item-assignment-actions">
                <button type="button" onClick={onOpenCategoryPicker} disabled={!canAssignLists}>
                  Select Weapon Category
                </button>
                <button type="button" onClick={onOpenGunShopPicker} disabled={!canAssignLists}>
                  Select GunShop
                </button>
              </div>

              {!canAssignLists ? (
                <p className="item-assignment-hint">
                  Load an item XML with a valid hidKey to prepare category and shop assignments.
                </p>
              ) : null}

              <div className="item-assignment-summary">
                <h3>Prepared working copies</h3>
                {assignmentState.category ? (
                  <div className={`item-assignment-summary-row ${assignmentState.category.status}`}>
                    <span>Weapon Category</span>
                    <strong>{assignmentState.category.fileName}</strong>
                    <em>
                      {assignmentState.category.status === "already_present"
                        ? "Already present"
                        : `Position ${assignmentState.category.insertIndex + 1}`}
                    </em>
                    <span className="item-assignment-working-path" title={assignmentState.category.workingPath}>
                      {assignmentState.category.workingPath}
                    </span>
                  </div>
                ) : (
                  <div className="item-assignment-summary-empty">No weapon category prepared yet</div>
                )}

                {assignmentState.shops.length > 0 ? (
                  assignmentState.shops.map((shop) => (
                    <div key={shop.templateId} className={`item-assignment-summary-row ${shop.status}`}>
                      <span>GunShop</span>
                      <strong>{shop.fileName}</strong>
                      <em>
                        {shop.status === "already_present"
                          ? "Already present"
                          : `Position ${shop.insertIndex + 1}`}
                      </em>
                      <span className="item-assignment-working-path" title={shop.workingPath}>
                        {shop.workingPath}
                      </span>
                    </div>
                  ))
                ) : (
                  <div className="item-assignment-summary-empty">No GunShops prepared yet</div>
                )}
              </div>
            </section>

            <p className="item-inspector-hint">
              Edit XML variables in the inspector on the right. Changes appear in the item diff below.
            </p>
          </div>
        )}
      </div>

      {isItemPackPickerOpen ? (
        <div className="template-modal-backdrop" role="presentation">
          <div
            className="pack-modal item-pack-modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="item-pack-modal-title"
          >
            <div className="template-modal-header">
              <div>
                <h2 id="item-pack-modal-title">Pack Item Libs</h2>
                <span>items.lib.xml, iteminventorylists.lib.xml, shopsettings.lib.xml</span>
              </div>
              <button onClick={onCloseItemPackPicker} disabled={isItemPacking}>
                Close
              </button>
            </div>

            {hasOpenItemPatches ? (
              <div className="template-status error">
                Open item or assignment patches — run Save Item XML first.
              </div>
            ) : null}

            {itemPackLocalizationHint ? (
              <div
                className={`template-status ${
                  canPackItem && itemPackLocalizationHint.includes("require") ? "error" : "ok"
                }`}
              >
                {itemPackLocalizationHint}
              </div>
            ) : null}

            <div className="item-pack-item-selection">
              <h2>Item XML for pack</h2>
              <span>Exactly one workspace item XML is overlaid on the original `items/` folder.</span>
              <div className="pack-file-list">
                {itemWorkspaceFiles.length === 0 ? (
                  <div className="template-empty">No item XML files in workspace</div>
                ) : (
                  itemWorkspaceFiles.map((file) => (
                    <label
                      key={file.id}
                      className={
                        itemPackSelectedFilePath === file.path
                          ? "pack-file-row selected"
                          : "pack-file-row"
                      }
                    >
                      <input
                        type="radio"
                        name="item-pack-file"
                        checked={itemPackSelectedFilePath === file.path}
                        onChange={() => onSelectItemPackFile(file.path)}
                        disabled={isItemPacking}
                      />
                      <span>{file.name}</span>
                      <strong>{file.kind}</strong>
                      <em>{file.path}</em>
                    </label>
                  ))
                )}
              </div>
            </div>

            <div className="pack-modal-body item-pack-modal-body">
              <div className="item-pack-validation-panel">
                <h2>Original source validation</h2>
                {isValidatingItemPackSources ? (
                  <div className="template-empty">Validating original sources...</div>
                ) : !itemPackValidation ? (
                  <div className="template-empty">
                    Item Original Game Folder is not set in Settings or has not been validated yet.
                    Configure the unpacked original game folder in Settings.
                  </div>
                ) : (
                  <>
                    <div
                      className={`template-status ${itemPackValidation.ready ? "ok" : "error"}`}
                    >
                      {itemPackValidation.ready
                        ? "All original sources complete — packing allowed."
                        : "Original sources incomplete — packing blocked."}
                    </div>
                    <ItemLibValidationSection
                      title="Items"
                      folderName="items"
                      section={itemPackValidation.items}
                    />
                    <ItemLibValidationSection
                      title="Item Inventory Lists"
                      folderName="iteminventorylists"
                      section={itemPackValidation.iteminventorylists}
                    />
                    <ItemLibValidationSection
                      title="Shop Settings"
                      folderName="shopsettings"
                      section={itemPackValidation.shopsettings}
                    />
                  </>
                )}
              </div>

              <div className="pack-report-panel">
                <h2>Pack Report</h2>
                {itemPackStatus ? (
                  <div className={`template-status ${itemPackStatus.status}`}>
                    {itemPackStatus.message}
                  </div>
                ) : null}
                {itemPackReport ? (
                  <div className="pack-report-content">
                    <div className="pack-report-meta">
                      <span>Overall exit code {itemPackReport.exit_code}</span>
                      <span className={packOverallSuccess ? "ok" : "error"}>
                        Status {packOverallSuccess ? "ok" : "error"}
                      </span>
                      <span>Temp Folder {itemPackReport.temp_folder}</span>
                      <span>Output Folder {itemPackReport.output_folder}</span>
                      {itemPackReport.output_files.length > 0 ? (
                        <span>Overall output {itemPackReport.output_files.join(", ")}</span>
                      ) : null}
                    </div>
                    {itemPackReport.lib_steps.map((step) => (
                      <ItemLibPackReportSection key={step.lib_file_name} step={step} />
                    ))}
                    {itemPackReport.localization_merge_step ? (
                      <ItemLocalizationMergeReportSection
                        step={itemPackReport.localization_merge_step}
                      />
                    ) : null}
                    {itemPackReport.localization_pack_step ? (
                      <ItemLocalizationPackReportSection
                        step={itemPackReport.localization_pack_step}
                      />
                    ) : null}
                  </div>
                ) : (
                  <div className="template-empty">
                    Pack report appears here after the external Gibbed tool starts.
                  </div>
                )}
              </div>
            </div>

            <div className="template-modal-footer">
              <button onClick={onCloseItemPackPicker} disabled={isItemPacking}>
                Cancel
              </button>
              <button
                onClick={onPackItemLibraries}
                disabled={!canPackItem || isItemPacking || isValidatingItemPackSources}
              >
                {isItemPacking ? "Packing..." : "Pack Item Libs"}
              </button>
            </div>
          </div>
        </div>
      ) : null}

      {isItemTemplatePickerOpen ? (
        <div className="template-modal-backdrop" role="presentation">
          <div
            className="template-modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="item-template-modal-title"
          >
            <div className="template-modal-header">
              <div>
                <h2 id="item-template-modal-title">Item Template Import</h2>
                <span>
                  {visibleTemplates.length} of {itemTemplates.length} template(s)
                </span>
              </div>
              <button onClick={onCloseItemTemplatePicker} disabled={isImportingTemplate}>
                Close
              </button>
            </div>

            <input
              className="template-search-input"
              placeholder="Search templates by name, file or group"
              value={templateSearch}
              onChange={(event) => setTemplateSearch(event.target.value)}
              disabled={isImportingTemplate}
            />

            <div className="template-modal-body">
              <div className="template-result-list">
                {visibleTemplates.length === 0 ? (
                  <div className="template-empty">{templateListEmptyMessage}</div>
                ) : (
                  visibleTemplates.map((template) => (
                    <button
                      key={template.id}
                      className={
                        template.id === selectedItemTemplateId
                          ? "template-result selected"
                          : "template-result"
                      }
                      onClick={() => onSelectItemTemplate(template.id)}
                      disabled={isImportingTemplate}
                    >
                      <span>{template.name}</span>
                      <strong>{template.file_name}</strong>
                      <em>{template.group}</em>
                    </button>
                  ))
                )}
              </div>

              <div className="template-selection-panel">
                <h2>Selected</h2>
                {selectedTemplate ? (
                  <div className="template-selection">
                    <span>{selectedTemplate.name}</span>
                    <strong>{selectedTemplate.file_name}</strong>
                    <em>{selectedTemplate.group}</em>
                  </div>
                ) : (
                  <div className="template-empty">Select an item template to import</div>
                )}
                {itemTemplateImportStatus ? (
                  <div className={`template-status ${itemTemplateImportStatus.status}`}>
                    {itemTemplateImportStatus.message}
                  </div>
                ) : null}
              </div>
            </div>

            <div className="template-modal-footer">
              {!workspaceRoot ? (
                <span className="template-footer-hint">
                  Import requires an open workspace.
                </span>
              ) : null}
              <button onClick={onCloseItemTemplatePicker} disabled={isImportingTemplate}>
                Cancel
              </button>
              <button
                onClick={onImportItemTemplate}
                disabled={!selectedItemTemplateId || isImportingTemplate || isLoadingTemplateCatalog}
              >
                {isImportingTemplate ? "Importing..." : "Import Template"}
              </button>
            </div>
          </div>
        </div>
      ) : null}
    </section>
  );
}
