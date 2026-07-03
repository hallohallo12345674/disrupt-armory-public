import { useMemo, useState } from "react";
import { getFieldDisplayValue } from "../patches";
import type { TextPatch, WorkspaceFile, XmlDocumentIndex, XmlField } from "../types";
import {
  buildItemRelevantFieldRows,
  displayKind,
  findItemArchetypeFields,
  findItemWeaponParamField,
  ITEM_RELEVANT_FIELD_NAMES,
  nonCurveFields,
} from "../viewModel";

const itemRelevantFieldNames = new Set<string>(ITEM_RELEVANT_FIELD_NAMES);

interface ItemPropertyInspectorProps {
  selectedFile: WorkspaceFile | null;
  document: XmlDocumentIndex | null;
  patches: Map<string, TextPatch>;
  isLoadingIndex: boolean;
  indexError: string | null;
  onFieldChange: (field: XmlField, newValue: string) => void;
  onFieldCommit: (field: XmlField, newValue: string) => void;
  onGenerateArchetypeUuid: () => void;
  onLinkWeaponParam: () => void;
  linkedWeaponParamFileName: string | null;
}

export function ItemPropertyInspector({
  selectedFile,
  document,
  patches,
  isLoadingIndex,
  indexError,
  onFieldChange,
  onFieldCommit,
  onGenerateArchetypeUuid,
  onLinkWeaponParam,
  linkedWeaponParamFileName,
}: ItemPropertyInspectorProps) {
  const [filterText, setFilterText] = useState("");
  const filePath = selectedFile?.path ?? "";

  const missingFields = useMemo(() => {
    if (!document) {
      return [];
    }
    return buildItemRelevantFieldRows(document.fields).filter((row) => row.status === "missing");
  }, [document]);

  const xmlFields = useMemo(() => (document ? nonCurveFields(document.fields) : []), [document]);
  const xmlFieldCount = xmlFields.length;
  const archetypeHashField = useMemo(
    () => (document ? findItemArchetypeFields(document.fields).hashField : null),
    [document],
  );
  const weaponParamField = useMemo(
    () => (document ? findItemWeaponParamField(document.fields) : null),
    [document],
  );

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

  function fieldCommitHandlers(field: XmlField) {
    return {
      onBlur: (event: React.FocusEvent<HTMLInputElement>) =>
        onFieldCommit(field, event.target.value),
      onKeyDown: (event: React.KeyboardEvent<HTMLInputElement>) => {
        if (event.key === "Enter") {
          event.currentTarget.blur();
        }
      },
    };
  }

  if (!selectedFile) {
    return (
      <div className="item-inspector-placeholder">
        <strong>Item XML Tool</strong>
        <p>No item data loaded yet</p>
        <span>Select an item XML in the Project Explorer.</span>
      </div>
    );
  }

  if (isLoadingIndex) {
    return <div className="empty">Loading item XML index...</div>;
  }

  if (indexError) {
    return <div className="empty">{indexError}</div>;
  }

  return (
    <div className="property-inspector item-property-inspector">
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
          <strong>
            {selectedFile.text_hid_name ??
              document?.fields.find((f) => f.name === "text_hidName")?.value ??
              "-"}
          </strong>
        </div>
        <div>
          <span>hidName</span>
          <strong>
            {selectedFile.hid_name ?? document?.fields.find((f) => f.name === "hidName")?.value ?? "-"}
          </strong>
        </div>
        <div>
          <span>hidKey</span>
          <strong>
            {selectedFile.hid_key ?? document?.fields.find((f) => f.name === "hidKey")?.value ?? "-"}
          </strong>
        </div>
        <div>
          <span>Fields</span>
          <strong>{document ? xmlFieldCount : selectedFile.field_count}</strong>
        </div>
      </div>

      {missingFields.length > 0 ? (
        <div className="item-field-warnings">
          <h3>Missing relevant fields</h3>
          <ul>
            {missingFields.map((row) => (
              <li key={row.name} className="item-field-warning">
                Field <strong>{row.name}</strong> not found
              </li>
            ))}
          </ul>
        </div>
      ) : document ? (
        <div className="item-field-warnings item-field-warnings-ok">
          All relevant item fields were found.
        </div>
      ) : null}

      {document && (
        <>
          <div className="field-list-header">
            <h3>XML Fields</h3>
          </div>

          <input
            className="filter-input inspector-filter-input"
            placeholder="Filter variables"
            value={filterText}
            onChange={(event) => setFilterText(event.target.value)}
            spellCheck={false}
          />

          <div className="field-list">
            {visibleFields.length === 0 ? (
              <div className="empty">No variables match search</div>
            ) : (
              visibleFields.map((field) => {
                const displayValue = getFieldDisplayValue(patches, field, filePath);
                const isPatched = displayValue !== field.value;
                const isRelevant = itemRelevantFieldNames.has(field.name);

                return (
                  <div
                    key={`${field.path}:${field.value_start}`}
                    className={isPatched ? "field-row patched" : "field-row"}
                  >
                    <div className="field-meta">
                      <span
                        className={isRelevant ? "field-path item-relevant-field" : "field-path"}
                        title={field.path}
                      >
                        {field.path}
                      </span>
                      <span className="field-type">{field.field_type}</span>
                      <span className="field-span">
                        {field.value_start}..{field.value_end}
                      </span>
                    </div>
                    {field.name === "text_archItemArchetype" ? (
                      <div className="item-archetype-field-row">
                        <input
                          className="field-input"
                          value={displayValue}
                          onChange={(event) => onFieldChange(field, event.target.value)}
                          {...fieldCommitHandlers(field)}
                          spellCheck={false}
                        />
                        <button
                          type="button"
                          onClick={onGenerateArchetypeUuid}
                          disabled={!archetypeHashField}
                        >
                          Generate Archetype UUID
                        </button>
                      </div>
                    ) : field.name === "weaponWeaponParam" ? (
                      <div className="item-weapon-param-field-row">
                        <input
                          className="field-input"
                          value={displayValue}
                          onChange={(event) => onFieldChange(field, event.target.value)}
                          {...fieldCommitHandlers(field)}
                          spellCheck={false}
                        />
                        <button
                          type="button"
                          onClick={onLinkWeaponParam}
                          disabled={!document || !weaponParamField}
                        >
                          Select Weapon Parameter XML
                        </button>
                      </div>
                    ) : (
                      <input
                        className="field-input"
                        value={displayValue}
                        onChange={(event) => onFieldChange(field, event.target.value)}
                        {...fieldCommitHandlers(field)}
                        spellCheck={false}
                      />
                    )}
                    {field.name === "text_archItemArchetype" && !archetypeHashField ? (
                      <span className="item-archetype-field-hint">
                        archItemArchetype (BinHex) is missing — patches are not possible.
                      </span>
                    ) : null}
                    {field.name === "weaponWeaponParam" && linkedWeaponParamFileName ? (
                      <span className="item-weapon-param-field-hint">
                        Linked to: {linkedWeaponParamFileName}
                      </span>
                    ) : null}
                    {field.name === "weaponWeaponParam" && !weaponParamField ? (
                      <span className="item-weapon-param-field-hint">
                        weaponWeaponParam is missing — linking is not possible.
                      </span>
                    ) : null}
                  </div>
                );
              })
            )}
          </div>
        </>
      )}
    </div>
  );
}
