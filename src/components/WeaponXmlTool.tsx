import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { filterPatchesReferencingPath, getFieldDisplayValue } from "../patches";
import type {
  CurveKnot,
  CurveSummary,
  TemplateEntry,
  TextPatch,
  ValidationEntry,
  WeaponPackReport,
  WorkspaceFile,
  XmlDocumentIndex,
  XmlField,
} from "../types";

interface WeaponXmlToolProps {
  selectedFile: WorkspaceFile | null;
  document: XmlDocumentIndex | null;
  files: WorkspaceFile[];
  templates: TemplateEntry[];
  selectedTemplateId: string;
  isTemplatePickerOpen: boolean;
  templateImportStatus: ValidationEntry | null;
  isPackPickerOpen: boolean;
  packStatus: ValidationEntry | null;
  packReport: WeaponPackReport | null;
  patches: Map<string, TextPatch>;
  isImportingTemplate: boolean;
  isSaving: boolean;
  isPacking: boolean;
  onSelectTemplate: (templateId: string) => void;
  onOpenTemplatePicker: () => void;
  onCloseTemplatePicker: () => void;
  onImportTemplate: () => void;
  onOpenPackPicker: () => void;
  onClosePackPicker: () => void;
  onPackWeaponLibrary: (selectedFilePaths: string[]) => void;
  onFieldChange: (field: XmlField, newValue: string) => void;
  onSavePatches: () => void;
}

interface PlotPoint {
  knot: CurveKnot;
  x: number;
  y1: number;
  y2: number;
  y3: number;
  field: XmlField;
}

interface PlotScale {
  minX: number;
  maxX: number;
  minY: number;
  maxY: number;
  left: number;
  right: number;
  top: number;
  bottom: number;
}

const viewBoxWidth = 720;
const viewBoxHeight = 300;
const plotScale: Pick<PlotScale, "left" | "right" | "top" | "bottom"> = {
  left: 48,
  right: 700,
  top: 18,
  bottom: 264,
};

