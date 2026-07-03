import { useMemo, useState } from "react";
import { fileHasPendingPatches } from "../patches";
import type { WorkspaceFile } from "../types";
import { displayKind } from "../viewModel";

interface ProjectExplorerProps {
  workspaceRoot: string | null;
  files: WorkspaceFile[];
  selectedFileId: string | null;
  isScanning: boolean;
  emptyListMessage?: string;
  unsavedFilePaths: ReadonlySet<string>;
  onOpenWorkspace: () => void;
  onSelectFile: (fileId: string) => void;
}

export function ProjectExplorer({
  workspaceRoot,
  files,
  selectedFileId,
  isScanning,
  emptyListMessage,
  unsavedFilePaths,
  onOpenWorkspace,
  onSelectFile,
}: ProjectExplorerProps) {
  const [filterText, setFilterText] = useState("");

  const visibleFiles = useMemo(() => {
    const query = filterText.trim().toLowerCase();
    if (!query) {
      return files;
    }
    return files.filter((file) => file.name.toLowerCase().includes(query));
  }, [files, filterText]);

  return (
    <section className="panel explorer">
      <div className="panel-title-row">
        <h2>Project Explorer</h2>
        <button onClick={onOpenWorkspace}>{isScanning ? "..." : "Open"}</button>
      </div>
      <div className="workspace-path" title={workspaceRoot ?? ""}>
        {workspaceRoot ?? "No workspace loaded"}
      </div>
      <input
        className="filter-input"
        placeholder="Filter XML files"
        value={filterText}
        onChange={(event) => setFilterText(event.target.value)}
      />
      <div className="file-tree">
        {!workspaceRoot ? (
          <div className="empty">No workspace loaded</div>
        ) : files.length === 0 ? (
          <div className="empty">{emptyListMessage ?? "No XML files in workspace"}</div>
        ) : visibleFiles.length === 0 ? (
          <div className="empty">No files match filter</div>
        ) : (
          visibleFiles.map((file) => {
            const hasUnsaved = fileHasPendingPatches(unsavedFilePaths, file.path);
            return (
              <button
                key={file.id}
                className={file.id === selectedFileId ? "file-node selected" : "file-node"}
                onClick={() => onSelectFile(file.id)}
              >
                <span className="file-node-name">
                  <span className="file-node-label" title={file.name}>
                    {file.name}
                  </span>
                  {hasUnsaved ? (
                    <span
                      className="file-node-unsaved"
                      title="Unsaved changes"
                      aria-label="Unsaved changes"
                    >
                      *
                    </span>
                  ) : null}
                </span>
                <em>{displayKind(file.kind)}</em>
              </button>
            );
          })
        )}
      </div>
    </section>
  );
}
