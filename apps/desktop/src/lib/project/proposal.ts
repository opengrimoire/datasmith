import type { ProposalKind, TableView } from "../api/generated/commands.ts";
import type { Catalog } from "../text/en.ts";

/** A proposal in words. */
export interface ProposalText {
  /** What would change. */
  says: string;
  /** Why the app believes it. */
  evidence: string | null;
  /** Rows that do not agree, and what happens with them. */
  exceptions: string[];
}

/** Says what a proposal would change, why, and which rows do not agree. */
export function proposalText(t: Catalog, what: ProposalKind, tables: readonly TableView[]): ProposalText {
  const tableOf = (id: string): TableView | undefined => tables.find((table) => table.id === id);
  const nameOf = (id: string): string => tableOf(id)?.name ?? "";
  const columnOf = (table: string, id: string): string =>
    tableOf(table)?.columns.find((column) => column.id === id)?.name ?? "";
  const table = nameOf(what.table);
  const own = (ids: readonly string[]): string => t.common.list(ids.map((id) => columnOf(what.table, id)));
  const say = t.database;

  if (what.type === "same") {
    return { says: say.same(table, nameOf(what.into)), evidence: null, exceptions: [] };
  }
  if (what.type === "split") {
    const key = columnOf(what.table, what.key);
    const exceptions = [
      ...(what.conflicts > 0 ? [say.conflicts(what.conflicts, key)] : []),
      ...(what.filled > 0 ? [say.filled(what.filled, key)] : []),
      ...(what.withoutKey > 0 ? [say.withoutKey(what.withoutKey, key)] : []),
    ];
    return {
      says: say.split(what.columns.length, own(what.columns), table, key, what.name),
      evidence: say.fewer(what.things, what.rows, what.name),
      exceptions,
    };
  }
  const to = nameOf(what.to);
  const texts = what.texts.map((text) =>
    say.becomesText(columnOf(text.table, text.column), nameOf(text.table)),
  );
  const isWhole = what.withoutPartner === 0;
  return {
    says: say.relation(table, to, own(what.columns)),
    evidence: [...(isWhole ? [say.allFound(what.different, to)] : []), ...texts].join(" ") || null,
    exceptions: isWhole ? [] : [say.someFound(what.different, what.withoutPartner, what.rows, to)],
  };
}
