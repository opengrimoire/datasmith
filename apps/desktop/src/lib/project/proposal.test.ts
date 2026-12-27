import { expect, test } from "vitest";
import type { ColumnView, ProposalKind, TableView } from "../api/generated/commands.ts";
import { en } from "../text/en.ts";
import { proposalText } from "./proposal.ts";

function table(id: string, name: string, columns: Record<string, string>): TableView {
  const views = Object.entries(columns).map(([id, name]): ColumnView => ({
    id,
    name,
    kind: { type: "text" },
    required: false,
    meaning: "",
    strip: null,
    longest: null,
    asks: [],
    notices: [],
  }));
  return {
    id,
    name,
    areas: [],
    reads: [],
    relations: [],
    columns: views,
    steps: [],
    meaning: "",
    suggestions: [],
    count: null,
    taken: [],
    problem: null,
  };
}

const tables = [
  table("t1", "sales", { c1: "Agency", c2: "Product code", c3: "Product" }),
  table("t2", "agencies", { c5: "Code" }),
];
const relation: ProposalKind = {
  type: "relation",
  table: "t1",
  columns: ["c1"],
  to: "t2",
  different: 9,
  withoutPartner: 1,
  rows: 12,
  texts: [],
};

test("a relation says how many values are in the other table", () => {
  expect(proposalText(en, relation, tables)).toEqual({
    says: "Each row of sales belongs to one row of agencies, through Agency.",
    evidence: null,
    exceptions: ["8 of 9 different values are in agencies. 1 is not, in 12 rows."],
  });
  const whole = { ...relation, withoutPartner: 0, rows: 0, texts: [{ table: "t1", column: "c1" }] };
  const { evidence, exceptions } = proposalText(en, whole, tables);
  expect(evidence).toContain("All 9 different values are in agencies.");
  expect(evidence).toContain("Agency of sales would be a text");
  expect(exceptions).toEqual([]);
});

test("a table of its own says which rows do not agree, and only those", () => {
  const split: ProposalKind = {
    type: "split",
    table: "t1",
    name: "Product",
    key: "c2",
    columns: ["c3"],
    things: 6,
    rows: 60,
    conflicts: 2,
    withoutKey: 1,
    filled: 0,
  };
  const { says, exceptions } = proposalText(en, split, tables);
  expect(says).toContain("Product is the same each time that Product code is the same");
  expect(exceptions).toHaveLength(2);
  expect(exceptions[1]).toContain("1 row has no Product code");
});
