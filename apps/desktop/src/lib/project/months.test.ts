import { expect, test } from "vitest";
import { areMonths } from "./months.ts";

test("names with a month in one of the languages are months", () => {
  expect(areMonths(["January", "February"])).toBe(true);
  expect(areMonths(["ENE", "Feb.", "Sept"])).toBe(true);
  expect(areMonths(["Ventas enero 2026", "Ventas febrero 2026"])).toBe(true);
});

test("one other name, or only one name, is not enough", () => {
  expect(areMonths(["January", "Total"])).toBe(false);
  expect(areMonths(["Marzipan", "Mayor"])).toBe(false);
  expect(areMonths(["2024", "2025"])).toBe(false);
  expect(areMonths(["May"])).toBe(false);
});
