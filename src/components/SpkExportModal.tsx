import { useEffect, useMemo, useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import type {
  PrepareSpkSoundDeploadReport,
  SpkCombinedExportResult,
  SpkConvertReport,
  SpkExportFileReport,
  SpkSoundDeploadInput,
  SpkWorkspaceDeploadStatusReport,
  WorkspaceFile,
  XmlDocumentIndex,
} from "../types";

export type SpkExportModalMode = "workspace" | "converter";

interface SpkExportModalProps {
  isOpen: boolean;
  mode: SpkExportModalMode;
  isBusy: boolean;
  onClose: () => void;
  workspaceFile: WorkspaceFile | null;
  workspaceDocument: XmlDocumentIndex | null;
  workspaceRoot: string | null;
  eventSpkId: string;
  spkWorkspaceSourceSpkPath: string | null;
  hasOpenSpkXmlPatches: boolean;
  spkSourceMatchesSelected: boolean;
  spkDeploadStatus: SpkWorkspaceDeploadStatusReport | null;
  pendingXmlPatchCount: number;
  converterSourceSpkPath: string | null;
  convertReport: SpkConvertReport | null;
  onSelectSourceSpk: () => void;
  onConfirmWorkspaceExport: (
    outputPath: string,
    deploadInput: SpkSoundDeploadInput | null,
  ) => Promise<SpkCombinedExportResult>;
  onConfirmConverterExport: (outputPath: string) => Promise<SpkExportFileReport | null>;
  onPreviewSoundDepload: (input: SpkSoundDeploadInput) => Promise<PrepareSpkSoundDeploadReport | null>;
}

function dirnameFromPath(filePath: string): string {
  const lastBackslash = filePath.lastIndexOf("\\");
  const lastSlash = filePath.lastIndexOf("/");
  const lastSep = Math.max(lastBackslash, lastSlash);
  if (lastSep <= 0) {
    return "";
  }
  return filePath.slice(0, lastSep);
}

function joinPath(dir: string, fileName: string): string {
  if (!dir) {
    return fileName;
  }
  const usesBackslash = dir.includes("\\");
  const separator = usesBackslash ? "\\" : "/";
  if (dir.endsWith("\\") || dir.endsWith("/")) {
    return `${dir}${fileName}`;
  }
  return `${dir}${separator}${fileName}`;
}

function normalizeSpkIdInput(value: string): string {
  return value.trim().replace(/^0x/i, "").toUpperCase();
}

function buildDefaultOutputPath(sourceSpkPath: string): string {
  const sourceDir = dirnameFromPath(sourceSpkPath);
  const baseName = sourceSpkPath.split(/[/\\]/).pop() ?? "output.spk";
  return joinPath(sourceDir, `${baseName.replace(/\.spk$/i, "")}.exported.spk`);
}

function formatList(values: string[]): string {
  return values.length > 0 ? values.join(", ") : "—";
}

function DeploadReportDetails({ report }: { report: PrepareSpkSoundDeploadReport }) {
  return (
    <ul>
      <li>Exported SPK path: {report.exported_spk_path}</li>
      <li>Container hash: {report.container_hash}</li>
      <li>defaultEvent: {formatList(report.default_event_ids)}</li>
      <li>eventRef: {formatList(report.event_ref_ids)}</li>
      <li>Unique sound SPK paths: {formatList(report.unique_sound_spk_paths)}</li>
      <li>CSoundResource hashes: {formatList(report.sound_resource_hashes)}</li>
      <li>Container exists: {report.duplicates.container_exists ? "yes" : "no"}</li>
      <li>
        Skipped existing resources:{" "}
        {formatList(report.duplicates.skipped_existing_resource_hashes)}
      </li>
      <li>Pending depload patches: {report.patches.length}</li>
    </ul>
  );
}

export function SpkExportModal({
  isOpen,
  mode,
  isBusy,
  onClose,
  workspaceFile,
  workspaceDocument,
  workspaceRoot,
  eventSpkId,
  spkWorkspaceSourceSpkPath,
  hasOpenSpkXmlPatches,
  spkSourceMatchesSelected,
  spkDeploadStatus,
  pendingXmlPatchCount,
  converterSourceSpkPath,
  convertReport,
  onSelectSourceSpk,
  onConfirmWorkspaceExport,
  onConfirmConverterExport,
  onPreviewSoundDepload,
}: SpkExportModalProps) {
  const [outputPath, setOutputPath] = useState<string | null>(null);
  const [prepareDepload, setPrepareDepload] = useState(true);
  const [previewReport, setPreviewReport] = useState<PrepareSpkSoundDeploadReport | null>(null);
  const [previewError, setPreviewError] = useState<string | null>(null);
  const [isPreviewing, setIsPreviewing] = useState(false);
  const [exportResult, setExportResult] = useState<SpkCombinedExportResult | null>(null);
  const [converterExportReport, setConverterExportReport] = useState<SpkExportFileReport | null>(null);
  const [exportError, setExportError] = useState<string | null>(null);
  const [isExporting, setIsExporting] = useState(false);

  const sourceSpkPath = mode === "workspace" ? spkWorkspaceSourceSpkPath : converterSourceSpkPath;

  useEffect(() => {
    if (!isOpen) {
      return;
    }
    setOutputPath(null);
    setPreviewReport(null);
    setPreviewError(null);
    setExportResult(null);
    setConverterExportReport(null);
    setExportError(null);
    setPrepareDepload(mode === "workspace");
  }, [isOpen, mode]);

  const workspaceExportBlocked =
    mode === "workspace" &&
    (hasOpenSpkXmlPatches || !spkWorkspaceSourceSpkPath || !workspaceRoot);

  const converterExportBlocked =
    mode === "converter" &&
    (!convertReport ||
      convertReport.overall_status === "failed" ||
      convertReport.xml.trim().length === 0 ||
      !converterSourceSpkPath);

  const deploadInputValid = useMemo(() => {
    if (!prepareDepload || mode !== "workspace") {
      return true;
    }
    return Boolean(
      eventSpkId &&
        normalizeSpkIdInput(eventSpkId) &&
        workspaceFile?.path &&
        workspaceRoot,
    );
  }, [prepareDepload, mode, eventSpkId, workspaceFile?.path, workspaceRoot]);

  function buildDeploadInput(): SpkSoundDeploadInput | null {
    if (!prepareDepload || mode !== "workspace" || !eventSpkId || !workspaceFile?.path) {
      return null;
    }
    return {
      exportedSpkId: normalizeSpkIdInput(eventSpkId),
      spkXmlPath: workspaceFile.path,
    };
  }

  async function handleChooseOutputPath() {
    if (!sourceSpkPath) {
      return;
    }
    const chosen = await save({
      title: "Export SPK",
      defaultPath: buildDefaultOutputPath(sourceSpkPath),
      filters: [{ name: "SPK", extensions: ["spk"] }],
    });
    if (typeof chosen === "string") {
      setOutputPath(chosen);
    }
  }

  async function handlePreviewDepload() {
    const input = buildDeploadInput();
    if (!input) {
      setPreviewError("Workspace SPK XML and exported SPK id are required for depload preview.");
      return;
    }
    setPreviewError(null);
    setIsPreviewing(true);
    try {
      const report = await onPreviewSoundDepload(input);
      setPreviewReport(report);
      if (report?.blocked) {
        setPreviewError(report.blocking_error ?? "Depload preview blocked");
      }
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setPreviewReport(null);
      setPreviewError(message);
    } finally {
      setIsPreviewing(false);
    }
  }

  async function handleConfirmExport() {
    if (!sourceSpkPath) {
      return;
    }
    let targetPath = outputPath;
    if (!targetPath) {
      const chosen = await save({
        title: "Export SPK",
        defaultPath: buildDefaultOutputPath(sourceSpkPath),
        filters: [{ name: "SPK", extensions: ["spk"] }],
      });
      if (typeof chosen !== "string") {
        return;
      }
      targetPath = chosen;
      setOutputPath(chosen);
    }

    setExportError(null);
    setIsExporting(true);
    try {
      if (mode === "workspace") {
        const result = await onConfirmWorkspaceExport(targetPath, buildDeploadInput());
        setExportResult(result);
        if (result.deploadReport && !result.deploadReport.blocked) {
          setPreviewReport(result.deploadReport);
        }
        if (!result.exportReport?.output_written) {
          const blocked =
            result.exportReport?.flow.export.blocked_reason ??
            result.exportReport?.flow.export.overall_status ??
            "Export blocked";
          setExportError(blocked);
        } else if (result.deploadReport?.blocked) {
          setExportError(result.deploadReport.blocking_error ?? "Depload preparation blocked");
        }
      } else {
        const report = await onConfirmConverterExport(targetPath);
        setConverterExportReport(report);
        if (!report?.output_written) {
          const blocked =
            report?.flow.export.blocked_reason ?? report?.flow.export.overall_status ?? "Export blocked";
          setExportError(blocked);
        }
      }
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setExportError(message);
    } finally {
      setIsExporting(false);
    }
  }

  const activeExportReport =
    mode === "workspace" ? (exportResult?.exportReport ?? null) : converterExportReport;
  const activeDeploadReport = exportResult?.deploadReport ?? null;
  const exportSucceeded = activeExportReport?.output_written === true;

  if (!isOpen) {
    return null;
  }

  return (
    <div className="template-modal-backdrop" role="presentation">
      <div
        className="pack-modal spk-export-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="spk-export-modal-title"
      >
        <div className="template-modal-header">
          <div>
            <h2 id="spk-export-modal-title">Export SPK</h2>
            <span>
              {mode === "workspace"
                ? "Export workspace SPK XML with optional sound depload preparation"
                : "Export SPK from converted XML"}
            </span>
          </div>
          <button type="button" onClick={onClose} disabled={isBusy || isExporting}>
            Close
          </button>
        </div>

        <div className="spk-export-modal-body">
          <section className="spk-export-section">
            <h3>Export context</h3>
            <div className="spk-tool-meta spk-export-meta-grid">
              {mode === "workspace" && workspaceFile ? (
                <>
                  <div>
                    <span className="spk-tool-meta-label">SPK XML</span>
                    <strong>{workspaceFile.name}</strong>
                    <span className="spk-tool-meta-path">{workspaceFile.path}</span>
                  </div>
                  <div>
                    <span className="spk-tool-meta-label">Exported SPK ID</span>
                    <strong>{eventSpkId || "—"}</strong>
                  </div>
                </>
              ) : (
                <div>
                  <span className="spk-tool-meta-label">Generated XML</span>
                  <strong>
                    {convertReport?.suggested_output_file_name ?? "—"} (
                    {convertReport?.serialized_object_count ?? 0}/
                    {convertReport?.container_object_count ?? 0} objects)
                  </strong>
                </div>
              )}
              <div>
                <span className="spk-tool-meta-label">Source SPK</span>
                {sourceSpkPath ? (
                  <>
                    <strong>{sourceSpkPath.split(/[/\\]/).pop()}</strong>
                    <span className="spk-tool-meta-path">{sourceSpkPath}</span>
                  </>
                ) : (
                  <strong>Not selected</strong>
                )}
              </div>
              <div>
                <span className="spk-tool-meta-label">Output SPK</span>
                {outputPath ? (
                  <>
                    <strong>{outputPath.split(/[/\\]/).pop()}</strong>
                    <span className="spk-tool-meta-path">{outputPath}</span>
                  </>
                ) : (
                  <strong>Not chosen yet</strong>
                )}
              </div>
            </div>

            {mode === "workspace" && workspaceDocument?.spk_xml_index ? (
              <div className="spk-tool-meta spk-export-meta-grid">
                <div>
                  <span className="spk-tool-meta-label">Import status</span>
                  <strong>{workspaceDocument.spk_xml_index.overall_status}</strong>
                </div>
                <div>
                  <span className="spk-tool-meta-label">Writable</span>
                  <strong>{workspaceDocument.spk_xml_index.fully_writable_count}</strong>
                </div>
                <div>
                  <span className="spk-tool-meta-label">Blocked</span>
                  <strong>{workspaceDocument.spk_xml_index.blocked_count}</strong>
                </div>
                <div>
                  <span className="spk-tool-meta-label">Open XML patches</span>
                  <strong>{pendingXmlPatchCount}</strong>
                </div>
              </div>
            ) : null}

            <div className="toolbar-cluster spk-export-actions">
              {mode === "workspace" ? (
                <button type="button" onClick={onSelectSourceSpk} disabled={isBusy || isExporting}>
                  Select source SPK
                </button>
              ) : null}
              <button
                type="button"
                onClick={() => void handleChooseOutputPath()}
                disabled={!sourceSpkPath || isBusy || isExporting}
              >
                Choose output SPK
              </button>
            </div>

            {mode === "workspace" && hasOpenSpkXmlPatches ? (
              <div className="spk-tool-banner spk-tool-banner-warning">
                Open SPK XML patches block export — save the workspace XML first.
              </div>
            ) : null}
            {mode === "workspace" && spkWorkspaceSourceSpkPath && !spkSourceMatchesSelected ? (
              <div className="spk-tool-banner spk-tool-banner-info">
                Clone export: source SPK is the template; output uses the workspace XML id.
              </div>
            ) : null}
            {mode === "workspace" && !workspaceRoot ? (
              <div className="spk-tool-banner spk-tool-banner-warning">
                Open a workspace to export workspace SPK XML.
              </div>
            ) : null}
          </section>

          {mode === "workspace" ? (
            <section className="spk-export-section">
              <h3>Sound depload</h3>
              <div className="spk-tool-meta spk-export-meta-grid">
                <div>
                  <span className="spk-tool-meta-label">Depload file</span>
                  <strong>{spkDeploadStatus?.exists ? "Present" : "Missing"}</strong>
                </div>
                <div>
                  <span className="spk-tool-meta-label">Containers</span>
                  <strong>{spkDeploadStatus?.container_count ?? 0}</strong>
                </div>
              </div>
              {spkDeploadStatus?.depload_path ? (
                <span className="spk-tool-meta-path">{spkDeploadStatus.depload_path}</span>
              ) : null}

              <label className="spk-depload-checkbox">
                <input
                  type="checkbox"
                  checked={prepareDepload}
                  onChange={(event) => {
                    setPrepareDepload(event.target.checked);
                    setPreviewReport(null);
                    setPreviewError(null);
                  }}
                  disabled={isBusy || isExporting}
                />
                <span>Prepare sound depload after export</span>
              </label>

              {prepareDepload ? (
                <div className="spk-depload-form">
                  <p className="spk-depload-hint">
                    Sound resources are derived from the exported SPK id, defaultEvent, and all
                    eventRef values in the workspace SPK XML.
                  </p>
                  <button
                    type="button"
                    onClick={() => void handlePreviewDepload()}
                    disabled={!deploadInputValid || isBusy || isExporting || isPreviewing}
                  >
                    {isPreviewing ? "Previewing…" : "Preview depload"}
                  </button>
                </div>
              ) : (
                <p className="spk-depload-hint">Export SPK without sound depload preparation.</p>
              )}

              {previewError ? (
                <div className="spk-tool-banner spk-tool-banner-error">{previewError}</div>
              ) : null}

              {previewReport && !previewReport.blocked ? (
                <div className="spk-tool-warnings">
                  <h4>Depload preview</h4>
                  <DeploadReportDetails report={previewReport} />
                </div>
              ) : null}
            </section>
          ) : null}

          {(exportSucceeded || exportError || activeDeploadReport) && (
            <section className="spk-export-section spk-export-report-section">
              <h3>Export report</h3>
              {exportError ? (
                <div className="spk-tool-banner spk-tool-banner-error">{exportError}</div>
              ) : null}
              {exportSucceeded && activeExportReport ? (
                <div className="spk-tool-warnings">
                  <h4>SPK export</h4>
                  <ul>
                    <li>Output: {activeExportReport.output_path}</li>
                    <li>Bytes written: {activeExportReport.bytes_written}</li>
                    <li>Preserved objects: {activeExportReport.flow.export.source_preserved_count}</li>
                    <li>Re-encoded objects: {activeExportReport.flow.export.re_encoded_count}</li>
                    <li>CRC rebuilt: {activeExportReport.flow.export.crc_rebuilt_count}</li>
                    <li>
                      Binary identical to source:{" "}
                      {activeExportReport.flow.export.binary_identical_to_source ? "yes" : "no"}
                    </li>
                    {activeExportReport.flow.semantic_validation ? (
                      <li>
                        Semantic validation:{" "}
                        {activeExportReport.flow.semantic_validation.passed ? "passed" : "failed"} (
                        {activeExportReport.flow.semantic_validation.unchanged_object_count} unchanged,{" "}
                        {activeExportReport.flow.semantic_validation.changed_object_count} changed)
                      </li>
                    ) : null}
                  </ul>
                </div>
              ) : null}
              {activeDeploadReport ? (
                <div className="spk-tool-warnings">
                  <h4>Depload preparation</h4>
                  {activeDeploadReport.blocked ? (
                    <div className="spk-tool-banner spk-tool-banner-error">
                      {activeDeploadReport.blocking_error ?? "Depload preparation blocked"}
                    </div>
                  ) : (
                    <>
                      <ul>
                        <li>Depload file: {activeDeploadReport.depload_path}</li>
                        <li>Prepared patches: {activeDeploadReport.patches.length}</li>
                      </ul>
                      <DeploadReportDetails report={activeDeploadReport} />
                    </>
                  )}
                </div>
              ) : null}
            </section>
          )}
        </div>

        <div className="template-modal-footer spk-export-modal-footer">
          <div className="toolbar-cluster">
            <button type="button" onClick={onClose} disabled={isBusy || isExporting}>
              Cancel
            </button>
            <button
              type="button"
              onClick={() => void handleConfirmExport()}
              disabled={
                isBusy ||
                isExporting ||
                workspaceExportBlocked ||
                converterExportBlocked ||
                (mode === "workspace" && prepareDepload && !deploadInputValid)
              }
            >
              {isExporting ? "Exporting…" : "Export SPK"}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
