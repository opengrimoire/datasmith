import { expect, test } from "vitest";
import { contains, moveInTable, rangeOf, reveal } from "./select.ts";

const size = { rows: 100, columns: 5, page: 20 };

test("keys move inside of the table and stop at its edges", () => {
  expect(moveInTable("ArrowUp", false, { row: 0, column: 2 }, size)).toEqual({ row: 0, column: 2 });
  expect(moveInTable("PageDown", false, { row: 90, column: 2 }, size)).toEqual({ row: 99, column: 2 });
  expect(moveInTable("End", false, { row: 7, column: 2 }, size)).toEqual({ row: 7, column: 4 });
  expect(moveInTable("Home", true, { row: 7, column: 2 }, size)).toEqual({ row: 0, column: 0 });
  expect(moveInTable("a", false, { row: 7, column: 2 }, size)).toBeNull();
  expect(moveInTable("ArrowDown", false, { row: 0, column: 0 }, { ...size, rows: 0 })).toBeNull();
});

test("a selection can go back over its start", () => {
  const range = rangeOf({ row: 5, column: 3 }, { row: 2, column: 4 });
  expect(range).toEqual({ from: { row: 2, column: 3 }, to: { row: 5, column: 4 } });
  expect(contains(range, 4, 4)).toBe(true);
  expect(contains(range, 4, 2)).toBe(false);
});

test("a cell comes into view with the smallest move", () => {
  expect(reveal(50, 78, 0, 100)).toBe(0);
  expect(reveal(150, 178, 0, 100)).toBe(78);
  expect(reveal(20, 48, 100, 100)).toBe(20);
  expect(reveal(200, 500, 0, 100)).toBe(200);
});
