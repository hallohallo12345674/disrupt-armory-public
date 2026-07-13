import type {
  AppSettings,
  BackendValidationMessage,
  EntityAttributeSpan,
  EntityFileModelEntry,
  EntityReferenceEntry,
  EntityTemplateEntry,
  ItemAssignmentState,
  ItemsItemEntrySummary,
  TemplateEntry,
  TextPatch,
  ValidationEntry,
  WorkspaceFile,
  XmlDocumentIndex,
  XmlFileKind,
  XmlField,
  SpkXmlFieldEntry,
  SpkXmlObjectFieldIndex,
  SpkXmlObjectSummary,
} from "./types";
import type { EntityAttributeValidationKind } from "./entityHexFormat";
import { findNextFreeDisEntityId, normalizeSpacedHex } from "./entityHexFormat";
import {
  filterPatchesByFile,
  filterPatchesReferencingPath,
  findPatchForEntityAttribute,
  getEntityAttributeDisplayValue,
  getFieldDisplayValue,
  getSpkObjectIndexFromFieldPath,
  pathsReferToSameFile,
  normalizeComparablePath,
  patchesToArray,
  upsertEntityAttributePatch,
  buildAutoDisEntityIdPatchLabel,
  isAutoDisEntityIdPatch,
} from "./patches";
import { validateLocalizationSaveContext } from "./itemLocalization";
import type { CustomLocalizationEntry, LocalizationPendingEntry } from "./types";

export const ITEM_LIST_STAGING_MARKER = "item_list_staging";

export const ITEM_RELEVANT_FIELD_NAMES = [
  "text_hidName",
  "hidName",
  "hidKey",
  "weaponWeaponParam",
  "itemcategoryItemCategory",
  "text_archItemArchetype",
  "archItemArchetype",
] as const;

export type ItemRelevantFieldName = (typeof ITEM_RELEVANT_FIELD_NAMES)[number];

export const ITEM_RELEVANT_FIELD_LABELS: Record<ItemRelevantFieldName, string> = {
  text_hidName: "Text HID Name",
  hidName: "HID Name",
  hidKey: "HID Key",
  weaponWeaponParam: "Weapon Parameter Link",
  itemcategoryItemCategory: "Shop Item Category",
  text_archItemArchetype: "Archetype UUID",
  archItemArchetype: "Archetype Hash",
};

export interface ItemRelevantFieldRow {
  name: ItemRelevantFieldName;
  label: string;
  field: XmlField | null;
  status: "ok" | "missing";
}

export function isItemWorkspaceFile(file: WorkspaceFile): boolean {
  return file.kind === "WeaponItem";
}

export function isWeaponWorkspaceFile(file: WorkspaceFile): boolean {
  return file.kind === "WeaponParam" || file.kind === "Pistol";
}

export function isEntityWorkspaceFile(file: WorkspaceFile): boolean {
  return file.kind === "EntityLibrary";
}

export function isSpkWorkspaceFile(file: WorkspaceFile): boolean {
  return file.kind === "SpkXml";
}

export interface SpkInspectorGroup {
  name: string;
  fields: SpkXmlFieldEntry[];
}

const SPK_INSPECTOR_GROUP_ORDER = [
  "Common Header",
  "Event Common",
  "SwitchEventDescriptor",
  "PlayEventDescriptor",
  "MultiEventDescriptor",
  "StopEventDescriptor",
  "ResourceDescriptor",
  "SampleResourceDescriptor",
  "SwitchResourceDescriptor",
  "Descriptor",
  "Other",
] as const;

export function getSpkObjectSummaries(document: XmlDocumentIndex | null): SpkXmlObjectSummary[] {
  return document?.spk_xml_index?.objects ?? [];
}

export function getSpkObjectFieldIndex(
  document: XmlDocumentIndex | null,
  objectIndex: number | null,
): SpkXmlObjectFieldIndex | null {
  if (objectIndex == null || !document?.spk_xml_index?.field_index) {
    return null;
  }
  return (
    document.spk_xml_index.field_index.objects.find((entry) => entry.index === objectIndex) ?? null
  );
}

export function formatSpkObjectLabel(obj: SpkXmlObjectSummary): string {
  const nested = obj.nested_resource_type ? ` / ${obj.nested_resource_type}` : "";
  return `${obj.index} — ${obj.recognized_type}${nested} — ${obj.object_id}`;
}

export function filterSpkInspectorFieldRows(
  fields: SpkXmlFieldEntry[],
  searchQuery: string,
  linkableOnly: boolean,
): SpkXmlFieldEntry[] {
  const normalizedQuery = searchQuery.trim().toLowerCase();
  return fields.filter((field) => {
    if (linkableOnly && !field.is_linkable) {
      return false;
    }
    if (!normalizedQuery) {
      return true;
    }
    return (
      field.field_name.toLowerCase().includes(normalizedQuery) ||
      field.field_path.toLowerCase().includes(normalizedQuery) ||
      field.value.toLowerCase().includes(normalizedQuery) ||
      field.group.toLowerCase().includes(normalizedQuery)
    );
  });
}

export function buildSpkInspectorGroups(fields: SpkXmlFieldEntry[]): SpkInspectorGroup[] {
  const grouped = new Map<string, SpkXmlFieldEntry[]>();
  for (const field of fields) {
    const bucket = grouped.get(field.group) ?? [];
    bucket.push(field);
    grouped.set(field.group, bucket);
  }
  const groups: SpkInspectorGroup[] = [];
  for (const name of SPK_INSPECTOR_GROUP_ORDER) {
    const bucket = grouped.get(name);
    if (bucket && bucket.length > 0) {
      groups.push({ name, fields: bucket });
      grouped.delete(name);
    }
  }
  for (const [name, bucket] of grouped.entries()) {
    groups.push({ name, fields: bucket });
  }
  return groups;
}

export function resolveSpkObjectSelectionAfterReload(
  summaries: SpkXmlObjectSummary[],
  previousIndex: number | null,
): number | null {
  if (previousIndex == null) {
    return summaries.length > 0 ? summaries[0].index : null;
  }
  return summaries.some((entry) => entry.index === previousIndex) ? previousIndex : null;
}

export function getSpkWorkspaceSavePath(
  selectedFile: WorkspaceFile | null,
): string | null {
  if (!selectedFile || !isSpkWorkspaceFile(selectedFile)) {
    return null;
  }
  return selectedFile.path;
}

export function hasOpenSpkXmlPatchesForFile(
  spkXmlPatches: Map<string, TextPatch>,
  filePath: string | null,
): boolean {
  if (!filePath) {
    return false;
  }
  return filterPatchesReferencingPath(spkXmlPatches, filePath).length > 0;
}

export function extractSpkIdFromFileName(fileName: string): string | null {
  const lower = fileName.trim().toLowerCase();
  const base = lower.endsWith(".spk.xml")
    ? lower.slice(0, -".spk.xml".length)
    : lower.endsWith(".spk")
      ? lower.slice(0, -".spk".length)
      : null;
  if (!base || base.length !== 8 || !/^[0-9a-f]+$/.test(base)) {
    return null;
  }
  return base.toUpperCase();
}