export function WeaponXmlTool({
  selectedFile,
  document,
  files,
  templates,
  selectedTemplateId,
  isTemplatePickerOpen,
  templateImportStatus,
  isPackPickerOpen,
  packStatus,
  packReport,
  patches,
  isImportingTemplate,
  isSaving,
  isPacking,
  onSelectTemplate,
  onOpenTemplatePicker,
  onCloseTemplatePicker,
  onImportTemplate,
  onOpenPackPicker,
  onClosePackPicker,
  onPackWeaponLibrary,
  onFieldChange,
  onSavePatches,
}: WeaponXmlToolProps) {
  const weaponFilePath = document?.path ?? selectedFile?.path ?? null;
  const canSaveCurrentWeapon =
    filterPatchesReferencingPath(patches, weaponFilePath).length > 0;

  const [selectedCurvePath, setSelectedCurvePath] = useState<string>("");
  const [showValue2, setShowValue2] = useState(false);
  const [showValue3, setShowValue3] = useState(false);
  const [selectedKnotIndex, setSelectedKnotIndex] = useState<number | null>(null);
  const [draggingKnotIndex, setDraggingKnotIndex] = useState<number | null>(null);
  const [templateSearch, setTemplateSearch] = useState("");
  const [packSearch, setPackSearch] = useState("");
  const [selectedPackFilePaths, setSelectedPackFilePaths] = useState<string[]>([]);
  const svgRef = useRef<SVGSVGElement | null>(null);

  useEffect(() => {
    if (!document?.curves.length) {
      setSelectedCurvePath("");
      setSelectedKnotIndex(null);
      return;
    }
    if (!document.curves.some((curve) => curve.path === selectedCurvePath)) {
      setSelectedCurvePath(document.curves[0].path);
      setSelectedKnotIndex(null);
    }
  }, [document, selectedCurvePath]);

  const selectedCurve =
    document?.curves.find((curve) => curve.path === selectedCurvePath) ?? document?.curves[0] ?? null;
  const points = useMemo(
    () => (selectedCurve && document ? toPlotPoints(selectedCurve, patches, document.path) : []),
    [document, patches, selectedCurve],
  );
  const scale = useMemo(() => buildScale(points, showValue2, showValue3), [points, showValue2, showValue3]);
  const selectedPoint = points.find((point) => point.knot.index === selectedKnotIndex) ?? null;
  const mainPath = toPath(points, scale, "y1");
  const value2Path = showValue2 ? toPath(points, scale, "y2") : "";
  const value3Path = showValue3 ? toPath(points, scale, "y3") : "";
  const [xDraft, setXDraft] = useState("");
  const [yDraft, setYDraft] = useState("");
  const [knotEditorError, setKnotEditorError] = useState<string | null>(null);
  const weaponTemplates = useMemo(
    () => templates.filter((template) => template.group === "weapon"),
    [templates],
  );
  const selectedTemplate = weaponTemplates.find((template) => template.id === selectedTemplateId) ?? null;
  const visibleTemplates = useMemo(() => {
    const query = templateSearch.trim().toLowerCase();
    if (!query) {
      return weaponTemplates;
    }

    return weaponTemplates.filter((template) => {
      const searchable = `${template.name} ${template.file_name} ${template.group}`.toLowerCase();
      return searchable.includes(query);
    });
  }, [templateSearch, weaponTemplates]);

  const visiblePackFiles = useMemo(() => {
    const query = packSearch.trim().toLowerCase();
    const sorted = [...files].sort((left, right) => left.name.localeCompare(right.name));
    if (!query) {
      return sorted;
    }

    return sorted.filter((file) => {
      const searchable = `${file.name} ${file.path} ${file.kind}`.toLowerCase();
      return searchable.includes(query);
    });
  }, [files, packSearch]);

  useEffect(() => {
    if (!isPackPickerOpen) {
      return;
    }

    setSelectedPackFilePaths((current) => {
      if (current.length > 0) {
        return current.filter((path) => files.some((file) => file.path === path));
      }
      if (selectedFile) {
        return [selectedFile.path];
      }
      return [];
    });
  }, [files, isPackPickerOpen, selectedFile]);

  useEffect(() => {
    if (!selectedPoint) {
      setXDraft("");
      setYDraft("");
      setKnotEditorError(null);
      return;
    }

    setXDraft(formatNumber(selectedPoint.x));
    setYDraft(formatNumber(selectedPoint.y1));
    setKnotEditorError(null);
  }, [selectedPoint?.knot.index, selectedPoint?.x, selectedPoint?.y1]);

  function handlePointerMove(event: PointerEvent<SVGSVGElement>) {
    if (draggingKnotIndex === null || !scale) {
      return;
    }
    const point = svgPointFromEvent(event);
    const plotPoint = points.find((item) => item.knot.index === draggingKnotIndex);
    if (!point || !plotPoint) {
      return;
    }

    const x = screenToDataX(clamp(point.x, scale.left, scale.right), scale);
    const y = screenToDataY(clamp(point.y, scale.top, scale.bottom), scale);
    const newValue = [
      formatNumber(x),
      formatNumber(y),
      formatNumber(plotPoint.y2),
      formatNumber(plotPoint.y3),
    ].join(",");
    onFieldChange(plotPoint.field, newValue);
  }

  function handlePointerEnd() {
    setDraggingKnotIndex(null);
  }

  function commitSelectedKnot() {
    if (!selectedPoint) {
      return;
    }

    const x = Number(xDraft.trim());
    const y = Number(yDraft.trim());
    if (!Number.isFinite(x) || !Number.isFinite(y)) {
      setKnotEditorError("X and Y must be finite numbers.");
      return;
    }

    const newValue = [
      formatNumber(x),
      formatNumber(y),
      formatNumber(selectedPoint.y2),
      formatNumber(selectedPoint.y3),
    ].join(",");
    setKnotEditorError(null);
    onFieldChange(selectedPoint.field, newValue);
  }

  function resetSelectedKnotDraft() {
    if (!selectedPoint) {
      return;
    }

    setXDraft(formatNumber(selectedPoint.x));
    setYDraft(formatNumber(selectedPoint.y1));
    setKnotEditorError(null);
  }

  function handleEditorKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key === "Enter") {
      commitSelectedKnot();
      event.currentTarget.blur();
    }
    if (event.key === "Escape") {
      resetSelectedKnotDraft();
      event.currentTarget.blur();
    }
  }

  function togglePackFile(path: string) {
    setSelectedPackFilePaths((current) =>
      current.includes(path) ? current.filter((entry) => entry !== path) : [...current, path],
    );
  }

  function handlePackSelection() {
    onPackWeaponLibrary(selectedPackFilePaths);
  }

  function fileHasPendingPatches(filePath: string) {
    return Array.from(patches.values()).some((patch) => patch.file_path === filePath);
  }

  function svgPointFromEvent(event: PointerEvent<SVGSVGElement>) {
    const svg = svgRef.current;
    if (!svg) {
      return null;
    }
    const point = svg.createSVGPoint();
    point.x = event.clientX;
    point.y = event.clientY;
    const matrix = svg.getScreenCTM();
    return matrix ? point.matrixTransform(matrix.inverse()) : null;
  }

  return (
    <section className="main-panel">
      <div className="panel-header">
        <div>
          <h1>Weapon XML Tool</h1>
          <span>{selectedFile ? selectedFile.path : "Load a workspace and select a weapon XML file"}</span>
        </div>
        <div className="toolbar-cluster">
          <button>Ignore AI</button>
          <button onClick={onOpenTemplatePicker}>Template</button>
          <button onClick={onOpenPackPicker} disabled={files.length === 0 || isPacking}>
            {isPacking ? "Packing..." : "Pack"}
          </button>
          <button onClick={onSavePatches} disabled={!canSaveCurrentWeapon || isSaving}>
            {isSaving ? "Saving..." : "Save Patches"}
          </button>
        </div>
      </div>

      <div className="tool-grid">
        <div className="panel graph-panel">
          <h2>Selected Knot</h2>
          {!selectedPoint ? (
            <div className="knot-editor-empty">Select a knot to edit values</div>
          ) : (
            <div className="knot-editor">
              <div className="knot-editor-meta">
                <span>{selectedCurve?.name ?? "Curve"}</span>
                <strong>Knot #{selectedPoint.knot.index + 1}</strong>
              </div>
              <div className="knot-editor-fields">
                <label>
                  <span>X / Value[0]</span>
                  <input
                    className={knotEditorError ? "knot-editor-input invalid" : "knot-editor-input"}
                    value={xDraft}
                    onChange={(event) => setXDraft(event.target.value)}
                    onBlur={commitSelectedKnot}
                    onKeyDown={handleEditorKeyDown}
                    spellCheck={false}
                  />
                </label>
                <label>
                  <span>Y / Value[1]</span>
                  <input
                    className={knotEditorError ? "knot-editor-input invalid" : "knot-editor-input"}
                    value={yDraft}
                    onChange={(event) => setYDraft(event.target.value)}
                    onBlur={commitSelectedKnot}
                    onKeyDown={handleEditorKeyDown}
                    spellCheck={false}
                  />
                </label>
              </div>
              <div className="knot-editor-readonly">
                <span>Value[2] {formatNumber(selectedPoint.y2)}</span>
                <span>Value[3] {formatNumber(selectedPoint.y3)}</span>
                <span>Info {selectedPoint.knot.info_components?.map(formatNumber).join(",") ?? "-"}</span>
                <span>Type {selectedPoint.knot.knot_type ?? "-"}</span>
              </div>
              {knotEditorError && <div className="knot-editor-error">{knotEditorError}</div>}
            </div>
          )}
        </div>

        <div className="panel curve-panel">
          <div className="curve-title-row">
            <h2>Curve Editor</h2>
            <select
              className="curve-select"
              value={selectedCurve?.path ?? ""}
              onChange={(event) => {
                setSelectedCurvePath(event.target.value);
                setSelectedKnotIndex(null);
              }}
              disabled={!document?.curves.length}
            >
              {!document?.curves.length && <option value="">No curves</option>}
              {document?.curves.map((curve) => (
                <option key={curve.path} value={curve.path}>
                  {curve.name} ({curve.actual_knots})
                </option>
              ))}
            </select>
          </div>

          <div className="curve-controls">
            <label>
              <input
                type="checkbox"
                checked={showValue2}
                onChange={(event) => setShowValue2(event.target.checked)}
              />
              Value[2]
            </label>
            <label>
              <input
                type="checkbox"
                checked={showValue3}
                onChange={(event) => setShowValue3(event.target.checked)}
              />
              Value[3]
            </label>
            {selectedCurve && (
              <span>
                hidNumKnots {selectedCurve.hid_num_knots ?? "-"} / actual {selectedCurve.actual_knots}
              </span>
            )}
          </div>

          <div className="curve-workspace">
            <div className="curve-plot-frame">
              {points.length === 0 || !scale ? (
                <div className="curve-empty">Select an indexed XML curve with valid Value knots</div>
              ) : (
                <svg
                  ref={svgRef}
                  className="curve-svg"
                  viewBox={`0 0 ${viewBoxWidth} ${viewBoxHeight}`}
                  role="img"
                  onPointerMove={handlePointerMove}
                  onPointerUp={handlePointerEnd}
                  onPointerCancel={handlePointerEnd}
                >
                  {gridLines(scale).map((line) => (
                    <line
                      key={line.key}
                      className="curve-grid-line"
                      x1={line.x1}
                      y1={line.y1}
                      x2={line.x2}
                      y2={line.y2}
                    />
                  ))}
                  <line className="curve-axis-line" x1={scale.left} y1={scale.bottom} x2={scale.right} y2={scale.bottom} />
                  <line className="curve-axis-line" x1={scale.left} y1={scale.top} x2={scale.left} y2={scale.bottom} />
                  <text className="curve-axis-label" x={scale.left} y={scale.bottom + 18}>
                    {formatNumber(scale.minX)}
                  </text>
                  <text className="curve-axis-label" x={scale.right - 42} y={scale.bottom + 18}>
                    {formatNumber(scale.maxX)}
                  </text>
                  <text className="curve-axis-label" x={8} y={scale.top + 5}>
                    {formatNumber(scale.maxY)}
                  </text>
                  <text className="curve-axis-label" x={8} y={scale.bottom}>
                    {formatNumber(scale.minY)}
                  </text>
                  {value2Path && <path className="curve-line overlay-two" d={value2Path} />}
                  {value3Path && <path className="curve-line overlay-three" d={value3Path} />}
                  <path className="curve-line main" d={mainPath} />
                  {points.map((point) => {
                    const cx = dataToScreenX(point.x, scale);
                    const cy = dataToScreenY(point.y1, scale);
                    const selected = selectedKnotIndex === point.knot.index;
                    return (
                      <circle
                        key={point.knot.index}
                        className={selected ? "curve-knot selected" : "curve-knot"}
                        cx={cx}
                        cy={cy}
                        r={selected ? 6 : 4.5}
                        tabIndex={0}
                        onPointerDown={(event) => {
                          event.currentTarget.setPointerCapture(event.pointerId);
                          setDraggingKnotIndex(point.knot.index);
                          setSelectedKnotIndex(point.knot.index);
                        }}
                        onPointerUp={(event) => {
                          event.currentTarget.releasePointerCapture(event.pointerId);
                          handlePointerEnd();
                        }}
                      />
                    );
                  })}
                </svg>
              )}
            </div>

            <div className="curve-knot-list">
              {points.map((point) => (
                <button
                  key={point.knot.index}
                  className={selectedKnotIndex === point.knot.index ? "curve-knot-row selected" : "curve-knot-row"}
                  onClick={() => setSelectedKnotIndex(point.knot.index)}
                >
                  <span>#{point.knot.index + 1}</span>
                  <strong>
                    X {formatNumber(point.x)} / Y {formatNumber(point.y1)}
                  </strong>
                  <em>
                    V2 {formatNumber(point.y2)} / V3 {formatNumber(point.y3)} / Type {point.knot.knot_type ?? "-"}
                  </em>
                </button>
              ))}
            </div>
          </div>
        </div>
      </div>

      {isPackPickerOpen ? (
        <div className="template-modal-backdrop" role="presentation">
          <div className="pack-modal" role="dialog" aria-modal="true" aria-labelledby="pack-modal-title">
            <div className="template-modal-header">
              <div>
                <h2 id="pack-modal-title">Pack Weapon Library</h2>
                <span>
                  {selectedPackFilePaths.length} of {files.length} workspace file(s) selected
                </span>
              </div>
              <button onClick={onClosePackPicker} disabled={isPacking}>
                Close
              </button>
            </div>

            <input
              className="template-search-input"
              placeholder="Search workspace XML files"
              value={packSearch}
              onChange={(event) => setPackSearch(event.target.value)}
              disabled={isPacking}
            />

            <div className="pack-modal-body">
              <div className="pack-file-list">
                {visiblePackFiles.length === 0 ? (
                  <div className="template-empty">No workspace XML files match search</div>
                ) : (
                  visiblePackFiles.map((file) => {
                    const selected = selectedPackFilePaths.includes(file.path);
                    const hasPatches = fileHasPendingPatches(file.path);
                    return (
                      <label
                        key={file.id}
                        className={selected ? "pack-file-row selected" : "pack-file-row"}
                      >
                        <input
                          type="checkbox"
                          checked={selected}
                          onChange={() => togglePackFile(file.path)}
                          disabled={isPacking}
                        />
                        <span>{file.name}</span>
                        <strong>{file.kind}</strong>
                        {hasPatches ? <em>Pending patches</em> : <em>{file.path}</em>}
                      </label>
                    );
                  })
                )}
              </div>

              <div className="pack-report-panel">
                <h2>Pack Report</h2>
                {packStatus ? <div className={`template-status ${packStatus.status}`}>{packStatus.message}</div> : null}
                {packReport ? (
                  <div className="pack-report-content">
                    <div className="pack-report-meta">
                      <span>Exit-Code {packReport.exit_code}</span>
                      <span>Output Folder {packReport.output_folder}</span>
                      <span>Working Dir {packReport.working_directory}</span>
                      <span>weapon.lib.xml {packReport.weapon_lib_xml_path}</span>
                      <span>Temp Folder {packReport.temp_folder}</span>
                      {packReport.output_files.length > 0 ? (
                        <span>Output {packReport.output_files.join(", ")}</span>
                      ) : null}
                    </div>
                    <label>
                      <span>stdout</span>
                      <textarea className="pack-report-output" readOnly value={packReport.stdout || "(empty)"} />
                    </label>
                    <label>
                      <span>stderr</span>
                      <textarea className="pack-report-output" readOnly value={packReport.stderr || "(empty)"} />
                    </label>
                  </div>
                ) : (
                  <div className="template-empty">Pack output appears here after running the external tool.</div>
                )}
              </div>
            </div>

            <div className="template-modal-footer">
              <button onClick={onClosePackPicker} disabled={isPacking}>
                Cancel
              </button>
              <button
                onClick={handlePackSelection}
                disabled={selectedPackFilePaths.length === 0 || isPacking}
              >
                {isPacking ? "Packing..." : "Pack Selected Files"}
              </button>
            </div>
          </div>
        </div>
      ) : null}

      {isTemplatePickerOpen ? (
        <div className="template-modal-backdrop" role="presentation">
          <div className="template-modal" role="dialog" aria-modal="true" aria-labelledby="template-modal-title">
            <div className="template-modal-header">
              <div>
                <h2 id="template-modal-title">Template Import</h2>
                <span>
                  {visibleTemplates.length} of {weaponTemplates.length} template(s)
                </span>
              </div>
              <button onClick={onCloseTemplatePicker} disabled={isImportingTemplate}>
                Close
              </button>
            </div>

            <input
              className="template-search-input"
              placeholder="Search templates by name or file"
              value={templateSearch}
              onChange={(event) => setTemplateSearch(event.target.value)}
              disabled={isImportingTemplate}
            />

            <div className="template-modal-body">
              <div className="template-result-list">
                {visibleTemplates.length === 0 ? (
                  <div className="template-empty">No templates match search</div>
                ) : (
                  visibleTemplates.map((template) => (
                    <button
                      key={template.id}
                      className={template.id === selectedTemplateId ? "template-result selected" : "template-result"}
                      onClick={() => onSelectTemplate(template.id)}
                      disabled={isImportingTemplate}
                    >
                      <span>{template.name}</span>
                      <strong>{template.file_name}</strong>
                      <em>{template.group}</em>
                    </button>
                  ))
                )}
              </div>

              <div className="template-selection-panel">
                <h2>Selected</h2>
                {selectedTemplate ? (
                  <div className="template-selection">
                    <span>{selectedTemplate.name}</span>
                    <strong>{selectedTemplate.file_name}</strong>
                    <em>{selectedTemplate.group}</em>
                  </div>
                ) : (
                  <div className="template-empty">Select a template to import</div>
                )}
                {templateImportStatus ? (
                  <div className={`template-status ${templateImportStatus.status}`}>
                    {templateImportStatus.message}
                  </div>
                ) : null}
              </div>
            </div>

            <div className="template-modal-footer">
              <button onClick={onCloseTemplatePicker} disabled={isImportingTemplate}>
                Cancel
              </button>
              <button onClick={onImportTemplate} disabled={!selectedTemplateId || isImportingTemplate}>
                {isImportingTemplate ? "Importing..." : "Import Template"}
              </button>
            </div>
          </div>
        </div>
      ) : null}
    </section>
  );
}

