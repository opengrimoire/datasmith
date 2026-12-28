import type { ColumnHead, ColumnKind, Strip } from "../api/generated/commands.ts";

/** A column as the table draws it. */
export interface TableColumn extends ColumnHead {
  /** Its width in pixels, for text of the normal size. */
  width: number;
  /** Its cells by their kind, or `null` when they are not counted. */
  strip: Strip | null;
  /** True when a question about it is open. */
  asks: boolean;
}

/** The narrowest and widest column that a person can make, in pixels. */
export const NARROWEST = 48;
export const WIDEST = 800;

const WIDTHS: Record<ColumnKind["type"], number> = {
  raw: 176,
  text: 176,
  integer: 96,
  decimal: 112,
  date: 112,
  dateTime: 176,
  time: 96,
  boolean: 80,
};
/** The width of a letter in a cell and in a header, and the space around them. */
const LETTER = 7.8;
const HEADER_LETTER = 7.6;
const SPACE = 24;
/** The width of a digit in a line number, the space around it, and the digits that always have space. */
const DIGIT = 8;
const DIGIT_SPACE = 16;
const DIGITS = 6;
/** The widest column that the app makes. */
const MOST = 280;
const LEAST = 72;

/** A width that shows most values and the name, when the person did not choose one. */
export function widthOf({ name, kind }: Pick<ColumnHead, "name" | "kind">, longest: number | null): number {
  const isText = kind.type === "text" || kind.type === "raw";
  const values = isText && longest !== null ? longest * LETTER + SPACE : WIDTHS[kind.type];
  const width = Math.max(values, name.length * HEADER_LETTER + SPACE, LEAST);
  return Math.round(Math.min(width, MOST));
}

/** The width of the line numbers. It has space for one more digit, because a file also has lines without data. */
export function gutterWidth(lines: number): number {
  return Math.max(String(lines).length + 1, DIGITS) * DIGIT + DIGIT_SPACE;
}

/** Keeps a width that a person makes with the pointer inside its limits. */
export function limitWidth(width: number): number {
  return Math.round(Math.min(Math.max(width, NARROWEST), WIDEST));
}

/** A file whose rows a table has. */
export interface TableFile {
  name: string;
  /** Rows before the first one that only the app counts. A database and a JSON file have no row with the names. */
  above: number;
}
