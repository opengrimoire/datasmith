import { describe, expect, it } from "vitest";
import type { RuleInput } from "../api/generated/commands.ts";
import { unreadable } from "./condition.ts";
import { type RuleStep, finishedRule, matchesOf, ruleOf, withCheckPicked, withWhat } from "./rule.ts";

const HEADS = [
  { id: "c1", name: "City", kind: { type: "raw" } },
  { id: "c2", name: "Amount", kind: { type: "decimal", scale: 2 } },
  { id: "c3", name: "Paid", kind: { type: "boolean" } },
] as const;
const OTHERS = [
  { id: "t2", name: "Prices", columns: [{ id: "c8", name: "Price", kind: { type: "integer" } }] },
  { id: "t3", name: "Cities", columns: [{ id: "c9", name: "city", kind: { type: "text" } }] },
] as const;

function step(rule: RuleInput, otherwise: RuleStep["otherwise"] = "setAside"): RuleStep {
  return { type: "rule", rule, otherwise };
}

describe("a rule", () => {
  it("keeps only the columns that it can look at", () => {
    const all = ["c1", "c2", "c3"];
    expect(ruleOf("range", all, HEADS, [])).toEqual({ type: "range", column: "c2", least: null, most: null });
    expect(ruleOf("email", ["c2"], HEADS, [])).toEqual({ type: "email", column: "" });
    expect(ruleOf("unique", ["c2", "c1"], HEADS, [])).toEqual({ type: "unique", columns: ["c2", "c1"] });
  });

  it("starts with the table that has a column with the same name", () => {
    const exists = { type: "exists", column: "c1", table: "t3", there: "c9" };
    expect(ruleOf("exists", ["c1"], HEADS, OTHERS)).toEqual(exists);
    expect(ruleOf("exists", ["c3"], HEADS, OTHERS)).toMatchObject({ table: "t2", there: "" });
    expect(matchesOf("c1", HEADS, OTHERS[0])).toEqual([{ value: "c8", label: "Price", disabled: true }]);
  });

  it("about whole rows never makes a value empty", () => {
    const range = step({ type: "range", column: "c2", least: "1", most: null }, "empty");
    expect(withWhat(range, "notEmpty", HEADS, [])).toEqual(step({ type: "notEmpty", column: "c2" }));
    expect(withWhat(range, "list", HEADS, []).otherwise).toBe("empty");
  });

  it("follows a click on a column", () => {
    const range = step({ type: "range", column: "c2", least: "1", most: null });
    expect(withCheckPicked(range, "c1", HEADS, [])).toBe(range);
    expect(withCheckPicked(range, "c2", HEADS, [])).toBe(range);
    const unique = step({ type: "unique", columns: ["c2"] });
    const both = withCheckPicked(unique, "c1", HEADS, []);
    expect(both.rule).toEqual({ type: "unique", columns: ["c2", "c1"] });
    expect(withCheckPicked(both, "c2", HEADS, []).rule).toEqual({ type: "unique", columns: ["c1"] });
    const exists = step({ type: "exists", column: "c3", table: "t2", there: "" });
    expect(withCheckPicked(exists, "c1", HEADS, OTHERS).rule).toMatchObject({ column: "c1", table: "t2" });
  });

  it("waits until it has what it needs", () => {
    const range = (least: string | null, most: string | null): RuleStep =>
      step({ type: "range", column: "c2", least, most });
    expect(finishedRule(range(null, ""))).toBeNull();
    expect(finishedRule(range("1", unreadable("x")))).toBeNull();
    expect(finishedRule(range("", "5"))).toEqual(range(null, "5"));
    const list = (values: string[]): RuleStep => step({ type: "list", column: "c1", values });
    expect(finishedRule(list([""]))).toBeNull();
    expect(finishedRule(list(["", "Lima"]))).toEqual(list(["Lima"]));
    expect(finishedRule(step({ type: "like", column: "c1", shapes: [] }))).toBeNull();
    expect(finishedRule(step({ type: "unique", columns: [] }))).toBeNull();
    expect(finishedRule(step({ type: "email", column: "" }))).toBeNull();
    expect(finishedRule(step({ type: "exists", column: "c1", table: "t3", there: "" }))).toBeNull();
  });
});
