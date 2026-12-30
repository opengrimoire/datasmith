import { expect, test } from "vitest";
import { marksOf, show, understand } from "./format.ts";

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

test("a person writes a value as the table shows it", () => {
  const decimal = { type: "decimal", scale: 2 } as const;
  for (const region of ["es-MX", "de-DE", "fr-FR"]) {
    const marks = marksOf(region);
    for (const value of ["1234567.5", "-0.25", "12"]) {
      expect(understand(show(value, decimal, marks, words), decimal, marks)).toBe(value);
    }
  }
  expect(understand(" 1234.50 ", decimal, marks)).toBe("1234.5");
  expect(understand("2026-03-01 10:20:00", { type: "dateTime" }, marks)).toBe("2026-03-01 10:20:00");
  expect(understand(" a ", { type: "text" }, marks)).toBe(" a ");
});

test("a text that is not a value of the column is never guessed", () => {
  const decimal = { type: "decimal", scale: 2 } as const;
  for (const text of ["", "1.234,50", "1,23", "12,34,567", "1.5.2", "0.005", "5.", "12 kg", "1e5"]) {
    expect(understand(text, decimal, marks)).toBeNull();
  }
  expect(understand("1.5", { type: "integer" }, marks)).toBeNull();
  expect(understand("01/03/2026", { type: "date" }, marks)).toBeNull();
});
