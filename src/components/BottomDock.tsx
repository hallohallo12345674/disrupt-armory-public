import { patchesToArray, pathsReferToSameFile } from "../patches";
import { buildLocalizationDiffRows } from "../itemLocalization";
import type { LocalizationPendingEntry, LogEntry, TextPatch, ValidationEntry } from "../types";

interface BottomDockProps {
  logs: LogEntry[];
  validations: ValidationEntry[];
  patches: Map<string, TextPatch>;
  assignmentPatches?: Map<string, TextPatch>;
  localizationPendingEntries?: Map<string, LocalizationPendingEntry>;
  entityDeploadPatches?: Map<string, TextPatch>;
  entityDeploadDiffTitle?: string;
  activeFilePath: string | null;
  diffTitle?: string;
}

export function BottomDock({
  logs,
  validations,
  patches,
  assignmentPatches,
  localizationPendingEntries,
  entityDeploadPatches,
  entityDeploadDiffTitle = "Entity Depload Diff",
  activeFilePath,
  diffTitle = "Diff",
}: BottomDockProps) {
  const pendingPatches = patchesToArray(patches).filter((patch) =>
    activeFilePath ? pathsReferToSameFile(patch.file_path, activeFilePath) : false,
  );
  const otherItemFilesWithPatches = new Set(
    patchesToArray(patches)
      .filter((patch) => patch.file_path !== activeFilePath)
      .map((patch) => patch.file_path),
  ).size;
  const assignmentDiffPatches = assignmentPatches ? patchesToArray(assignmentPatches) : [];
  const localizationDiffRows = localizationPendingEntries
    ? buildLocalizationDiffRows(localizationPendingEntries)
    : [];
  const entityDeploadDiffPatches = entityDeploadPatches ? patchesToArray(entityDeploadPatches) : [];

  return (
    <footer className="bottom-dock">
      <section className="dock-panel">
        <h2>Logs</h2>
        {logs.map((entry, index) => (
          <div key={index} className={`log-line ${entry.level}`}>
            {entry.message}
          </div>
        ))}
      </section>
      <section className="dock-panel">
        <h2>
          {diffTitle} {pendingPatches.length > 0 ? `(${pendingPatches.length})` : ""}
        </h2>
        {pendingPatches.length === 0 ? (
          <div className="empty">
            {otherItemFilesWithPatches > 0
              ? `No changes on this file — ${otherItemFilesWithPatches} other file${
                  otherItemFilesWithPatches === 1 ? "" : "s"
                } with open patches`
              : "No pending patches"}
          </div>
        ) : (
          <div className="diff-list">
            {pendingPatches.map((patch) => (
              <div
                key={`${patch.file_path}:${patch.value_start}:${patch.value_end}`}
                className="diff-row"
              >
                <div className="diff-path" title={patch.label}>
                  {patch.label}
                </div>
                <div className="diff-values">
                  <span className="diff-old" title={patch.old_text}>
                    {patch.old_text || "(insert)"}
                  </span>
                  <span className="diff-arrow">→</span>
                  <span className="diff-new" title={patch.new_text}>
                    {patch.new_text}
                  </span>
                </div>
              </div>
            ))}
          </div>
        )}
        {assignmentPatches ? (
          <div className="assignment-diff-section">
            <h3>
              Assignment Diff{" "}
              {assignmentDiffPatches.length > 0 ? `(${assignmentDiffPatches.length})` : ""}
            </h3>
            {assignmentDiffPatches.length === 0 ? (
              <div className="empty">No prepared category/shop changes</div>
            ) : (
              <div className="diff-list">
                {assignmentDiffPatches.map((patch) => (
                  <div
                    key={`assignment:${patch.file_path}:${patch.value_start}:${patch.value_end}`}
                    className="diff-row assignment-diff-row"
                  >
                    <div className="diff-path" title={patch.file_path}>
                      {patch.file_path.split(/[/\\]/).pop() ?? patch.file_path}
                    </div>
                    <div className="diff-values">
                      <span className="diff-old" title={patch.old_text}>
                        {patch.old_text || "(insert)"}
                      </span>
                      <span className="diff-arrow">→</span>
                      <span className="diff-new" title={patch.new_text}>
                        {patch.new_text}
                      </span>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>
        ) : null}
        {localizationPendingEntries ? (
          <div className="assignment-diff-section">
            <h3>
              Localization Diff{" "}
              {localizationDiffRows.length > 0 ? `(${localizationDiffRows.length})` : ""}
            </h3>
            {localizationDiffRows.length === 0 ? (
              <div className="empty">No prepared localization changes</div>
            ) : (
              <div className="diff-list">
                {localizationDiffRows.map((row) => (
                  <div key={`localization:${row.key}`} className="diff-row assignment-diff-row">
                    <div className="diff-path" title={row.lineId}>
                      LineId {row.lineId}
                    </div>
                    <div className="diff-values">
                      {row.isNew ? (
                        <>
                          <span className="diff-old">(new)</span>
                          <span className="diff-arrow">→</span>
                          <span className="diff-new" title={row.newText}>
                            &quot;{row.newText}&quot;
                          </span>
                        </>
                      ) : (
                        <>
                          <span className="diff-old" title={row.oldText ?? ""}>
                            &quot;{row.oldText ?? ""}&quot;
                          </span>
                          <span className="diff-arrow">→</span>
                          <span className="diff-new" title={row.newText}>
                            &quot;{row.newText}&quot;
                          </span>
                        </>
                      )}
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>
        ) : null}
        {entityDeploadPatches ? (
          <div className="assignment-diff-section">
            <h3>
              {entityDeploadDiffTitle}{" "}
              {entityDeploadDiffPatches.length > 0 ? `(${entityDeploadDiffPatches.length})` : ""}
            </h3>
            {entityDeploadDiffPatches.length === 0 ? (
              <div className="empty">No prepared Depload changes</div>
            ) : (
              <div className="diff-list">
                {entityDeploadDiffPatches.map((patch) => (
                  <div
                    key={`depload:${patch.file_path}:${patch.value_start}:${patch.value_end}`}
                    className="diff-row assignment-diff-row"
                  >
                    <div className="diff-path" title={patch.label}>
                      {patch.label}
                    </div>
                    <div className="diff-values">
                      <span className="diff-old" title={patch.old_text}>
                        {patch.old_text || "(insert)"}
                      </span>
                      <span className="diff-arrow">→</span>
                      <span className="diff-new" title={patch.new_text}>
                        {patch.new_text}
                      </span>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>
        ) : null}
      </section>
      <section className="dock-panel">
        <h2>Validation</h2>
        {validations.map((entry, index) => (
          <div key={index} className={`validation-line ${entry.status}`}>
            {entry.message}
          </div>
        ))}
      </section>
    </footer>
  );
}