function toPlotPoints(curve: CurveSummary, patches: Map<string, TextPatch>, filePath: string): PlotPoint[] {
  return curve.knots.flatMap((knot) => {
    if (!knot.value_field) {
      return [];
    }
    const value = getFieldDisplayValue(patches, knot.value_field, filePath);
    const components = parseVector(value) ?? knot.value_components;
    if (!components || components.length !== 4) {
      return [];
    }

    return [
      {
        knot,
        x: components[0],
        y1: components[1],
        y2: components[2],
        y3: components[3],
        field: knot.value_field,
      },
    ];
  });
}

function parseVector(value: string): number[] | null {
  const parts = value.split(",");
  if (parts.length !== 4) {
    return null;
  }
  const components = parts.map((part) => Number(part.trim()));
  return components.every((component) => Number.isFinite(component)) ? components : null;
}

function buildScale(points: PlotPoint[], showValue2: boolean, showValue3: boolean): PlotScale | null {
  if (points.length === 0) {
    return null;
  }

  const xValues = points.map((point) => point.x);
  const yValues = points.flatMap((point) => [
    point.y1,
    ...(showValue2 ? [point.y2] : []),
    ...(showValue3 ? [point.y3] : []),
  ]);
  const [minX, maxX] = paddedDomain(Math.min(...xValues), Math.max(...xValues));
  const [minY, maxY] = paddedDomain(Math.min(...yValues), Math.max(...yValues));

  return {
    ...plotScale,
    minX,
    maxX,
    minY,
    maxY,
  };
}

