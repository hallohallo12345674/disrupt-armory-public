import { useEffect, useMemo, useState } from "react";
import { getEntityAttributeValidationError } from "../entityHexFormat";
import { getEntityAttributeDisplayValue } from "../patches";
import type { EntityAttributeSpan, TextPatch, WorkspaceFile, XmlDocumentIndex } from "../types";
import {
  buildEntityAdditionalAttributeRows,
  buildEntityInspectorGroups,
  ENTITY_LINK_BUTTON_LABELS,
  filterEntityInspectorFieldRows,
  findEntityEntryByIndex,
  formatEntityAttribute,
  formatEntityReferenceDropdownLabel,
  getEntityEntries,
  isItemEntityLinkSource,
  isModelFileEntityLinkSource,
  isSpkFileEntityLinkSource,
  type EntityInspectorFieldRow,
  type EntityLinkSourceKind,
} from "../viewModel";

interface EntityPropertyInspectorProps {
  selectedFile: WorkspaceFile | null;
  document: XmlDocumentIndex | null;
  selectedEntityIndex: number | null;
  isLoadingIndex: boolean;
  indexError: string | null;
  entityPatches: Map<string, TextPatch>;
  filePath: string | null;
  entityLinkedItemFileName: string | null;
  entityLinkedWeaponParamFileName: string | null;
  entityLinkedModelFileName: string | null;
  entityLinkedSpkFileName: string | null;
  onSelectEntity: (entryIndex: number) => void;
  onAttributeCommit: (row: EntityInspectorFieldRow, span: EntityAttributeSpan, newValue: string) => void;
  onEntityLink: (
    linkSource: EntityLinkSourceKind,
    row: EntityInspectorFieldRow,
    span: EntityAttributeSpan,
  ) => void;
}

function EntityInspectorField({
  field,
  filePath,
  entityPatches,
  entityLinkedItemFileName,
  entityLinkedWeaponParamFileName,
  entityLinkedModelFileName,
  entityLinkedSpkFileName,
  onAttributeCommit,
  onEntityLink,
}: {
  field: EntityInspectorFieldRow;
  filePath: string;
  entityPatches: Map<string, TextPatch>;
  entityLinkedItemFileName: string | null;
  entityLinkedWeaponParamFileName: string | null;
  entityLinkedModelFileName: string | null;
  entityLinkedSpkFileName: string | null;
  onAttributeCommit: (row: EntityInspectorFieldRow, span: EntityAttributeSpan, newValue: string) => void;
  onEntityLink: (
    linkSource: EntityLinkSourceKind,
    row: EntityInspectorFieldRow,
    span: EntityAttributeSpan,
  ) => void;
}) {
  const span = field.span;
  const [draftValue, setDraftValue] = useState("");
  const [validationError, setValidationError] = useState<string | null>(null);

  const isMissing = field.validationKind === "missing" || !span;
  const displayValue = span ? getEntityAttributeDisplayValue(entityPatches, span, filePath) : "";
  const isPatched = span != null && displayValue !== span.value;
  const linkSource = field.linkSource;
  const linkButtonLabel = linkSource ? ENTITY_LINK_BUTTON_LABELS[linkSource] : null;
  const displayLabel = field.contextLabel ?? field.label;
  const linkedSourceFileName =
    linkSource && isItemEntityLinkSource(linkSource)
      ? entityLinkedItemFileName
      : linkSource && isModelFileEntityLinkSource(linkSource)
        ? entityLinkedModelFileName
        : linkSource && isSpkFileEntityLinkSource(linkSource)
          ? entityLinkedSpkFileName
          : linkSource
            ? entityLinkedWeaponParamFileName
            : null;
  const linkButtonText =
    linkSource && isSpkFileEntityLinkSource(linkSource) ? "Link SPK" : "Link";

  const fieldKey =
    span != null ? `${field.label}:${span.value_start}:${span.value_end}` : field.label;

  useEffect(() => {
    if (isMissing || !span) {
      setDraftValue("");
      setValidationError(null);
      return;
    }
    setDraftValue(displayValue);
    setValidationError(null);
  }, [displayValue, isMissing, span, fieldKey]);

  if (isMissing || !span) {
    return (
      <div className="entity-inspector-field entity-inspector-field-missing">
        <dt>{displayLabel}</dt>
        <dd>— (missing)</dd>
      </div>
    );
  }

  function commitValue(rawValue: string) {
    if (!span) {
      return;
    }
    const trimmed = rawValue.trim();
    const error =
      field.validationKind === "missing"
        ? null
        : getEntityAttributeValidationError(field.validationKind, trimmed);
    if (error) {
      setValidationError(error);
      setDraftValue(displayValue);
      return;
    }

    setValidationError(null);
    setDraftValue(trimmed);
    onAttributeCommit(field, span, trimmed);
  }

  const fieldClassName = [
    "entity-inspector-field",
    linkSource ? "entity-inspector-field-linkable" : "",
    isPatched ? "patched" : "",
    validationError ? "invalid" : "",
  ]
    .filter(Boolean)
    .join(" ");

  return (
    <div className={fieldClassName}>
      <dt>
        {displayLabel}
        {linkSource ? <span className="entity-inspector-linkable-badge">Linkable</span> : null}
      </dt>
      <dd>
        {field.hidNodeName ? (
          <div className="entity-file-model-meta">hidNodeName: {field.hidNodeName}</div>
        ) : null}
        {field.hidIndex != null && field.hidIndex.length > 0 ? (
          <div className="entity-file-model-meta">hidIndex: {field.hidIndex}</div>
        ) : null}
        {field.isAmbiguousGroup ? (
          <div className="entity-file-model-hint">
            Multiple distinct fileModel values for the same hidNodeName — each entry separately.
          </div>
        ) : null}
        {field.collapsedEntryCount != null && field.collapsedEntryCount > 1 ? (
          <div className="entity-file-model-hint">
            {field.collapsedEntryCount} entries with this hidNodeName found; showing the non-placeholder
            value.
          </div>
        ) : null}
        <div className="entity-inspector-field-row">
          <input
            className="entity-inspector-input"
            value={draftValue}
            onChange={(event) => {
              setDraftValue(event.target.value);
              if (validationError) {
                setValidationError(null);
              }
            }}
            onBlur={(event) => commitValue(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                event.currentTarget.blur();
              }
            }}
            spellCheck={false}
            aria-invalid={validationError ? true : undefined}
          />
          {linkSource && linkButtonLabel ? (
            <button
              type="button"
              className="entity-inspector-link-button"
              title={linkButtonLabel}
              onClick={() => onEntityLink(linkSource, field, span)}
            >
              {linkButtonText}
            </button>
          ) : null}
        </div>
        {linkedSourceFileName ? (
          <span className="entity-inspector-link-hint">Source: {linkedSourceFileName}</span>
        ) : null}
        {validationError ? (
          <span className="entity-inspector-field-error">{validationError}</span>
        ) : null}
      </dd>
    </div>
  );
}

