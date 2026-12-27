import { expect, test } from "vitest";
import type { ColumnKind, ColumnView } from "../api/generated/commands.ts";
import { type Target, canRefer, firstPairs, isWhole } from "./connect.ts";

function column(id: string, name: string, kind: ColumnKind): ColumnView {
  return { id, name, kind, meaning: "", required: false, strip: null, longest: null, asks: [], notices: [] };
}

const clients: Target = {
  id: "t2",
  name: "clients",
  columns: [column("c1", "Code", { type: "raw" }), column("c2", "Since", { type: "date" })],
  key: ["c1"],
  isFixed: false,
};

test("a connection starts with the own column of the same name", () => {
  const own = [column("c7", "Total", { type: "text" }), column("c8", " code", { type: "integer" })];
  expect(firstPairs(own, clients)).toEqual([{ own: "c8", other: "c1" }]);
  // A date never says what a code says, also when it has its name.
  expect(firstPairs([column("c9", "Code", { type: "date" })], clients)).toEqual([{ own: "", other: "c1" }]);
  expect(firstPairs(own, { ...clients, key: [] })).toEqual([{ own: "", other: "" }]);
});

test("a whole number can refer to a text, and a date cannot", () => {
  const text = column("c1", "Code", { type: "text" });
  expect(canRefer(column("c2", "Client", { type: "integer" }), text)).toBe(true);
  expect(canRefer(column("c2", "Client", { type: "date" }), text)).toBe(false);
});

test("a connection needs both columns of each pair, one time each", () => {
  expect(isWhole([])).toBe(false);
  expect(isWhole([{ own: "c1", other: "" }])).toBe(false);
  const two = [
    { own: "c1", other: "c5" },
    { own: "c2", other: "c6" },
  ];
  expect(isWhole(two)).toBe(true);
  expect(isWhole([...two, { own: "c1", other: "c7" }])).toBe(false);
});
