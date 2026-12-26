import type { ColumnHead, ColumnKind, StepInput } from "../api/generated/commands.ts";
import type { Catalog } from "../text/en.ts";
import { hasOrder, isDay } from "./condition.ts";
import { unused } from "./names.ts";

type Heads = readonly Pick<ColumnHead, "id" | "name" | "kind">[];
export type GroupInput = Extract<StepInput, { type: "group" }>;
/** One result that each group gets, with the name of its new column. */
export type Figure = GroupInput["figures"][number];
export type Summary = Figure["what"];

/** The results in the order in which a person sees them. */
export const SUMMARIES: readonly Summary[] = [
  "count",
  "sum",
  "average",
  "smallest",
  "largest",
  "first",
  "last",
];

/** The largest day has another word than the largest number. */
const DAY_RULES = {
  count: "count",
  sum: "sum",
  average: "average",
  smallest: "earliest",
  largest: "latest",
  first: "first",
  last: "last",
} as const;

/** True when the values of a column of this type can give the result. */
export function canSummarize(what: Summary, kind: ColumnKind): boolean {
  if (what === "sum" || what === "average") return kind.type === "integer" || kind.type === "decimal";
  return (what !== "smallest" && what !== "largest") || hasOrder(kind);
}

/** True when it is clear what the result is about. Only a count can be about the rows and not about a column. */
function isAboutSomething(figure: Figure): boolean {
  return figure.what === "count" || figure.column !== null;
}

/** The name that says what the result is, or an empty one while that is not clear. */
function plainName(t: Catalog, { what, column }: Figure, heads: Heads): string {
  const head = heads.find((one) => one.id === column);
  if (head !== undefined) return t.group.start[isDay(head.kind) ? DAY_RULES[what] : what](head.name);
  return what === "count" ? t.group.start.rows : "";
}

/** True until the person writes another name. */
function hasFirstName(t: Catalog, figure: Figure, heads: Heads): boolean {
  return figure.name === "" || figure.name.replace(/ \(\d+\)$/, "") === plainName(t, figure, heads);
}

/** The figure at one place with a name that no other column has after the step. */
function named(t: Catalog, input: GroupInput, index: number, figure: Figure, heads: Heads): Figure {
  const keys = heads.filter((head) => input.columns.includes(head.id));
  const others = input.figures.filter((_, place) => place !== index);
  const name = plainName(t, figure, heads);
  return { ...figure, name: name === "" ? "" : unused(name, [...keys, ...others]) };
}

/** The only column that can give a result, or `null` when a person has to choose. */
function onlyColumn(what: Summary, columns: readonly string[], heads: Heads): string | null {
  const able = heads.filter((head) => canSummarize(what, head.kind) && !columns.includes(head.id));
  return able.length === 1 ? (able[0]?.id ?? null) : null;
}

/** A group for some columns that counts its rows. */
export function groupOf(t: Catalog, columns: readonly string[], heads: Heads): GroupInput {
  return withFigure(t, { type: "group", columns: [...columns], figures: [] }, 0, {}, heads);
}

/** The same results for other groups. */
export function withKeys(
  t: Catalog,
  input: GroupInput,
  columns: readonly string[],
  heads: Heads,
): GroupInput {
  let next: GroupInput = { ...input, columns: [...columns] };
  for (const [index, figure] of input.figures.entries()) {
    if (figure.name === "" || !hasFirstName(t, figure, heads)) continue;
    next = { ...next, figures: next.figures.with(index, named(t, next, index, figure, heads)) };
  }
  return next;
}

/**
 * The step after a change of one result. A place after the last one is a new result. The name follows until the person
 * writes another one.
 */
export function withFigure(
  t: Catalog,
  input: GroupInput,
  index: number,
  change: Partial<Pick<Figure, "what" | "column">>,
  heads: Heads,
): GroupInput {
  const old = input.figures[index] ?? { what: "count", column: null, name: "" };
  const next = { ...old, ...change };
  const kind = heads.find((head) => head.id === next.column)?.kind;
  if (next.what !== "count" && (kind === undefined || !canSummarize(next.what, kind)))
    next.column = onlyColumn(next.what, input.columns, heads);
  const figure = hasFirstName(t, old, heads) ? named(t, input, index, next, heads) : next;
  return { ...input, figures: [...input.figures.slice(0, index), figure, ...input.figures.slice(index + 1)] };
}

/** One more result: a sum when the table has numbers, else another count. */
export function withAnotherFigure(t: Catalog, input: GroupInput, heads: Heads): GroupInput {
  const what = heads.some((head) => canSummarize("sum", head.kind)) ? "sum" : "count";
  return withFigure(t, input, input.figures.length, { what }, heads);
}

/** True when each group has its columns and each result says what it is about. */
export function isClearGroup(input: GroupInput): boolean {
  return input.columns.length > 0 && input.figures.length > 0 && input.figures.every(isAboutSomething);
}
