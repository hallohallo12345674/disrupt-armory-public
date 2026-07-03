import { useMemo, useState } from "react";
import type { TextPatch, WorkspaceFile, XmlDocumentIndex, XmlField } from "../types";
import { getFieldDisplayValue } from "../patches";
import { displayKind, nonCurveFields } from "../viewModel";

interface PropertyInspectorProps {
  selectedFile: WorkspaceFile | null;
  document: XmlDocumentIndex | null;
  patches: Map<string, TextPatch>;
  isLoadingIndex: boolean;
  indexError: string | null;
  onFieldChange: (field: XmlField, newValue: string) => void;
  onFieldCommit: (field: XmlField, newValue: string) => void;
}

export function PropertyInspector({
  selectedFile,
  document,
  patches,
  isLoadingIndex,
  indexError,
  onFieldChange,
  onFieldCommit,
}: PropertyInspectorProps) {
  const [filterText, setFilterText] = useState("");
  const filePath = document?.path ?? selectedFile?.path ?? "";
  const xmlFields = useMemo(() => (document ? nonCurveFields(document.fields) : []), [document]);
  const visibleFields = useMemo(() => {
    const query = filterText.trim().toLowerCase();
    if (!query) {
      return xmlFields;
    }

    return xmlFields.filter((field) => {
      const displayValue = filePath ? getFieldDisplayValue(patches, field, filePath) : field.value;

      return [field.name, field.path, field.field_type, displayValue].some((value) =>
        value.toLowerCase().includes(query),
      );
    });
  }, [filePath, patches, xmlFields, filterText]);

  if (!selectedFile) {
    return <div className="empty">Select an XML file or weapon node</div>;
  }

  return (
    <div className="property-inspector">
      <div className="property-list property-summary">
        <div>
          <span>Name</span>
          <strong title={selectedFile.name}>{selectedFile.name}</strong>
        </div>
        <div>
          <span>Type</span>
          <strong>{displayKind(selectedFile.kind)}</strong>
        </div>
        <div>
          <span>Path</span>
          <strong title={selectedFile.path}>{selectedFile.path}</strong>
        </div>
        <div>
          <span>text_hidName</span>
          <strong>{selectedFile.text_hid_name ?? "-"}</strong>
        </div>
        <div>
          <span>hidName</span>
          <strong>{selectedFile.hid_name ?? "-"}</strong>
        </div>
        <div>
          <span>hidKey</span>
          <strong>{selectedFile.hid_key ?? "-"}</strong>
        </div>
        <div>
          <span>Fields</span>
          <strong>{document ? xmlFields.length : selectedFile.field_count}</strong>
        </div>
        <div>
          <span>Curves</span>
          <strong>{document?.curves.length ?? selectedFile.curve_count}</strong>
        </div>
        <div>
          <span>BinHex/Hash</span>
          <strong>{document?.hashes.length ?? selectedFile.hash_count}</strong>
        </div>
      </div>

      <div className="field-list-header">
        <h3>XML Fields</h3>
        {isLoadingIndex && <span className="field-list-status">Loading…</span>}
      </div>

      {indexError && <div className="field-list-error">{indexError}</div>}

      {!isLoadingIndex && !indexError && document && (
        <input
          className="filter-input inspector-filter-input"
          placeholder="Filter variables"
          value={filterText}
          onChange={(event) => setFilterText(event.target.value)}
          spellCheck={false}
        />
      )}

      {!isLoadingIndex && !indexError && document && (
        <div className="field-list">
          {visibleFields.length === 0 ? (
            <div className="empty">No variables match search</div>
          ) : (
            visibleFields.map((field) => {
              const displayValue = getFieldDisplayValue(patches, field, filePath);
              const isPatched = displayValue !== field.value;

              return (
                <div
                  key={`${field.path}:${field.value_start}`}
                  className={isPatched ? "field-row patched" : "field-row"}
                >
                  <div className="field-meta">
                    <span className="field-path" title={field.path}>
                      {field.path}
                    </span>
                    <span className="field-type">{field.field_type}</span>
                    <span className="field-span">
                      {field.value_start}..{field.value_end}
                    </span>
                  </div>
                  <input
                    className="field-input"
                    value={displayValue}
                    onChange={(event) => onFieldChange(field, event.target.value)}
                    onBlur={(event) => onFieldCommit(field, event.target.value)}
                    onKeyDown={(event) => {
                      if (event.key === "Enter") {
                        event.currentTarget.blur();
                      }
                    }}
                    spellCheck={false}
                  />
                </div>
              );
            })
          )}
        </div>
      )}
    </div>
  );
}
