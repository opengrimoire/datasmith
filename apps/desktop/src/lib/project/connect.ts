import type { ColumnView, MatchInput, TableKeyView, TableView } from "../api/generated/commands.ts";
import { plain } from "../ui/list.ts";
import { canMatch } from "./lookup.ts";
import { columnsOfKey, parentOf } from "./structure.ts";

/** A table that another one can refer to. */
export interface Target {
  id: string;
  name: string;
  columns: readonly ColumnView[];
  /** The columns that name its rows now. */
  key: readonly string[];
  /** True when other parts of the project need this key, so a new relation cannot choose another one. */
  isFixed: boolean;
}

/** The tables that a table can refer to. */
export function targetsOf(
  table: string,
  tables: readonly TableView[],
  keys: readonly TableKeyView[],
): Target[] {
  const others = tables.filter((other) => other.id !== table);
  return others.map(({ id, name, columns }) => {
    const isUsed = tables.some((one) => one.relations.some((relation) => relation.to === id));
    return {
      id,
      name,
      columns,
      key: columnsOfKey(keys.find((key) => key.table === id)?.key),
      isFixed: isUsed || parentOf(id, tables) !== null,
    };
  });
}

/** True when a column can refer to another one. A number becomes a text when the other one is a text. */
export function canRefer(own: ColumnView, other: ColumnView): boolean {
  if (canMatch(own.kind, other.kind)) return true;
  const kinds = [own.kind.type, other.kind.type];
  return kinds.includes("integer") && (kinds.includes("text") || kinds.includes("raw"));
}

/** The pairs that a person starts with: the key of the other table, with own columns of the same name. */
export function firstPairs(columns: readonly ColumnView[], target: Target): MatchInput[] {
  const key = target.key.length > 0 ? target.key : [""];
  return key.map((id) => {
    const other = target.columns.find((column) => column.id === id);
    const own = columns.find(
      (column) =>
        other !== undefined &&
        plain(column.name.trim()) === plain(other.name.trim()) &&
        canRefer(column, other),
    );
    return { own: own?.id ?? "", other: id };
  });
}

/** True when each pair has two columns, and no column is there two times. */
export function isWhole(pairs: readonly MatchInput[]): boolean {
  const isFull = pairs.every((pair) => pair.own !== "" && pair.other !== "");
  const areDifferent = (names: string[]): boolean => new Set(names).size === names.length;
  return (
    pairs.length > 0 &&
    isFull &&
    areDifferent(pairs.map((pair) => pair.own)) &&
    areDifferent(pairs.map((pair) => pair.other))
  );
}
