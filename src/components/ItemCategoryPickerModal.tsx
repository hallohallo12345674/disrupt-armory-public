import { useMemo, useState } from "react";
import type { ItemsItemEntrySummary, StagedListTemplateReport, TemplateEntry } from "../types";
import { formatInsertPositionLabel } from "../viewModel";

interface ItemCategoryPickerModalProps {
  isOpen: boolean;
  hidKey: string | null;
  templates: TemplateEntry[];
  selectedTemplateId: string;
  stagedReport: StagedListTemplateReport | null;
  insertIndex: number;
  isLoading: boolean;
  isConfirming: boolean;
  onSelectTemplate: (templateId: string) => void;
  onInsertIndexChange: (insertIndex: number) => void;
  onClose: () => void;
  onConfirm: () => void;
}

function buildPositionOptions(entries: ItemsItemEntrySummary[]): Array<{ index: number; label: string }> {
  const options = entries.map((entry, index) => ({
    index,
    label: formatInsertPositionLabel(entries, index),
  }));
  options.push({
    index: entries.length,
    label: "End of list",
  });
  return options;
}

export function ItemCategoryPickerModal({
  isOpen,
  hidKey,
  templates,
  selectedTemplateId,
  stagedReport,
  insertIndex,
  isLoading,
  isConfirming,
  onSelectTemplate,
  onInsertIndexChange,
  onClose,
  onConfirm,
}: ItemCategoryPickerModalProps) {
  const [search, setSearch] = useState("");

  const visibleTemplates = useMemo(() => {
    const query = search.trim().toLowerCase();
    if (!query) {
      return templates;
    }
    return templates.filter(
      (template) =>
        template.name.toLowerCase().includes(query) ||
        template.file_name.toLowerCase().includes(query),
    );
  }, [search, templates]);

  const positionOptions = stagedReport ? buildPositionOptions(stagedReport.entries) : [];

  if (!isOpen) {
    return null;
  }

  return (
    <div className="template-modal-backdrop" role="presentation">
      <div className="template-modal item-assignment-modal" role="dialog" aria-modal="true">
        <div className="template-modal-header">
          <div>
            <h2>Select Weapon Category</h2>
            <span>hidKey to insert: {hidKey ?? "—"}</span>
          </div>
          <button onClick={onClose} disabled={isConfirming}>
            Close
          </button>
        </div>

        <input
          className="template-search-input"
          placeholder="Search category file"
          value={search}
          onChange={(event) => setSearch(event.target.value)}
          disabled={isLoading || isConfirming}
        />

        <div className="template-modal-body item-assignment-modal-body">
          <div className="template-result-list">
            {visibleTemplates.length === 0 ? (
              <div className="template-empty">No category templates found</div>
            ) : (
              visibleTemplates.map((template) => (
                <button
                  key={template.id}
                  className={
                    template.id === selectedTemplateId ? "template-result selected" : "template-result"
                  }
                  onClick={() => onSelectTemplate(template.id)}
                  disabled={isLoading || isConfirming}
                >
                  <span>{template.name}</span>
                  <strong>{template.file_name}</strong>
                </button>
              ))
            )}
          </div>

          <div className="template-selection-panel item-assignment-detail-panel">
            <h2>itemsItem-Liste</h2>
            {isLoading ? (
              <div className="template-empty">Preparing working copy…</div>
            ) : stagedReport ? (
              <>
                <div className="item-assignment-meta">
                  <span>Working copy</span>
                  <strong title={stagedReport.working_path}>{stagedReport.file_name}</strong>
                  <em>{stagedReport.list_container}</em>
                </div>
                <div className="item-assignment-entry-list">
                  {stagedReport.entries.map((entry) => (
                    <div
                      key={`${entry.index}-${entry.value}`}
                      className={entry.is_terminator ? "item-assignment-entry terminator" : "item-assignment-entry"}
                    >
                      <span>#{entry.index + 1}</span>
                      <strong>{entry.value}</strong>
                      {entry.is_terminator ? <em>Terminator</em> : null}
                    </div>
                  ))}
                </div>
                <label className="item-assignment-position-field">
                  <span>Insert position</span>
                  <select
                    value={insertIndex}
                    onChange={(event) => onInsertIndexChange(Number(event.target.value))}
                    disabled={isConfirming}
                  >
                    {positionOptions.map((option) => (
                      <option key={option.index} value={option.index}>
                        {option.label}
                      </option>
                    ))}
                  </select>
                </label>
              </>
            ) : (
              <div className="template-empty">Select a weapon category</div>
            )}
          </div>
        </div>

        <div className="template-modal-footer">
          <button onClick={onClose} disabled={isConfirming}>
            Cancel
          </button>
          <button
            onClick={onConfirm}
            disabled={!selectedTemplateId || !stagedReport || !hidKey || isLoading || isConfirming}
          >
            {isConfirming ? "Preparing…" : "Prepare assignment"}
          </button>
        </div>
      </div>
    </div>
  );
}
