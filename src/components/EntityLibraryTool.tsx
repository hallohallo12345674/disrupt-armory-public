import type {
  EntityPackReport,
  EntityPackStep,
  EntityTemplateEntry,
  ValidationEntry,
  WorkspaceFile,
  XmlDocumentIndex,
} from "../types";
import {
  buildDeploadPackFileName,
  deploadNamePrefixHasSpaces,
  formatEntityAttribute,
  getEntityEntries,
  normalizeDeploadNamePrefix,
  validateDeploadNamePrefix,
} from "../viewModel";
import { EntityTemplatePickerModal } from "./EntityTemplatePickerModal";

interface EntityLibraryToolProps {
  workspaceRoot: string | null;
  hasEntityFiles: boolean;
  hasExistingWeaponsXml: boolean;
  entityLibraryPath: string | null;
  selectedFile: WorkspaceFile | null;
  document: XmlDocumentIndex | null;
  selectedEntityIndex: number | null;
  isLoadingIndex: boolean;
  indexError: string | null;
  entityTemplates: EntityTemplateEntry[];
  selectedEntityTemplateIds: string[];
  isEntityTemplatePickerOpen: boolean;
  isLoadingEntityTemplates: boolean;
  entityTemplateLoadError: string | null;
  isCreatingEntityLibrary: boolean;
  onSelectEntity: (entryIndex: number) => void;
  onOpenEntityTemplatePicker: () => void;
  onCloseEntityTemplatePicker: () => void;
  onConfirmEntityTemplateSelection: () => void;
  onToggleEntityTemplate: (templateId: string, selected: boolean) => void;
  isSaving: boolean;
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
}

