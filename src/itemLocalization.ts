import { getFieldDisplayValue } from "./patches";
import type {
  CustomLocalizationEntry,
  LocalizationIndex,
  LocalizationPendingEntry,
  XmlDocumentIndex,
  XmlField,
} from "./types";

export const ITEM_LOCALIZATION_OBJECT_NAMES = [
  "locstridItemNameId",
  "locstridItemDescriptionId",
  "locstridItemLongDescriptionId",
] as const;

export type ItemLocalizationObjectName = (typeof ITEM_LOCALIZATION_OBJECT_NAMES)[number];

export const ITEM_LOCALIZATION_LABELS: Record<ItemLocalizationObjectName, string> = {
  locstridItemNameId: "Item Name",
  locstridItemDescriptionId: "Item Description",
  locstridItemLongDescriptionId: "Item Long Description",
};

export const DEFAULT_LOCALIZATION_ID_START = 19001000;

export type ItemLocalizationResolvedStatus = "missing" | "original" | "saved" | "pending" | "unknown";

export interface ItemLocalizationFieldRow {
  objectName: ItemLocalizationObjectName;
  label: string;
  localizationField: XmlField | null;
  lineId: string | null;
  resolvedText: string | null;
  status: ItemLocalizationResolvedStatus;
  hasPending: boolean;
  hasSavedCustom: boolean;
}

export interface LocalizationDiffRow {
  key: string;
  lineId: string;
  oldText: string | null;
  newText: string;
  isNew: boolean;
}

export function getLocalizationPendingKey(filePath: string, objectName: string): string {
  return `${filePath}::${objectName}`;
}

export function findItemLocalizationField(
  fields: XmlField[],
  objectName: ItemLocalizationObjectName,
): XmlField | null {
  return (
    fields.find(
      (field) =>
        field.name === "LocalizationId" &&
        field.field_type === "Int64" &&
        field.object_path.split("/").pop() === objectName,
    ) ?? null
  );
}

export function resolveLocalizationObjectNameFromField(
  field: XmlField,
): ItemLocalizationObjectName | null {
  if (field.name !== "LocalizationId" || field.field_type !== "Int64") {
    return null;
  }

  const objectName = field.object_path.split("/").pop();
  if (!objectName) {
    return null;
  }

  return ITEM_LOCALIZATION_OBJECT_NAMES.find((name) => name === objectName) ?? null;
}

export function buildLocalizationRowLookup(
  rows: ItemLocalizationFieldRow[],
): Map<ItemLocalizationObjectName, ItemLocalizationFieldRow> {
  return new Map(rows.map((row) => [row.objectName, row]));
}

export function buildItemLocalizationFieldRows(
  document: XmlDocumentIndex | null,
  filePath: string,
  itemPatches: Map<string, import("./types").TextPatch>,
  localizationIndex: LocalizationIndex | null,
  savedCustomEntries: Map<string, CustomLocalizationEntry>,
  localizationPendingEntries: Map<string, LocalizationPendingEntry>,
): ItemLocalizationFieldRow[] {
  if (!document) {
    return [];
  }

  return ITEM_LOCALIZATION_OBJECT_NAMES.map((objectName) => {
    const localizationField = findItemLocalizationField(document.fields, objectName);
    const pendingKey = getLocalizationPendingKey(filePath, objectName);
    const pending = localizationPendingEntries.get(pendingKey) ?? null;

    const lineId = localizationField
      ? getFieldDisplayValue(itemPatches, localizationField, filePath).trim()
      : null;

    if (!localizationField || !lineId) {
      return {
        objectName,
        label: ITEM_LOCALIZATION_LABELS[objectName],
        localizationField,
        lineId,
        resolvedText: null,
        status: "missing" as const,
        hasPending: Boolean(pending),
        hasSavedCustom: false,
      };
    }

    if (pending) {
      return {
        objectName,
        label: ITEM_LOCALIZATION_LABELS[objectName],
        localizationField,
        lineId: pending.lineId,
        resolvedText: pending.text,
        status: "pending" as const,
        hasPending: true,
        hasSavedCustom: savedCustomEntries.has(pending.lineId),
      };
    }

    const saved = savedCustomEntries.get(lineId) ?? null;
    if (saved) {
      return {
        objectName,
        label: ITEM_LOCALIZATION_LABELS[objectName],
        localizationField,
        lineId,
        resolvedText: saved.value,
        status: "saved" as const,
        hasPending: false,
        hasSavedCustom: true,
      };
    }

    const original = localizationIndex?.entries.find(
      (entry) => entry.line_id.toString() === lineId,
    );
    if (original) {
      return {
        objectName,
        label: ITEM_LOCALIZATION_LABELS[objectName],
        localizationField,
        lineId,
        resolvedText: original.value,
        status: "original" as const,
        hasPending: false,
        hasSavedCustom: false,
      };
    }

    return {
      objectName,
      label: ITEM_LOCALIZATION_LABELS[objectName],
      localizationField,
      lineId,
      resolvedText: null,
      status: "unknown" as const,
      hasPending: false,
      hasSavedCustom: false,
    };
  });
}

