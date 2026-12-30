import { expect, test } from "vitest";
import {
  aboutColumn,
  conditionOf,
  finishedCondition,
  testsOf,
  unreadable,
  unreadableText,
  withValue,
} from "./condition.ts";

test("another column keeps the question when its type has it, and never the values", () => {
  const from = conditionOf("c1", "atLeast", ["10"]);
  expect(aboutColumn(from, "c1", { type: "integer" })).toBe(from);
  expect(aboutColumn(from, "c2", { type: "date" })).toEqual({ type: "atLeast", column: "c2", limit: "" });
  expect(aboutColumn(from, "c2", { type: "text" })).toEqual({ type: "oneOf", column: "c2", values: [] });
});

test("only values that have an order can be more or less", () => {
  expect(testsOf({ type: "text" })).not.toContain("atLeast");
  expect(testsOf({ type: "boolean" })).not.toContain("atMost");
  expect(testsOf({ type: "decimal", scale: 2 })).not.toContain("contains");
});

test("a value that cannot be read is never left out in silence", () => {
  const list = withValue(withValue(conditionOf("c1", "oneOf"), 0, "5"), 1, unreadable("1.234,50"));
  expect(finishedCondition(list)).toBeNull();
  expect(unreadableText(unreadable("1.234,50"))).toBe("1.234,50");
  expect(unreadableText("5")).toBeNull();
});

test("an empty place of a list stays out, and a condition needs a value", () => {
  const list = conditionOf("c1", "notOneOf", ["", "a", ""]);
  expect(finishedCondition(list)).toEqual({ type: "notOneOf", column: "c1", values: ["a"] });
  expect(finishedCondition(conditionOf("c1", "contains"))).toBeNull();
  expect(finishedCondition(conditionOf("c1", "empty"))).not.toBeNull();
  expect(finishedCondition(conditionOf("", "empty"))).toBeNull();
});