function EntityPackStepSection({ step }: { step: EntityPackStep }) {
  return (
    <div className="pack-report-step">
      <h3>{step.step_name}</h3>
      <div className="pack-report-meta">
        {step.depload_source_file ? (
          <span>Depload source {step.depload_source_file}</span>
        ) : null}
        {step.depload_pack_file_name ? (
          <span>Depload pack name {step.depload_pack_file_name}</span>
        ) : null}
        <span>Tool {step.tool_path}</span>
        <span>Input {step.input_file}</span>
        <span>Working Dir {step.working_directory}</span>
        <span>Exit-Code {step.exit_code}</span>
        {step.output_files.length > 0 ? (
          <span>Detected outputs {step.output_files.join(", ")}</span>
        ) : null}
        {step.copied_output_files.length > 0 ? (
          <span>Copied outputs {step.copied_output_files.join(", ")}</span>
        ) : null}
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

export function EntityLibraryTool({
  workspaceRoot,
  hasEntityFiles,
  hasExistingWeaponsXml,
  entityLibraryPath,
  selectedFile,
  document,
  selectedEntityIndex,
  isLoadingIndex,
  indexError,
  entityTemplates,
  selectedEntityTemplateIds,
  isEntityTemplatePickerOpen,
  isLoadingEntityTemplates,
  entityTemplateLoadError,
  isCreatingEntityLibrary,
  onSelectEntity,
  onOpenEntityTemplatePicker,
  onCloseEntityTemplatePicker,
  onConfirmEntityTemplateSelection,
  onToggleEntityTemplate,
  isSaving,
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
}: EntityLibraryToolProps) {
  const entries = getEntityEntries(document);
  const entityCount = document?.entity_library_index?.entity_count ?? 0;
  const packButtonTitle = canPackEntity
    ? "Pack Entity Library and Depload from the workspace."
    : entityPackValidationMessage ?? "Entity pack is not available right now.";
  const normalizedDeploadPrefix = normalizeDeploadNamePrefix(entityDeploadNamePrefix);
  const deploadPrefixValidation = normalizedDeploadPrefix.prefix
    ? validateDeploadNamePrefix(normalizedDeploadPrefix.prefix)
    : { ok: false, errors: normalizedDeploadPrefix.error ? [normalizedDeploadPrefix.error] : [] };
  const deploadPackPreview =
    normalizedDeploadPrefix.prefix && deploadPrefixValidation.ok
      ? buildDeploadPackFileName(normalizedDeploadPrefix.prefix)
      : null;
  const deploadPrefixSpaceWarning =
    normalizedDeploadPrefix.prefix && deploadNamePrefixHasSpaces(normalizedDeploadPrefix.prefix)
      ? "Note: The prefix contains spaces."
      : null;

  return (
    <section className="main-panel">
      <div className="panel-header">
        <div>
          <h1>Entity Library Tool</h1>
          <span>View Entity Library XML and EntityReference entries</span>
        </div>
        <div className="toolbar-cluster entity-tool-toolbar">
          <button type="button" onClick={onOpenEntityTemplatePicker}>
            Entity Templates
          </button>
          <button
            type="button"
            onClick={onOpenEntityPackModal}
            disabled={!workspaceRoot || isEntityPacking}
            title={packButtonTitle}
          >
            Pack Entity Library
          </button>
          <button
            type="button"
            onClick={onSaveEntityLibraryXml}
            disabled={isSaving || !canSaveEntity || !document}
            title={
              !canSaveEntity
                ? "No open entity patches to save."
                : "Write entity patches to the workspace Entity Library."
            }
          >
            {isSaving ? "Saving..." : "Save Entity Library XML"}
          </button>
        </div>
      </div>

      <div className="entity-tool-content">
        {entityTemplateLoadError ? (
          <div className="entity-tool-banner entity-tool-banner-error">
            {entityTemplateLoadError}
          </div>
        ) : null}

        {hasExistingWeaponsXml ? (
          <div className="entity-tool-banner entity-tool-banner-info">
            <code>libraries/Weapons.xml</code> already exists in the workspace. Add more entity
            templates via <strong>Entity Templates</strong> as prepared changes.
          </div>
        ) : null}

        {selectedEntityTemplateIds.length > 0 ? (
          <div className="entity-tool-banner entity-tool-banner-info">
            {selectedEntityTemplateIds.length} entity template(s) selected. Use the modal to{" "}
            {hasExistingWeaponsXml
              ? "add templates to the workspace Entity Library."
              : "create libraries/Weapons.xml."}
          </div>
        ) : null}

        {!workspaceRoot ? (
          <div className="entity-tool-placeholder">
            <strong>Entity Library Tool</strong>
            <p>No workspace loaded</p>
            <span>
              Open a project folder via Open Project first, or pick entity templates from the
              read-only template source.
            </span>
          </div>
        ) : !hasEntityFiles ? (
          <div className="entity-tool-placeholder">
            <strong>Entity Library Tool</strong>
            <p>No Entity Library files found in workspace</p>
            <span>
              Create <code>libraries/Weapons.xml</code> from entity templates, or add a file with root{" "}
              <code>&lt;EntityLibrary&gt;</code> manually.
            </span>
          </div>
        ) : !selectedFile ? (
          <div className="entity-tool-placeholder">
            <strong>Entity Library Tool</strong>
            <p>No Entity Library loaded yet</p>
            <span>Select an Entity Library file in the Project Explorer.</span>
          </div>
        ) : isLoadingIndex ? (
          <div className="entity-tool-placeholder">
            <strong>Entity Library Tool</strong>
            <p>Loading Entity Library…</p>
          </div>
        ) : indexError ? (
          <div className="entity-tool-placeholder entity-tool-error">
            <strong>Entity Library Tool</strong>
            <p>Load error</p>
            <span>{indexError}</span>
          </div>
        ) : (
          <div className="entity-tool-summary">
            <div className="entity-tool-meta">
              <div>
                <span className="entity-tool-meta-label">Loaded file</span>
                <strong>{selectedFile.name}</strong>
                <span className="entity-tool-meta-path">{document?.path ?? selectedFile.path}</span>
              </div>
              <div>
                <span className="entity-tool-meta-label">Entity count</span>
                <strong>{entityCount}</strong>
              </div>
            </div>

            {entries.length === 0 ? (
              <div className="entity-tool-placeholder entity-tool-empty-list">
                <p>No EntityReferences in this file</p>
                <span>The file has an empty <code>&lt;EntityLibrary&gt;</code> root.</span>
              </div>
            ) : (
              <div className="entity-list-panel">
                <h2>EntityReference entries</h2>
                <ul className="entity-list">
                  {entries.map((entry) => {
                    const isSelected = entry.entry_index === selectedEntityIndex;
                    return (
                      <li key={entry.entry_index}>
                        <button
                          type="button"
                          className={isSelected ? "entity-list-item selected" : "entity-list-item"}
                          onClick={() => onSelectEntity(entry.entry_index)}
                        >
                          <span className="entity-list-item-primary">
                            {formatEntityAttribute(entry.entity_hid_name)}
                          </span>
                          <span className="entity-list-item-meta">
                            UID {formatEntityAttribute(entry.uid)}
                          </span>
                          <span className="entity-list-item-meta">
                            disEntityId {formatEntityAttribute(entry.dis_entity_id)}
                          </span>
                        </button>
                      </li>
                    );
                  })}
                </ul>
              </div>
            )}
          </div>
        )}
      </div>

      {isEntityPackModalOpen ? (
        <div className="template-modal-backdrop" role="presentation">
          <div className="pack-modal" role="dialog" aria-modal="true" aria-labelledby="entity-pack-modal-title">
            <div className="template-modal-header">
              <div>
                <h2 id="entity-pack-modal-title">Pack Entity Library</h2>
                <span>Pack Entity Library and Depload from the workspace</span>
              </div>
              <button onClick={onCloseEntityPackModal} disabled={isEntityPacking}>
                Close
              </button>
            </div>

            <div className="pack-modal-body">
              <div className="entity-pack-prefix-row">
                <label>
                  <span>Depload file name / mod abbreviation</span>
                  <input
                    className="template-search-input"
                    value={entityDeploadNamePrefix}
                    onChange={(event) => onEntityDeploadNamePrefixChange(event.target.value)}
                    placeholder="e.g. G19"
                    disabled={isEntityPacking}
                  />
                </label>
                {deploadPackPreview ? (
                  <div className="template-status ok">Result: {deploadPackPreview}</div>
                ) : null}
                {!normalizedDeploadPrefix.ok && normalizedDeploadPrefix.error ? (
                  <div className="template-status error">{normalizedDeploadPrefix.error}</div>
                ) : null}
                {normalizedDeploadPrefix.ok && !deploadPrefixValidation.ok ? (
                  <div className="template-status error">
                    {deploadPrefixValidation.errors[0]}
                  </div>
                ) : null}
                {deploadPrefixSpaceWarning ? (
                  <div className="template-status warning">{deploadPrefixSpaceWarning}</div>
                ) : null}
              </div>
              <div className="pack-report-panel">
                <h2>Pack Report</h2>
                {entityPackStatus ? (
                  <div className={`template-status ${entityPackStatus.status}`}>
                    {entityPackStatus.message}
                  </div>
                ) : null}
                {!canPackEntity && entityPackValidationMessage ? (
                  <div className="template-status error">{entityPackValidationMessage}</div>
                ) : null}
                {entityPackReport ? (
                  <div className="pack-report-content">
                    <div className="pack-report-meta">
                      <span>Status {entityPackReport.overall_status}</span>
                      <span>Overall exit code {entityPackReport.exit_code}</span>
                      <span>Temp Folder {entityPackReport.temp_folder}</span>
                      <span>Output Folder {entityPackReport.output_folder}</span>
                      {entityPackReport.output_files.length > 0 ? (
                        <span>Overall output {entityPackReport.output_files.join(", ")}</span>
                      ) : null}
                    </div>
                    {entityPackReport.entity_library_step ? (
                      <EntityPackStepSection step={entityPackReport.entity_library_step} />
                    ) : null}
                    {entityPackReport.depload_step ? (
                      <EntityPackStepSection step={entityPackReport.depload_step} />
                    ) : null}
                  </div>
                ) : (
                  <div className="template-empty">
                    Pack report appears here after the entity pack flow starts.
                  </div>
                )}
              </div>
            </div>

            <div className="template-modal-footer">
              <button onClick={onCloseEntityPackModal} disabled={isEntityPacking}>
                Cancel
              </button>
              <button onClick={onPackEntityLibrary} disabled={!canPackEntity || isEntityPacking}>
                {isEntityPacking ? "Packing..." : "Pack Entity Library"}
              </button>
            </div>
          </div>
        </div>
      ) : null}

      <EntityTemplatePickerModal
        isOpen={isEntityTemplatePickerOpen}
        workspaceRoot={workspaceRoot}
        templates={entityTemplates}
        selectedTemplateIds={selectedEntityTemplateIds}
        isLoading={isLoadingEntityTemplates}
        loadError={entityTemplateLoadError}
        isCreating={isCreatingEntityLibrary}
        hasExistingWeaponsXml={hasExistingWeaponsXml}
        entityLibraryPath={entityLibraryPath}
        onToggleTemplate={onToggleEntityTemplate}
        onClose={onCloseEntityTemplatePicker}
        onConfirm={onConfirmEntityTemplateSelection}
      />
    </section>
  );
}
