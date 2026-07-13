export type EntityAttributeValidationKind = "text" | "spaced_u32" | "spaced_u16";

// Mirror of src-tauri/src/entity_hex_format.rs — keep validation rules in sync.

function isValidSpacedHexGroups(value: string, expectedGroups: number): boolean {
  const parts = value.trim().split(/\s+/).filter((part) => part.length > 0);
  if (parts.length !== expectedGroups) {
    return false;
  }
  return parts.every((part) => part.length === 2 && /^[0-9A-Fa-f]{2}$/.test(part));
}

export function isValidSpacedU32Hex(value: string): boolean {
  return isValidSpacedHexGroups(value, 4);
}

export function isValidSpacedU16Hex(value: string): boolean {
  return isValidSpacedHexGroups(value, 2);
}

export function isValidCompactU32Hex(value: string): boolean {
  const trimmed = value.trim();
  return trimmed.length === 8 && /^[0-9A-Fa-f]{8}$/.test(trimmed);
}

/** SPK id (8 hex chars) → EntityLibrary sound bytes with reversed byte order. */
export function formatSpkIdToEntitySoundBytes(value: string): string {
  const trimmed = value.trim();
  if (!isValidCompactU32Hex(trimmed)) {
    throw new Error("invalid compact u32 hex");
  }
  const upper = trimmed.toUpperCase();
  return `${upper.slice(6, 8)} ${upper.slice(4, 6)} ${upper.slice(2, 4)} ${upper.slice(0, 2)}`;
}

export function parseSpkIdFromFileName(
  fileName: string,
): { ok: true; id: string } | { ok: false; error: string } {
  const baseName = fileName.trim().split(/[/\\]/).pop() ?? fileName.trim();
  const lower = baseName.toLowerCase();
  if (!lower.endsWith(".spk")) {
    return {
      ok: false,
      error: "Invalid SPK file name: expected an .spk file with an 8-digit hex id (e.g. 003a9714.spk).",
    };
  }
  const stem = baseName.slice(0, -4);
  if (stem.length !== 8 || !/^[0-9A-Fa-f]{8}$/.test(stem)) {
    return {
      ok: false,
      error: `Invalid SPK file name "${baseName}": the name without extension must be exactly 8 hex characters (e.g. 003a9714.spk).`,
    };
  }
  return { ok: true, id: stem.toUpperCase() };
}

export function formatCompactHexToSpacedBytes(value: string): string {
  const trimmed = value.trim();
  if (!isValidCompactU32Hex(trimmed)) {
    throw new Error("invalid compact u32 hex");
  }
  const upper = trimmed.toUpperCase();
  return `${upper.slice(0, 2)} ${upper.slice(2, 4)} ${upper.slice(4, 6)} ${upper.slice(6, 8)}`;
}

export function getCompactU32HexValidationError(value: string): string | null {
  const trimmed = value.trim();
  if (trimmed.length === 0) {
    return "Source value is missing or empty.";
  }
  return isValidCompactU32Hex(trimmed)
    ? null
    : "Invalid hex format: expected 8 hex characters (e.g. 9FBD0681).";
}

export function normalizeSpacedHex(value: string): string {
  return value
    .trim()
    .split(/\s+/)
    .filter((part) => part.length > 0)
    .map((part) => part.toUpperCase())
    .join(" ");
}

export function formatSpacedU16(high: number, low: number): string {
  return `${high.toString(16).padStart(2, "0").toUpperCase()} ${low.toString(16).padStart(2, "0").toUpperCase()}`;
}

export function findNextFreeDisEntityId(used: Set<string>): string | null {
  for (let value = 1; value <= 0xfffe; value += 1) {
    const high = (value >> 8) & 0xff;
    const low = value & 0xff;
    const candidate = formatSpacedU16(high, low);
    if (!used.has(candidate)) {
      return candidate;
    }
  }
  return null;
}

export function getEntityAttributeValidationError(
  kind: EntityAttributeValidationKind,
  value: string,
): string | null {
  const trimmed = value.trim();
  if (kind === "text") {
    return trimmed.length === 0 ? "Value must not be empty." : null;
  }
  if (kind === "spaced_u32") {
    return isValidSpacedU32Hex(trimmed)
      ? null
      : "Invalid byte format: expected AA BB CC DD (4 hex byte groups).";
  }
  if (kind === "spaced_u16") {
    return isValidSpacedU16Hex(trimmed)
      ? null
      : "Invalid byte format: expected AA BB (2 hex byte groups).";
  }
  return null;
}
