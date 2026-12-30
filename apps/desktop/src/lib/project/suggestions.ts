import type { StepInput, SuggestionView, TableView } from "../api/generated/commands.ts";
import type { Catalog } from "../text/en.ts";
import { type FormKind, startInput } from "./input.ts";
import type { Place } from "./place.svelte.ts";

/** The columns that a suggestion is about. Equal rows are about all of them. */
export function suggestedColumns(suggestion: SuggestionView): readonly string[] {
  if (suggestion.type === "copies") return [];
  return suggestion.type === "spellings" ? [suggestion.column] : suggestion.columns;
}

/** What the form of a suggestion is about. */
const FORMS: Readonly<Record<SuggestionView["type"], FormKind>> = {
  spaces: "clean",
  empty: "remove",
  periods: "unpivot",
  fill: "fill",
  spellings: "spellings",
  copies: "duplicates",
  repeated: "duplicates",
};

/** The step that a suggestion proposes, as the person would write it. */
export function suggestedInput(
  t: Catalog,
  suggestion: SuggestionView,
  heads: TableView["columns"],
): StepInput {
  const input = startInput(t, FORMS[suggestion.type], suggestedColumns(suggestion), heads);
  if (input.type !== "duplicates" || suggestion.type !== "repeated" || suggestion.date === null) return input;
  return { ...input, keep: { type: "largest", column: suggestion.date } };
}

/** Opens the form of a suggestion. Nothing changes until the person accepts it. */
export function openSuggestion(t: Catalog, place: Place, table: TableView, suggestion: SuggestionView): void {
  const form = place.write(
    table.id,
    null,
    suggestedInput(t, suggestion, table.columns),
    FORMS[suggestion.type],
  );
  form.joinsSuggested = suggestion.type === "spellings";
}

/** What a suggestion says, with the names of its columns. */
export function suggestionText(
  t: Catalog,
  suggestion: SuggestionView,
  heads: readonly Pick<TableView["columns"][number], "id" | "name">[],
): string {
  const names = suggestedColumns(suggestion).map((id) => heads.find((head) => head.id === id)?.name ?? "");
  const texts = t.suggestions;
  switch (suggestion.type) {
    case "spaces":
      return texts.spaces(suggestion.cells);
    case "empty":
      return names.length === 1 ? texts.emptyOne(names[0] ?? "") : texts.empty(names.length);
    case "periods":
      return texts.periods(names.length);
    case "fill":
      return texts.fill(t.common.list(names), suggestion.cells);
    case "spellings":
      return texts.spellings(suggestion.names, names[0] ?? "");
    case "copies":
      return texts.copies(suggestion.rows);
    case "repeated":
      return texts.repeated(suggestion.rows, t.common.list(names));
  }
}
