import { useMemo, useState } from "react";
import type { ItemsItemEntrySummary, StagedListTemplateReport, TemplateEntry } from "../types";
import { formatInsertPositionLabel } from "../viewModel";

export interface GunShopDraftSelection {
  templateId: string;
  stagedReport: StagedListTemplateReport;
  insertIndex: number;
}

interface ItemGunShopPickerModalProps {
  isOpen: boolean;
  hidKey: string | null;
  templates: TemplateEntry[];
  selectedTemplateIds: string[];
  drafts: Record<string, GunShopDraftSelection>;
  loadingTemplateId: string | null;
  isConfirming: boolean;
  onToggleTemplate: (templateId: string, selected: boolean) => void;
  onInsertIndexChange: (templateId: string, insertIndex: number) => void;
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

export function ItemGunShopPickerModal({
  isOpen,
  hidKey,
  templates,
  selectedTemplateIds,
  drafts,
  loadingTemplateId,
  isConfirming,
  onToggleTemplate,
  onInsertIndexChange,
  onClose,
  onConfirm,
}: ItemGunShopPickerModalProps) {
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

  if (!isOpen) {
    return null;
  }

  return (
    <div className="template-modal-backdrop" role="presentation">
      <div className="template-modal item-assignment-modal item-gunshop-modal" role="dialog" aria-modal="true">
        <div className="template-modal-header">
          <div>
            <h2>Select GunShop</h2>
            <span>hidKey to insert: {hidKey ?? "—"} · {selectedTemplateIds.length} shop(s) selected</span>
          </div>
          <button onClick={onClose} disabled={isConfirming}>
            Close
          </button>
        </div>

        <input
          className="template-search-input"
          placeholder="Search GunShop file"
          value={search}
          onChange={(event) => setSearch(event.target.value)}
          disabled={isConfirming}
        />

        <div className="template-modal-body item-gunshop-modal-body">
          {visibleTemplates.length === 0 ? (
            <div className="template-empty">No GunShop templates found</div>
          ) : (
            visibleTemplates.map((template) => {
              const isSelected = selectedTemplateIds.includes(template.id);
              const draft = drafts[template.id];
              const isLoading = loadingTemplateId === template.id;
              const positionOptions = draft ? buildPositionOptions(draft.stagedReport.entries) : [];

              return (
                <div key={template.id} className={isSelected ? "item-gunshop-row selected" : "item-gunshop-row"}>
                  <label className="item-gunshop-select">
                    <input
                      type="checkbox"
                      checked={isSelected}
                      onChange={(event) => onToggleTemplate(template.id, event.target.checked)}
                      disabled={isConfirming || isLoading}
                    />
                    <span>
                      <strong>{template.name}</strong>
                      <em>{template.file_name}</em>
                    </span>
                  </label>

                  {isSelected ? (
                    <div className="item-gunshop-detail">
                      {isLoading ? (
                        <div className="template-empty">Preparing working copy…</div>
                      ) : draft ? (
                        <>
                          <div className="item-assignment-meta">
                            <span>Working copy</span>
                            <strong title={draft.stagedReport.working_path}>{draft.stagedReport.file_name}</strong>
                          </div>
                          <div className="item-assignment-entry-list compact">
                            {draft.stagedReport.entries.map((entry) => (
                              <div
                                key={`${template.id}-${entry.index}-${entry.value}`}
                                className={
                                  entry.is_terminator ? "item-assignment-entry terminator" : "item-assignment-entry"
                                }
                              >
                                <span>#{entry.index + 1}</span>
                                <strong>{entry.value}</strong>
                              </div>
                            ))}
                          </div>
                          <label className="item-assignment-position-field">
                            <span>Insert position</span>
                            <select
                              value={draft.insertIndex}
                              onChange={(event) =>
                                onInsertIndexChange(template.id, Number(event.target.value))
                              }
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
                        <div className="template-empty">Loading shop…</div>
                      )}
                    </div>
                  ) : null}
                </div>
              );
            })
          )}
        </div>

        <div className="template-modal-footer">
          <button onClick={onClose} disabled={isConfirming}>
            Cancel
          </button>
          <button
            onClick={onConfirm}
            disabled={selectedTemplateIds.length === 0 || !hidKey || isConfirming || loadingTemplateId != null}
          >
            {isConfirming ? "Preparing…" : "Prepare assignments"}
          </button>
        </div>
      </div>
    </div>
  );
}
