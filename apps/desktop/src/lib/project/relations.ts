import type { PartnerChoice, RelationView, TableView } from "../api/generated/commands.ts";
import type { Catalog } from "../text/en.ts";

/** The names of the columns of a relation, and of the table that they refer to. */
export interface RelationNames {
  columns: string[];
  to: string;
}

/** Says which columns refer to which table. */
export function namesOf(
  relation: RelationView,
  table: TableView,
  tables: readonly TableView[],
): RelationNames {
  const nameOf = (id: string): string => table.columns.find((column) => column.id === id)?.name ?? "";
  const to = tables.find((other) => other.id === relation.to)?.name ?? "";
  return { columns: relation.columns.map(nameOf), to };
}

/** What the rows of a relation have in common that refer to nothing. */
export function withoutPartnerText(
  t: Catalog,
  id: string,
  table: TableView,
  tables: readonly TableView[],
): string {
  const relation = table.relations.find((relation) => relation.id === id);
  if (relation === undefined) return "";
  const { columns, to } = namesOf(relation, table, tables);
  return t.steps.noPartner(t.common.list(columns), to);
}

/** The answers about rows that refer to nothing, in words. */
export function choiceTexts(t: Catalog, { columns, to }: RelationNames): Record<PartnerChoice, string> {
  return {
    setAside: t.run.setThemAside,
    empty: t.run.makeEmpty(t.common.list(columns)),
    add: t.run.addThere(to),
  };
}
