import { expect, it } from "vitest";
import type { ColumnView, SuggestionView } from "../api/generated/commands.ts";
import { en } from "../text/en.ts";
import { es } from "../text/es.ts";
import { suggestedInput, suggestionText } from "./suggestions.ts";

function column(id: string, name: string): ColumnView {
  const view = { id, name, meaning: "", required: false, strip: null, longest: null, asks: [], notices: [] };
  return { ...view, kind: { type: "raw" } };
}

const HEADS = [column("c1", "Customer"), column("c2", "City"), column("c3", "Updated")];

it("a repeated key keeps the newest row when the table has one date", () => {
  const suggestion: SuggestionView = { type: "repeated", columns: ["c1"], rows: 2, date: "c3" };
  expect(suggestedInput(en, suggestion, HEADS)).toEqual({
    type: "duplicates",
    all: false,
    columns: ["c1"],
    keep: { type: "largest", column: "c3" },
  });
  const undated = suggestedInput(en, { ...suggestion, date: null }, HEADS);
  expect(undated).toMatchObject({ columns: ["c1"], keep: { type: "first" } });
});

it("equal rows are about all columns", () => {
  const input = suggestedInput(en, { type: "copies", rows: 3 }, HEADS);
  expect(input).toMatchObject({ type: "duplicates", all: true, columns: [] });
});

it("spellings start without a joined value, because the app knows them later", () => {
  const input = suggestedInput(en, { type: "spellings", column: "c2", names: 1 }, HEADS);
  expect(input).toEqual({ type: "replace", column: "c2", pairs: [] });
});

it("the text says what was found and where", () => {
  const one: SuggestionView = { type: "empty", columns: ["c2"] };
  expect(suggestionText(en, one, HEADS)).toBe("City is always empty");
  expect(suggestionText(en, { ...one, columns: ["c1", "c2"] }, HEADS)).toBe("2 columns are always empty");
  const names: SuggestionView = { type: "spellings", column: "c2", names: 14 };
  expect(suggestionText(en, names, HEADS)).toBe("14 names in City with more than one spelling");
  expect(suggestionText(es, { type: "copies", rows: 1 }, HEADS)).toBe("1 fila es copia exacta de otra");
});
