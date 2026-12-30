import type { ColumnHead, ColumnKind, RuleInput, RuleKind, StepInput } from "../api/generated/commands.ts";
import { hasOrder, unreadableText } from "./condition.ts";
import { type Other, canMatch, partnerOf } from "./lookup.ts";

type Head = Pick<ColumnHead, "id" | "name" | "kind">;
export type RuleStep = Extract<StepInput, { type: "rule" }>;

/** What a rule can look at, in the order in which a person sees it. */
export const RULE_KINDS: readonly RuleKind[] = [
  "notEmpty",
  "unique",
  "range",
  "list",
  "like",
  "email",
  "exists",
];

/** True for the rules about whole rows. A value that is not there cannot become empty. */
export function isAboutRows(what: RuleKind): boolean {
  return what === "notEmpty" || what === "unique";
}

/** True when a rule can look at a column of this type. */
export function canCheck(what: RuleKind, kind: ColumnKind): boolean {
  switch (what) {
    case "range":
      return hasOrder(kind);
    case "list":
      return kind.type !== "boolean";
    case "like":
    case "email":
      return kind.type === "raw" || kind.type === "text";
    default:
      return true;
  }
}

/** The columns of a rule. */
export function checkedColumns(rule: RuleInput): readonly string[] {
  if (rule.type === "unique") return rule.columns;
  return rule.column === "" ? [] : [rule.column];
}

/** A rule that knows only its columns. A column that it cannot look at stays out. */
export function ruleOf(
  what: RuleKind,
  columns: readonly string[],
  heads: readonly Head[],
  others: readonly Other[],
): RuleInput {
  const good = heads.filter((head) => columns.includes(head.id) && canCheck(what, head.kind));
  const [first] = good;
  const column = first?.id ?? "";
  switch (what) {
    case "unique":
      return { type: what, columns: columns.filter((id) => good.some((head) => head.id === id)) };
    case "range":
      return { type: what, column, least: null, most: null };
    case "list":
      return { type: what, column, values: [] };
    case "like":
      return { type: what, column, shapes: [] };
    case "exists": {
      const pairs = others.map((other) => ({ table: other.id, there: partnerOf(first, other)?.id ?? "" }));
      const pair = pairs.find(({ there }) => there !== "") ?? pairs[0];
      return { type: what, column, table: pair?.table ?? "", there: pair?.there ?? "" };
    }
    default:
      return { type: what, column };
  }
}

/** The step with another rule about the same columns. */
export function withWhat(
  input: RuleStep,
  what: RuleKind,
  heads: readonly Head[],
  others: readonly Other[],
): RuleStep {
  const rule = ruleOf(what, checkedColumns(input.rule), heads, others);
  const isEmptied = isAboutRows(what) && input.otherwise === "empty";
  return { ...input, rule, otherwise: isEmptied ? "setAside" : input.otherwise };
}

/** The same rule about other columns. The values of one column mean nothing in another. */
export function withChecked(
  input: RuleStep,
  columns: readonly string[],
  heads: readonly Head[],
  others: readonly Other[],
): RuleStep {
  const { rule } = input;
  if (rule.type === "unique") return { ...input, rule: { ...rule, columns: [...columns] } };
  const [column] = columns;
  if (column === undefined || column === rule.column) return input;
  if (rule.type !== "exists") return { ...input, rule: ruleOf(rule.type, [column], heads, others) };
  // The person can have chosen the other table already.
  const other = others.filter((one) => one.id === rule.table);
  return { ...input, rule: ruleOf(rule.type, [column], heads, other) };
}

/** The step after a click on a column. A column that the rule cannot look at changes nothing. */
export function withCheckPicked(
  input: RuleStep,
  column: string,
  heads: readonly Head[],
  others: readonly Other[],
): RuleStep {
  const head = heads.find((one) => one.id === column);
  if (head === undefined || !canCheck(input.rule.type, head.kind)) return input;
  if (input.rule.type !== "unique") return withChecked(input, [column], heads, others);
  const now = input.rule.columns;
  const next = now.includes(column) ? now.filter((one) => one !== column) : [...now, column];
  return withChecked(input, next, heads, others);
}

/** The columns of the other table, without those that can never say the same as this one. */
export function matchesOf(
  column: string,
  heads: readonly Head[],
  other: Other | undefined,
): { value: string; label: string; disabled: boolean }[] {
  const kind = heads.find((head) => head.id === column)?.kind;
  return (other?.columns ?? []).map((one) => ({
    value: one.id,
    label: one.name,
    disabled: kind !== undefined && !canMatch(kind, one.kind),
  }));
}

/** The step without the places that the person left empty, or `null` when the rule needs something more. */
export function finishedRule(input: RuleStep): RuleStep | null {
  const { rule } = input;
  if (checkedColumns(rule).length === 0) return null;
  switch (rule.type) {
    case "range": {
      const [least, most] = [rule.least, rule.most].map((limit) => (limit === "" ? null : limit));
      const limits = [least, most].flatMap((limit) => limit ?? []);
      if (limits.length === 0 || !limits.every(isReadable)) return null;
      return { ...input, rule: { ...rule, least: least ?? null, most: most ?? null } };
    }
    case "list": {
      const values = rule.values.filter((value) => value !== "");
      return values.length > 0 && values.every(isReadable) ? { ...input, rule: { ...rule, values } } : null;
    }
    case "like":
      return rule.shapes.length > 0 ? input : null;
    case "exists":
      return rule.table !== "" && rule.there !== "" ? input : null;
    default:
      return input;
  }
}

function isReadable(value: string): boolean {
  return unreadableText(value) === null;
}
