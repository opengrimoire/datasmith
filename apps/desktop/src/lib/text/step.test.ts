import { expect, test } from "vitest";
import { conditionOf } from "../project/condition.ts";
import { marksOf } from "../table/format.ts";
import { en } from "./en.ts";
import { es } from "./es.ts";
import { stepText } from "./step.ts";

const writing = {
  columns: [
    { id: "c1", kind: { type: "decimal", scale: 2 } },
    { id: "c2", kind: { type: "text" } },
    { id: "c3", kind: { type: "date" } },
  ],
  marks: marksOf("es-MX"),
} as const;

test("a condition reads as a sentence, with the values as the table shows them", () => {
  const conditions = [
    conditionOf("c1", "atLeast", ["1234.5"]),
    conditionOf("c2", "oneOf", ["Leon", "Puebla"]),
    conditionOf("c3", "atMost", ["2026-03-01"]),
  ];
  const step = {
    action: { type: "filter", keep: true, any: false, conditions },
    columns: ["c1", "c2", "c3"],
    names: ["Price", "City", "Day"],
  } as const;
  const shown = { ...step, columns: [...step.columns], names: [...step.names] };
  expect(stepText(en, shown, writing)).toBe(
    "Keep the rows where Price is at least 1,234.50, City is “Leon” or “Puebla”, and Day is on or before 2026-03-01",
  );
  const any = {
    ...shown,
    action: { ...step.action, keep: false, any: true, conditions: conditions.slice(0, 2) },
  };
  expect(stepText(es, any, writing)).toBe(
    "Quitar las filas donde Price es al menos 1,234.50 o City es “Leon” o “Puebla”",
  );
});

test("a condition whose values are on another computer still says what it does", () => {
  const action = { type: "filter", keep: false, any: false, conditions: null } as const;
  expect(stepText(en, { action, columns: ["c1"], names: ["Price"] }, writing)).toBe(en.steps.filterRemove);
});

test("the row that stays has the words of its type", () => {
  const text = (column: string, name: string): string => {
    const action = { type: "duplicates", all: false, keep: { type: "largest", column } } as const;
    return stepText(en, { action, columns: ["c2", column], names: ["City", name] }, writing);
  };
  expect(text("c1", "Price")).toBe("One row for each City, with the largest Price");
  expect(text("c3", "Day")).toBe("One row for each City, with the latest Day");
});
