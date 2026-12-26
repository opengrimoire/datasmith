import type { ColumnHead, LabelInput, StepInput } from "../api/generated/commands.ts";
import { isNumber } from "../table/format.ts";
import { canSummarize } from "./group.ts";
import { unused } from "./names.ts";

type Heads = readonly Pick<ColumnHead, "id" | "name" | "kind">[];
export type PivotInput = Extract<StepInput, { type: "pivot" }>;
/** One value that can become a column. The name is `null` while it has no column. */
export interface Line {
  text: string;
  name: string | null;
}

/** Characters that nobody sees. The name of a column cannot have them. */
const HIDDEN = /[\p{Cc}\u{ad}\u{200b}-\u{200f}\u{202a}-\u{202e}\u{2060}-\u{2069}\u{feff}]/gu;
/** Most characters of a first name. A name can have more, for the number of a repeated one. */
const LONGEST = 100;

/** The columns that can say what a new row is about. */
export function keysFor<Head extends { id: string }>(
  input: Pick<PivotInput, "label" | "value">,
  heads: readonly Head[],
): Head[] {
  return heads.filter((head) => head.id !== input.label && head.id !== input.value);
}

/** A step that gives each value of the first column its own column, and keeps the other columns. */
export function pivotOf(columns: readonly string[], heads: Heads): PivotInput {
  const [label = "", wanted] = columns;
  const numbers = heads.filter((head) => isNumber(head.kind) && head.id !== label);
  const value = wanted ?? (numbers.length === 1 ? (numbers[0]?.id ?? "") : "");
  const keys = keysFor({ label, value }, heads).map((head) => head.id);
  return { type: "pivot", columns: keys, label, value, to: [], several: null };
}

/**
 * The step with another column for the names or for the cells. The column that was there goes to the ones that stay,
 * unless the person chose those. Other names need other new columns.
 */
export function withPlace(
  input: PivotInput,
  change: Partial<Pick<PivotInput, "label" | "value">>,
  heads: Heads,
): PivotInput {
  const next = { ...input, ...change };
  if (next.label === next.value) {
    if (change.label === undefined) next.label = "";
    else next.value = "";
  }
  const hasAll = keysFor(input, heads).every((head) => input.columns.includes(head.id));
  const keys = keysFor(next, heads).filter((head) => hasAll || input.columns.includes(head.id));
  const kind = heads.find((head) => head.id === next.value)?.kind;
  const canStay = next.several !== null && kind !== undefined && canSummarize(next.several, kind);
  return {
    ...next,
    columns: keys.map((head) => head.id),
    to: next.label === input.label ? input.to : [],
    several: canStay ? next.several : null,
  };
}

/** The step after a click on a column. It takes the first place that is empty, or goes in and out of the ones that stay. */
export function withPivotPicked(input: PivotInput, column: string, heads: Heads): PivotInput {
  if (column === input.label || column === input.value) return input;
  if (input.label === "") return withPlace(input, { label: column }, heads);
  if (input.value === "") return withPlace(input, { value: column }, heads);
  const columns = input.columns.includes(column)
    ? input.columns.filter((one) => one !== column)
    : [...input.columns, column];
  return { ...input, columns };
}

/** All values that the column has, with the ones that already are columns. */
export function linesOf(input: PivotInput, values: readonly string[]): Line[] {
  const names = new Map(input.to.map(({ text, name }) => [text, name]));
  const gone = input.to.filter(({ text }) => !values.includes(text));
  return [...values.map((text) => ({ text, name: names.get(text) ?? null })), ...gone];
}

/**
 * The step where some values become columns, in the order of the values. A new column gets the name of its value.
 *
 * @param lines - All values, with the names that they already have.
 * @param texts - The values that become columns.
 * @param write - Writes a value as a person reads it.
 */
export function withLabels(
  input: PivotInput,
  lines: readonly Line[],
  texts: ReadonlySet<string>,
  heads: Heads,
  write: (text: string) => string,
): PivotInput {
  const wanted = lines.filter((line) => texts.has(line.text));
  const used = [...keysFor(input, heads), ...wanted.flatMap(({ name }) => (name === null ? [] : [{ name }]))];
  const to = wanted.map(({ text, name }): LabelInput => {
    if (name !== null) return { text, name };
    const plain = Array.from(write(text).replace(HIDDEN, "").trim()).slice(0, LONGEST).join("");
    const made = { name: plain === "" ? "" : unused(plain, used) };
    used.push(made);
    return { text, ...made };
  });
  return { ...input, to };
}

/** True when only the names of the new columns can be missing. */
export function isClearPivot(input: PivotInput): boolean {
  return input.label !== "" && input.value !== "" && input.columns.length > 0 && input.to.length > 0;
}