function paddedDomain(min: number, max: number): [number, number] {
  if (min === max) {
    const pad = Math.abs(min) > 0 ? Math.abs(min) * 0.1 : 1;
    return [min - pad, max + pad];
  }
  const pad = (max - min) * 0.08;
  return [min - pad, max + pad];
}

function toPath(points: PlotPoint[], scale: PlotScale | null, key: "y1" | "y2" | "y3") {
  if (!scale || points.length === 0) {
    return "";
  }
  return points
    .map((point, index) => {
      const x = dataToScreenX(point.x, scale);
      const y = dataToScreenY(point[key], scale);
      return `${index === 0 ? "M" : "L"} ${x} ${y}`;
    })
    .join(" ");
}

function dataToScreenX(value: number, scale: PlotScale) {
  const ratio = (value - scale.minX) / (scale.maxX - scale.minX);
  return scale.left + ratio * (scale.right - scale.left);
}

function dataToScreenY(value: number, scale: PlotScale) {
  const ratio = (value - scale.minY) / (scale.maxY - scale.minY);
  return scale.bottom - ratio * (scale.bottom - scale.top);
}

function screenToDataX(value: number, scale: PlotScale) {
  const ratio = (value - scale.left) / (scale.right - scale.left);
  return scale.minX + ratio * (scale.maxX - scale.minX);
}

function screenToDataY(value: number, scale: PlotScale) {
  const ratio = (scale.bottom - value) / (scale.bottom - scale.top);
  return scale.minY + ratio * (scale.maxY - scale.minY);
}

function gridLines(scale: PlotScale) {
  const lines = [];
  for (let index = 0; index <= 4; index += 1) {
    const x = scale.left + ((scale.right - scale.left) / 4) * index;
    const y = scale.top + ((scale.bottom - scale.top) / 4) * index;
    lines.push({ key: `x-${index}`, x1: x, y1: scale.top, x2: x, y2: scale.bottom });
    lines.push({ key: `y-${index}`, x1: scale.left, y1: y, x2: scale.right, y2: y });
  }
  return lines;
}

function clamp(value: number, min: number, max: number) {
  return Math.min(Math.max(value, min), max);
}

function formatNumber(value: number) {
  if (!Number.isFinite(value)) {
    return "0";
  }
  if (Math.abs(value) < 0.000001) {
    return "0";
  }
  return Number(value.toFixed(6)).toString();
}