export function hexSpkIdToDecimal(hexId: string): string {
  const normalized = hexId.trim().toLowerCase();
  const parsed = Number.parseInt(normalized, 16);
  if (!Number.isFinite(parsed) || parsed < 0) {
    throw new Error("Invalid SPK hex id");
  }
  return String(parsed);
}

export function findSpkObjectIdFields(
  document: XmlDocumentIndex | null,
  objectIndex: number,
): { descriptor: SpkXmlFieldEntry | null; container: SpkXmlFieldEntry | null } {
  const objectFields = getSpkObjectFieldIndex(document, objectIndex)?.fields ?? [];
  return {
    descriptor:
      objectFields.find((field) => field.field_path.endsWith(".Id.descriptor")) ?? null,
    container:
      objectFields.find((field) => field.field_path.endsWith(".Id.container_object")) ?? null,
  };
}

export function spkObjectIdMatchesFileName(
  objectId: string,
  fileName: string,
): boolean {
  const fileId = extractSpkIdFromFileName(fileName);
  if (!fileId) {
    return false;
  }
  return objectId.trim().toLowerCase() === fileId.toLowerCase();
}

export function resolvePendingSpkDescriptorRenameId(
  patches: Map<string, TextPatch>,
  filePath: string,
  fileName: string,
  document: XmlDocumentIndex | null,
): string | null {
  const currentFileId = extractSpkIdFromFileName(fileName);
  if (!currentFileId) {
    return null;
  }

  for (const patch of patches.values()) {
    if (!pathsReferToSameFile(patch.file_path, filePath)) {
      continue;
    }
    if (!patch.label.includes(".Id.descriptor")) {
      continue;
    }
    const objectIndex = getSpkObjectIndexFromFieldPath(patch.label);
    if (objectIndex == null) {
      continue;
    }
    const objectSummary = getSpkObjectSummaries(document).find((entry) => entry.index === objectIndex);
    if (!objectSummary || !spkObjectIdMatchesFileName(objectSummary.object_id, fileName)) {
      continue;
    }
    const newId = patch.new_text.trim().toLowerCase();
    if (newId.length !== 8 || !/^[0-9a-f]+$/.test(newId)) {
      return null;
    }
    if (newId === currentFileId.toLowerCase()) {
      return null;
    }
    return newId;
  }

  return null;
}

export function spkSourceMatchesWorkspaceXml(sourceSpkPath: string, xmlPath: string): boolean {
  const sourceId = extractSpkIdFromFileName(sourceSpkPath.split(/[/\\]/).pop() ?? "");
  const xmlId = extractSpkIdFromFileName(xmlPath.split(/[/\\]/).pop() ?? "");
  return sourceId != null && xmlId != null && sourceId === xmlId;
}

export function getSpkDeploadWorkspacePath(workspaceRoot: string | null): string | null {
  return getEntityDepLoadWorkspacePath(workspaceRoot);
}

export function hasOpenSpkDeploadPatchesForFile(
  spkDeploadPatches: Map<string, TextPatch>,
  deplogPath: string | null,
): boolean {
  if (!deplogPath) {
    return false;
  }
  return filterPatchesReferencingPath(spkDeploadPatches, deplogPath).length > 0;
}

export function hasOpenEntityDeploadPatchesForFile(
  entityDeploadPatches: Map<string, TextPatch>,
  deplogPath: string | null,
): boolean {
  if (!deplogPath) {
    return false;
  }
  return filterPatchesReferencingPath(entityDeploadPatches, deplogPath).length > 0;
}

export function formatEntityAttribute(span: EntityAttributeSpan | null | undefined): string {
  return span?.value?.trim() ? span.value : "—";
}

export function getEntityEntries(document: XmlDocumentIndex | null): EntityReferenceEntry[] {
  return document?.entity_library_index?.entries ?? [];
}

export function findEntityEntryByIndex(
  document: XmlDocumentIndex | null,
  entryIndex: number | null,
): EntityReferenceEntry | null {
  if (entryIndex == null || !document?.entity_library_index) {
    return null;
  }

  return (
    document.entity_library_index.entries.find((entry) => entry.entry_index === entryIndex) ?? null
  );
}

export function formatEntityReferenceDropdownLabel(entry: EntityReferenceEntry): string {
  const hidName = formatEntityAttribute(entry.entity_hid_name);
  const uid = formatEntityAttribute(entry.uid);
  let label = `${hidName} — UID ${uid}`;

  const disEntityId = entry.dis_entity_id?.value?.trim();
  if (disEntityId) {
    label += ` — disEntityId ${disEntityId}`;
  }

  return label;
}

export type { EntityAttributeValidationKind };

export type EntityLinkSourceKind =
  | "item_archItemArchetype"
  | "item_hidKey"
  | "weapon_param_hidKey"
  | "weapon_param_itemsBulletItem"
  | "model_file"
  | "spk_file";

export const ENTITY_LINK_BUTTON_LABELS: Record<EntityLinkSourceKind, string> = {
  item_archItemArchetype: "Link from Item archItemArchetype",
  item_hidKey: "Link from Item hidKey",
  weapon_param_hidKey: "Link from Weapon Parameter hidKey",
  weapon_param_itemsBulletItem: "Link from Weapon Parameter itemsBulletItem",
  model_file: "Link from Model File",
  spk_file: "Link SPK",
};

/** Sound-ID attributes in EntityLibrary that reference SPK files (4-byte AA BB CC DD). */
export const ENTITY_SOUND_SPK_ID_ATTRIBUTE_NAMES: ReadonlySet<string> = new Set([
  "sndFireSound",
  "sndFireAutomaticModeStartSound",
  "sndFireAutomaticModeStopSound",
  "sndFireBulletAdrenalineSound",
  "sndFireNoAmmoSound",
  "sndLaserLoopStartSoundId",
  "sndLaserLoopStopSoundId",
  "sndOnReloadCurvePushedSound",
  "sndPickupSound",
  "sndPressTriggerSound",
  "sndReloadSound",
]);

export function isEntitySoundSpkIdAttribute(attrName: string): boolean {
  return ENTITY_SOUND_SPK_ID_ATTRIBUTE_NAMES.has(attrName);
}

export const ENTITY_LINK_SOURCE_FIELD_NAMES: Partial<Record<EntityLinkSourceKind, string>> = {
  item_archItemArchetype: "archItemArchetype",
  item_hidKey: "hidKey",
  weapon_param_hidKey: "hidKey",
  weapon_param_itemsBulletItem: "itemsBulletItem",
};

export function isItemEntityLinkSource(
  linkSource: EntityLinkSourceKind,
): linkSource is "item_archItemArchetype" | "item_hidKey" {
  return linkSource === "item_archItemArchetype" || linkSource === "item_hidKey";
}

export function isModelFileEntityLinkSource(
  linkSource: EntityLinkSourceKind,
): linkSource is "model_file" {
  return linkSource === "model_file";
}

export function isSpkFileEntityLinkSource(
  linkSource: EntityLinkSourceKind,
): linkSource is "spk_file" {
  return linkSource === "spk_file";
}

const PLACEHOLDER_FILE_MODEL = "FF FF FF FF";

