import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { cancelSpkCorpusScan, exportSpkCoverageReport, scanSpkCorpus } from "../api";
import type {
  LogEntry,
  SpkConvertDiagnostic,
  SpkCoverageDiagnosticAggregate,
  SpkCoverageFileResult,
  SpkCoverageScanMode,
  SpkCoverageScanProgress,
  SpkCoverageScanReport,
  SpkCoverageSummary,
  SpkCoverageTypeAggregate,
} from "../types";

interface SpkCoverageToolProps {
  onAppendLog: (entry: LogEntry) => void;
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

function formatStatusLabel(status: string): string {
  return status.replaceAll("_", " ");
}

function statusBadgeClass(status: string): string {
  if (status === "success") {
    return "spk-coverage-status success";
  }
  if (status === "success_with_warnings" || status === "partial_conversion") {
    return "spk-coverage-status warning";
  }
  return "spk-coverage-status error";
}

const EMPTY_PROGRESS: SpkCoverageScanProgress = {
  files_discovered: 0,
  files_processed: 0,
  success_count: 0,
  warning_partial_count: 0,
  unsupported_count: 0,
  error_count: 0,
  current_file: null,
  cancelled: false,
};

function formatPercent(value: number | null): string {
  if (value == null) {
    return "—";
  }
  return `${value.toFixed(1)}%`;
}

function formatExampleLabel(example: { file_name: string; file_size: number }): string {
  return `${example.file_name} (${example.file_size} B)`;
}

function renderTypeTable(title: string, entries: SpkCoverageTypeAggregate[]) {
  if (entries.length === 0) {
    return null;
  }

  return (
    <section className="spk-coverage-summary-table-section">
      <h3>{title}</h3>
      <table className="spk-coverage-summary-table">
        <thead>
          <tr>
            <th>Type</th>
            <th>Occurrences</th>
            <th>Files</th>
            <th>Support</th>
            <th>First example</th>
            <th>Smallest example</th>
          </tr>
        </thead>
        <tbody>
          {entries.map((entry) => (
            <tr key={`${title}-${entry.type_key}-${entry.discriminator ?? "none"}`}>
              <td>{entry.type_key}</td>
              <td>{entry.occurrence_count}</td>
              <td>{entry.affected_file_count}</td>
              <td>{entry.support_status.replaceAll("_", " ")}</td>
              <td className="spk-coverage-summary-example">{formatExampleLabel(entry.first_example)}</td>
              <td className="spk-coverage-summary-example">
                {entry.smallest_example ? formatExampleLabel(entry.smallest_example) : "—"}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}

function renderDiagnosticTable(entries: SpkCoverageDiagnosticAggregate[]) {
  if (entries.length === 0) {
    return null;
  }

  return (
    <section className="spk-coverage-summary-table-section">
      <h3>Unconsumed data</h3>
      <table className="spk-coverage-summary-table">
        <thead>
          <tr>
            <th>Code</th>
            <th>Occurrences</th>
            <th>Files</th>
            <th>Total remaining</th>
            <th>Common remaining</th>
            <th>First example</th>
          </tr>
        </thead>
        <tbody>
          {entries.map((entry) => (
            <tr key={entry.code}>
              <td>{entry.code}</td>
              <td>{entry.occurrence_count}</td>
              <td>{entry.affected_file_count}</td>
              <td>{entry.total_remaining_bytes ?? "—"}</td>
              <td>{entry.common_remaining_bytes ?? "—"}</td>
              <td>{formatExampleLabel(entry.first_example)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}

function CoverageSummaryPanel({ summary }: { summary: SpkCoverageSummary }) {
  const unsupportedTopLevel = summary.top_level_types.filter(
    (entry) => entry.support_status === "unsupported",
  );
  const unsupportedNested = summary.nested_resource_types.filter(
    (entry) => entry.support_status === "unsupported",
  );

  return (
    <section className="spk-coverage-summary">
      <h2>Coverage summary</h2>
      <div className="spk-coverage-progress-grid">
        <div>
          <span className="spk-tool-meta-label">Files scanned</span>
          <strong>{summary.total_files_scanned}</strong>
        </div>
        <div>
          <span className="spk-tool-meta-label">Fully supported</span>
          <strong>{summary.fully_supported_files}</strong>
        </div>
        <div>
          <span className="spk-tool-meta-label">Supported with warnings</span>
          <strong>{summary.supported_with_warnings_files}</strong>
        </div>
        <div>
          <span className="spk-tool-meta-label">Partial</span>
          <strong>{summary.partial_files}</strong>
        </div>
        <div>
          <span className="spk-tool-meta-label">Unsupported</span>
          <strong>{summary.unsupported_files}</strong>
        </div>
        <div>
          <span className="spk-tool-meta-label">Errors</span>
          <strong>{summary.error_files}</strong>
        </div>
        <div>
          <span className="spk-tool-meta-label">Full support coverage</span>
          <strong>{formatPercent(summary.full_support_coverage_percent)}</strong>
        </div>
      </div>

      {summary.total_objects != null ? (
        <>
          <h3>Object coverage</h3>
          <div className="spk-coverage-progress-grid">
            <div>
              <span className="spk-tool-meta-label">Total objects</span>
              <strong>{summary.total_objects}</strong>
            </div>
            <div>
              <span className="spk-tool-meta-label">Fully decoded</span>
              <strong>{summary.fully_decoded_objects ?? 0}</strong>
            </div>
            <div>
              <span className="spk-tool-meta-label">Partial</span>
              <strong>{summary.partial_objects ?? 0}</strong>
            </div>
            <div>
              <span className="spk-tool-meta-label">Unsupported</span>
              <strong>{summary.unsupported_objects ?? 0}</strong>
            </div>
            <div>
              <span className="spk-tool-meta-label">Errors</span>
              <strong>{summary.error_objects ?? 0}</strong>
            </div>
          </div>
        </>
      ) : null}

      <div className="spk-coverage-summary-tables">
        {renderTypeTable("Top-level types", summary.top_level_types)}
        {renderTypeTable("Nested resource types", summary.nested_resource_types)}
        {unsupportedTopLevel.length > 0
          ? renderTypeTable("Unsupported top-level gaps", unsupportedTopLevel)
          : null}
        {unsupportedNested.length > 0
          ? renderTypeTable("Unsupported nested gaps", unsupportedNested)
          : null}
        {renderDiagnosticTable(summary.unconsumed_diagnostics)}
      </div>
    </section>
  );
}

export function SpkCoverageTool({ onAppendLog }: SpkCoverageToolProps) {
  const [scanRoot, setScanRoot] = useState<string | null>(null);
  const [scanMode, setScanMode] = useState<SpkCoverageScanMode>("analysis");
  const [isScanning, setIsScanning] = useState(false);
  const [scanError, setScanError] = useState<string | null>(null);
  const [progress, setProgress] = useState<SpkCoverageScanProgress>(EMPTY_PROGRESS);
  const [scanReport, setScanReport] = useState<SpkCoverageScanReport | null>(null);
  const [selectedResult, setSelectedResult] = useState<SpkCoverageFileResult | null>(null);
  const [scanCompletedAt, setScanCompletedAt] = useState<string | null>(null);
  const [exportError, setExportError] = useState<string | null>(null);
  const [isExporting, setIsExporting] = useState(false);

  useEffect(() => {
    let unlisten: (() => void) | undefined;

    void listen<SpkCoverageScanProgress>("spk-coverage-progress", (event) => {
      setProgress(event.payload);
    }).then((dispose) => {
      unlisten = dispose;
    });

    return () => {
      unlisten?.();
    };
  }, []);

  async function handleSelectFolder() {
    if (isScanning) {
      return;
    }

    const selected = await open({
      directory: true,
      multiple: false,
      title: "Select SPK scan folder",
    });
    if (typeof selected !== "string") {
      return;
    }

    setScanRoot(selected);
    setScanError(null);
    setScanReport(null);
    setSelectedResult(null);
    setScanCompletedAt(null);
    setExportError(null);
    setProgress(EMPTY_PROGRESS);
    onAppendLog({ level: "info", message: `SPK coverage scan source: ${selected}` });
  }

  async function handleStartScan() {
    if (!scanRoot || isScanning) {
      return;
    }

    setScanError(null);
    setScanReport(null);
    setSelectedResult(null);
    setScanCompletedAt(null);
    setExportError(null);
    setProgress(EMPTY_PROGRESS);
    setIsScanning(true);

    try {
      const report = await scanSpkCorpus(scanRoot, scanMode);
      setScanReport(report);
      setScanCompletedAt(new Date().toISOString());
      setProgress({
        files_discovered: report.files_discovered,
        files_processed: report.files_processed,
        success_count: report.success_count,
        warning_partial_count: report.warning_partial_count,
        unsupported_count: report.unsupported_count,
        error_count: report.error_count,
        current_file: null,
        cancelled: report.cancelled,
      });

      const summary = report.cancelled
        ? `SPK coverage scan cancelled after ${report.files_processed}/${report.files_discovered} file(s)`
        : `SPK coverage scan finished: ${report.files_processed} file(s), ${report.success_count} success, ${report.warning_partial_count} warning/partial, ${report.unsupported_count} unsupported, ${report.error_count} error`;
      onAppendLog({
        level: report.cancelled || report.error_count > 0 ? "warn" : "info",
        message: summary,
      });
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setScanError(message);
      onAppendLog({ level: "error", message: `SPK coverage scan failed: ${message}` });
    } finally {
      setIsScanning(false);
    }
  }

  async function handleCancelScan() {
    if (!isScanning) {
      return;
    }

    try {
      await cancelSpkCorpusScan();
      onAppendLog({ level: "info", message: "SPK coverage scan cancellation requested." });
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      onAppendLog({ level: "warn", message: `SPK coverage cancel failed: ${message}` });
    }
  }

  async function handleExportReport() {
    if (!scanReport || isScanning || isExporting || scanReport.files_processed === 0) {
      return;
    }

    const selected = await open({
      directory: true,
      multiple: false,
      title: "Select export destination",
    });
    if (typeof selected !== "string") {
      return;
    }

    setExportError(null);
    setIsExporting(true);

    try {
      const result = await exportSpkCoverageReport(scanReport, selected, scanCompletedAt);
      onAppendLog({
        level: "info",
        message: `SPK coverage report exported to ${result.output_dir} (${result.files_written.length} file(s))`,
      });
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setExportError(message);
      onAppendLog({ level: "error", message: `SPK coverage export failed: ${message}` });
    } finally {
      setIsExporting(false);
    }
  }

  const canExportReport =
    scanReport != null && scanReport.files_processed > 0 && !isScanning && !isExporting;

  const progressPercent =
    progress.files_discovered > 0
      ? Math.round((progress.files_processed / progress.files_discovered) * 100)
      : 0;

  return (
    <section className="main-panel">
      <div className="panel-header">
        <div>
          <h1>SPK Coverage Testing</h1>
          <span>Scan large SPK corpora for structure and conversion coverage</span>
        </div>
        <div className="toolbar-cluster spk-tool-toolbar">
          <button type="button" onClick={() => void handleSelectFolder()} disabled={isScanning}>
            Select Folder
          </button>
          <button
            type="button"
            onClick={() => void handleStartScan()}
            disabled={!scanRoot || isScanning}
          >
            {isScanning ? "Scanning..." : "Start Scan"}
          </button>
          <button type="button" onClick={() => void handleCancelScan()} disabled={!isScanning}>
            Cancel Scan
          </button>
          <button
            type="button"
            onClick={() => void handleExportReport()}
            disabled={!canExportReport}
          >
            {isExporting ? "Exporting..." : "Export Analysis Report"}
          </button>
        </div>
      </div>

      <div className="spk-tool-content spk-coverage-content">
        <div className="spk-tool-summary">
          <div className="spk-tool-meta">
            <div>
              <span className="spk-tool-meta-label">Scan source</span>
              <span className="spk-tool-meta-path">{scanRoot ?? "No folder selected"}</span>
            </div>
            <div>
              <span className="spk-tool-meta-label">Scan mode</span>
              <div className="spk-coverage-mode-row">
                <label>
                  <input
                    type="radio"
                    name="spk-coverage-mode"
                    value="analysis"
                    checked={scanMode === "analysis"}
                    disabled={isScanning}
                    onChange={() => setScanMode("analysis")}
                  />
                  Structure Analysis
                </label>
                <label>
                  <input
                    type="radio"
                    name="spk-coverage-mode"
                    value="full_conversion"
                    checked={scanMode === "full_conversion"}
                    disabled={isScanning}
                    onChange={() => setScanMode("full_conversion")}
                  />
                  Full Conversion Coverage
                </label>
              </div>
            </div>
          </div>
        </div>

        {scanError ? <div className="spk-tool-banner spk-tool-banner-error">{scanError}</div> : null}
        {exportError ? (
          <div className="spk-tool-banner spk-tool-banner-error">{exportError}</div>
        ) : null}

        {(isScanning || progress.files_discovered > 0) && (
          <section className="spk-coverage-progress">
            <h2>Scan progress</h2>
            <div className="spk-coverage-progress-grid">
              <div>
                <span className="spk-tool-meta-label">Discovered</span>
                <strong>{progress.files_discovered}</strong>
              </div>
              <div>
                <span className="spk-tool-meta-label">Processed</span>
                <strong>{progress.files_processed}</strong>
              </div>
              <div>
                <span className="spk-tool-meta-label">Success</span>
                <strong>{progress.success_count}</strong>
              </div>
              <div>
                <span className="spk-tool-meta-label">Warning / Partial</span>
                <strong>{progress.warning_partial_count}</strong>
              </div>
              <div>
                <span className="spk-tool-meta-label">Unsupported</span>
                <strong>{progress.unsupported_count}</strong>
              </div>
              <div>
                <span className="spk-tool-meta-label">Errors</span>
                <strong>{progress.error_count}</strong>
              </div>
              <div>
                <span className="spk-tool-meta-label">Progress</span>
                <strong>{progressPercent}%</strong>
              </div>
            </div>
            {progress.current_file ? (
              <p className="spk-coverage-current-file">Current: {progress.current_file}</p>
            ) : null}
            {progress.cancelled ? (
              <div className="spk-tool-banner spk-tool-banner-warning">Scan cancelled.</div>
            ) : null}
          </section>
        )}

        {scanReport ? (
          <section className="spk-coverage-results">
            <CoverageSummaryPanel summary={scanReport.coverage_summary} />
            <h2>File results ({scanReport.file_results.length})</h2>
            <div className="spk-coverage-results-layout">
              <ul className="spk-coverage-results-list">
                {scanReport.file_results.map((result) => (
                  <li key={result.file_path}>
                    <button
                      type="button"
                      className={
                        selectedResult?.file_path === result.file_path
                          ? "spk-coverage-result active"
                          : "spk-coverage-result"
                      }
                      onClick={() => setSelectedResult(result)}
                    >
                      <span className="spk-coverage-result-name">{result.file_name}</span>
                      <span className={statusBadgeClass(result.scan_status)}>
                        {formatStatusLabel(result.scan_status)}
                      </span>
                      <span className="spk-coverage-result-category">
                        {formatStatusLabel(result.coverage_status)}
                      </span>
                      {result.error_category ? (
                        <span className="spk-coverage-result-category">
                          {formatStatusLabel(result.error_category)}
                        </span>
                      ) : null}
                    </button>
                  </li>
                ))}
              </ul>

              {selectedResult ? (
                <div className="spk-coverage-detail">
                  <h3>{selectedResult.file_name}</h3>
                  <dl className="spk-coverage-detail-grid">
                    <div>
                      <dt>Path</dt>
                      <dd>{selectedResult.relative_path}</dd>
                    </div>
                    <div>
                      <dt>Size</dt>
                      <dd>{selectedResult.file_size} bytes</dd>
                    </div>
                    <div>
                      <dt>Magic valid</dt>
                      <dd>{selectedResult.magic_valid ? "yes" : "no"}</dd>
                    </div>
                    <div>
                      <dt>Container parse</dt>
                      <dd>{selectedResult.container_parse_ok ? "ok" : "failed"}</dd>
                    </div>
                    <div>
                      <dt>Object count</dt>
                      <dd>{selectedResult.object_count ?? "—"}</dd>
                    </div>
                    <div>
                      <dt>Coverage status</dt>
                      <dd>{formatStatusLabel(selectedResult.coverage_status)}</dd>
                    </div>
                    {selectedResult.analysis_status ? (
                      <div>
                        <dt>Analysis status</dt>
                        <dd>{selectedResult.analysis_status}</dd>
                      </div>
                    ) : null}
                    {selectedResult.xml_conversion_status ? (
                      <div>
                        <dt>XML conversion</dt>
                        <dd>{selectedResult.xml_conversion_status}</dd>
                      </div>
                    ) : null}
                    {selectedResult.error_message ? (
                      <div>
                        <dt>Error</dt>
                        <dd>{selectedResult.error_message}</dd>
                      </div>
                    ) : null}
                    {selectedResult.problematic_object_index != null ? (
                      <div>
                        <dt>Object index</dt>
                        <dd>{selectedResult.problematic_object_index}</dd>
                      </div>
                    ) : null}
                    {selectedResult.object_id != null ? (
                      <div>
                        <dt>Object ID</dt>
                        <dd>0x{selectedResult.object_id.toString(16).padStart(8, "0")}</dd>
                      </div>
                    ) : null}
                    {selectedResult.type_discriminator != null ? (
                      <div>
                        <dt>Discriminator</dt>
                        <dd>0x{selectedResult.type_discriminator.toString(16).padStart(8, "0")}</dd>
                      </div>
                    ) : null}
                  </dl>

                  {selectedResult.diagnostics.length > 0 ? (
                    <div className="spk-tool-diagnostics">
                      <h2>Diagnostics</h2>
                      <ul>
                        {selectedResult.diagnostics.map((diagnostic, index) => (
                          <li key={`${diagnostic.code}-${index}`} className="spk-tool-diagnostic-item">
                            <strong>
                              [{diagnostic.severity}] {diagnostic.code}
                            </strong>
                            <span>{diagnostic.message}</span>
                            {formatDiagnosticMeta(diagnostic) ? (
                              <span className="spk-tool-diagnostic-meta">
                                {formatDiagnosticMeta(diagnostic)}
                              </span>
                            ) : null}
                          </li>
                        ))}
                      </ul>
                    </div>
                  ) : null}
                </div>
              ) : (
                <div className="spk-tool-placeholder">
                  <strong>Select a file result</strong>
                  <p>Choose a scanned SPK to inspect per-file diagnostics.</p>
                </div>
              )}
            </div>
          </section>
        ) : (
          <div className="spk-tool-placeholder">
            <strong>No scan results yet</strong>
            <p>Select a folder with SPK files and start a corpus scan.</p>
          </div>
        )}
      </div>
    </section>
  );
}
