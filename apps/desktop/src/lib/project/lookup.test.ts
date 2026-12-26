import { expect, test } from "vitest";
import {
  type Other,
  isFinishedLookup,
  lookupOf,
  onlyOne,
  withOwn,
  withOwnPicked,
  withTable,
  withTaken,
} from "./lookup.ts";

const HEADS = [
  { id: "c1", name: "Order", kind: { type: "text" } },
  { id: "c2", name: "Customer", kind: { type: "raw" } },
  { id: "c3", name: "Price", kind: { type: "decimal", scale: 2 } },
] as const;
const NOTES: Other = {
  id: "t2",
  name: "Notes",
  columns: [{ id: "n1", name: "Note", kind: { type: "text" } }],
};
const CUSTOMERS: Other = {
  id: "t3",
  name: "Customers",
  columns: [
    { id: "k1", name: "customer ", kind: { type: "text" } },
    { id: "k2", name: "Order", kind: { type: "date" } },
    { id: "k3", name: "City", kind: { type: "text" } },
    { id: "k4", name: "Level", kind: { type: "integer" } },
  ],
};

test("a lookup starts with the table and the column that have the same name and type", () => {
  const start = lookupOf([], HEADS, [NOTES, CUSTOMERS]);
  expect(start).toEqual({ type: "lookup", table: "t3", pairs: [{ own: "c2", other: "k1" }], take: [] });
  expect(isFinishedLookup(start)).toBe(false);
  // Nothing has the name of the chosen column, so the person says what is the same.
  expect(lookupOf(["c3"], HEADS, [NOTES, CUSTOMERS])).toMatchObject({
    table: "t2",
    pairs: [{ own: "c3", other: "" }],
  });
  expect(lookupOf([], HEADS, [])).toMatchObject({ table: "", pairs: [{ own: "", other: "" }] });
});

test("a column that comes gets a name that is free, and a second click takes it out", () => {
  const start = lookupOf([], HEADS, [CUSTOMERS]);
  const order = { id: "k2", name: "Order", kind: { type: "date" } } as const;
  const one = withTaken(start, order, HEADS);
  expect(one.take).toEqual([{ column: "k2", name: "Order (2)" }]);
  expect(isFinishedLookup(one)).toBe(true);
  expect(withTaken(one, order, HEADS).take).toEqual([]);
  expect(withTable(one, NOTES, HEADS)).toMatchObject({
    table: "t2",
    pairs: [{ own: "c2", other: "" }],
    take: [],
  });
});

test("the other column stays only when it can say the same", () => {
  const start = { ...lookupOf([], HEADS, [CUSTOMERS]), pairs: [{ own: "c2", other: "k3" }] };
  expect(withOwn(start, 0, "c1", HEADS, CUSTOMERS).pairs).toEqual([{ own: "c1", other: "k3" }]);
  expect(withOwn(start, 0, "c3", HEADS, CUSTOMERS).pairs).toEqual([{ own: "c3", other: "" }]);
});

test("a click on a column goes into the pair that waits", () => {
  const start = lookupOf([], HEADS, [CUSTOMERS]);
  expect(withOwnPicked(start, "c2", HEADS, CUSTOMERS)).toBe(start);
  expect(withOwnPicked(start, "c3", HEADS, CUSTOMERS).pairs).toEqual([{ own: "c3", other: "" }]);
  const two = { ...start, pairs: [...start.pairs, { own: "", other: "" }] };
  const full = withOwnPicked(two, "c1", HEADS, CUSTOMERS);
  expect(full.pairs.map((pair) => pair.own)).toEqual(["c2", "c1"]);
  expect(withOwnPicked(full, "c3", HEADS, CUSTOMERS)).toBe(full);
});

test("one row for each key is a step of the other table", () => {
  const start = lookupOf([], HEADS, [CUSTOMERS]);
  expect(onlyOne(start)).toEqual({
    type: "duplicates",
    all: false,
    columns: ["k1"],
    keep: { type: "first" },
  });
});
