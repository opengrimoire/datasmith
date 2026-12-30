import type { ColumnKind, ConditionInput } from "../api/generated/commands.ts";

/** What a condition asks about a value. */
export type Test = ConditionInput["type"];

/** The start of a value that cannot be read yet. No value of a file can begin with it. */
const UNREADABLE = "\u0000";

/** A value that the person wrote and that is not one of its column. The step waits until it is. */
export function unreadable(text: string): string {
  return UNREADABLE + text;
}

/** What the person wrote, when it is not a value of its column. */
export function unreadableText(value: string): string | null {
  return value.startsWith(UNREADABLE) ? value.slice(UNREADABLE.length) : null;
}

/** True when one value of this type can be more or less than another one. */
export function hasOrder(kind: ColumnKind): boolean {
  return kind.type !== "raw" && kind.type !== "text" && kind.type !== "boolean";
}

/** True for days and hours, which come before and after. */
export function isDay(kind: ColumnKind): boolean {
  return kind.type === "date" || kind.type === "dateTime" || kind.type === "time";
}

/** What a person can ask about a column of this type. */
export function testsOf(kind: ColumnKind): readonly Test[] {
  switch (kind.type) {
    case "raw":
    case "text":
      return ["oneOf", "notOneOf", "contains", "empty", "notEmpty"];
    case "boolean":
      return ["oneOf", "empty", "notEmpty"];
    default:
      return ["oneOf", "notOneOf", "atLeast", "atMost", "empty", "notEmpty"];
  }
}

/** The values of a condition, in their order. */
export function valuesOf(condition: ConditionInput): readonly string[] {
  if ("values" in condition) return condition.values;
  if ("limit" in condition) return [condition.limit];
  return "text" in condition ? [condition.text] : [];
}

/** A condition with some values. A condition that needs one takes the first. */
export function conditionOf(column: string, test: Test, values: readonly string[] = []): ConditionInput {
  const [value = ""] = values;
  switch (test) {
    case "empty":
    case "notEmpty":
      return { type: test, column };
    case "oneOf":
    case "notOneOf":
      return { type: test, column, values: [...values] };
    case "contains":
      return { type: test, column, text: value };
    case "atLeast":
    case "atMost":
      return { type: test, column, limit: value };
  }
}

/** The same question about another column. The values of one column mean nothing in another. */
export function aboutColumn(condition: ConditionInput, column: string, kind: ColumnKind): ConditionInput {
  if (condition.column === column) return condition;
  return conditionOf(column, testsOf(kind).includes(condition.type) ? condition.type : "oneOf");
}

/** The condition with another value at one place. A place after the last one is a new value. */
export function withValue(condition: ConditionInput, index: number, value: string): ConditionInput {
  const values = [...valuesOf(condition)];
  values[index] = value;
  return conditionOf(condition.column, condition.type, values);
}

/** The condition without the places that the person left empty, or `null` when it needs something more. */
export function finishedCondition(condition: ConditionInput): ConditionInput | null {
  if (condition.column === "") return null;
  if (condition.type === "empty" || condition.type === "notEmpty") return condition;
  const values = valuesOf(condition).filter((value) => value !== "");
  const isReady = values.length > 0 && values.every((value) => unreadableText(value) === null);
  return isReady ? conditionOf(condition.column, condition.type, values) : null;
}
