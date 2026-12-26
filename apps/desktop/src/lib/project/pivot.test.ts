import { expect, test } from "vitest";
import { en } from "../text/en.ts";
import { columnsOf, finished, lacksOnlyName, startInput, withPicked } from "./input.ts";
import { type PivotInput, linesOf, withLabels, withPlace } from "./pivot.ts";

const HEADS = [
  { id: "c1", name: "Product", kind: { type: "text" } },
  { id: "c2", name: "Month", kind: { type: "raw" } },
  { id: "c3", name: "Sales", kind: { type: "decimal", scale: 2 } },
  { id: "c4", name: "Note", kind: { type: "text" } },
] as const;

function pivot(...columns: string[]): PivotInput {
  const input = startInput(en, "pivot", columns, HEADS);
  if (input.type !== "pivot") throw new Error("another step");
  return input;
}

function labelled(input: PivotInput, ...values: string[]): PivotInput {
  return withLabels(input, linesOf(input, values), new Set(values), HEADS, (text) => text);
}

test("the only column with numbers fills the new ones, and the others stay", () => {
  expect(pivot("c2")).toMatchObject({ label: "c2", value: "c3", columns: ["c1", "c4"], to: [] });
  expect(pivot("c2", "c4")).toMatchObject({ value: "c4", columns: ["c1", "c3"] });
  // Nobody knows which column has the names before the person says it.
  expect(pivot()).toMatchObject({ label: "", value: "c3", columns: ["c1", "c2", "c4"] });
  expect(columnsOf(pivot("c2"))).toEqual(["c2", "c3"]);
});

test("each value gets a column with its name, different from the ones that stay", () => {
  const input = labelled(pivot("c2"), "Jan", "JAN", "note", "\u{200b}");
  expect(input.to.map(({ name }) => name)).toEqual(["Jan", "JAN (2)", "note (2)", ""]);
  expect(finished(input)).toBeNull();
  expect(lacksOnlyName(input)).toBe(true);
  const long = labelled(pivot("c2"), "\u{1f600}".repeat(300));
  expect(Array.from(long.to[0]?.name ?? "")).toHaveLength(100);
});

test("a value without a column comes back at its place, and the names of a person stay", () => {
  const all = labelled(pivot("c2"), "Jan", "Feb", "Mar");
  const mine = { ...all, to: all.to.map((one) => ({ ...one, name: `${one.text} 2026` })) };
  const lines = linesOf(mine, ["Jan", "Feb", "Mar"]);
  const two = withLabels(mine, lines, new Set(["Jan", "Mar"]), HEADS, (text) => text);
  expect(two.to.map(({ name }) => name)).toEqual(["Jan 2026", "Mar 2026"]);
  const back = linesOf(two, ["Jan", "Feb", "Mar"]);
  expect(back.map(({ name }) => name)).toEqual(["Jan 2026", null, "Mar 2026"]);
  const three = withLabels(two, back, new Set(["Jan", "Feb", "Mar"]), HEADS, (text) => text);
  expect(three.to.map(({ name }) => name)).toEqual(["Jan 2026", "Feb", "Mar 2026"]);
  // A value that is not in the files any more keeps its column.
  expect(linesOf(two, ["Feb"]).map(({ text }) => text)).toEqual(["Feb", "Jan", "Mar"]);
});

test("another place for a column changes only what depends on it", () => {
  const input: PivotInput = { ...labelled(pivot("c2"), "Jan"), several: "sum" };
  // A sum of texts does not exist, and the new columns are the same.
  const texts = withPlace(input, { value: "c4" }, HEADS);
  expect(texts).toMatchObject({ value: "c4", columns: ["c1", "c3"], several: null, to: input.to });
  expect(withPlace(input, { label: "c1" }, HEADS)).toMatchObject({ columns: ["c2", "c4"], to: [] });
  // Columns that the person left out stay out.
  const few = withPicked(en, input, "c4", HEADS);
  expect(few).toMatchObject({ columns: ["c1"] });
  expect(withPlace({ ...input, columns: ["c1"] }, { label: "c4" }, HEADS).columns).toEqual(["c1"]);
});

test("a click on a column takes the first empty place", () => {
  const first = withPicked(en, pivot(), "c2", HEADS);
  expect(first).toMatchObject({ label: "c2", value: "c3", columns: ["c1", "c4"] });
  expect(withPicked(en, pivot(), "c3", HEADS)).toEqual(pivot());
  expect(finished(first)).toBeNull();
});
