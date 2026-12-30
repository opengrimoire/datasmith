import { expect, test } from "vitest";
import { en } from "../text/en.ts";
import {
  STEP_KINDS,
  columnsOf,
  decidersOf,
  finished,
  startInput,
  withColumns,
  withPair,
  withPicked,
} from "./input.ts";
import { withAnotherFigure, withFigure } from "./group.ts";

const HEADS = [
  { id: "c1", name: "First", kind: { type: "text" } },
  { id: "c2", name: "Last", kind: { type: "text" } },
  { id: "c3", name: "Last 1", kind: { type: "decimal", scale: 2 } },
] as const;

test("a new column has a name that no other one has", () => {
  expect(startInput(en, "cut", ["c2"], HEADS)).toMatchObject({ names: ["Last 1 (2)", "Last 2"] });
  expect(startInput(en, "copy", ["c1"], HEADS)).toMatchObject({ name: en.forms.copyOf("First") });
});

test("the name follows the columns until the person writes one", () => {
  const start = startInput(en, "join", [], HEADS);
  const two = withPicked(en, withPicked(en, start, "c2", HEADS), "c1", HEADS);
  expect(two).toMatchObject({ columns: ["c2", "c1"], name: "Last First" });
  if (two.type !== "join") throw new Error("another step");
  const mine = withPicked(en, { ...two, name: "Person" }, "c3", HEADS);
  expect(mine).toMatchObject({ columns: ["c2", "c1", "c3"], name: "Person" });
});

test("a click takes a chosen column out, and a single column changes", () => {
  const remove = startInput(en, "remove", ["c1", "c2"], HEADS);
  expect(columnsOf(withPicked(en, remove, "c1", HEADS))).toEqual(["c2"]);
  const copy = startInput(en, "copy", ["c1"], HEADS);
  expect(columnsOf(withPicked(en, copy, "c2", HEADS))).toEqual(["c2"]);
  expect(columnsOf(withColumns(en, copy, [], HEADS))).toEqual([]);
});

test("a step without what it needs is not finished", () => {
  // Equal rows need no choice of a person.
  for (const kind of STEP_KINDS.filter((one) => one !== "duplicates")) {
    expect(finished(startInput(en, kind, [], HEADS))).toBeNull();
  }
  expect(finished(startInput(en, "join", ["c1"], HEADS))).toBeNull();
  expect(finished(startInput(en, "join", ["c1", "c2"], HEADS))).not.toBeNull();
  const clean = startInput(en, "clean", ["c1"], HEADS);
  if (clean.type !== "clean") throw new Error("another step");
  expect(finished({ ...clean, spaces: false })).toBeNull();
});

test("a pair that nobody finished stays out", () => {
  const first = withPair([], 0, { from: "N" });
  expect(first).toEqual([{ from: "N", stored: null, to: null }]);
  const input = { type: "replace", column: "c1", pairs: withPair(first, 1, { to: "x" }) } as const;
  expect(finished({ ...input, pairs: [...input.pairs] })).toMatchObject({ pairs: first });
});

test("a pair forgets how the file stored the old value only when that value changes", () => {
  const pairs = [{ from: "1", stored: "number", to: "one" }];
  expect(withPair(pairs, 0, { to: "two" })).toEqual([{ from: "1", stored: "number", to: "two" }]);
  expect(withPair(pairs, 0, { from: "2" })).toEqual([{ from: "2", stored: null, to: "one" }]);
});

test("a click on a column starts a condition only when it has none", () => {
  const start = startInput(en, "filter", [], HEADS);
  const one = withPicked(en, start, "c1", HEADS);
  expect(one).toMatchObject({ conditions: [{ type: "oneOf", column: "c1" }] });
  expect(withPicked(en, one, "c1", HEADS)).toBe(one);
  const two = withPicked(en, one, "c3", HEADS);
  expect(columnsOf(two)).toEqual(["c1", "c3"]);
  expect(finished(two)).toBeNull();
});

test("a click on a column makes it one that must be the same", () => {
  const start = startInput(en, "duplicates", [], HEADS);
  expect(finished(start)).toEqual({ type: "duplicates", all: true, columns: [], keep: { type: "first" } });
  if (start.type !== "duplicates") throw new Error("another step");
  expect(finished({ ...start, all: false })).toBeNull();
  const one = withPicked(en, start, "c1", HEADS);
  expect(one).toMatchObject({ all: false, columns: ["c1"] });
  if (one.type !== "duplicates") throw new Error("another step");
  expect(decidersOf(one, HEADS).map((head) => head.id)).toEqual(["c3"]);
  // A column that is the same in all rows cannot decide.
  const byPrice = { ...one, keep: { type: "largest", column: "c3" } } as const;
  expect(withPicked(en, byPrice, "c2", HEADS)).toMatchObject({ keep: byPrice.keep });
  expect(withPicked(en, byPrice, "c3", HEADS)).toMatchObject({ keep: { type: "first" } });
});

test("columns become rows only with the names of both new columns", () => {
  const start = startInput(en, "unpivot", ["c3"], HEADS);
  if (start.type !== "unpivot") throw new Error("another step");
  expect(finished(start)).toEqual(start);
  expect(finished({ ...start, label: " " })).toBeNull();
  expect(finished(withPicked(en, start, "c3", HEADS))).toBeNull();
  const taken = [...HEADS, { id: "c4", name: start.value, kind: { type: "text" } }] as const;
  expect(startInput(en, "unpivot", [], taken)).toMatchObject({ columns: [], value: `${start.value} (2)` });
});

test("the results of a group have names that follow until a person writes one", () => {
  const start = startInput(en, "group", ["c1"], HEADS);
  if (start.type !== "group") throw new Error("another step");
  expect(start.figures).toEqual([{ what: "count", column: null, name: en.group.start.rows }]);
  expect(finished(start)).toEqual(start);
  // The table has only one column with numbers, so a sum is about that one.
  const two = withAnotherFigure(en, start, HEADS);
  expect(two.figures[1]).toEqual({ what: "sum", column: "c3", name: en.group.start.sum("Last 1") });
  // Another result of the same column has another name, and a text has no average.
  expect(withFigure(en, two, 1, { what: "largest" }, HEADS).figures[1]?.name).toBe(
    en.group.start.largest("Last 1"),
  );
  expect(withFigure(en, two, 0, { column: "c2", what: "average" }, HEADS).figures[0]?.column).toBe("c3");
  const renamed = { ...two, figures: two.figures.map((figure) => ({ ...figure, name: "Mine" })) };
  expect(withFigure(en, renamed, 1, { what: "average" }, HEADS).figures[1]?.name).toBe("Mine");
  // A step without groups or without a name for a result is not finished.
  expect(finished(withPicked(en, start, "c1", HEADS))).toBeNull();
  expect(finished({ ...renamed, figures: [{ what: "sum", column: null, name: "Mine" }] })).toBeNull();
  expect(finished({ ...renamed, figures: [{ what: "count", column: null, name: " " }] })).toBeNull();
});

test("a result does not take the name of a column that stays", () => {
  const heads = [...HEADS, { id: "c4", name: en.group.start.rows, kind: { type: "text" } }] as const;
  const start = startInput(en, "group", ["c1"], heads);
  expect(start).toMatchObject({ figures: [{ name: en.group.start.rows }] });
  const both = withPicked(en, start, "c4", heads);
  expect(both).toMatchObject({ columns: ["c1", "c4"], figures: [{ name: `${en.group.start.rows} (2)` }] });
  expect(withPicked(en, both, "c4", heads)).toEqual(start);
});
