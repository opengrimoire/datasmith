import { expect, test } from "vitest";
import { marksOf, show } from "./format.ts";

const words = { yes: "yes", no: "no" };
const marks = marksOf("es-MX");

test("a number keeps every digit", () => {
  const decimal = { type: "decimal", scale: 2 } as const;
  expect(show("0.5", decimal, marks, words)).toBe("0.50");
  expect(show("-1234567890123456789012.75", decimal, marks, words)).toBe(
    "\u22121,234,567,890,123,456,789,012.75",
  );
  expect(show("999", { type: "integer" }, marks, words)).toBe("999");
  expect(show("10000", { type: "integer" }, marks, words)).toBe("10,000");
  expect(show("1234.5", decimal, marksOf("de-DE"), words)).toBe("1.234,50");
});

test("a year has no mark", () => {
  expect(show("2026", { type: "integer" }, marks, words)).toBe("2026");
  expect(show("2026", { type: "decimal", scale: 2 }, marks, words)).toBe("2,026.00");
});

test("a text that does not fit stays as it is", () => {
  expect(show("12 aprox", { type: "decimal", scale: 2 }, marks, words)).toBe("12 aprox");
  expect(show("007", { type: "text" }, marks, words)).toBe("007");
});

test("dates and yes or no are words that a person knows", () => {
  expect(show("2026-03-01T10:20:00", { type: "dateTime" }, marks, words)).toBe("2026-03-01 10:20:00");
  expect(show("true", { type: "boolean" }, marks, words)).toBe("yes");
});
