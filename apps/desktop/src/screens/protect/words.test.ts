import { describe, expect, it } from "vitest";
import type {
  BlockView,
  ColumnName,
  CopyView,
  ProtectionView,
  RemainsView,
} from "../../lib/api/generated/commands.ts";
import { en } from "../../lib/text/en.ts";
import { es } from "../../lib/text/es.ts";
import {
  aboutOf,
  CLASSES,
  columnOf,
  IDENTIFIERS,
  methodOf,
  sizeFor,
  textOf,
  usefulOf,
  valueOf,
  whoOf,
  whoValue,
  whyNot,
} from "./words.ts";

const COPY: CopyView = {
  id: "1",
  name: "For the clinic",
  receiver: "organization",
  group: 5,
  offered: 5,
  language: "en",
  leavesOut: false,
  key: { type: "once" },
  kind: "sqlite",
  place: "/home/a/copy.sqlite",
  server: null,
  accepted: false,
};

const REMAINS: RemainsView = {
  people: 40,
  descriptions: [],
  alone: 0,
  few: 0,
  secrets: [],
  sameSecret: 0,
  events: [],
  tried: 0,
  found: [0, 0, 0],
  matched: 0,
  leftOut: 0,
  leftRows: 0,
  blocks: [],
  worse: false,
  still: [],
  related: [],
  better: null,
};

function viewWith(blocks: BlockView[]): ProtectionView {
  return {
    revision: 1,
    copies: [],
    copy: COPY,
    tables: [],
    waits: false,
    searches: false,
    unfound: null,
    problem: null,
    remains: { ...REMAINS, blocks },
    end: null,
    saves: false,
    runs: [],
  };
}

function leftover(column: string): BlockView {
  return {
    type: "leftover",
    column: { table: "t", tableName: "Visits", column, name: `Column ${column}` },
    people: 2,
  };
}

describe("what a column says", () => {
  it("has one entry for each identifier and each class", () => {
    for (const value of [...CLASSES, ...IDENTIFIERS, "identifies"] as const) {
      expect(valueOf(aboutOf(value))).toBe(value);
    }
  });
});

describe("who the rows are about", () => {
  it("reads what the list wrote", () => {
    for (const who of [
      { type: "nobody" },
      { type: "column", column: "7" },
      { type: "through", relation: "9" },
    ] as const) {
      expect(whoOf(whoValue(who))).toEqual(who);
    }
    expect(whoOf(whoValue(null))).toBeNull();
    expect(whoOf("other 3")).toBeNull();
  });
});

describe("a group of numbers", () => {
  it("starts with a size that suits the number", () => {
    expect(sizeFor("47")).toBe("10");
    expect(sizeFor("18500.75")).toBe("10000");
    expect(sizeFor("-320")).toBe("100");
    expect(sizeFor("5")).toBe("1");
    expect(sizeFor(null)).toBe("10");
    expect(methodOf("range", { before: "47" })).toEqual({
      type: "range",
      size: "10",
      least: null,
      most: null,
    });
  });
});

describe("why a copy cannot be saved", () => {
  it("counts each column with original values one time", () => {
    const view = viewWith([leftover("1"), leftover("1"), leftover("2"), { type: "noColumns" }]);
    expect(whyNot(view, COPY, { questions: 0 })).toEqual({ type: "leftovers", count: 2 });
  });

  it("says the open questions of the project first", () => {
    expect(whyNot(viewWith([leftover("1")]), COPY, { questions: 1 })).toEqual({ type: "questions" });
  });

  it("waits for the measurement", () => {
    expect(whyNot({ ...viewWith([]), waits: true }, COPY, { questions: 0 })).toEqual({ type: "waits" });
    expect(whyNot({ ...viewWith([]), remains: null }, COPY, { questions: 0 })).toEqual({ type: "waits" });
  });

  it("needs a place", () => {
    expect(whyNot(viewWith([]), { ...COPY, place: null }, { questions: 0 })).toEqual({ type: "place" });
    expect(whyNot(viewWith([]), COPY, { questions: 0 })).toBeNull();
  });
});

describe("the texts of a problem", () => {
  it("names the column", () => {
    expect(columnOf(leftover("1"))?.column).toBe("1");
    expect(columnOf({ type: "noColumns" })).toBeNull();
    expect(textOf(en.protect.blocks, leftover("1"))).toBe(
      "Column 1 of Visits still has identifiers of 2 people.",
    );
  });
});

describe("the price of a change", () => {
  it("says what the person can no longer do", () => {
    const month = { type: "period", to: "month" } as const;
    const year = { type: "period", to: "year" } as const;
    expect(en.protect.change("Birth", month, year)).toBe(
      "Birth: year in place of month. You can no longer compare by month.",
    );
    expect(en.protect.change("Birth", { type: "keep" }, month)).toBe(
      "Birth: month in place of day. You can no longer compare by day.",
    );
    expect(es.protect.change("Nacimiento", month, year)).toBe(
      "Nacimiento: año en lugar de mes. Ya no podrás comparar por mes.",
    );
    expect(en.protect.change("City", { type: "keep" }, { type: "remove" })).toBe(
      "City: not in the copy. You can no longer use it.",
    );
  });
});

describe("what the data is still good for", () => {
  const column = (name: string): ColumnName => ({ table: "1", column: name, name, tableName: "visits" });

  it("starts with what changed and leaves out a column without values", () => {
    const useful = usefulOf({
      ...REMAINS,
      still: [
        { column: column("Same"), different: [4, 4], average: null },
        { column: column("Empty"), different: [0, 0], average: null },
        { column: column("Changed"), different: [4, 2], average: null },
      ],
      related: [
        { one: column("a"), other: column("b"), together: [0.5, 0.5] },
        { one: column("a"), other: column("c"), together: [0.5, 0.1] },
      ],
    });
    expect(useful.still.map((one) => one.column.name)).toEqual(["Changed", "Same"]);
    expect(useful.related.map((one) => one.other.name)).toEqual(["c", "b"]);
  });
});
