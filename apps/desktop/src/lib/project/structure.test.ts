import { expect, test } from "vitest";
import type { ColumnView, TableView } from "../api/generated/commands.ts";
import { linePath, parentOf, shownColumns } from "./structure.ts";

function table(id: string, columns: number): TableView {
  const column = (_: unknown, place: number): ColumnView => ({
    id: `c${String(place)}`,
    name: `Column ${String(place)}`,
    kind: { type: "text" },
    required: false,
    meaning: "",
    strip: null,
    longest: null,
    asks: [],
    notices: [],
  });
  return {
    id,
    name: id,
    areas: [],
    reads: [],
    relations: [],
    columns: Array.from({ length: columns }, column),
    steps: [],
    meaning: "",
    suggestions: [],
    count: null,
    taken: [],
    problem: null,
  };
}

test("a wide table shows its first columns and the ones that hold the tables together", () => {
  const wide = table("t1", 40);
  wide.relations = [
    { id: "r1", columns: ["c30"], to: "t2", withoutPartner: null, choices: [], alone: null, broken: false },
  ];
  const shown = shownColumns(wide, { type: "columns", columns: ["c2", "c35"] });
  expect(shown.map((column) => column.id).slice(11)).toEqual(["c11", "c30", "c35"]);
  expect(shownColumns(table("t2", 3), { type: "generated", name: null })).toHaveLength(3);
});

test("a table knows the one whose columns it took", () => {
  const orders = table("t1", 2);
  const view = {
    id: "s1",
    off: false,
    open: false,
    broken: null,
    columns: [],
    names: [],
    took: 0,
    alone: null,
  };
  orders.steps = [{ ...view, action: { type: "split", into: "t2" } }];
  const tables = [orders, table("t2", 2)];
  expect(parentOf("t2", tables)?.id).toBe("t1");
  expect(parentOf("t1", tables)).toBeNull();
});

test("a line leaves on the side of the other table", () => {
  const left = { left: 0, right: 100, middle: 10 };
  const right = { left: 200, right: 300, middle: 50 };
  expect(linePath(left, right)).toBe("M100 10C150 10 150 50 200 50");
  expect(linePath(right, left)).toBe("M200 50C150 50 150 10 100 10");
  // One below the other.
  expect(linePath(left, { left: 0, right: 100, middle: 90 })).toBe("M100 10C128 10 128 90 100 90");
});
