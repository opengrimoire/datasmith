import { expect, it } from "vitest";
import { moveInList, searched } from "./list.ts";

const entries = [
  { label: "Año" },
  { label: "Banco", disabled: true },
  { label: "Cliente" },
  { label: "Costo" },
];

it("moves over the entries that can be chosen", () => {
  expect(moveInList("ArrowDown", entries, -1)).toBe(0);
  expect(moveInList("ArrowDown", entries, 0)).toBe(2);
  expect(moveInList("ArrowDown", entries, 3)).toBe(0);
  expect(moveInList("ArrowUp", entries, 2)).toBe(0);
  expect(moveInList("ArrowUp", entries, -1)).toBe(3);
  expect(moveInList("End", entries, 0)).toBe(3);
  expect(moveInList("ArrowDown", [], -1)).toBeNull();
  expect(moveInList("ArrowDown", [{ label: "x", disabled: true }], -1)).toBeNull();
});

it("finds an entry by its first letter", () => {
  expect(moveInList("c", entries, -1)).toBe(2);
  expect(moveInList("C", entries, 2)).toBe(3);
  expect(moveInList("a", entries, 3)).toBe(0);
  expect(moveInList("b", entries, 0)).toBeNull();
  expect(moveInList("Tab", entries, 0)).toBeNull();
});

it("a search finds all words, and their order says what comes first", () => {
  const entries = ["Turn columns into rows", "Turn rows into columns", "Copy a column"];
  const find = (search: string): string[] => searched(search, entries, (entry) => entry);
  expect(find("rows into columns")).toEqual([entries[1], entries[0]]);
  expect(find("Columns  into")).toEqual([entries[0], entries[1]]);
  expect(find("cópy")).toEqual([entries[2]]);
  expect(find(" ")).toEqual(entries);
  expect(find("rows copy")).toEqual([]);
});