export function collectReservedLocalizationLineIds(
  localizationIndex: LocalizationIndex | null,
  savedCustomEntries: Map<string, CustomLocalizationEntry>,
  localizationPendingEntries: Map<string, LocalizationPendingEntry>,
): number[] {
  const reserved = new Set<number>();

  for (const entry of localizationIndex?.entries ?? []) {
    reserved.add(entry.line_id);
  }
  for (const entry of savedCustomEntries.values()) {
    const parsed = Number.parseInt(entry.line_id, 10);
    if (!Number.isNaN(parsed)) {
      reserved.add(parsed);
    }
  }
  for (const entry of localizationPendingEntries.values()) {
    const parsed = Number.parseInt(entry.lineId, 10);
    if (!Number.isNaN(parsed)) {
      reserved.add(parsed);
    }
  }

  return [...reserved];
}

export function upsertLocalizationPendingEntry(
  pending: Map<string, LocalizationPendingEntry>,
  entry: LocalizationPendingEntry,
): Map<string, LocalizationPendingEntry> {
  const next = new Map(pending);
  next.set(entry.key, entry);
  return next;
}

export function buildLocalizationDiffRows(
  localizationPendingEntries: Map<string, LocalizationPendingEntry>,
): LocalizationDiffRow[] {
  return [...localizationPendingEntries.values()].map((entry) => ({
    key: entry.key,
    lineId: entry.lineId,
    oldText: entry.previousText,
    newText: entry.text,
    isNew: entry.previousLineId !== entry.lineId || entry.previousText === null,
  }));
}

export function savedCustomEntriesToMap(
  entries: CustomLocalizationEntry[],
): Map<string, CustomLocalizationEntry> {
  const map = new Map<string, CustomLocalizationEntry>();
  for (const entry of entries) {
    map.set(entry.line_id, entry);
  }
  return map;
}

export function mergeCustomEntriesForSave(
  savedCustomEntries: Map<string, CustomLocalizationEntry>,
  localizationPendingEntries: Map<string, LocalizationPendingEntry>,
): CustomLocalizationEntry[] {
  const merged = new Map<string, CustomLocalizationEntry>();
  for (const entry of savedCustomEntries.values()) {
    merged.set(entry.line_id, { ...entry });
  }
  for (const pending of localizationPendingEntries.values()) {
    merged.set(pending.lineId, {
      line_id: pending.lineId,
      value: pending.text,
    });
  }
  return [...merged.values()];
}

export function validateLocalizationSaveContext(
  document: XmlDocumentIndex | null,
  filePath: string,
  itemPatches: Map<string, import("./types").TextPatch>,
  savedCustomEntries: Map<string, CustomLocalizationEntry>,
  localizationPendingEntries: Map<string, LocalizationPendingEntry>,
): string[] {
  if (!document) {
    return [];
  }

  const errors: string[] = [];
  const pendingLineIds = new Set(
    [...localizationPendingEntries.values()].map((entry) => entry.lineId),
  );

  for (const objectName of ITEM_LOCALIZATION_OBJECT_NAMES) {
    const field = findItemLocalizationField(document.fields, objectName);
    if (!field) {
      continue;
    }

    const effectiveLineId = getFieldDisplayValue(itemPatches, field, filePath).trim();
    if (!effectiveLineId) {
      continue;
    }

    const isPatched = getFieldDisplayValue(itemPatches, field, filePath).trim() !== field.value.trim();
    const saved = savedCustomEntries.get(effectiveLineId);
    const pendingForField = localizationPendingEntries.get(
      getLocalizationPendingKey(filePath, objectName),
    );

    if (pendingForField) {
      if (pendingForField.lineId !== effectiveLineId) {
        errors.push(
          `${ITEM_LOCALIZATION_LABELS[objectName]}: pending localization entry does not match item LocalizationId ${effectiveLineId}.`,
        );
      }
      continue;
    }

    if (saved) {
      continue;
    }

    if (isPatched) {
      errors.push(
        `${ITEM_LOCALIZATION_LABELS[objectName]}: item references LocalizationId ${effectiveLineId}, but no matching custom localization entry is pending for save.`,
      );
    }
  }

  if (localizationPendingEntries.size > 0) {
    for (const pending of localizationPendingEntries.values()) {
      if (!pendingLineIds.has(pending.lineId)) {
        continue;
      }
      if (!pending.text.trim()) {
        errors.push(`Localization entry ${pending.lineId} has empty text.`);
      }
    }
  }

  return errors;
}

export function formatResolvedLocalizationText(row: ItemLocalizationFieldRow): string {
  if (row.status === "missing") {
    return "— (field missing)";
  }
  if (row.status === "unknown" && row.lineId) {
    return `— (unknown ID ${row.lineId})`;
  }
  if (!row.resolvedText) {
    return "—";
  }
  return row.resolvedText;
}
