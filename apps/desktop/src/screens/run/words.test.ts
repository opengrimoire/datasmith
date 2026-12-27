import { expect, test } from "vitest";
import type { TableView } from "../../lib/api/generated/commands.ts";
import { en } from "../../lib/text/en.ts";
import { fileName, keyText } from "./words.ts";

/** A table with only what a key needs. */
function table(names: readonly string[]): TableView {
  const columns = names.map((name, place) => ({
    id: `c${String(place)}`,
    name,
    kind: { type: "text" as const },
    required: false,
    meaning: "",
    strip: null,
    longest: null,
    asks: [],
    notices: [],
  }));
  return {
    id: "t1",
    name: "Sales",
    areas: [],
    reads: [],
    relations: [],
    columns,
    steps: [],
    meaning: "",
    suggestions: [],
    count: null,
    taken: [],
    problem: null,
  };
}

test("a place of each system gives the name of its file", () => {
  expect(fileName("/home/ana/sales.sqlite")).toBe("sales.sqlite");
  expect(fileName("C:\\Data\\sales.sqlite")).toBe("sales.sqlite");
});

test("a key is written with the names of its columns", () => {
  const sales = table(["Folio", "Line"]);
  expect(keyText(en, sales, { type: "columns", columns: ["c0"] })).toBe("Folio");
  expect(keyText(en, sales, { type: "columns", columns: ["c0", "c1"] })).toBe("Folio and Line");
  expect(keyText(en, sales, { type: "generated", name: null })).toBe(en.run.number);
});
