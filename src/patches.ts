import type { EntityAttributeSpan, TextPatch, XmlField } from "./types";

export function normalizeComparablePath(path: string): string {
  return path
    .trim()
    .replace(/\\/g, "/")
    .replace(/^\/\/\?\//, "")
    .replace(/\/+$/, "");
}

export function pathsReferToSameFile(left: string, right: string): boolean {
  return normalizeComparablePath(left).toLowerCase() === normalizeComparablePath(right).toLowerCase();
}

export function collectPendingPatchFilePaths(
  ...patchMaps: Map<string, TextPatch>[]
): ReadonlySet<string> {
  const paths = new Set<string>();
  for (const map of patchMaps) {
    for (const patch of map.values()) {
      paths.add(normalizeComparablePath(patch.file_path).toLowerCase());
    }
  }
  return paths;
}

export function fileHasPendingPatches(
  pendingPaths: ReadonlySet<string>,
  filePath: string,
): boolean {
  return pendingPaths.has(normalizeComparablePath(filePath).toLowerCase());
}

export function patchKey(filePath: string, valueStart: number, valueEnd: number): string {
  return `${filePath}:${valueStart}:${valueEnd}`;
}

export function getFieldDisplayValue(
  patches: Map<string, TextPatch>,
  field: XmlField,
  filePath: string,
): string {
  return findPatchForField(patches, field, filePath)?.new_text ?? field.value;
}

export function findPatchForField(
  patches: Map<string, TextPatch>,
  field: XmlField,
  filePath: string,
): TextPatch | undefined {
  const directKey = patchKey(filePath, field.value_start, field.value_end);
  const direct = patches.get(directKey);
  if (direct) {
    return direct;
  }
  return patchesToArray(patches).find(
    (patch) =>
      pathsReferToSameFile(patch.file_path, filePath) &&
      patch.value_start === field.value_start &&
      patch.value_end === field.value_end,
  );
}

export function upsertPatch(
  patches: Map<string, TextPatch>,
  field: XmlField,
  filePath: string,
  newValue: string,
): Map<string, TextPatch> {
  const key = patchKey(filePath, field.value_start, field.value_end);
  const next = new Map(patches);

  for (const [existingKey, patch] of patches) {
    if (
      pathsReferToSameFile(patch.file_path, filePath) &&
      patch.value_start === field.value_start &&
      patch.value_end === field.value_end &&
      existingKey !== key
    ) {
      next.delete(existingKey);
    }
  }

  if (newValue === field.value) {
    next.delete(key);
  } else {
    next.set(key, {
      file_path: filePath,
      label: field.path,
      value_start: field.value_start,
      value_end: field.value_end,
      old_text: field.value,
      new_text: newValue,
    });
  }

  return next;
}

export function patchesToArray(patches: Map<string, TextPatch>): TextPatch[] {
  return Array.from(patches.values());
}

export function filterPatchesByFile(
  patches: Map<string, TextPatch>,
  filePath: string | null,
): TextPatch[] {
  if (!filePath) {
    return [];
  }
  return patchesToArray(patches).filter((patch) => patch.file_path === filePath);
}

export function filterPatchesReferencingPath(
  patches: Map<string, TextPatch>,
  filePath: string | null,
): TextPatch[] {
  if (!filePath) {
    return [];
  }
  return patchesToArray(patches).filter((patch) => pathsReferToSameFile(patch.file_path, filePath));
}

export function clearPatchesReferencingPath(
  patches: Map<string, TextPatch>,
  filePath: string,
): Map<string, TextPatch> {
  const next = new Map<string, TextPatch>();
  for (const patch of patches.values()) {
    if (!pathsReferToSameFile(patch.file_path, filePath)) {
      next.set(patchKey(patch.file_path, patch.value_start, patch.value_end), patch);
    }
  }
  return next;
}

export function remapPatchFilePaths(patches: TextPatch[], savePath: string): TextPatch[] {
  return patches.map((patch) => ({ ...patch, file_path: savePath }));
}

export function dedupePatchesBySpan(patches: TextPatch[]): TextPatch[] {
  const bySpan = new Map<string, TextPatch>();
  for (const patch of patches) {
    bySpan.set(`${patch.value_start}:${patch.value_end}`, patch);
  }
  return Array.from(bySpan.values());
}

export function countOtherFilesWithPatches(
  patches: Map<string, TextPatch>,
  filePath: string | null,
): number {
  const otherFiles = new Set<string>();
  for (const patch of patches.values()) {
    if (patch.file_path !== filePath) {
      otherFiles.add(patch.file_path);
    }
  }
  return otherFiles.size;
}

export function clearPatchesForFile(
  patches: Map<string, TextPatch>,
  filePath: string,
): Map<string, TextPatch> {
  const next = new Map<string, TextPatch>();
  for (const patch of patches.values()) {
    if (patch.file_path !== filePath) {
      next.set(patchKey(patch.file_path, patch.value_start, patch.value_end), patch);
    }
  }
  return next;
}

export function mergePatches(
  patches: Map<string, TextPatch>,
  incoming: TextPatch[],
): Map<string, TextPatch> {
  const next = new Map(patches);
  for (const patch of incoming) {
    next.set(patchKey(patch.file_path, patch.value_start, patch.value_end), patch);
  }
  return next;
}

export function isEntityTemplateInsertPatch(patch: TextPatch): boolean {
  return (
    patch.value_start === patch.value_end &&
    patch.old_text === "" &&
    /^insert EntityReference/i.test(patch.label)
  );
}

export function clearEntityDepLoadInsertPatchesForFile(
  patches: Map<string, TextPatch>,
  filePath: string,
): Map<string, TextPatch> {
  const next = new Map<string, TextPatch>();
  for (const patch of patches.values()) {
    if (pathsReferToSameFile(patch.file_path, filePath) && isEntityDepLoadInsertPatch(patch)) {
      continue;
    }
    next.set(patchKey(patch.file_path, patch.value_start, patch.value_end), patch);
  }
  return next;
}

export function isEntityDepLoadInsertPatch(patch: TextPatch): boolean {
  return (
    patch.value_start === patch.value_end &&
    patch.old_text === "" &&
    /^insert depload container/i.test(patch.label)
  );
}

export function clearEntityTemplateInsertPatchesForFile(
  patches: Map<string, TextPatch>,
  filePath: string,
): Map<string, TextPatch> {
  const next = new Map<string, TextPatch>();
  for (const patch of patches.values()) {
    if (pathsReferToSameFile(patch.file_path, filePath) && isEntityTemplateInsertPatch(patch)) {
      continue;
    }
    next.set(patchKey(patch.file_path, patch.value_start, patch.value_end), patch);
  }
  return next;
}

export function getEntityAttributeDisplayValue(
  patches: Map<string, TextPatch>,
  span: EntityAttributeSpan,
  filePath: string,
): string {
  return findPatchForEntityAttribute(patches, span, filePath)?.new_text ?? span.value;
}

export function findPatchForEntityAttribute(
  patches: Map<string, TextPatch>,
  span: EntityAttributeSpan,
  filePath: string,
): TextPatch | undefined {
  const directKey = patchKey(filePath, span.value_start, span.value_end);
  const direct = patches.get(directKey);
  if (direct) {
    return direct;
  }
  return patchesToArray(patches).find(
    (patch) =>
      pathsReferToSameFile(patch.file_path, filePath) &&
      patch.value_start === span.value_start &&
      patch.value_end === span.value_end,
  );
}

export const AUTO_DIS_ENTITY_ID_PATCH_LABEL_SUFFIX = " (auto-disEntityId)";

export function buildAutoDisEntityIdPatchLabel(entityIndex: number): string {
  return `EntityReference #${entityIndex + 1} / disEntityId${AUTO_DIS_ENTITY_ID_PATCH_LABEL_SUFFIX}`;
}

export function isAutoDisEntityIdPatch(patch: TextPatch): boolean {
  return patch.label.endsWith(AUTO_DIS_ENTITY_ID_PATCH_LABEL_SUFFIX);
}

export function upsertEntityAttributePatch(
  patches: Map<string, TextPatch>,
  span: EntityAttributeSpan,
  filePath: string,
  label: string,
  newValue: string,
): Map<string, TextPatch> {
  const key = patchKey(filePath, span.value_start, span.value_end);
  const next = new Map(patches);

  for (const [existingKey, patch] of patches) {
    if (
      pathsReferToSameFile(patch.file_path, filePath) &&
      patch.value_start === span.value_start &&
      patch.value_end === span.value_end &&
      existingKey !== key
    ) {
      next.delete(existingKey);
    }
  }

  if (newValue === span.value) {
    next.delete(key);
  } else {
    next.set(key, {
      file_path: filePath,
      label,
      value_start: span.value_start,
      value_end: span.value_end,
      old_text: span.value,
      new_text: newValue,
    });
  }

  return next;
}
