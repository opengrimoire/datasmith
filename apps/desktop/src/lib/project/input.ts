import type { ColumnHead, Language, PairInput, StepInput, TableView } from "../api/generated/commands.ts";
import type { Catalog } from "../text/en.ts";
import { aboutColumn, conditionOf, finishedCondition, hasOrder } from "./condition.ts";
import { columnText, usedIn } from "./formula.ts";
import { groupOf, isClearGroup, withKeys } from "./group.ts";
import { type Other, isFinishedLookup, lookupOf, withOwnPicked } from "./lookup.ts";
import { areMonths } from "./months.ts";
import { unused } from "./names.ts";
import { isClearPivot, pivotOf, withPivotPicked } from "./pivot.ts";
import { checkedColumns, finishedRule, ruleOf, withCheckPicked } from "./rule.ts";
import { spellingsOf } from "./spellings.ts";

/** The steps that have a form. */
export type StepKind = StepInput["type"];
/** What a person can add to a table: a step, or the rows of another table. */
export type Addition = FormKind | "unite";
/** What a form is about. Similar spellings become a list of other values. */
export type FormKind = StepKind | "spellings";
/** The steps in the order in which a person sees them. */
export const STEP_KINDS: readonly StepKind[] = [
  "filter",
  "duplicates",
  "lookup",
  "unpivot",
  "pivot",
  "group",
  "formula",
  "rule",
  "remove",
  "clean",
  "replace",
  "fill",
  "cut",
  "join",
  "copy",
];
/** Most columns that one cut makes. It is the limit in Rust. */
export const MOST_PARTS = 20;

type Head = Pick<ColumnHead, "id" | "name" | "kind">;
type FilterInput = Extract<StepInput, { type: "filter" }>;
export type DuplicatesInput = Extract<StepInput, { type: "duplicates" }>;
/** The columns before the step, which give the new ones their first names. */
type Heads = readonly Head[];

export function isStepKind(kind: string): kind is StepKind {
  return (STEP_KINDS as readonly string[]).includes(kind);
}

/** What a person can add to one of the tables. Some steps need another table. */
export function additionsOf(table: TableView, tables: readonly TableView[]): Addition[] {
  const steps = STEP_KINDS.filter((kind) => kind !== "lookup" || table.reads.length > 0);
  const all = steps.flatMap<FormKind>((kind) => (kind === "replace" ? ["spellings", kind] : [kind]));
  return tables.length > 1 ? [...all, "unite"] : all;
}

/**
 * A new step for some columns, with what most people want.
 *
 * @param kind - What it does.
 * @param columns - The columns that the person looked at.
 * @param others - The tables where the step can look.
 * @param language - The language of the words in a formula.
 */
export function startInput(
  t: Catalog,
  kind: FormKind,
  columns: readonly string[],
  heads: Heads,
  others: readonly Other[] = [],
  language: Language = "en",
): StepInput {
  const all = [...columns];
  const column = columns[0] ?? "";
  switch (kind) {
    case "remove":
      return { type: kind, columns: all };
    case "filter":
      return { type: kind, keep: true, any: false, conditions: [conditionOf(column, "oneOf")] };
    case "duplicates":
      return { type: kind, all: all.length === 0, columns: all, keep: { type: "first" } };
    case "lookup":
      return lookupOf(columns, heads, others);
    case "unpivot": {
      const { month, label, value } = t.unpivot.start;
      const chosen = heads.filter((head) => columns.includes(head.id)).map((head) => head.name);
      const names = {
        label: unused(areMonths(chosen) ? month : label, heads),
        value: unused(value, heads),
      };
      return { type: kind, columns: all, ...names, leaveOut: false };
    }
    case "pivot":
      return pivotOf(columns, heads);
    case "group":
      return groupOf(t, columns, heads);
    case "formula": {
      const names = heads.filter((head) => columns.includes(head.id)).map((head) => columnText(head.name));
      return { type: kind, text: names.join(" "), language, name: unused(t.formula.start, heads) };
    }
    case "rule":
      return { type: kind, rule: ruleOf("notEmpty", columns, heads, others), otherwise: "setAside" };
    case "clean":
      return { type: kind, columns: all, spaces: true, accents: false, case: null };
    case "replace":
      return { type: kind, column, pairs: [] };
    case "spellings":
      return spellingsOf(column, heads);
    case "fill":
      return { type: kind, columns: all };
    case "cut":
      return named(t, { type: kind, column, at: "space", from: "start", names: ["", ""] }, heads);
    case "join":
      return named(t, { type: kind, columns: all, between: "space", name: "" }, heads);
    case "copy":
      return named(t, { type: kind, column, name: "" }, heads);
  }
}

