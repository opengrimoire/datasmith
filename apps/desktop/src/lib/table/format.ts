import type { ColumnKind } from "../api/generated/commands.ts";

/** The marks of numbers in a region. */
export interface Marks {
  group: string;
  decimal: string;
}

/** The marks that a region uses. */
export function marksOf(region: string): Marks {
  const parts = new Intl.NumberFormat(region, { minimumFractionDigits: 1 }).formatToParts(12_345.6);
  const mark = (type: Intl.NumberFormatPartTypes): string =>
    parts.find((part) => part.type === type)?.value ?? "";
  return { group: mark("group"), decimal: mark("decimal") };
}

/** True for columns whose values stand at the right. */
export function isNumber(kind: ColumnKind): boolean {
  return kind.type === "integer" || kind.type === "decimal";
}

/**
 * Writes a value in the format of the language.
 *
 * Numbers can be longer than a number of JavaScript, so only their text is used. A text in another form stays as it is.
 *
 * @param text - The value as the engine writes it.
 * @param kind - The type of its column.
 * @param marks - The marks of the region.
 * @param words - The words for yes and no.
 */
export function show(
  text: string,
  kind: ColumnKind,
  marks: Marks,
  words: { yes: string; no: string },
): string {
  if (kind.type === "boolean") return text === "true" ? words.yes : text === "false" ? words.no : text;
  if (kind.type === "dateTime") return text.replace("T", " ");
  if (!isNumber(kind)) return text;
  const parts = /^(-?)(\d+)(?:\.(\d+))?$/.exec(text);
  if (parts === null) return text;
  const [, sign = "", whole = "", rest = ""] = parts;
  const scale = kind.type === "decimal" ? Math.max(kind.scale, rest.length) : rest.length;
  // A year is a whole number too, and nobody writes it as 2,026.
  const isShort = kind.type === "integer" && whole.length < 5;
  const grouped = isShort ? whole : whole.replace(/\B(?=(\d{3})+$)/g, marks.group);
  const decimals = scale > 0 ? marks.decimal + rest.padEnd(scale, "0") : "";
  return (sign === "" ? "" : "\u2212") + grouped + decimals;
}
