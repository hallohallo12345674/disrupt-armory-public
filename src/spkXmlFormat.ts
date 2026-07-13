export type SpkXmlValidationKind =
  | "u32_decimal"
  | "hex_id_8"
  | "f32"
  | "bool"
  | "i32"
  | "string";

export function getSpkFieldValidationError(
  validationKind: string,
  value: string,
): string | null {
  const trimmed = value.trim();
  if (!trimmed) {
    return "Value is required";
  }

  switch (validationKind as SpkXmlValidationKind) {
    case "u32_decimal": {
      if (!/^\d+$/.test(trimmed)) {
        return "Expected unsigned decimal integer";
      }
      const parsed = Number.parseInt(trimmed, 10);
      if (!Number.isSafeInteger(parsed) || parsed < 0) {
        return "Expected valid u32 decimal value";
      }
      return null;
    }
    case "hex_id_8": {
      const normalized = trimmed.toLowerCase();
      if (!/^[0-9a-f]{8}$/.test(normalized)) {
        return "Expected 8-character hex ID";
      }
      return null;
    }
    case "f32": {
      const parsed = Number.parseFloat(trimmed);
      if (!Number.isFinite(parsed)) {
        return "Expected finite float value";
      }
      return null;
    }
    case "bool": {
      if (trimmed !== "true" && trimmed !== "false") {
        return "Expected true or false";
      }
      return null;
    }
    case "i32": {
      if (!/^-?\d+$/.test(trimmed)) {
        return "Expected signed decimal integer";
      }
      return null;
    }
    default:
      return null;
  }
}

export function normalizeSpkFieldCommitValue(validationKind: string, value: string): string {
  const trimmed = value.trim();
  if (validationKind === "hex_id_8") {
    return trimmed.toLowerCase();
  }
  if (validationKind === "bool") {
    return trimmed;
  }
  return trimmed;
}
