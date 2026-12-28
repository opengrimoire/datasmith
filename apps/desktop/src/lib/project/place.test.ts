import { expect, test } from "vitest";
import type { ColumnView, ProjectView, StepView, TableView } from "../api/generated/commands.ts";
import { Place } from "./place.svelte.ts";

function column(id: string): ColumnView {
  return {
    id,
    name: id,
    kind: { type: "text" },
    required: false,
    meaning: "",
    strip: null,
    longest: null,
    asks: [],
    notices: [],
  };
}

function step(id: string): StepView {
  const view = { id, off: false, open: false, broken: null, columns: [], names: [], took: 0, alone: null };
  return { ...view, action: { type: "fill" } };
}

function table(id: string, columns: string[], steps: string[]): TableView {
  const view = {
    id,
    name: id,
    areas: [],
    reads: [],
    relations: [],
    meaning: "",
    suggestions: [],
    count: null,
    taken: [],
    problem: null,
  };
  return { ...view, columns: columns.map(column), steps: steps.map(step) };
}

function project(change: Partial<ProjectView>): ProjectView {
  return {
    key: "k",
    name: "Sales",
    status: { revision: 1, changes: 1, busy: false, suggests: false, work: null },
    canUndo: false,
    canRedo: false,
    sources: [],
    tables: [],
    proposals: [],
    drafts: [],
    trial: null,
    questions: 0,
    problem: null,
    ...change,
  };
}

const DRAFT = { id: 7, name: "new.csv", busy: false, problem: null };
const SOURCE = {
  id: "d1",
  name: "old.csv",
  place: "/old.csv",
  server: null,
  areas: [],
  files: null,
  format: { type: "book" },
} as const;

test("a project without tables shows its files", () => {
  const place = new Place(() => project({}));
  place.tab = "clean";
  expect(place.tab).toBe("files");
  expect(place.file).toBeNull();
  expect(place.table).toBeNull();
});

test("new files come before the table until the person chooses", () => {
  let now = project({ tables: [table("t1", [], [])], drafts: [DRAFT], sources: [{ ...SOURCE, areas: [] }] });
  const place = new Place(() => now);
  expect(place.tab).toBe("files");
  expect(place.file).toEqual({ type: "draft", id: 7 });
  now = { ...now, drafts: [] };
  expect(place.file).toEqual({ type: "source", id: "d1" });
  expect(place.source?.name).toBe("old.csv");
  place.tab = "clean";
  expect(place.tab).toBe("clean");
});

test("a view stays only while its step and its column exist", () => {
  let now = project({ tables: [table("t1", ["c1"], ["p1"])] });
  const place = new Place(() => now);
  place.column = "c1";
  place.view = { type: "taken", by: { type: "step", step: "p1" } };
  expect(place.view.type).toBe("taken");
  now = project({ tables: [table("t1", [], [])] });
  expect(place.view.type).toBe("all");
  expect(place.column).toBeNull();
});

test("another table opens from its beginning", () => {
  const now = project({ tables: [table("t1", ["c1"], []), table("t2", ["c1"], [])] });
  const place = new Place(() => now);
  place.column = "c1";
  place.view = { type: "cells", column: "c1", kind: "missing" };
  place.open("t2");
  expect(place.table?.id).toBe("t2");
  expect(place.view.type).toBe("all");
  expect(place.column).toBeNull();
});

test("the rows that a key does not tell apart show its columns", () => {
  const now = project({ tables: [table("t1", ["c1", "c2", "c3"], [])] });
  const place = new Place(() => now);
  expect(place.about).toEqual([]);
  place.showSameKey("t1", ["c3", "c1", "c9"]);
  expect(place.tab).toBe("clean");
  expect(place.view.type).toBe("sameKey");
  expect(place.about).toEqual(["c1", "c3"]);
  place.view = { type: "all" };
  expect(place.about).toEqual([]);
});
