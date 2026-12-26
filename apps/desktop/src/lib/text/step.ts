import type {
  ColumnHead,
  ColumnKind,
  ConditionInput,
  DateFormat,
  Reading,
  StepAction,
  StepView,
  Summary,
} from "../api/generated/commands.ts";
import { type Test, isDay, valuesOf } from "../project/condition.ts";
import { type Marks, show } from "../table/format.ts";
import type { Catalog } from "./en.ts";

/** What a sentence about values needs: the types of the columns and the marks of the region. */
export interface Writing {
  columns: readonly Pick<ColumnHead, "id" | "kind">[];
  marks: Marks;
}

/** The type of a column in words, with the order of its dates. */
export function readingText(t: Catalog, reading: Reading): string {
  const kind = t.kinds[reading.type];
  return "formats" in reading ? `${kind}, ${formatsText(t, reading.formats)}` : kind;
}

/** The forms of a date in words. */
export function formatsText(t: Catalog, formats: readonly DateFormat[]): string {
  return t.common.list(formats.map((format) => t.formats[format]));
}

/** What a step cleans in the texts. */
function cleanText(t: Catalog, action: Extract<StepAction, { type: "clean" }>): string {
  const changes = [];
  if (action.spaces) changes.push(t.steps.cleaned.spaces);
  if (action.accents) changes.push(t.steps.cleaned.accents);
  if (action.case !== null) changes.push(t.steps.cleaned.case[action.case]);
  return t.common.list(changes);
}

/** The largest day has another word than the largest number. */
const DAY_RULES = { largest: "latest", smallest: "earliest" } as const;

/** What a step calculates for a group. The largest day is the latest one. */
export function summaryText(t: Catalog, what: Summary, kind: ColumnKind | undefined): string {
  const isRule = what === "largest" || what === "smallest";
  return isRule && kind !== undefined && isDay(kind) ? t.group.days[what] : t.group.summaries[what];
}

/** What a condition asks. Days come before and after, and numbers are more and less. */
export function testText(t: Catalog, test: Test, kind: ColumnKind): string {
  if (isDay(kind) && test === "atLeast") return t.tests.from;
  if (isDay(kind) && test === "atMost") return t.tests.until;
  return t.tests[test];
}

/** A condition as a part of a sentence. */
function conditionText(t: Catalog, condition: ConditionInput, name: string, writing: Writing): string {
  // A column that a later step takes away has no type here, so its values stay as they are.
  const kind = writing.columns.find((column) => column.id === condition.column)?.kind ?? { type: "raw" };
  const isText = kind.type === "raw" || kind.type === "text";
  const values = valuesOf(condition).map((value) =>
    isText ? t.common.quoted(value) : show(value, kind, writing.marks, t.values),
  );
  return [name, testText(t, condition.type, kind), t.common.either(values)].join(" ").trimEnd();
}

/** What a step does, in a few words. */
export function stepText(
  t: Catalog,
  { action, names, columns: ids }: Pick<StepView, "action" | "names" | "columns">,
  writing: Writing,
): string {
  const columns = t.common.list(names);
  switch (action.type) {
    case "rename":
      return t.steps.rename(columns, action.name);
    case "remove":
      return t.steps.removeColumns(columns);
    case "clean":
      return t.steps.clean(columns, cleanText(t, action));
    case "copy":
      return t.steps.copy(columns, action.name);
    case "join":
      return t.steps.join(columns, action.name);
    case "cut":
      return t.steps.cut(columns, t.common.list(action.to));
    case "fill":
      return t.steps.fill(columns);
    case "missing":
      return action.words === null
        ? t.steps.missingUnknown(columns)
        : t.steps.missing(columns, t.common.list(action.words.map(t.common.quoted)));
    case "replace":
      return t.steps.replace(columns);
    case "setType":
      return t.steps.setType(columns, t.kinds[action.to.type]);
    case "filter": {
      if (action.conditions === null) return action.keep ? t.steps.filterKeep : t.steps.filterRemove;
      const parts = action.conditions.map((condition) =>
        conditionText(t, condition, names[ids.indexOf(condition.column)] ?? "", writing),
      );
      return t.steps.filter(action.keep, action.any ? t.common.either(parts) : t.common.list(parts));
    }
    case "duplicates": {
      if (action.all) return t.steps.sameRows;
      if (!("column" in action.keep)) return t.steps.duplicates[action.keep.type](columns);
      // The column that decides is the last one.
      const same = t.common.list(names.slice(0, -1));
      const { column, type } = action.keep;
      const kind = writing.columns.find((one) => one.id === column)?.kind ?? { type: "raw" };
      return t.steps.duplicates[isDay(kind) ? DAY_RULES[type] : type](same, names.at(-1) ?? "");
    }
    case "formula":
      return t.steps.formula(action.name);
    case "lookup":
      return t.steps.lookup(t.common.list(action.to), action.from);
    case "unpivot":
      return t.steps.unpivot(ids.length, action.label, action.value);
    case "pivot":
      // The columns that stay come first.
      return t.steps.pivot(names.at(-2) ?? "", names.at(-1) ?? "");
    case "group":
      return t.steps.group(columns, t.common.list(action.to));
    case "split":
      return t.steps.split;
  }
}