export function isPlaceholderFileModel(value: string): boolean {
  const normalized = value.trim().toUpperCase().split(/\s+/).join(" ");
  return normalized === PLACEHOLDER_FILE_MODEL;
}

export function extractGraphicsGamePath(
  absolutePath: string,
): { ok: true; gamePath: string } | { ok: false; error: string } {
  const normalized = absolutePath.trim().replace(/\//g, "\\");
  const lower = normalized.toLowerCase();
  const graphicsNeedle = "graphics\\";
  const index = lower.indexOf(graphicsNeedle);
  if (index < 0) {
    return {
      ok: false,
      error: "The selected path does not contain a graphics segment (expected: …\\graphics\\…).",
    };
  }

  const gamePath = normalized.slice(index);
  return { ok: true, gamePath };
}

export interface EntityInspectorFieldRow {
  label: string;
  contextLabel?: string;
  span: EntityAttributeSpan | null | undefined;
  validationKind: EntityAttributeValidationKind | "missing";
  linkSource?: EntityLinkSourceKind;
  hidIndex?: string | null;
  hidNodeName?: string | null;
  collapsedEntryCount?: number;
  isAmbiguousGroup?: boolean;
}

export interface EntityInspectorGroups {
  identity: EntityInspectorFieldRow[];
  weaponLinks: EntityInspectorFieldRow[];
  pickupLinks: EntityInspectorFieldRow[];
  resourceLinks: EntityInspectorFieldRow[];
}

function entityInspectorFieldRow(
  label: string,
  span: EntityAttributeSpan | null | undefined,
  validationKind: EntityAttributeValidationKind,
  linkSource?: EntityLinkSourceKind,
): EntityInspectorFieldRow {
  if (!span) {
    return { label, span: null, validationKind: "missing" };
  }
  return { label, span, validationKind, linkSource };
}

function fileModelGroupKey(entry: EntityFileModelEntry): string {
  const nodeName = entry.hid_node_name?.trim();
  if (nodeName) {
    return `node:${nodeName}`;
  }
  return `span:${entry.file_model.value_start}:${entry.file_model.value_end}`;
}

function buildFileModelInspectorRows(fileModels: EntityFileModelEntry[]): EntityInspectorFieldRow[] {
  const grouped = new Map<string, EntityFileModelEntry[]>();
  for (const entry of fileModels) {
    const key = fileModelGroupKey(entry);
    const bucket = grouped.get(key);
    if (bucket) {
      bucket.push(entry);
    } else {
      grouped.set(key, [entry]);
    }
  }

  const rows: EntityInspectorFieldRow[] = [];
  for (const entries of grouped.values()) {
    if (entries.length === 1) {
      const entry = entries[0];
      rows.push({
        label: "fileModel",
        span: entry.file_model,
        validationKind: "spaced_u32",
        linkSource: "model_file",
        hidIndex: entry.hid_index,
        hidNodeName: entry.hid_node_name,
      });
      continue;
    }

    const nonPlaceholders = entries.filter(
      (entry) => !isPlaceholderFileModel(entry.file_model.value),
    );
    const uniqueNonPlaceholderValues = new Set(
      nonPlaceholders.map((entry) => entry.file_model.value.trim().toUpperCase()),
    );

    if (uniqueNonPlaceholderValues.size > 1) {
      for (const entry of nonPlaceholders) {
        rows.push({
          label: "fileModel",
          span: entry.file_model,
          validationKind: "spaced_u32",
          linkSource: "model_file",
          hidIndex: entry.hid_index,
          hidNodeName: entry.hid_node_name,
          isAmbiguousGroup: true,
        });
      }
      continue;
    }

    const preferred =
      nonPlaceholders[0] ??
      entries.find((entry) => isPlaceholderFileModel(entry.file_model.value)) ??
      entries[0];

    rows.push({
      label: "fileModel",
      span: preferred.file_model,
      validationKind: "spaced_u32",
      linkSource: "model_file",
      hidIndex: preferred.hid_index,
      hidNodeName: preferred.hid_node_name,
      collapsedEntryCount: entries.length,
    });
  }

  return rows;
}

export function buildEntityInspectorGroups(entry: EntityReferenceEntry): EntityInspectorGroups {
  const fileModelRows = buildFileModelInspectorRows(entry.resource_links.file_models ?? []);

  return {
    identity: [
      entityInspectorFieldRow("UID", entry.uid, "spaced_u32", "item_archItemArchetype"),
      entityInspectorFieldRow("hidName", entry.entity_hid_name, "text"),
      entityInspectorFieldRow("disEntityId", entry.dis_entity_id, "spaced_u16"),
    ],
    weaponLinks: [
      entityInspectorFieldRow(
        "weaponWeaponPlayer",
        entry.weapon_links.weapon_weapon_player,
        "spaced_u32",
        "weapon_param_hidKey",
      ),
      entityInspectorFieldRow(
        "weaponWeaponAI",
        entry.weapon_links.weapon_weapon_ai,
        "spaced_u32",
      ),
    ],
    pickupLinks: [
      entityInspectorFieldRow(
        "TriggerPickupProperties/itemsItem",
        entry.pickup_links.trigger_pickup_items_item,
        "spaced_u32",
        "weapon_param_itemsBulletItem",
      ),
      entityInspectorFieldRow(
        "InteractionPickupProperties/itemsItem",
        entry.pickup_links.interaction_pickup_items_item,
        "spaced_u32",
        "item_hidKey",
      ),
    ],
    resourceLinks: [
      entityInspectorFieldRow("fileName", entry.resource_links.file_name, "spaced_u32"),
      entityInspectorFieldRow("hidResourceId", entry.resource_links.hid_resource_id, "spaced_u32"),
      ...fileModelRows,
      entityInspectorFieldRow("fileSkeleton", entry.resource_links.file_skeleton, "spaced_u32"),
    ],
  };
}

const ENTITY_SPACED_U32_ATTR_NAMES = new Set([
  "UID",
  "weaponWeaponPlayer",
  "weaponWeaponAI",
  "itemsItem",
  "fileName",
  "hidResourceId",
  "fileModel",
  "fileSkeleton",
]);

export function formatEntityAttributeContextLabel(tagName: string, attrName: string): string {
  return `${tagName} @ ${attrName}`;
}

export function validationKindForEntityAttribute(
  attrName: string,
): EntityAttributeValidationKind {
  if (attrName === "disEntityId") {
    return "spaced_u16";
  }
  if (ENTITY_SPACED_U32_ATTR_NAMES.has(attrName) || isEntitySoundSpkIdAttribute(attrName)) {
    return "spaced_u32";
  }
  return "text";
}

export function linkSourceForEntityAttribute(
  attrName: string,
  tagName: string,
): EntityLinkSourceKind | undefined {
  if (isEntitySoundSpkIdAttribute(attrName)) {
    return "spk_file";
  }
  if (attrName === "UID") {
    return "item_archItemArchetype";
  }
  if (attrName === "weaponWeaponPlayer") {
    return "weapon_param_hidKey";
  }
  if (attrName === "itemsItem" && tagName === "TriggerPickupProperties") {
    return "weapon_param_itemsBulletItem";
  }
  if (attrName === "itemsItem" && tagName === "InteractionPickupProperties") {
    return "item_hidKey";
  }
  if (attrName === "fileModel") {
    return "model_file";
  }
  return undefined;
}

export function buildEntityAllAttributeRows(entry: EntityReferenceEntry): EntityInspectorFieldRow[] {
  return (entry.all_attributes ?? []).map((attribute) => {
    const contextLabel = formatEntityAttributeContextLabel(attribute.tag_name, attribute.attr_name);
    const validationKind = validationKindForEntityAttribute(attribute.attr_name);
    const linkSource = linkSourceForEntityAttribute(attribute.attr_name, attribute.tag_name);

    return {
      label: attribute.attr_name,
      contextLabel,
      span: attribute.span,
      validationKind,
      linkSource,
      hidIndex: attribute.hid_index,
      hidNodeName: attribute.hid_node_name,
    };
  });
}

function entityAttributeSpanKey(span: EntityAttributeSpan): string {
  return `${span.value_start}:${span.value_end}`;
}

export function collectCuratedEntityAttributeSpanKeys(groups: EntityInspectorGroups): Set<string> {
  const keys = new Set<string>();
  const allCuratedRows = [
    ...groups.identity,
    ...groups.weaponLinks,
    ...groups.pickupLinks,
    ...groups.resourceLinks,
  ];
  for (const row of allCuratedRows) {
    if (row.span) {
      keys.add(entityAttributeSpanKey(row.span));
    }
  }
  return keys;
}

export function buildEntityAdditionalAttributeRows(entry: EntityReferenceEntry): EntityInspectorFieldRow[] {
  const groups = buildEntityInspectorGroups(entry);
  const curatedKeys = collectCuratedEntityAttributeSpanKeys(groups);
  return buildEntityAllAttributeRows(entry).filter((row) => {
    if (!row.span) {
      return false;
    }
    return !curatedKeys.has(entityAttributeSpanKey(row.span));
  });
}

export function isEntityInspectorLinkableRow(row: EntityInspectorFieldRow): boolean {
  return row.linkSource != null;
}

export function filterEntityAllAttributeRows(
  rows: EntityInspectorFieldRow[],
  query: string,
  displayValueForRow: (row: EntityInspectorFieldRow) => string,
): EntityInspectorFieldRow[] {
  const normalizedQuery = query.trim().toLowerCase();
  if (!normalizedQuery) {
    return rows;
  }

  return rows.filter((row) => {
    const displayValue = displayValueForRow(row);
    const haystack = [
      row.label,
      row.contextLabel,
      row.span?.value,
      displayValue,
      row.hidIndex,
      row.hidNodeName,
    ]
      .filter((value): value is string => typeof value === "string" && value.length > 0)
      .join(" ")
      .toLowerCase();

    return haystack.includes(normalizedQuery);
  });
}

export function filterEntityInspectorFieldRows(
  rows: EntityInspectorFieldRow[],
  query: string,
  linkOnly: boolean,
  displayValueForRow: (row: EntityInspectorFieldRow) => string,
): EntityInspectorFieldRow[] {
  let filtered = filterEntityAllAttributeRows(rows, query, displayValueForRow);
  if (linkOnly) {
    filtered = filtered.filter(isEntityInspectorLinkableRow);
  }
  return filtered;
}

export function resolveEntitySelectionAfterReload(
  entries: EntityReferenceEntry[],
  previousIndex: number | null,
): number | null {
  if (entries.length === 0) {
    return null;
  }

  if (
    previousIndex != null &&
    entries.some((entry) => entry.entry_index === previousIndex)
  ) {
    return previousIndex;
  }

  return entries[0]?.entry_index ?? null;
}

export function itemHidHashesDiffer(fields: XmlField[]): boolean {
  const hidName = fields.find((candidate) => candidate.name === "hidName")?.value;
  const hidKey = fields.find((candidate) => candidate.name === "hidKey")?.value;
  return hidName != null && hidKey != null && hidName !== hidKey;
}

export function generateArchetypeUuidV4(): string {
  return `{${crypto.randomUUID()}}`;
}

export function findItemWeaponParamField(fields: XmlField[]): XmlField | null {
  return fields.find((candidate) => candidate.name === "weaponWeaponParam") ?? null;
}

export function findItemArchetypeFields(fields: XmlField[]): {
  uuidField: XmlField | null;
  hashField: XmlField | null;
} {
  const uuidField = fields.find((candidate) => candidate.name === "text_archItemArchetype") ?? null;
  const hashField =
    fields.find(
      (candidate) => candidate.name === "archItemArchetype" && candidate.field_type === "BinHex",
    ) ?? null;
  return { uuidField, hashField };
}

export function buildItemRelevantFieldRows(fields: XmlField[]): ItemRelevantFieldRow[] {
  return ITEM_RELEVANT_FIELD_NAMES.map((name) => {
    const field = fields.find((candidate) => candidate.name === name) ?? null;
    return {
      name,
      label: ITEM_RELEVANT_FIELD_LABELS[name],
      field,
      status: field ? "ok" : "missing",
    };
  });
}

export function displayKind(kind: XmlFileKind): string {
  switch (kind) {
    case "WeaponItem":
      return "Weapon Item";
    case "EntityLibrary":
      return "Entity Library";
    case "SpkXml":
      return "SPK XML";
    case "UnknownXml":
      return "Unknown XML";
    default:
      return kind;
  }
}

export function toValidationEntries(messages: BackendValidationMessage[]): ValidationEntry[] {
  return messages.map((message) => ({
    status: message.severity === "Ok" ? "ok" : message.severity === "Warning" ? "warning" : "error",
    message: `${message.file_path}: ${message.message}`,
  }));
}

export function isCurveRelatedField(field: XmlField): boolean {
  return (
    field.object_path.split("/").some((segment) => segment.startsWith("curve")) ||
    field.object_path.includes("/Knots/")
  );
}

export function nonCurveFields(fields: XmlField[]): XmlField[] {
  return fields.filter((field) => !isCurveRelatedField(field));
}

export function getEffectiveItemHidKey(
  fields: XmlField[],
  patches: Map<string, TextPatch>,
  filePath: string,
): string | null {
  const hidKeyField = fields.find((candidate) => candidate.name === "hidKey");
  if (!hidKeyField) {
    return null;
  }
  const value = getFieldDisplayValue(patches, hidKeyField, filePath).trim().toUpperCase();
  return isValidItemHidKey(value) ? value : null;
}

export function isValidItemHidKey(value: string): boolean {
  const normalized = value.trim().toUpperCase();
  return normalized.length === 8 && /^[0-9A-F]{8}$/.test(normalized) && normalized !== "FF";
}

export interface AssignmentSavedHidKeyMismatch {
  mismatched: boolean;
  entries: string[];
}

export function getAssignmentSavedHidKeyMismatches(
  effectiveHidKey: string | null,
  assignmentState: ItemAssignmentState,
): AssignmentSavedHidKeyMismatch {
  if (!effectiveHidKey) {
    return { mismatched: false, entries: [] };
  }

  const normalizedHidKey = effectiveHidKey.trim().toUpperCase();
  const entries: string[] = [];

  if (
    assignmentState.category?.savedToDiskHidKey &&
    assignmentState.category.savedToDiskHidKey !== normalizedHidKey
  ) {
    entries.push(`Weapon Category: ${assignmentState.category.fileName}`);
  }

  for (const shop of assignmentState.shops) {
    if (shop.savedToDiskHidKey && shop.savedToDiskHidKey !== normalizedHidKey) {
      entries.push(`GunShop: ${shop.fileName}`);
    }
  }

  return { mismatched: entries.length > 0, entries };
}

export function formatInsertPositionLabel(
  entries: ItemsItemEntrySummary[],
  insertIndex: number,
): string {
  if (insertIndex >= entries.length) {
    return "End of list";
  }
  const entry = entries[insertIndex];
  if (entry.is_terminator) {
    return `Before FF terminator (${entry.value})`;
  }
  return `Before entry #${insertIndex + 1} (${entry.value})`;
}

const ARCHETYPE_UUID_PATTERN =
  /^\{[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}\}$/i;

export { normalizeComparablePath, pathsReferToSameFile } from "./patches";

export function getItemWorkspaceSavePath(
  selectedFile: WorkspaceFile | null,
  workspaceFiles: WorkspaceFile[],
): string | null {
  if (!selectedFile) {
    return null;
  }
  const listedFile = workspaceFiles.find((file) => file.id === selectedFile.id);
  return listedFile?.path ?? null;
}

export function getEntityWorkspaceSavePath(
  selectedFile: WorkspaceFile | null,
  workspaceFiles: WorkspaceFile[],
): string | null {
  return getItemWorkspaceSavePath(selectedFile, workspaceFiles);
}

export const WORKSPACE_DEPLOAD_FILE_NAME = "windy_city_depload.dat.converted.xml";
export const DEPLOAD_PACK_FILE_SUFFIX = "_depload.dat.converted.xml";

export interface DeploadNamePrefixResult {
  ok: boolean;
  prefix?: string;
  error?: string;
}

export function buildDeploadPackFileName(prefix: string): string {
  return `${prefix}${DEPLOAD_PACK_FILE_SUFFIX}`;
}

export function normalizeDeploadNamePrefix(input: string): DeploadNamePrefixResult {
  const trimmed = input.trim();
  if (!trimmed) {
    return {
      ok: false,
      error:
        "Entity pack blocked: Depload file name prefix is missing. Enter only the prefix, e.g. G19.",
    };
  }

  const prefix = trimmed.endsWith(DEPLOAD_PACK_FILE_SUFFIX)
    ? trimmed.slice(0, -DEPLOAD_PACK_FILE_SUFFIX.length).trim()
    : trimmed;

  if (!prefix) {
    return {
      ok: false,
      error:
        "Entity pack blocked: Depload file name prefix is missing. Enter only the prefix, e.g. G19.",
    };
  }

  return { ok: true, prefix };
}

export function validateDeploadNamePrefix(prefix: string): EntityPackValidationResult {
  const errors: string[] = [];

  if (!prefix) {
    errors.push(
      "Entity pack blocked: Depload file name prefix is missing. Enter only the prefix, e.g. G19.",
    );
    return { ok: false, errors };
  }

  if (prefix === "." || prefix === "..") {
    errors.push(
      "Entity pack blocked: Depload file name prefix must not be a relative path component.",
    );
  } else if (prefix.includes("/") || prefix.includes("\\") || prefix.includes("..")) {
    errors.push(
      "Entity pack blocked: Depload file name prefix must not contain path segments.",
    );
  } else if (/[<>:"|?*\u0000-\u001f]/.test(prefix)) {
    errors.push(
      "Entity pack blocked: Depload file name prefix contains invalid file name characters.",
    );
  } else {
    const reservedName = prefix.split(".")[0]?.toUpperCase() ?? "";
    const reserved =
      reservedName === "CON" ||
      reservedName === "PRN" ||
      reservedName === "AUX" ||
      reservedName === "NUL" ||
      /^COM[1-9]$/.test(reservedName) ||
      /^LPT[1-9]$/.test(reservedName);
    if (reserved) {
      errors.push(
        "Entity pack blocked: Depload file name prefix is a reserved Windows file name.",
      );
    }
  }

  return { ok: errors.length === 0, errors };
}

export function deploadNamePrefixHasSpaces(prefix: string): boolean {
  return /\s/.test(prefix);
}

const SYNCABLE_DEPLOAD_ATTRIBUTE_NAMES = new Set([
  "UID",
  "hidResourceId",
  "fileModel",
  "fileSkeleton",
  "psMuzzleFlashParticleId",
  "psMuzzleFlashParticleNonPlayerId",
  "psBulletCaseParticleId",
  "fileBulletTraceTexture",
]);

export function isSyncableDeploadAttribute(attrName: string): boolean {
  return (
    SYNCABLE_DEPLOAD_ATTRIBUTE_NAMES.has(attrName) || isEntitySoundSpkIdAttribute(attrName)
  );
}

export function buildOpenSpkDeploadPatchesBlockMessage(): string {
  return "Open SPK Depload patches must be saved via Save SPK XML before syncing Entity sound redirects.";
}

export function buildOpenEntityDeploadPatchesBlockMessage(): string {
  return "Open Entity Depload patches must be saved via Save Entity Library XML before saving SPK Depload changes.";
}

export interface EntityPatchSyncContext {
  attrName: string;
  entityIndex: number;
  entityUid: string;
  oldValue: string;
  newValue: string;
}

function parseEntityIndexFromPatchLabel(label: string): number | null {
  const match = /^EntityReference #(\d+) \//.exec(label);
  if (!match) {
    return null;
  }
  const oneBased = Number.parseInt(match[1], 10);
  if (!Number.isFinite(oneBased) || oneBased < 1) {
    return null;
  }
  return oneBased - 1;
}

function parseAttrNameFromEntityPatchLabel(label: string): string | null {
  const match = /^EntityReference #\d+ \/ (.+)$/.exec(label);
  if (!match) {
    return null;
  }
  let fieldPart = match[1].trim();
  const parenIndex = fieldPart.indexOf(" (");
  if (parenIndex >= 0) {
    fieldPart = fieldPart.slice(0, parenIndex);
  }
  const atIndex = fieldPart.lastIndexOf(" @ ");
  if (atIndex >= 0) {
    return fieldPart.slice(atIndex + 3).trim();
  }
  return fieldPart;
}

export function findPendingUidPatchOldTextForEntity(
  entityPatches: Map<string, TextPatch>,
  entityFilePath: string,
  entityIndex: number,
): string | null {
  const patches = filterPatchesReferencingPath(entityPatches, entityFilePath);
  for (const patch of patches) {
    const patchEntityIndex = parseEntityIndexFromPatchLabel(patch.label);
    if (patchEntityIndex !== entityIndex) {
      continue;
    }
    const attrName = parseAttrNameFromEntityPatchLabel(patch.label);
    if (attrName === "UID") {
      return patch.old_text.trim();
    }
  }
  return null;
}

export type AutoDisEntityIdResultKind =
  | "applied"
  | "skipped_manual"
  | "missing_attribute"
  | "no_free_value";

export interface AutoDisEntityIdResult {
  kind: AutoDisEntityIdResultKind;
  value?: string;
  disEntityIdSpan?: EntityAttributeSpan;
  templateCatalogChecked: boolean;
}

export function resolveDisEntityIdPatchForEntity(
  entityPatches: Map<string, TextPatch>,
  entityFilePath: string,
  disEntityIdSpan: EntityAttributeSpan,
): TextPatch | undefined {
  return findPatchForEntityAttribute(entityPatches, disEntityIdSpan, entityFilePath);
}

export function hasManualDisEntityIdPatchForEntity(
  entityPatches: Map<string, TextPatch>,
  entityFilePath: string,
  disEntityIdSpan: EntityAttributeSpan,
): boolean {
  const patch = resolveDisEntityIdPatchForEntity(entityPatches, entityFilePath, disEntityIdSpan);
  return patch != null && !isAutoDisEntityIdPatch(patch);
}

export function collectUsedDisEntityIds(
  document: XmlDocumentIndex,
  entityPatches: Map<string, TextPatch>,
  entityFilePath: string,
  entityTemplates: EntityTemplateEntry[],
  excludeEntityIndex: number,
): Set<string> {
  const used = new Set<string>();

  for (const template of entityTemplates) {
    if (template.dis_entity_id?.trim()) {
      used.add(normalizeSpacedHex(template.dis_entity_id));
    }
  }

  const entries = document.entity_library_index?.entries ?? [];
  for (const entry of entries) {
    if (!entry.dis_entity_id) {
      continue;
    }
    const effective = getEntityAttributeDisplayValue(
      entityPatches,
      entry.dis_entity_id,
      entityFilePath,
    ).trim();
    if (effective.length > 0) {
      used.add(normalizeSpacedHex(effective));
    }
  }

  const currentEntry = entries[excludeEntityIndex];
  if (currentEntry?.dis_entity_id) {
    const currentEffective = getEntityAttributeDisplayValue(
      entityPatches,
      currentEntry.dis_entity_id,
      entityFilePath,
    ).trim();
    if (currentEffective.length > 0) {
      used.delete(normalizeSpacedHex(currentEffective));
    }
  }

  return used;
}

export function tryBuildAutoDisEntityIdAfterUidChange(
  document: XmlDocumentIndex,
  entityPatches: Map<string, TextPatch>,
  entityFilePath: string,
  entityIndex: number,
  entityTemplates: EntityTemplateEntry[],
): AutoDisEntityIdResult {
  const entry = document.entity_library_index?.entries[entityIndex];
  const disEntityIdSpan = entry?.dis_entity_id ?? null;
  if (!disEntityIdSpan) {
    return { kind: "missing_attribute", templateCatalogChecked: entityTemplates.length > 0 };
  }

  if (hasManualDisEntityIdPatchForEntity(entityPatches, entityFilePath, disEntityIdSpan)) {
    return { kind: "skipped_manual", templateCatalogChecked: entityTemplates.length > 0 };
  }

  const used = collectUsedDisEntityIds(
    document,
    entityPatches,
    entityFilePath,
    entityTemplates,
    entityIndex,
  );
  const nextValue = findNextFreeDisEntityId(used);
  if (!nextValue) {
    return { kind: "no_free_value", templateCatalogChecked: entityTemplates.length > 0 };
  }

  return {
    kind: "applied",
    value: nextValue,
    disEntityIdSpan,
    templateCatalogChecked: entityTemplates.length > 0,
  };
}

export function applyEntityUidPatchWithAutoDisEntityId(
  patches: Map<string, TextPatch>,
  document: XmlDocumentIndex,
  entityFilePath: string,
  entityIndex: number,
  entityTemplates: EntityTemplateEntry[],
  uidSpan: EntityAttributeSpan,
  effectiveOldUid: string,
  newUid: string,
  uidPatchLabel: string,
): { patches: Map<string, TextPatch>; autoDisResult: AutoDisEntityIdResult | null } {
  let next = upsertEntityAttributePatch(
    patches,
    uidSpan,
    entityFilePath,
    uidPatchLabel,
    newUid,
  );
  if (effectiveOldUid.trim() === newUid.trim()) {
    return { patches: next, autoDisResult: null };
  }

  const autoDisResult = tryBuildAutoDisEntityIdAfterUidChange(
    document,
    next,
    entityFilePath,
    entityIndex,
    entityTemplates,
  );
  if (
    autoDisResult.kind === "applied" &&
    autoDisResult.value &&
    autoDisResult.disEntityIdSpan
  ) {
    next = upsertEntityAttributePatch(
      next,
      autoDisResult.disEntityIdSpan,
      entityFilePath,
      buildAutoDisEntityIdPatchLabel(entityIndex),
      autoDisResult.value,
    );
  }

  return { patches: next, autoDisResult };
}

export function resolveEntityContainerLookupUid(
  entityIndex: number,
  attrName: string,
  patchOldText: string,
  document: XmlDocumentIndex,
  entityPatches: Map<string, TextPatch>,
  entityFilePath: string,
): string | null {
  if (attrName === "UID") {
    return patchOldText.trim();
  }
  const pendingUid = findPendingUidPatchOldTextForEntity(
    entityPatches,
    entityFilePath,
    entityIndex,
  );
  if (pendingUid) {
    return pendingUid;
  }
  const entry = document.entity_library_index?.entries[entityIndex];
  return entry?.uid?.value.trim() ?? null;
}

export function resolveEntityPatchSyncContext(
  patch: TextPatch,
  document: XmlDocumentIndex,
  entityPatches: Map<string, TextPatch>,
  entityFilePath: string,
): EntityPatchSyncContext | null {
  const attrName = parseAttrNameFromEntityPatchLabel(patch.label);
  const entityIndex = parseEntityIndexFromPatchLabel(patch.label);
  if (!attrName || entityIndex == null) {
    return null;
  }

  const entries = document.entity_library_index?.entries ?? [];
  const entry = entries[entityIndex];
  if (!entry) {
    return null;
  }

  const entityUid = resolveEntityContainerLookupUid(
    entityIndex,
    attrName,
    patch.old_text,
    document,
    entityPatches,
    entityFilePath,
  );
  if (!entityUid) {
    return null;
  }

  return {
    attrName,
    entityIndex,
    entityUid,
    oldValue: patch.old_text,
    newValue: patch.new_text,
  };
}

export function getEntityDepLoadWorkspacePath(workspaceRoot: string | null): string | null {
  if (!workspaceRoot) {
    return null;
  }
  const normalizedRoot = normalizeComparablePath(workspaceRoot);
  return `${normalizedRoot}/${WORKSPACE_DEPLOAD_FILE_NAME}`;
}

export function hasOpenEntityBundlePatches(
  entityPatches: Map<string, TextPatch>,
  entityDeploadPatches: Map<string, TextPatch>,
  entityFilePath: string | null,
  deploadFilePath: string | null,
): boolean {
  const hasEntity =
    entityFilePath != null &&
    filterPatchesReferencingPath(entityPatches, entityFilePath).length > 0;
  const hasDepload =
    deploadFilePath != null &&
    filterPatchesReferencingPath(entityDeploadPatches, deploadFilePath).length > 0;
  return hasEntity || hasDepload;
}

export function isWorkspaceFileInExplorer(
  selectedFile: WorkspaceFile,
  workspaceFiles: WorkspaceFile[],
): boolean {
  return workspaceFiles.some((file) => file.id === selectedFile.id);
}

export function isPathListedInWorkspace(
  filePath: string,
  workspaceFiles: WorkspaceFile[],
): boolean {
  return workspaceFiles.some((file) => pathsReferToSameFile(file.path, filePath));
}

export function isPathUnderWorkspaceRoot(filePath: string, workspaceRoot: string): boolean {
  const normalizedFile = normalizeComparablePath(filePath).toLowerCase();
  const normalizedRoot = normalizeComparablePath(workspaceRoot).toLowerCase();
  return normalizedFile === normalizedRoot || normalizedFile.startsWith(`${normalizedRoot}/`);
}

export function collectWorkspacePatchPathsWithMissingSources(
  workspaceRoot: string | null,
  workspaceFiles: WorkspaceFile[],
  patchMaps: Map<string, TextPatch>[],
): string[] {
  if (!workspaceRoot) {
    return [];
  }
  const listedPaths = new Set(
    workspaceFiles.map((file) => normalizeComparablePath(file.path).toLowerCase()),
  );
  const missing = new Set<string>();
  for (const map of patchMaps) {
    for (const patch of map.values()) {
      if (!isPathUnderWorkspaceRoot(patch.file_path, workspaceRoot)) {
        continue;
      }
      const normalized = normalizeComparablePath(patch.file_path).toLowerCase();
      if (!listedPaths.has(normalized)) {
        missing.add(patch.file_path);
      }
    }
  }
  return Array.from(missing);
}

export function remapSelectionPathForRenames(
  path: string | null,
  renameHints: { old_path: string; new_path: string }[],
): string | null {
  if (!path) {
    return null;
  }
  let current = path;
  for (const hint of renameHints) {
    if (pathsReferToSameFile(current, hint.old_path)) {
      current = hint.new_path;
    }
  }
  return current;
}

export function resolveWorkspaceFileIdByPath(
  workspaceFiles: WorkspaceFile[],
  filePath: string | null | undefined,
): string | null {
  if (!filePath) {
    return null;
  }
  return workspaceFiles.find((file) => pathsReferToSameFile(file.path, filePath))?.id ?? null;
}

export function isItemFileInActiveWorkspace(
  selectedFile: WorkspaceFile,
  filePath: string,
  workspaceRoot: string | null,
  workspaceFiles: WorkspaceFile[],
): boolean {
  if (isWorkspaceFileInExplorer(selectedFile, workspaceFiles)) {
    return true;
  }
  if (isPathListedInWorkspace(filePath, workspaceFiles)) {
    return true;
  }
  if (workspaceRoot && isPathUnderWorkspaceRoot(filePath, workspaceRoot)) {
    return true;
  }
  return false;
}

export function isValidArchetypeUuid(value: string): boolean {
  return ARCHETYPE_UUID_PATTERN.test(value.trim());
}

export interface ValidateItemSaveOptions {
  includeAssignment: boolean;
  includeLocalization?: boolean;
}

export interface ItemSaveValidationResult {
  ok: boolean;
  errors: string[];
}

export function validateItemSaveContext(
  document: XmlDocumentIndex | null,
  selectedFile: WorkspaceFile | null,
  workspaceRoot: string | null,
  workspaceFiles: WorkspaceFile[],
  itemPatches: Map<string, TextPatch>,
  itemListPatches: Map<string, TextPatch>,
  assignmentState: ItemAssignmentState,
  options: ValidateItemSaveOptions,
  savedCustomEntries: Map<string, CustomLocalizationEntry> = new Map(),
  localizationPendingEntries: Map<string, LocalizationPendingEntry> = new Map(),
  customEntriesLoadError: string | null = null,
): ItemSaveValidationResult {
  const errors: string[] = [];

  if (!workspaceRoot) {
    errors.push("No workspace loaded.");
  }

  if (!document || !selectedFile) {
    errors.push("No item XML loaded.");
    return { ok: false, errors };
  }

  const filePath = getItemWorkspaceSavePath(selectedFile, workspaceFiles) ?? selectedFile.path;
  if (!isItemFileInActiveWorkspace(selectedFile, filePath, workspaceRoot, workspaceFiles)) {
    errors.push("The current item file does not belong to the loaded workspace.");
  }

  const textHidNameField = document.fields.find((candidate) => candidate.name === "text_hidName");
  const hidNameField = document.fields.find(
    (candidate) => candidate.name === "hidName" && candidate.field_type === "BinHex",
  );
  const hidKeyField = document.fields.find(
    (candidate) => candidate.name === "hidKey" && candidate.field_type === "BinHex",
  );

  const textHidName = textHidNameField
    ? getFieldDisplayValue(itemPatches, textHidNameField, filePath).trim()
    : "";
  if (!textHidName) {
    errors.push("text_hidName must not be empty.");
  }

  const hidName = hidNameField
    ? getFieldDisplayValue(itemPatches, hidNameField, filePath).trim().toUpperCase()
    : "";
  if (!hidNameField) {
    errors.push("hidName (BinHex) is missing in the item XML.");
  } else if (!isValidItemHidKey(hidName)) {
    errors.push("hidName is not set or invalid.");
  }

  const hidKey = hidKeyField
    ? getFieldDisplayValue(itemPatches, hidKeyField, filePath).trim().toUpperCase()
    : "";
  if (!hidKeyField) {
    errors.push("hidKey (BinHex) is missing in the item XML.");
  } else if (!isValidItemHidKey(hidKey)) {
    errors.push("hidKey is not set or invalid.");
  }

  const { uuidField, hashField } = findItemArchetypeFields(document.fields);

  if (hashField) {
    const archHash = getFieldDisplayValue(itemPatches, hashField, filePath).trim().toUpperCase();
    if (!isValidItemHidKey(archHash)) {
      errors.push("archItemArchetype is not set or invalid.");
    }
  }

  if (uuidField) {
    const isUuidPatched = patchesToArray(itemPatches).some(
      (patch) =>
        pathsReferToSameFile(patch.file_path, filePath) &&
        patch.value_start === uuidField.value_start &&
        patch.value_end === uuidField.value_end,
    );
    if (isUuidPatched) {
      const uuidValue = getFieldDisplayValue(itemPatches, uuidField, filePath).trim();
      if (!isValidArchetypeUuid(uuidValue)) {
        errors.push("text_archItemArchetype does not have a valid UUID v4 brace format.");
      }
    }
  }

  for (const patch of itemPatches.values()) {
    if (!pathsReferToSameFile(patch.file_path, filePath)) {
      errors.push(`Item patch belongs to a different file: ${patch.file_path}`);
      break;
    }
  }

  if (options.includeAssignment) {
    const allowedStagingPaths = new Set<string>();
    if (assignmentState.category) {
      allowedStagingPaths.add(assignmentState.category.workingPath);
      if (
        assignmentState.category.status === "already_present" &&
        filterPatchesByFile(itemListPatches, assignmentState.category.workingPath).length > 0
      ) {
        errors.push(
          `Category staging ${assignmentState.category.fileName}: entry already present, but assignment patch exists.`,
        );
      }
    }
    for (const shop of assignmentState.shops) {
      allowedStagingPaths.add(shop.workingPath);
      if (
        shop.status === "already_present" &&
        filterPatchesByFile(itemListPatches, shop.workingPath).length > 0
      ) {
        errors.push(
          `GunShop staging ${shop.fileName}: entry already present, but assignment patch exists.`,
        );
      }
    }

    for (const patch of itemListPatches.values()) {
      if (!patch.file_path.includes(ITEM_LIST_STAGING_MARKER)) {
        errors.push(`Assignment patch does not target a staging file: ${patch.file_path}`);
        continue;
      }
      if (!allowedStagingPaths.has(patch.file_path)) {
        errors.push(`Assignment patch without matching preparation: ${patch.file_path}`);
      }
    }

    if (itemListPatches.size === 0) {
      errors.push("No category/shop assignment patches prepared.");
    }
  }

  if (options.includeLocalization) {
    if (customEntriesLoadError) {
      errors.push(`Custom localization file is invalid: ${customEntriesLoadError}`);
    }
    errors.push(
      ...validateLocalizationSaveContext(
        document,
        getItemWorkspaceSavePath(selectedFile, workspaceFiles) ?? selectedFile?.path ?? "",
        itemPatches,
        savedCustomEntries,
        localizationPendingEntries,
      ),
    );
  }

  return { ok: errors.length === 0, errors };
}

export interface EntitySaveValidationResult {
  ok: boolean;
  errors: string[];
}

export function validateEntitySaveContext(
  document: XmlDocumentIndex | null,
  selectedFile: WorkspaceFile | null,
  workspaceRoot: string | null,
  workspaceFiles: WorkspaceFile[],
  entityPatches: Map<string, TextPatch>,
  entityDeploadPatches: Map<string, TextPatch>,
): EntitySaveValidationResult {
  const errors: string[] = [];

  if (!workspaceRoot) {
    errors.push("No workspace loaded.");
  }

  if (!document || !selectedFile) {
    errors.push("No Entity Library loaded.");
    return { ok: false, errors };
  }

  if (selectedFile.kind !== "EntityLibrary") {
    errors.push("The selected file is not an Entity Library.");
  }

  const filePath = getEntityWorkspaceSavePath(selectedFile, workspaceFiles) ?? selectedFile.path;
  if (!isItemFileInActiveWorkspace(selectedFile, filePath, workspaceRoot, workspaceFiles)) {
    errors.push("The current Entity Library does not belong to the loaded workspace.");
  }

  const pendingEntityPatches = filterPatchesReferencingPath(entityPatches, filePath);
  const deploadPath = getEntityDepLoadWorkspacePath(workspaceRoot);
  const pendingDeploadPatches = deploadPath
    ? filterPatchesReferencingPath(entityDeploadPatches, deploadPath)
    : [];
  if (pendingEntityPatches.length === 0 && pendingDeploadPatches.length === 0) {
    errors.push("No entity or Depload patches to save.");
  }

  const hasSyncableEntityPatches = pendingEntityPatches.some((patch) => {
    const context = resolveEntityPatchSyncContext(patch, document, entityPatches, filePath);
    return context != null && isSyncableDeploadAttribute(context.attrName);
  });
  if (hasSyncableEntityPatches && !deploadPath) {
    errors.push(
      "Syncable entity changes require a workspace Depload file, but no workspace is loaded.",
    );
  }

  return { ok: errors.length === 0, errors };
}

export interface EntityPackValidationResult {
  ok: boolean;
  errors: string[];
}

export function validateEntityPackContext(
  workspaceRoot: string | null,
  hasExistingWeaponsXml: boolean,
  entityPatches: Map<string, TextPatch>,
  entityDeploadPatches: Map<string, TextPatch>,
  appSettings: AppSettings,
  deploadNamePrefix: string,
): EntityPackValidationResult {
  const errors: string[] = [];

  if (!workspaceRoot) {
    errors.push("No workspace loaded.");
  }

  if (!hasExistingWeaponsXml) {
    errors.push("Entity pack blocked: libraries/Weapons.xml is missing in the workspace.");
  }

  if (entityPatches.size > 0 || entityDeploadPatches.size > 0) {
    errors.push(
      "Entity pack blocked: open entity or Depload patches must be saved first.",
    );
  }

  if (!appSettings.entity_library_pack_tool_path?.trim()) {
    errors.push("Entity Library pack tool is missing in app settings.");
  }

  if (!appSettings.depload_pack_tool_path?.trim()) {
    errors.push("Depload pack tool is missing in app settings.");
  }

  const normalized = normalizeDeploadNamePrefix(deploadNamePrefix);
  if (!normalized.ok || !normalized.prefix) {
    errors.push(
      normalized.error ??
        "Entity pack blocked: Depload file name prefix is missing. Enter only the prefix, e.g. G19.",
    );
  } else {
    const prefixValidation = validateDeploadNamePrefix(normalized.prefix);
    errors.push(...prefixValidation.errors);
  }

  return { ok: errors.length === 0, errors };
}

export interface TemplateGroupCounts {
  weapon: number;
  item: number;
  iteminventorylists: number;
  shopsettings: number;
}

export function countTemplatesByGroup(entries: TemplateEntry[]): TemplateGroupCounts {
  return {
    weapon: entries.filter((entry) => entry.group === "weapon").length,
    item: entries.filter((entry) => entry.group === "item").length,
    iteminventorylists: entries.filter((entry) => entry.group === "iteminventorylists").length,
    shopsettings: entries.filter((entry) => entry.group === "shopsettings").length,
  };
}

function buildEntityTemplateSearchText(template: EntityTemplateEntry): string {
  return [
    template.hid_name,
    template.uid,
    template.dis_entity_id,
    template.hid_name_prefix,
    template.weapon_weapon_player,
    template.interaction_pickup_items_item,
    template.template_id,
  ]
    .filter((value): value is string => Boolean(value))
    .join(" ")
    .toLowerCase();
}

export function filterEntityTemplates(
  templates: EntityTemplateEntry[],
  query: string,
): EntityTemplateEntry[] {
  const normalizedQuery = query.trim().toLowerCase();
  if (!normalizedQuery) {
    return templates;
  }

  return templates.filter((template) =>
    buildEntityTemplateSearchText(template).includes(normalizedQuery),
  );
}

export function formatEntityTemplateRow(template: EntityTemplateEntry): {
  primary: string;
  uid: string;
  disEntityId: string;
  weaponWeaponPlayer: string | null;
  interactionItem: string | null;
  prefix: string | null;
} {
  return {
    primary: template.hid_name ?? "—",
    uid: template.uid ?? "—",
    disEntityId: template.dis_entity_id ?? "—",
    weaponWeaponPlayer: template.weapon_weapon_player,
    interactionItem: template.interaction_pickup_items_item,
    prefix: template.hid_name_prefix,
  };
}