function EntityInspectorGroup({
  title,
  fields,
  filePath,
  entityPatches,
  entityLinkedItemFileName,
  entityLinkedWeaponParamFileName,
  entityLinkedModelFileName,
  entityLinkedSpkFileName,
  onAttributeCommit,
  onEntityLink,
}: {
  title: string;
  fields: EntityInspectorFieldRow[];
  filePath: string;
  entityPatches: Map<string, TextPatch>;
  entityLinkedItemFileName: string | null;
  entityLinkedWeaponParamFileName: string | null;
  entityLinkedModelFileName: string | null;
  entityLinkedSpkFileName: string | null;
  onAttributeCommit: (row: EntityInspectorFieldRow, span: EntityAttributeSpan, newValue: string) => void;
  onEntityLink: (
    linkSource: EntityLinkSourceKind,
    row: EntityInspectorFieldRow,
    span: EntityAttributeSpan,
  ) => void;
}) {
  return (
    <section className="entity-inspector-group">
      <h3 className="entity-inspector-group-title">{title}</h3>
      <dl className="entity-inspector-fields">
        {fields.map((field) => {
          const spanKey =
            field.span != null
              ? `${field.label}:${field.span.value_start}:${field.span.value_end}`
              : field.label;
          return (
            <EntityInspectorField
              key={spanKey}
              field={field}
              filePath={filePath}
              entityPatches={entityPatches}
              entityLinkedItemFileName={entityLinkedItemFileName}
              entityLinkedWeaponParamFileName={entityLinkedWeaponParamFileName}
              entityLinkedModelFileName={entityLinkedModelFileName}
              entityLinkedSpkFileName={entityLinkedSpkFileName}
              onAttributeCommit={onAttributeCommit}
              onEntityLink={onEntityLink}
            />
          );
        })}
      </dl>
    </section>
  );
}

