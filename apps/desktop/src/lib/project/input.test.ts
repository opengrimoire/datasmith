import { expect, test } from "vitest";
import { en } from "../text/en.ts";
import { columnsOf, finished, startInput, withColumns, withPair, withPicked } from "./input.ts";

const HEADS = [
  { id: "c1", name: "First" },
  { id: "c2", name: "Last" },
  { id: "c3", name: "Last 1" },
];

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
  for (const kind of ["remove", "clean", "replace", "fill", "cut", "join", "copy"] as const) {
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
