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

/**
 * Reads a value that a person writes as `show` writes it. It gives the value as the engine writes it, or `null` when
 * the text is something else. It never guesses: `1.234,50` is not a number in a region that writes `1,234.50`.
 *
 * @param text - What the person wrote.
 * @param kind - The type of its column.
 * @param marks - The marks of the region.
 */
export function understand(text: string, kind: ColumnKind, marks: Marks): string | null {
  const plain = text.trim();
  const only = (form: RegExp): string | null => (form.test(plain) ? plain : null);
  switch (kind.type) {
    case "raw":
    case "text":
      return text;
    case "boolean":
      return only(/^(true|false)$/);
    case "date":
      return only(/^\d{4}-\d{2}-\d{2}$/);
    case "dateTime":
      return only(/^\d{4}-\d{2}-\d{2}[ T]\d{1,2}:\d{2}(:\d{2})?$/);
    case "time":
      return only(/^\d{1,2}:\d{2}(:\d{2})?$/);
    case "integer":
      return understandNumber(plain, 0, marks);
    case "decimal":
      return understandNumber(plain, kind.scale, marks);
  }
}

/** Reads a number that has no more decimals than its column. */
function understandNumber(text: string, scale: number, marks: Marks): string | null {
  const [, sign = "", digits = ""] = /^([-\u2212]?)(.*)$/.exec(text) ?? [];
  const [whole = "", rest = "", ...more] = digits.split(marks.decimal);
  // Some regions group with a space that no keyboard has.
  const groups = marks.group.trim() === "" ? whole.split(/\s/) : whole.split(marks.group);
  const isGrouped = groups.every((group, place) => (place === 0 ? /^\d{1,3}$/ : /^\d{3}$/).test(group));
  const isWhole = groups.length === 1 ? /^\d+$/.test(whole) : isGrouped;
  const decimals = rest.replace(/0+$/, "");
  const isRest = /^\d*$/.test(rest) && decimals.length <= scale && !digits.endsWith(marks.decimal);
  if (more.length > 0 || !isWhole || !isRest) return null;
  return (sign === "" ? "" : "-") + groups.join("") + (decimals === "" ? "" : `.${decimals}`);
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