export function EntityPropertyInspector({
  selectedFile,
  document,
  selectedEntityIndex,
  isLoadingIndex,
  indexError,
  entityPatches,
  filePath,
  entityLinkedItemFileName,
  entityLinkedWeaponParamFileName,
  entityLinkedModelFileName,
  entityLinkedSpkFileName,
  onSelectEntity,
  onAttributeCommit,
  onEntityLink,
}: EntityPropertyInspectorProps) {
  const [filterText, setFilterText] = useState("");
  const [linkableOnly, setLinkableOnly] = useState(false);
  const entries = getEntityEntries(document);
  const selectedEntry = findEntityEntryByIndex(document, selectedEntityIndex);
  const resolvedFilePath = filePath ?? document?.path ?? "";
  const groups = useMemo(
    () => (selectedEntry ? buildEntityInspectorGroups(selectedEntry) : null),
    [selectedEntry],
  );
  const additionalRows = useMemo(
    () => (selectedEntry ? buildEntityAdditionalAttributeRows(selectedEntry) : []),
    [selectedEntry],
  );
  const displayValueForRow = useMemo(
    () => (row: EntityInspectorFieldRow) => {
      if (!row.span) {
        return "";
      }
      return getEntityAttributeDisplayValue(entityPatches, row.span, resolvedFilePath);
    },
    [entityPatches, resolvedFilePath],
  );
  const filterFields = useMemo(
    () => (fields: EntityInspectorFieldRow[]) =>
      filterEntityInspectorFieldRows(fields, filterText, linkableOnly, displayValueForRow),
    [filterText, linkableOnly, displayValueForRow],
  );
  const visibleIdentityFields = useMemo(
    () => (groups ? filterFields(groups.identity) : []),
    [groups, filterFields],
  );
  const visibleWeaponLinkFields = useMemo(
    () => (groups ? filterFields(groups.weaponLinks) : []),
    [groups, filterFields],
  );
  const visiblePickupLinkFields = useMemo(
    () => (groups ? filterFields(groups.pickupLinks) : []),
    [groups, filterFields],
  );
  const visibleResourceLinkFields = useMemo(
    () => (groups ? filterFields(groups.resourceLinks) : []),
    [groups, filterFields],
  );
  const visibleAdditionalRows = useMemo(
    () => filterFields(additionalRows),
    [additionalRows, filterFields],
  );
  const hasAnyVisibleFields =
    visibleIdentityFields.length > 0 ||
    visibleWeaponLinkFields.length > 0 ||
    visiblePickupLinkFields.length > 0 ||
    visibleResourceLinkFields.length > 0 ||
    visibleAdditionalRows.length > 0;
  const hasActiveFilter = filterText.trim().length > 0 || linkableOnly;

  useEffect(() => {
    setFilterText("");
  }, [selectedEntityIndex]);

  if (!selectedFile) {
    return (
      <div className="entity-inspector-placeholder">
        <strong>Entity Library Tool</strong>
        <p>No entity data loaded yet</p>
        <span>Select an Entity Library file in the Project Explorer.</span>
      </div>
    );
  }

  if (isLoadingIndex) {
    return <div className="empty">Loading entity library index...</div>;
  }

  if (indexError) {
    return (
      <div className="entity-inspector-placeholder entity-tool-error">
        <strong>Entity Library Tool</strong>
        <p>Load error</p>
        <span>{indexError}</span>
      </div>
    );
  }

  if (!document) {
    return (
      <div className="entity-inspector-placeholder">
        <strong>Entity Library Tool</strong>
        <p>No index loaded</p>
      </div>
    );
  }

  if (entries.length === 0) {
    return (
      <div className="entity-inspector-placeholder">
        <strong>Entity Library Tool</strong>
        <p>No EntityReferences in this file</p>
        <span>The loaded Entity Library is empty.</span>
      </div>
    );
  }

  if (selectedEntityIndex == null || !selectedEntry) {
    return (
      <div className="entity-inspector">
        <div className="entity-reference-select-row">
          <label className="entity-reference-select-label" htmlFor="entity-reference-select">
            Selected EntityReference:
          </label>
          <select
            id="entity-reference-select"
            className="entity-reference-select"
            value=""
            disabled
          >
            <option value="">No EntityReference selected</option>
          </select>
        </div>
        <div className="entity-inspector-placeholder">
          <p>No EntityReference selected</p>
          <span>Select an entry in the dropdown or in the entity list in the main panel.</span>
        </div>
      </div>
    );
  }

  return (
    <div className="entity-inspector" key={selectedEntry.entry_index}>
      <div className="entity-reference-select-row">
        <label className="entity-reference-select-label" htmlFor="entity-reference-select">
          Selected EntityReference:
        </label>
        <select
          id="entity-reference-select"
          className="entity-reference-select"
          value={String(selectedEntityIndex)}
          onChange={(event) => onSelectEntity(Number(event.target.value))}
        >
          {entries.map((entry) => (
            <option key={entry.entry_index} value={String(entry.entry_index)}>
              {formatEntityReferenceDropdownLabel(entry)}
            </option>
          ))}
        </select>
      </div>
      <div className="entity-inspector-header">
        <strong>{formatEntityAttribute(selectedEntry.entity_hid_name)}</strong>
        <span>EntityReference #{selectedEntry.entry_index + 1}</span>
      </div>
      <div className="entity-inspector-filters">
        <input
          className="filter-input inspector-filter-input entity-inspector-filter-search"
          placeholder="Filter attributes"
          value={filterText}
          onChange={(event) => setFilterText(event.target.value)}
          spellCheck={false}
        />
        <label className="entity-inspector-filter-row">
          <input
            type="checkbox"
            checked={linkableOnly}
            onChange={(event) => setLinkableOnly(event.target.checked)}
          />
          Show linkable fields only
        </label>
      </div>
      {!hasAnyVisibleFields && hasActiveFilter ? (
        <div className="empty">No fields match the search</div>
      ) : null}
      {visibleIdentityFields.length > 0 ? (
        <EntityInspectorGroup
          title="Identity"
          fields={visibleIdentityFields}
          filePath={resolvedFilePath}
          entityPatches={entityPatches}
          entityLinkedItemFileName={entityLinkedItemFileName}
          entityLinkedWeaponParamFileName={entityLinkedWeaponParamFileName}
          entityLinkedModelFileName={entityLinkedModelFileName}
          entityLinkedSpkFileName={entityLinkedSpkFileName}
          onAttributeCommit={onAttributeCommit}
          onEntityLink={onEntityLink}
        />
      ) : null}
      {visibleWeaponLinkFields.length > 0 ? (
        <EntityInspectorGroup
          title="Weapon Links"
          fields={visibleWeaponLinkFields}
          filePath={resolvedFilePath}
          entityPatches={entityPatches}
          entityLinkedItemFileName={entityLinkedItemFileName}
          entityLinkedWeaponParamFileName={entityLinkedWeaponParamFileName}
          entityLinkedModelFileName={entityLinkedModelFileName}
          entityLinkedSpkFileName={entityLinkedSpkFileName}
          onAttributeCommit={onAttributeCommit}
          onEntityLink={onEntityLink}
        />
      ) : null}
      {visiblePickupLinkFields.length > 0 ? (
        <EntityInspectorGroup
          title="Pickup Links"
          fields={visiblePickupLinkFields}
          filePath={resolvedFilePath}
          entityPatches={entityPatches}
          entityLinkedItemFileName={entityLinkedItemFileName}
          entityLinkedWeaponParamFileName={entityLinkedWeaponParamFileName}
          entityLinkedModelFileName={entityLinkedModelFileName}
          entityLinkedSpkFileName={entityLinkedSpkFileName}
          onAttributeCommit={onAttributeCommit}
          onEntityLink={onEntityLink}
        />
      ) : null}
      {visibleResourceLinkFields.length > 0 ? (
        <EntityInspectorGroup
          title="Resource Links"
          fields={visibleResourceLinkFields}
          filePath={resolvedFilePath}
          entityPatches={entityPatches}
          entityLinkedItemFileName={entityLinkedItemFileName}
          entityLinkedWeaponParamFileName={entityLinkedWeaponParamFileName}
          entityLinkedModelFileName={entityLinkedModelFileName}
          entityLinkedSpkFileName={entityLinkedSpkFileName}
          onAttributeCommit={onAttributeCommit}
          onEntityLink={onEntityLink}
        />
      ) : null}
      {additionalRows.length > 0 ? (
        <section className="entity-inspector-group entity-inspector-additional">
          <h3 className="entity-inspector-group-title">Additional Attributes</h3>
          {visibleAdditionalRows.length === 0 && hasActiveFilter ? (
            <div className="empty">No additional attributes match the search</div>
          ) : (
            <>
              <div className="entity-inspector-additional-count">
                {visibleAdditionalRows.length} of {additionalRows.length} attributes
              </div>
              <dl className="entity-inspector-fields">
                {visibleAdditionalRows.map((field) => {
                  const spanKey =
                    field.span != null
                      ? `${field.contextLabel ?? field.label}:${field.span.value_start}:${field.span.value_end}`
                      : field.contextLabel ?? field.label;
                  return (
                    <EntityInspectorField
                      key={spanKey}
                      field={field}
                      filePath={resolvedFilePath}
                      entityPatches={entityPatches}
                      entityLinkedItemFileName={entityLinkedItemFileName}
                      entityLinkedWeaponParamFileName={entityLinkedWeaponParamFileName}
                      entityLinkedModelFileName={entityLinkedModelFileName}
                      entityLinkedSpkFileName={entityLinkedSpkFileName}
                      onAttributeCommit={onAttributeCommit}
                      onEntityLink={onEntityLink}
                    />
                  );
                })}
              </dl>
            </>
          )}
        </section>
      ) : null}
      <p className="entity-inspector-hint">
        Changes appear in the Entity Diff. Save them with Save Entity Library XML. Link buttons read
        compact hex values from item or weapon parameter XML; fileModel links hash the game path from
        graphics\ via WD1-FNV32.
      </p>
    </div>
  );
}
