import { useEffect, useMemo, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { convertSpkToXml, exportSpkFromXml, saveSpkConvertedXml } from "../api";
import { SpkExportModal } from "./SpkExportModal";
import { extractSpkIdFromFileName } from "../viewModel";
import type {
  LogEntry,
  PrepareSpkSoundDeploadReport,
  SpkCombinedExportResult,
  SpkConvertDiagnostic,
  SpkConvertReport,
  SpkExportFileReport,
  SpkSoundDeploadInput,
  SpkWorkspaceDeploadStatusReport,
  SpkXmlObjectSummary,
  TextPatch,
  WorkspaceFile,
  XmlDocumentIndex,
} from "../types";

interface SpkXmlToolProps {
  onAppendLog: (entry: LogEntry) => void;
  selectedFile: WorkspaceFile | null;
  document: XmlDocumentIndex | null;
  isLoadingIndex: boolean;
  indexError: string | null;
  selectedObjectIndex: number | null;
  onSelectObject: (objectIndex: number) => void;
  canSaveSpk: boolean;
  onSaveSpkXml: () => void;
  onSpkConverterXmlSaved?: (savedPath: string) => void;
  isWorkspaceSaving: boolean;
  workspaceRoot: string | null;
  spkWorkspaceSourceSpkPath: string | null;
  onSelectSpkWorkspaceSourceSpk?: () => void;
  onSpkWorkspaceSourceSpkPathChange?: (path: string | null) => void;
  hasOpenSpkXmlPatchesForExport: boolean;
  pendingSpkXmlPatchCount: number;
  spkSourceMatchesSelected: boolean;
  spkDeploadStatus: SpkWorkspaceDeploadStatusReport | null;
  spkDeploadPatches: Map<string, TextPatch>;
  onConfirmSpkWorkspaceExport?: (
    outputPath: string,
    deploadInput: SpkSoundDeploadInput | null,
  ) => Promise<SpkCombinedExportResult>;
  onPreviewSpkSoundDepload?: (input: SpkSoundDeploadInput) => Promise<PrepareSpkSoundDeploadReport | null>;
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

function formatDiagnosticMeta(diagnostic: SpkConvertDiagnostic): string {
  const parts: string[] = [];
  if (diagnostic.object_index != null) {
    parts.push(`index ${diagnostic.object_index}`);
  }
  if (diagnostic.object_id != null) {
    parts.push(`id 0x${diagnostic.object_id.toString(16).padStart(8, "0")}`);
  }
  if (diagnostic.file_offset != null) {
    parts.push(`offset 0x${diagnostic.file_offset.toString(16).toUpperCase()}`);
  }
  if (diagnostic.discriminator != null) {
    parts.push(`discriminator 0x${diagnostic.discriminator.toString(16).padStart(8, "0")}`);
  }
  if (diagnostic.consumed_bytes != null) {
    parts.push(`consumed ${diagnostic.consumed_bytes}`);
  }
  if (diagnostic.remaining_bytes != null) {
    parts.push(`remaining ${diagnostic.remaining_bytes}`);
  }
  return parts.join(" · ");
}

function formatNestedResourceType(value: string | null): string {
  return value?.trim() ? value : "—";
}

function formatObjectTypeLabel(obj: SpkXmlObjectSummary): string {
  if (obj.nested_resource_type) {
    return `${obj.recognized_type} / ${obj.nested_resource_type}`;
  }
  return obj.recognized_type;
}

export function SpkXmlTool({
  onAppendLog,
  selectedFile,
  document,
  isLoadingIndex,
  indexError,
  selectedObjectIndex,
  onSelectObject,
  canSaveSpk,
  onSaveSpkXml,
  onSpkConverterXmlSaved,
  isWorkspaceSaving,
  workspaceRoot,
  spkWorkspaceSourceSpkPath,
  onSelectSpkWorkspaceSourceSpk,
  onSpkWorkspaceSourceSpkPathChange,
  hasOpenSpkXmlPatchesForExport,
  pendingSpkXmlPatchCount,
  spkSourceMatchesSelected,
  spkDeploadStatus,
  spkDeploadPatches,
  onConfirmSpkWorkspaceExport,
  onPreviewSpkSoundDepload,
}: SpkXmlToolProps) {
  const [selectedSpkPath, setSelectedSpkPath] = useState<string | null>(null);
  const [selectedSpkFileName, setSelectedSpkFileName] = useState<string | null>(null);
  const [convertReport, setConvertReport] = useState<SpkConvertReport | null>(null);
  const [convertError, setConvertError] = useState<string | null>(null);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [saveSuccessPath, setSaveSuccessPath] = useState<string | null>(null);
  const [exportReport, setExportReport] = useState<SpkExportFileReport | null>(null);
  const [exportError, setExportError] = useState<string | null>(null);
  const [exportSuccessPath, setExportSuccessPath] = useState<string | null>(null);
  const [workspaceExportResult, setWorkspaceExportResult] = useState<SpkCombinedExportResult | null>(null);
  const [workspaceExportError, setWorkspaceExportError] = useState<string | null>(null);
  const [workspaceExportSuccessPath, setWorkspaceExportSuccessPath] = useState<string | null>(null);
  const [isExportModalOpen, setIsExportModalOpen] = useState(false);
  const [isConverting, setIsConverting] = useState(false);
  const [isSaving, setIsSaving] = useState(false);
  const [isExporting, setIsExporting] = useState(false);

  const eventSpkId = useMemo(
    () => extractSpkIdFromFileName(selectedFile?.name ?? "") ?? "",
    [selectedFile?.name],
  );

  const pendingDeploadPatchCount = spkDeploadPatches.size;

  const exportModalMode = selectedFile ? "workspace" : "converter";

  useEffect(() => {
    if (!selectedSpkPath || !selectedFile || !onSpkWorkspaceSourceSpkPathChange) {
      return;
    }
    const sourceId = extractSpkIdFromFileName(selectedSpkPath.split(/[/\\]/).pop() ?? "");
    const xmlId = extractSpkIdFromFileName(selectedFile.name);
    if (sourceId && xmlId && sourceId === xmlId) {
      onSpkWorkspaceSourceSpkPathChange(selectedSpkPath);
    }
  }, [selectedSpkPath, selectedFile, onSpkWorkspaceSourceSpkPathChange]);

  async function handleSelectSpk() {
    setConvertError(null);
    setSaveError(null);

    const selected = await open({
      multiple: false,
      title: "Select SPK file",
      filters: [{ name: "SPK", extensions: ["spk"] }],
    });
    if (typeof selected !== "string") {
      return;
    }

    const fileName = selected.split(/[/\\]/).pop() ?? selected;
    setSelectedSpkPath(selected);
    setSelectedSpkFileName(fileName);
    setConvertReport(null);
    setSaveSuccessPath(null);
    setExportReport(null);
    setExportError(null);
    setExportSuccessPath(null);
    onAppendLog({ level: "info", message: `SPK selected: ${fileName}` });
  }

  async function handleConvert() {
    if (!selectedSpkPath || isConverting) {
      return;
    }

    setConvertError(null);
    setSaveError(null);
    setSaveSuccessPath(null);
    setExportReport(null);
    setExportError(null);
    setExportSuccessPath(null);
    setConvertReport(null);
    setIsConverting(true);

    try {
      const report = await convertSpkToXml(selectedSpkPath);
      setConvertReport(report);
      const statusLabel =
        report.overall_status === "partial"
          ? "with issues"
          : report.overall_status === "success"
            ? "successfully"
            : "with failures";
      onAppendLog({
        level: report.overall_status === "success" ? "info" : "warn",
        message: `SPK converted ${statusLabel}: ${report.source_file_name} (${report.serialized_object_count}/${report.container_object_count} object(s))`,
      });
      for (const warning of report.warnings) {
        onAppendLog({ level: "warn", message: `SPK warning: ${warning}` });
      }
      for (const diagnostic of report.diagnostics) {
        onAppendLog({
          level: diagnostic.severity === "error" ? "error" : "warn",
          message: `SPK diagnostic [${diagnostic.code}]: ${diagnostic.message}`,
        });
      }
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setConvertReport(null);
      setConvertError(message);
      onAppendLog({ level: "error", message: `SPK conversion failed: ${message}` });
    } finally {
      setIsConverting(false);
    }
  }

  async function handleSaveConverterXml() {
    if (!convertReport || isSaving) {
      return;
    }

    setSaveError(null);

    const sourceDir = dirnameFromPath(convertReport.source_path);
    const defaultPath = joinPath(sourceDir, convertReport.suggested_output_file_name);

    const outputPath = await save({
      title: "Save SPK XML",
      defaultPath,
      filters: [{ name: "XML", extensions: ["xml"] }],
    });
    if (typeof outputPath !== "string") {
      return;
    }

    setSaveSuccessPath(null);
    setIsSaving(true);
    try {
      const report = await saveSpkConvertedXml(outputPath, convertReport.xml);
      setSaveSuccessPath(report.output_path);
      onAppendLog({
        level: "info",
        message: `SPK XML saved and validated: ${report.output_path} (${report.bytes_written} bytes)`,
      });
      onSpkConverterXmlSaved?.(report.output_path);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setSaveError(message);
      onAppendLog({ level: "error", message: `SPK XML save failed: ${message}` });
    } finally {
      setIsSaving(false);
    }
  }

  function handleToolbarSave() {
    if (selectedFile && canSaveSpk) {
      void onSaveSpkXml();
      return;
    }
    void handleSaveConverterXml();
  }

  async function handleConfirmConverterExport(outputPath: string): Promise<SpkExportFileReport | null> {
    if (!selectedSpkPath || !convertReport) {
      return null;
    }
    setIsExporting(true);
    setExportError(null);
    setExportSuccessPath(null);
    try {
      const report = await exportSpkFromXml(convertReport.xml, selectedSpkPath, outputPath, false);
      setExportReport(report);
      if (report.output_written) {
        setExportSuccessPath(report.output_path);
        onAppendLog({
          level: "info",
          message: `SPK exported: ${report.output_path} (${report.bytes_written} bytes, preserved ${report.flow.export.source_preserved_count}, re-encoded ${report.flow.export.re_encoded_count})`,
        });
      } else {
        const blocked = report.flow.export.blocked_reason ?? report.flow.export.overall_status;
        onAppendLog({ level: "warn", message: `SPK export blocked: ${blocked}` });
      }
      return report;
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setExportError(message);
      onAppendLog({ level: "error", message: `SPK export failed: ${message}` });
      throw error;
    } finally {
      setIsExporting(false);
    }
  }

  async function handleConfirmWorkspaceExport(
    outputPath: string,
    deploadInput: SpkSoundDeploadInput | null,
  ): Promise<SpkCombinedExportResult> {
    if (!onConfirmSpkWorkspaceExport) {
      return { exportReport: null, deploadReport: null };
    }
    setWorkspaceExportError(null);
    setWorkspaceExportSuccessPath(null);
    setIsExporting(true);
    try {
      const result = await onConfirmSpkWorkspaceExport(outputPath, deploadInput);
      setWorkspaceExportResult(result);
      if (result.exportReport?.output_written) {
        setWorkspaceExportSuccessPath(result.exportReport.output_path);
      }
      return result;
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setWorkspaceExportError(message);
      throw error;
    } finally {
      setIsExporting(false);
    }
  }

  const canSaveConverterXml =
    convertReport != null &&
    convertReport.overall_status !== "failed" &&
    convertReport.xml.trim().length > 0;

  const toolbarSaveEnabled = selectedFile ? canSaveSpk : canSaveConverterXml;
  const toolbarSaveLabel = selectedFile && canSaveSpk ? "Save SPK XML" : "Save XML";
  const toolbarSaveBusy = selectedFile ? isWorkspaceSaving : isSaving;

  const canOpenExportModal =
    (selectedFile != null && workspaceRoot != null) ||
    (convertReport != null &&
      convertReport.overall_status !== "failed" &&
      convertReport.xml.trim().length > 0 &&
      selectedSpkPath != null);

  const conversionBannerClass =
    convertReport?.overall_status === "partial"
      ? "spk-tool-banner spk-tool-banner-warning"
      : convertReport?.overall_status === "failed"
        ? "spk-tool-banner spk-tool-banner-error"
        : "spk-tool-banner spk-tool-banner-success";

  const conversionBannerText = convertReport
    ? convertReport.overall_status === "partial"
      ? `Converted with issues (${convertReport.serialized_object_count}/${convertReport.container_object_count} objects). Suggested output name: `
      : convertReport.overall_status === "failed"
        ? "Conversion produced no usable objects."
        : "Conversion successful. Suggested output name: "
    : "";

  return (
    <section className="main-panel">
      <div className="panel-header">
        <div>
          <h1>SPK XML Converter</h1>
          <span>Convert SPK to XML and export source-backed SPK roundtrips</span>
        </div>
        <div className="toolbar-cluster spk-tool-toolbar">
          <button
            type="button"
            onClick={() => void handleSelectSpk()}
            disabled={isConverting || isSaving || isExporting || isWorkspaceSaving}
          >
            Select SPK
          </button>
          <button
            type="button"
            onClick={() => void handleConvert()}
            disabled={!selectedSpkPath || isConverting || isSaving || isExporting || isWorkspaceSaving}
          >
            {isConverting ? "Converting..." : "Convert to XML"}
          </button>
          <button
            type="button"
            onClick={() => void handleToolbarSave()}
            disabled={!toolbarSaveEnabled || isConverting || toolbarSaveBusy || isExporting || isWorkspaceSaving}
          >
            {toolbarSaveBusy ? "Saving..." : toolbarSaveLabel}
          </button>
          <button
            type="button"
            onClick={() => setIsExportModalOpen(true)}
            disabled={!canOpenExportModal || isConverting || isSaving || isExporting || isWorkspaceSaving}
          >
            Export SPK
          </button>
        </div>
      </div>

      <div className="spk-tool-content">
        {selectedFile ? (
          <section className="spk-workspace-panel">
            <div className="spk-tool-meta spk-workspace-summary">
              <div>
                <span className="spk-tool-meta-label">Workspace SPK XML</span>
                <strong>{selectedFile.name}</strong>
                <span className="spk-tool-meta-path">{selectedFile.path}</span>
              </div>
            </div>

            {isLoadingIndex ? (
              <div className="spk-tool-banner spk-tool-banner-info">Loading SPK XML index…</div>
            ) : null}

            {indexError ? (
              <div className="spk-tool-banner spk-tool-banner-error">{indexError}</div>
            ) : null}

            {document?.spk_xml_index ? (
              <>
                <div className="spk-tool-meta spk-workspace-summary">
                  <div>
                    <span className="spk-tool-meta-label">Objects</span>
                    <strong>{document.spk_xml_index.object_count}</strong>
                  </div>
                  <div>
                    <span className="spk-tool-meta-label">Import status</span>
                    <strong>{document.spk_xml_index.overall_status}</strong>
                  </div>
                  <div>
                    <span className="spk-tool-meta-label">Writable</span>
                    <strong>{document.spk_xml_index.fully_writable_count}</strong>
                  </div>
                  <div>
                    <span className="spk-tool-meta-label">Source preservation</span>
                    <strong>{document.spk_xml_index.source_preservation_required_count}</strong>
                  </div>
                  <div>
                    <span className="spk-tool-meta-label">Blocked</span>
                    <strong>{document.spk_xml_index.blocked_count}</strong>
                  </div>
                  <div>
                    <span className="spk-tool-meta-label">Depload file</span>
                    <strong>{spkDeploadStatus?.exists ? "Present" : "Missing"}</strong>
                  </div>
                  <div>
                    <span className="spk-tool-meta-label">Pending depload patches</span>
                    <strong>{pendingDeploadPatchCount}</strong>
                  </div>
                </div>

                <div className="spk-object-list-panel">
                  <h2>Object list (read-only)</h2>
                  <div className="spk-object-list-scroll">
                    <table className="spk-object-list-table">
                      <thead>
                        <tr>
                          <th>Index</th>
                          <th>Type</th>
                          <th>ID</th>
                          <th>Nested resource</th>
                          <th>Exportability</th>
                          <th>Status</th>
                        </tr>
                      </thead>
                      <tbody>
                        {document.spk_xml_index.objects.map((obj) => (
                          <tr
                            key={`${obj.index}:${obj.object_id}:${obj.recognized_type}`}
                            className={[
                              obj.is_source_preserved ? "spk-object-row-preserved" : undefined,
                              selectedObjectIndex === obj.index ? "spk-object-row-selected" : undefined,
                            ]
                              .filter(Boolean)
                              .join(" ")}
                            onClick={() => onSelectObject(obj.index)}
                          >
                            <td>{obj.index}</td>
                            <td>{formatObjectTypeLabel(obj)}</td>
                            <td>
                              <code>{obj.object_id}</code>
                            </td>
                            <td>{formatNestedResourceType(obj.nested_resource_type)}</td>
                            <td>{obj.exportability_status}</td>
                            <td>{obj.read_only_status}</td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                </div>
              </>
            ) : null}

            {(workspaceExportSuccessPath || workspaceExportError || workspaceExportResult) && (
              <section className="spk-workspace-export-panel">
                <h2>Last workspace export</h2>
                {workspaceExportSuccessPath ? (
                  <div className="spk-tool-banner spk-tool-banner-success">
                    SPK exported from saved XML at <code>{workspaceExportSuccessPath}</code>
                    {workspaceExportResult?.exportReport?.flow.semantic_validation ? (
                      <span>
                        {" "}
                        — semantic check{" "}
                        {workspaceExportResult.exportReport.flow.semantic_validation.passed
                          ? "passed"
                          : "failed"}
                      </span>
                    ) : null}
                  </div>
                ) : null}
                {workspaceExportError ? (
                  <div className="spk-tool-banner spk-tool-banner-error">{workspaceExportError}</div>
                ) : null}
                {workspaceExportResult?.exportReport && !workspaceExportResult.exportReport.output_written ? (
                  <div className="spk-tool-banner spk-tool-banner-warning">
                    Export blocked:{" "}
                    <code>
                      {workspaceExportResult.exportReport.flow.export.blocked_reason ??
                        workspaceExportResult.exportReport.flow.export.overall_status}
                    </code>
                  </div>
                ) : null}
                {workspaceExportResult?.exportReport?.output_written ? (
                  <div className="spk-tool-warnings">
                    <h3>SPK export report</h3>
                    <ul>
                      <li>
                        Preserved objects:{" "}
                        {workspaceExportResult.exportReport.flow.export.source_preserved_count}
                      </li>
                      <li>
                        Re-encoded objects:{" "}
                        {workspaceExportResult.exportReport.flow.export.re_encoded_count}
                      </li>
                      <li>
                        CRC rebuilt: {workspaceExportResult.exportReport.flow.export.crc_rebuilt_count}
                      </li>
                      <li>
                        Binary identical to source:{" "}
                        {workspaceExportResult.exportReport.flow.export.binary_identical_to_source
                          ? "yes"
                          : "no"}
                      </li>
                    </ul>
                  </div>
                ) : null}
                {workspaceExportResult?.deploadReport && !workspaceExportResult.deploadReport.blocked ? (
                  <div className="spk-tool-warnings">
                    <h3>Depload preparation report</h3>
                    <ul>
                      <li>
                        Prepared patches: {workspaceExportResult.deploadReport.patches.length}
                      </li>
                      <li>
                        Container hash: {workspaceExportResult.deploadReport.container_hash}
                      </li>
                      <li>
                        Unique sound SPK paths:{" "}
                        {workspaceExportResult.deploadReport.unique_sound_spk_paths.join(", ")}
                      </li>
                      <li>
                        CSoundResource hashes:{" "}
                        {workspaceExportResult.deploadReport.sound_resource_hashes.join(", ")}
                      </li>
                    </ul>
                  </div>
                ) : null}
              </section>
            )}
          </section>
        ) : (
          <div className="spk-tool-placeholder spk-workspace-placeholder">
            <strong>Workspace SPK XML</strong>
            <p>No SPK XML selected</p>
            <span>Select a *.spk.xml file in the explorer, or convert an SPK below.</span>
          </div>
        )}

        <section className="spk-converter-panel">
          <h2 className="spk-converter-heading">SPK → XML Converter</h2>
          {!selectedSpkPath ? (
            <div className="spk-tool-placeholder">
              <strong>SPK XML Converter</strong>
              <p>No SPK file selected</p>
              <span>Select an SPK file to start conversion.</span>
            </div>
          ) : (
            <div className="spk-tool-summary">
              <div className="spk-tool-meta">
                <div>
                  <span className="spk-tool-meta-label">Source file</span>
                  <strong>{selectedSpkFileName}</strong>
                  <span className="spk-tool-meta-path">{selectedSpkPath}</span>
                </div>
                {convertReport ? (
                  <div>
                    <span className="spk-tool-meta-label">Objects converted</span>
                    <strong>
                      {convertReport.serialized_object_count}/{convertReport.container_object_count}
                    </strong>
                  </div>
                ) : null}
              </div>

              {isConverting ? (
                <div className="spk-tool-banner spk-tool-banner-info">Converting SPK to XML…</div>
              ) : null}

              {convertError ? (
                <div className="spk-tool-banner spk-tool-banner-error">{convertError}</div>
              ) : null}

              {convertReport ? (
                <div className={conversionBannerClass}>
                  {conversionBannerText}
                  <code>{convertReport.suggested_output_file_name}</code>
                </div>
              ) : null}

              {saveSuccessPath ? (
                <div className="spk-tool-banner spk-tool-banner-success">
                  XML saved and validated at <code>{saveSuccessPath}</code>
                </div>
              ) : null}

              {saveError ? <div className="spk-tool-banner spk-tool-banner-error">{saveError}</div> : null}

              {exportSuccessPath ? (
                <div className="spk-tool-banner spk-tool-banner-success">
                  SPK exported and validated at <code>{exportSuccessPath}</code>
                  {exportReport?.flow.semantic_validation ? (
                    <span>
                      {" "}
                      — semantic check{" "}
                      {exportReport.flow.semantic_validation.passed ? "passed" : "failed"}
                    </span>
                  ) : null}
                </div>
              ) : null}

              {exportError ? <div className="spk-tool-banner spk-tool-banner-error">{exportError}</div> : null}

              {exportReport && !exportReport.output_written ? (
                <div className="spk-tool-banner spk-tool-banner-warning">
                  Export blocked:{" "}
                  <code>{exportReport.flow.export.blocked_reason ?? exportReport.flow.export.overall_status}</code>
                </div>
              ) : null}

              {exportReport?.output_written ? (
                <div className="spk-tool-warnings">
                  <h2>Export report</h2>
                  <ul>
                    <li>Preserved objects: {exportReport.flow.export.source_preserved_count}</li>
                    <li>Re-encoded objects: {exportReport.flow.export.re_encoded_count}</li>
                    <li>CRC rebuilt: {exportReport.flow.export.crc_rebuilt_count}</li>
                    <li>
                      Binary identical to source:{" "}
                      {exportReport.flow.export.binary_identical_to_source ? "yes" : "no"}
                    </li>
                    {exportReport.flow.semantic_validation ? (
                      <li>
                        Semantic validation:{" "}
                        {exportReport.flow.semantic_validation.passed ? "passed" : "failed"} (
                        {exportReport.flow.semantic_validation.unchanged_object_count} unchanged,{" "}
                        {exportReport.flow.semantic_validation.changed_object_count} changed)
                      </li>
                    ) : null}
                  </ul>
                </div>
              ) : null}

              {convertReport && convertReport.warnings.length > 0 ? (
                <div className="spk-tool-warnings">
                  <h2>Converter warnings</h2>
                  <ul>
                    {convertReport.warnings.map((warning, index) => (
                      <li key={`${index}:${warning}`}>{warning}</li>
                    ))}
                  </ul>
                </div>
              ) : null}

              {convertReport && convertReport.diagnostics.length > 0 ? (
                <div className="spk-tool-diagnostics">
                  <h2>Converter diagnostics</h2>
                  <ul>
                    {convertReport.diagnostics.map((diagnostic, index) => (
                      <li
                        key={`${index}:${diagnostic.code}:${diagnostic.message}`}
                        className="spk-tool-diagnostic-item"
                      >
                        <strong>
                          [{diagnostic.severity}] {diagnostic.code}
                        </strong>
                        <span>{diagnostic.message}</span>
                        <span className="spk-tool-diagnostic-meta">{formatDiagnosticMeta(diagnostic)}</span>
                      </li>
                    ))}
                  </ul>
                </div>
              ) : null}

              {convertReport ? (
                <label className="spk-tool-xml-preview">
                  <span>Generated XML</span>
                  <textarea readOnly value={convertReport.xml} spellCheck={false} />
                </label>
              ) : null}
            </div>
          )}
        </section>
      </div>

      <SpkExportModal
        isOpen={isExportModalOpen}
        mode={exportModalMode}
        isBusy={isWorkspaceSaving || isExporting}
        onClose={() => setIsExportModalOpen(false)}
        workspaceFile={selectedFile}
        workspaceDocument={document}
        workspaceRoot={workspaceRoot}
        eventSpkId={eventSpkId}
        spkWorkspaceSourceSpkPath={spkWorkspaceSourceSpkPath}
        hasOpenSpkXmlPatches={hasOpenSpkXmlPatchesForExport}
        spkSourceMatchesSelected={spkSourceMatchesSelected}
        spkDeploadStatus={spkDeploadStatus}
        pendingXmlPatchCount={pendingSpkXmlPatchCount}
        converterSourceSpkPath={selectedSpkPath}
        convertReport={convertReport}
        onSelectSourceSpk={() => onSelectSpkWorkspaceSourceSpk?.()}
        onConfirmWorkspaceExport={handleConfirmWorkspaceExport}
        onConfirmConverterExport={handleConfirmConverterExport}
        onPreviewSoundDepload={(input) =>
          onPreviewSpkSoundDepload ? onPreviewSpkSoundDepload(input) : Promise.resolve(null)
        }
      />
    </section>
  );
}
