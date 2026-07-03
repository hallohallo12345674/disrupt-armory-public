import { useMemo, useState } from "react";
import type { EntityTemplateEntry } from "../types";
import { filterEntityTemplates, formatEntityTemplateRow } from "../viewModel";

interface EntityTemplatePickerModalProps {
  isOpen: boolean;
  workspaceRoot: string | null;
  entityLibraryPath: string | null;
  templates: EntityTemplateEntry[];
  selectedTemplateIds: string[];
  isLoading: boolean;
  loadError: string | null;
  isCreating: boolean;
  hasExistingWeaponsXml: boolean;
  onToggleTemplate: (templateId: string, selected: boolean) => void;
  onClose: () => void;
  onConfirm: () => void;
}

export function EntityTemplatePickerModal({
  isOpen,
  workspaceRoot,
  entityLibraryPath,
  templates,
  selectedTemplateIds,
  isLoading,
  loadError,
  isCreating,
  hasExistingWeaponsXml,
  onToggleTemplate,
  onClose,
  onConfirm,
}: EntityTemplatePickerModalProps) {
  const [search, setSearch] = useState("");

  const visibleTemplates = useMemo(
    () => filterEntityTemplates(templates, search),
    [search, templates],
  );

  const canCreate =
    workspaceRoot != null &&
    selectedTemplateIds.length > 0 &&
    !hasExistingWeaponsXml &&
    !isLoading &&
    !isCreating;

  const canAppend =
    workspaceRoot != null &&
    entityLibraryPath != null &&
    selectedTemplateIds.length > 0 &&
    hasExistingWeaponsXml &&
    !isLoading &&
    !isCreating;

  const canConfirm = canCreate || canAppend;

  const listEmptyMessage = (() => {
    if (isLoading) {
      return "Loading entity templates…";
    }
    if (loadError) {
      return loadError;
    }
    if (templates.length === 0) {
      return "Could not load entity template source.";
    }
    if (search.trim()) {
      return "No search results";
    }
    return "No entity templates available";
  })();

  const confirmLabel = (() => {
    if (isCreating) {
      return hasExistingWeaponsXml
        ? "Preparing insertion…"
        : "Creating workspace file…";
    }
    return hasExistingWeaponsXml
      ? "Add Templates"
      : "Create Workspace Weapons.xml";
  })();

  if (!isOpen) {
    return null;
  }

  return (
    <div className="template-modal-backdrop" role="presentation">
      <div
        className="template-modal entity-template-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="entity-template-modal-title"
      >
        <div className="template-modal-header">
          <div>
            <h2 id="entity-template-modal-title">Entity Templates</h2>
            <span>
              {visibleTemplates.length} of {templates.length} template(s) ·{" "}
              {selectedTemplateIds.length} selected
            </span>
          </div>
          <button type="button" onClick={onClose} disabled={isCreating}>
            Close
          </button>
        </div>

        {!workspaceRoot ? (
          <div className="entity-tool-banner entity-tool-banner-warning entity-template-modal-hint">
            Open a workspace first to create or extend <code>libraries/Weapons.xml</code>.
          </div>
        ) : null}

        {hasExistingWeaponsXml && !entityLibraryPath ? (
          <div className="entity-tool-banner entity-tool-banner-warning entity-template-modal-hint">
            Select <code>libraries/Weapons.xml</code> in the Project Explorer before adding
            templates.
          </div>
        ) : null}

        {hasExistingWeaponsXml && entityLibraryPath ? (
          <div className="entity-tool-banner entity-tool-banner-info entity-template-modal-hint">
            Selected templates will be prepared as changes to{" "}
            <code>libraries/Weapons.xml</code>. Nothing is saved directly.
          </div>
        ) : null}

        <input
          className="template-search-input"
          placeholder="Search by hidName, UID, disEntityId, or prefix"
          value={search}
          onChange={(event) => setSearch(event.target.value)}
          disabled={isLoading || isCreating}
        />

        <div className="template-modal-body entity-template-modal-body">
          {visibleTemplates.length === 0 ? (
            <div className={`template-empty${loadError ? " entity-template-error" : ""}`}>
              {listEmptyMessage}
            </div>
          ) : (
            visibleTemplates.map((template) => {
              const isSelected = selectedTemplateIds.includes(template.template_id);
              const row = formatEntityTemplateRow(template);

              return (
                <label
                  key={template.template_id}
                  className={isSelected ? "entity-template-row selected" : "entity-template-row"}
                >
                  <input
                    type="checkbox"
                    checked={isSelected}
                    onChange={(event) =>
                      onToggleTemplate(template.template_id, event.target.checked)
                    }
                    disabled={isLoading || isCreating}
                  />
                  <span className="entity-template-row-content">
                    <strong>{row.primary}</strong>
                    <span>UID {row.uid}</span>
                    <span>disEntityId {row.disEntityId}</span>
                    {row.prefix ? <em>Prefix {row.prefix}</em> : null}
                    {row.weaponWeaponPlayer ? (
                      <span>weaponWeaponPlayer {row.weaponWeaponPlayer}</span>
                    ) : null}
                    {row.interactionItem ? (
                      <span>Interaction item {row.interactionItem}</span>
                    ) : null}
                  </span>
                </label>
              );
            })
          )}
        </div>

        <div className="template-modal-footer">
          <button type="button" onClick={onClose} disabled={isCreating}>
            Cancel
          </button>
          <button type="button" onClick={onConfirm} disabled={!canConfirm}>
            {confirmLabel}
          </button>
        </div>
      </div>
    </div>
  );
}