/**
 * The columns that a step is about, in the order of the person.
 *
 * @param heads - The columns before the step. A formula has only their names.
 */
export function columnsOf(input: StepInput, heads: Heads = []): readonly string[] {
  if (input.type === "formula") return usedIn(input.text, heads);
  if (input.type === "rule") return checkedColumns(input.rule);
  if (input.type === "duplicates" && input.all) return [];
  // The columns that stay are most of the table, so they are not what the step is about.
  if (input.type === "pivot") return known([input.label, input.value]);
  if ("columns" in input) return input.columns;
  if (input.type === "filter") return known(input.conditions.map((condition) => condition.column));
  if (input.type === "lookup") return known(input.pairs.map((pair) => pair.own));
  return known([input.column]);
}

/** Each chosen column one time. */
function known(columns: readonly string[]): string[] {
  return columns.filter((column, place) => column !== "" && columns.indexOf(column) === place);
}

/** The columns whose value can decide which of the equal rows stays. A column that is the same in all cannot. */
export function decidersOf(input: DuplicatesInput, heads: Heads): Head[] {
  return heads.filter((head) => hasOrder(head.kind) && !input.columns.includes(head.id));
}

/** The step with other columns that must be the same. A rule about one of them goes back to the first row. */
export function withSame(input: DuplicatesInput, columns: readonly string[]): DuplicatesInput {
  const isSame = "column" in input.keep && columns.includes(input.keep.column);
  return { ...input, all: false, columns: [...columns], keep: isSame ? { type: "first" } : input.keep };
}

/** The condition at one place with another column. A place after the last one is a new condition. */
export function withConditionColumn(
  input: FilterInput,
  index: number,
  column: string,
  heads: Heads,
): FilterInput {
  const kind = heads.find((head) => head.id === column)?.kind ?? { type: "raw" };
  const conditions = [...input.conditions];
  conditions[index] = aboutColumn(conditions[index] ?? conditionOf("", "oneOf"), column, kind);
  return { ...input, conditions };
}

/**
 * The same step about other columns. New columns follow with their names, until the person writes another one.
 */
export function withColumns(
  t: Catalog,
  input: StepInput,
  columns: readonly string[],
  heads: Heads,
): StepInput {
  if (input.type === "filter" || input.type === "lookup" || input.type === "pivot") return input;
  if (input.type === "formula" || input.type === "rule") return input;
  if (input.type === "duplicates") return withSame(input, columns);
  if (input.type === "group") return withKeys(t, input, columns, heads);
  const next =
    "columns" in input ? { ...input, columns: [...columns] } : { ...input, column: columns.at(-1) ?? "" };
  if (JSON.stringify(named(t, input, heads)) !== JSON.stringify(input)) return next;
  return named(t, next, heads);
}

/**
 * The step after a click on a column: many columns go in and out, a single one changes, and a condition starts for a
 * column that has none.
 *
 * @param kind - What the form is about, when the step does not say it.
 */
export function withPicked(
  t: Catalog,
  input: StepInput,
  column: string,
  heads: Heads,
  others: readonly Other[] = [],
  kind: FormKind = input.type,
): StepInput {
  if (kind === "spellings") {
    // The groups are the ones of the column that was there.
    const next = spellingsOf(column, heads);
    return next.column === "" || next.column === columnsOf(input)[0] ? input : next;
  }
  const now = columnsOf(input);
  if (input.type === "filter") {
    const last = input.conditions.length - 1;
    const isOpen = input.conditions[last]?.column === "";
    return now.includes(column) ? input : withConditionColumn(input, isOpen ? last : last + 1, column, heads);
  }
  if (input.type === "lookup") {
    const other = others.find((one) => one.id === input.table);
    return withOwnPicked(input, column, heads, other);
  }
  if (input.type === "pivot") return withPivotPicked(input, column, heads);
  if (input.type === "rule") return withCheckPicked(input, column, heads, others);
  if (!("columns" in input)) return withColumns(t, input, [column], heads);
  const next = now.includes(column) ? now.filter((one) => one !== column) : [...now, column];
  return withColumns(t, input, next, heads);
}

