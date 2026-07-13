import { useEffect, useMemo, useState } from "react";
import { getSpkFieldDisplayValue } from "../patches";
import { getSpkFieldValidationError, normalizeSpkFieldCommitValue } from "../spkXmlFormat";
import type { SpkXmlFieldEntry, SpkXmlObjectFieldIndex, TextPatch, WorkspaceFile, XmlDocumentIndex } from "../types";
import {
  buildSpkInspectorGroups,
  filterSpkInspectorFieldRows,
  formatSpkObjectLabel,
  getSpkObjectFieldIndex,
  getSpkObjectSummaries,
} from "../viewModel";

interface SpkPropertyInspectorProps {
  selectedFile: WorkspaceFile | null;
  document: XmlDocumentIndex | null;
  selectedObjectIndex: number | null;
  isLoadingIndex: boolean;
  indexError: string | null;
  spkXmlPatches: Map<string, TextPatch>;
  onSelectObject: (objectIndex: number) => void;
  onFieldCommit: (field: SpkXmlFieldEntry, newValue: string) => void;
}

function SpkInspectorFieldRow({
  field,
  filePath,
  spkXmlPatches,
  onFieldCommit,
}: {
  field: SpkXmlFieldEntry;
  filePath: string;
  spkXmlPatches: Map<string, TextPatch>;
  onFieldCommit: (field: SpkXmlFieldEntry, newValue: string) => void;
}) {
  const isEditable = field.editability === "editable";
  const displayValue = getSpkFieldDisplayValue(spkXmlPatches, field, filePath);
  const isPatched = displayValue !== field.value;
  const [draftValue, setDraftValue] = useState(displayValue);
  const [validationError, setValidationError] = useState<string | null>(null);

  useEffect(() => {
    setDraftValue(displayValue);
    setValidationError(null);
  }, [displayValue, field.field_path]);

  const editabilityClass =
    field.editability === "editable"
      ? "spk-inspector-field-editable"
      : field.editability === "locked"
        ? "spk-inspector-field-locked"
        : "spk-inspector-field-readonly";

  function commitDraft() {
    if (!isEditable) {
      return;
    }
    const normalized = normalizeSpkFieldCommitValue(field.validation_kind, draftValue);
    const error = getSpkFieldValidationError(field.validation_kind, normalized);
    if (error) {
      setValidationError(error);
      return;
    }
    setValidationError(null);
    onFieldCommit(field, normalized);
  }

  return (
    <div className={`spk-inspector-field ${editabilityClass}${isPatched ? " spk-inspector-field-patched" : ""}`}>
      <dt>
        {field.field_name}
        {field.is_linkable ? <span className="spk-inspector-badge">Linkable</span> : null}
        <span className="spk-inspector-editability">{field.editability}</span>
      </dt>
      <dd>
        {isEditable ? (
          <input
            className="spk-inspector-input"
            value={draftValue}
            onChange={(event) => {
              setDraftValue(event.target.value);
              setValidationError(null);
            }}
            onBlur={() => commitDraft()}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                event.currentTarget.blur();
              }
            }}
          />
        ) : (
          <code>{displayValue}</code>
        )}
        {field.field_path.endsWith(".Id.descriptor") ? (
          <span className="spk-inspector-field-hint">
            Changing this ID also updates the object ID and renames the SPK XML file after save.
          </span>
        ) : null}
        <span className="spk-inspector-field-meta">{field.validation_kind}</span>
      </dd>
      {validationError ? <span className="spk-inspector-validation-error">{validationError}</span> : null}
      <span className="spk-inspector-field-path">{field.field_path}</span>
    </div>
  );
}

export function SpkPropertyInspector({
  selectedFile,
  document,
  selectedObjectIndex,
  isLoadingIndex,
  indexError,
  spkXmlPatches,
  onSelectObject,
  onFieldCommit,
}: SpkPropertyInspectorProps) {
  const [searchQuery, setSearchQuery] = useState("");
  const [linkableOnly, setLinkableOnly] = useState(false);

  const objectSummaries = useMemo(() => getSpkObjectSummaries(document), [document]);
  const selectedObject: SpkXmlObjectFieldIndex | null = useMemo(
    () => getSpkObjectFieldIndex(document, selectedObjectIndex),
    [document, selectedObjectIndex],
  );

  const filteredGroups = useMemo(() => {
    if (!selectedObject) {
      return [];
    }
    return buildSpkInspectorGroups(
      filterSpkInspectorFieldRows(selectedObject.fields, searchQuery, linkableOnly),
    );
  }, [selectedObject, searchQuery, linkableOnly]);

  if (!selectedFile) {
    return (
      <div className="spk-inspector-placeholder">
        <strong>SPK XML Inspector</strong>
        <p>No SPK XML selected</p>
        <span>Select a *.spk.xml file in the explorer.</span>
      </div>
    );
  }

  if (isLoadingIndex) {
    return (
      <div className="spk-inspector-placeholder">
        <strong>SPK XML Inspector</strong>
        <p>Loading index…</p>
      </div>
    );
  }

  if (indexError) {
    return (
      <div className="spk-inspector-placeholder">
        <strong>SPK XML Inspector</strong>
        <p className="spk-inspector-error">{indexError}</p>
      </div>
    );
  }

  if (!document?.spk_xml_index) {
    return (
      <div className="spk-inspector-placeholder">
        <strong>SPK XML Inspector</strong>
        <p>No SPK index available</p>
      </div>
    );
  }

  const filePath = document.path;

  return (
    <div className="spk-property-inspector">
      <div className="spk-inspector-header">
        <div>
          <strong>{selectedFile.name}</strong>
          <span className="spk-inspector-subtitle">Editable writer-supported fields are marked editable</span>
        </div>
      </div>

      <label className="spk-inspector-select">
        <span>Selected object</span>
        <select
          value={selectedObjectIndex ?? ""}
          onChange={(event) => {
            const value = event.target.value;
            if (value !== "") {
              onSelectObject(Number.parseInt(value, 10));
            }
          }}
        >
          <option value="" disabled>
            Select object…
          </option>
          {objectSummaries.map((obj) => (
            <option key={obj.index} value={obj.index}>
              {formatSpkObjectLabel(obj)}
            </option>
          ))}
        </select>
      </label>

      <div className="spk-inspector-toolbar">
        <input
          type="search"
          placeholder="Search fields…"
          value={searchQuery}
          onChange={(event) => setSearchQuery(event.target.value)}
        />
        <label className="spk-inspector-checkbox">
          <input
            type="checkbox"
            checked={linkableOnly}
            onChange={(event) => setLinkableOnly(event.target.checked)}
          />
          Linkable only
        </label>
      </div>

      {!selectedObject ? (
        <div className="spk-inspector-placeholder spk-inspector-placeholder-inline">
          <p>Select an object to inspect fields.</p>
        </div>
      ) : filteredGroups.length === 0 ? (
        <div className="spk-inspector-placeholder spk-inspector-placeholder-inline">
          <p>No fields match the current filter.</p>
        </div>
      ) : (
        filteredGroups.map((group) => (
          <section key={group.name} className="spk-inspector-group">
            <h3>{group.name}</h3>
            <dl>
              {group.fields.map((field) => (
                <SpkInspectorFieldRow
                  key={field.field_path}
                  field={field}
                  filePath={filePath}
                  spkXmlPatches={spkXmlPatches}
                  onFieldCommit={onFieldCommit}
                />
              ))}
            </dl>
          </section>
        ))
      )}
    </div>
  );
}
