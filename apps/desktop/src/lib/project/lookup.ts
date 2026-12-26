import type { ColumnHead, ColumnKind, StepInput, TableView } from "../api/generated/commands.ts";
import { plain } from "../ui/list.ts";
import { unused } from "./names.ts";

type Head = Pick<ColumnHead, "id" | "name" | "kind">;
type Match = LookupInput["pairs"][number];
export type LookupInput = Extract<StepInput, { type: "lookup" }>;
/** A table where a step can look, with its columns at the end of its own steps. */
export type Other = Pick<TableView, "id" | "name"> & { readonly columns: readonly Head[] };

/** The tables where a step of one table can look. A table that looks in this one is not among them. */
export function readable(table: TableView, tables: readonly TableView[]): TableView[] {
  return tables.filter((one) => table.reads.includes(one.id));
}

/** Types whose values can say the same. The other ones only say the same as their own type. */
const ALIKE: Partial<Record<ColumnKind["type"], ColumnKind["type"]>> = { raw: "text", integer: "decimal" };

/** True when a value of one type can be the same as one of the other. */
export function canMatch(one: ColumnKind, other: ColumnKind): boolean {
  return (ALIKE[one.type] ?? one.type) === (ALIKE[other.type] ?? other.type);
}

/** The column of another table that has the name of this one and can say the same. */
export function partnerOf(head: Head | undefined, other: Other | undefined): Head | undefined {
  if (head === undefined) return undefined;
  const isPartner = (one: Head): boolean =>
    plain(one.name.trim()) === plain(head.name.trim()) && canMatch(one.kind, head.kind);
  return other?.columns.find(isPartner);
}

/** The first pair of columns with the same name, or a pair that a person has to finish. */
function firstPair(columns: readonly string[], heads: readonly Head[], other: Other | undefined): Match {
  const own = columns.length > 0 ? heads.filter((head) => columns.includes(head.id)) : heads;
  for (const head of own) {
    const partner = partnerOf(head, other);
    if (partner !== undefined) return { own: head.id, other: partner.id };
  }
  return { own: columns[0] ?? "", other: "" };
}

/**
 * A new step that brings columns. It starts with a table that has a column with the same name.
 *
 * @param columns - The columns that the person looked at.
 * @param heads - All columns of the table.
 */
export function lookupOf(
  columns: readonly string[],
  heads: readonly Head[],
  others: readonly Other[],
): LookupInput {
  const starts = others.map((other) => ({ table: other.id, pair: firstPair(columns, heads, other) }));
  const start = starts.find(({ pair }) => pair.other !== "") ?? starts[0];
  const pair = start?.pair ?? firstPair(columns, heads, undefined);
  return { type: "lookup", table: start?.table ?? "", pairs: [pair], take: [] };
}

/** The step with another table. The columns of the old one are not there. */
export function withTable(input: LookupInput, other: Other, heads: readonly Head[]): LookupInput {
  const own = input.pairs.flatMap((pair) => (pair.own === "" ? [] : [pair.own]));
  return { ...input, table: other.id, pairs: [firstPair(own, heads, other)], take: [] };
}

/** The step with another own column in one pair. The other column stays only when it can say the same. */
export function withOwn(
  input: LookupInput,
  index: number,
  column: string,
  heads: readonly Head[],
  other: Other | undefined,
): LookupInput {
  const head = heads.find((one) => one.id === column);
  const old = other?.columns.find((one) => one.id === input.pairs[index]?.other);
  const stays = old !== undefined && head !== undefined && canMatch(old.kind, head.kind);
  const partner = partnerOf(head, other) ?? (stays ? old : undefined);
  const pairs = [...input.pairs];
  pairs[index] = { own: column, other: partner?.id ?? "" };
  return { ...input, pairs };
}

/** The step after a click on a column of the table. It goes into the pair that waits, or into the only one. */
export function withOwnPicked(
  input: LookupInput,
  column: string,
  heads: readonly Head[],
  other: Other | undefined,
): LookupInput {
  if (input.pairs.some((pair) => pair.own === column)) return input;
  const open = input.pairs.findIndex((pair) => pair.own === "");
  const index = open < 0 && input.pairs.length === 1 ? 0 : open;
  return index < 0 ? input : withOwn(input, index, column, heads, other);
}

/** Takes a column of the other table in or out. A new one gets a name that no column has. */
export function withTaken(input: LookupInput, column: Head, heads: readonly Head[]): LookupInput {
  const take = input.take.filter((one) => one.column !== column.id);
  if (take.length === input.take.length) {
    take.push({ column: column.id, name: unused(column.name, [...heads, ...take]) });
  }
  return { ...input, take };
}

/** True when each pair has two columns and at least one column comes. */
export function isFinishedLookup(input: LookupInput): boolean {
  const isWhole = input.pairs.every((pair) => pair.own !== "" && pair.other !== "");
  return input.table !== "" && isWhole && input.pairs.length > 0 && input.take.length > 0;
}

/** The step for the other table that leaves one row of each key, so the lookup finds only one. */
export function onlyOne(input: LookupInput): Extract<StepInput, { type: "duplicates" }> {
  const columns = input.pairs.map((pair) => pair.other);
  return { type: "duplicates", all: false, columns, keep: { type: "first" } };
}