/** Gives the new columns names from the columns that they come from. */
function named(t: Catalog, input: StepInput, heads: Heads): StepInput {
  const names = columnsOf(input).flatMap((id) => heads.find((head) => head.id === id)?.name ?? []);
  const [name] = names;
  switch (input.type) {
    case "copy":
      return { ...input, name: name === undefined ? "" : unused(t.forms.copyOf(name), heads) };
    case "join":
      return { ...input, name: names.length < 2 ? "" : unused(names.join(" "), heads) };
    case "cut":
      return { ...input, names: input.names.map((_, index) => partName(input, index, heads)) };
    default:
      return input;
  }
}

/** The first name of one part of a column. */
export function partName(input: Extract<StepInput, { type: "cut" }>, index: number, heads: Heads): string {
  const name = heads.find((head) => head.id === input.column)?.name;
  return name === undefined ? "" : unused(`${name} ${String(index + 1)}`, heads);
}

/** The step without what the person did not finish, or `null` when something that it needs is not there. */
export function finished(input: StepInput): StepInput | null {
  switch (input.type) {
    case "remove":
    case "fill":
      return input.columns.length > 0 ? input : null;
    case "filter": {
      const conditions = input.conditions.flatMap((condition) => finishedCondition(condition) ?? []);
      const isReady = conditions.length > 0 && conditions.length === input.conditions.length;
      return isReady ? { ...input, conditions } : null;
    }
    case "duplicates":
      // With every column the rows are equal, so it does not matter which one stays.
      if (input.all) return { ...input, columns: [], keep: { type: "first" } };
      return input.columns.length > 0 ? input : null;
    case "lookup":
      return isFinishedLookup(input) ? input : null;
    case "unpivot": {
      const hasNames = input.label.trim() !== "" && input.value.trim() !== "";
      return input.columns.length > 0 && hasNames ? input : null;
    }
    case "pivot":
      return isClearPivot(input) && input.to.every(({ name }) => name.trim() !== "") ? input : null;
    case "group":
      return isClearGroup(input) && input.figures.every(({ name }) => name.trim() !== "") ? input : null;
    case "rule":
      return finishedRule(input);
    case "clean":
      return input.columns.length > 0 && (input.spaces || input.accents || input.case !== null)
        ? input
        : null;
    case "formula":
      return input.text.trim() !== "" && input.name.trim() !== "" ? input : null;
    case "copy":
      return input.column !== "" && input.name.trim() !== "" ? input : null;
    case "join":
      return input.columns.length > 1 && input.name.trim() !== "" ? input : null;
    case "cut":
      return input.column !== "" && input.names.every((name) => name.trim() !== "") ? input : null;
    case "replace": {
      const pairs = input.pairs.filter((pair) => pair.from !== "");
      return input.column !== "" && pairs.length > 0 ? { ...input, pairs } : null;
    }
  }
}

/** The pairs after a person wrote in one of them. A place after the last one is a new pair. */
export function withPair(
  pairs: readonly PairInput[],
  index: number,
  change: Partial<Pick<PairInput, "from" | "to">>,
): PairInput[] {
  const next = [...pairs];
  const pair = next[index] ?? { from: "", stored: null, to: null };
  // How the file stored the old value is not known for another one.
  next[index] = { ...pair, ...change, stored: "from" in change ? null : pair.stored };
  return next;
}

/** True when a step only waits for the name of a new column. */
export function lacksOnlyName(input: StepInput): boolean {
  if (input.type === "join") return input.columns.length > 1;
  if (input.type === "formula") return input.text.trim() !== "";
  if (input.type === "unpivot") return input.columns.length > 0;
  if (input.type === "group") return isClearGroup(input);
  if (input.type === "pivot") return isClearPivot(input);
  return (input.type === "copy" || input.type === "cut") && input.column !== "";
}
