import { expect, test } from "vitest";
import type { Reading } from "../../lib/api/generated/commands.ts";
import { orderOf, withFirstYear, withOrder, wordsOf } from "./readings.ts";

const date: Reading = { type: "date", formats: ["yearFirst", "dayFirst"], shortYears: [1950, 2049] };

test("the order of a date changes and its other forms stay", () => {
  expect(orderOf(date)).toBe("dayFirst");
  expect(withOrder(date, "monthFirst")).toEqual({ ...date, formats: ["yearFirst", "monthFirst"] });
});

test("two orders become the one that the person chose", () => {
  const both: Reading = { ...date, formats: ["dayFirst", "monthFirst"] };
  expect(withOrder(both, "monthFirst")).toEqual({ ...date, formats: ["monthFirst"] });
});

test("a reading without an order does not change", () => {
  const iso: Reading = { type: "date", formats: ["yearFirst"], shortYears: null };
  expect(orderOf(iso)).toBeNull();
  expect(orderOf({ type: "text" })).toBeNull();
  expect(withOrder({ type: "text" }, "dayFirst")).toEqual({ type: "text" });
});

test("two digits cover one hundred years", () => {
  expect(withFirstYear(date, 1930)).toEqual({ ...date, shortYears: [1930, 2029] });
});

test("a list of words has each word one time", () => {
  expect(wordsOf(" N/A, -, ,N/A,s/d ")).toEqual(["N/A", "-", "s/d"]);
  expect(wordsOf("")).toEqual([]);
});
