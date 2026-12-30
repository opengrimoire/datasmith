import type { ColumnView, KeyView, TableView } from "../api/generated/commands.ts";

/** Columns that a person can look through in a list of them. */
const MOST_COLUMNS = 12;

/** The place of a row of a list, in the space where the lines are. */
export interface Box {
  left: number;
  right: number;
  middle: number;
}

/** The table whose rows gave a table of its own, with the step that made it. */
export function parentOf(table: string, tables: readonly TableView[]): TableView | null {
  const isMaker = ({ steps }: TableView): boolean =>
    steps.some(({ action }) => action.type === "split" && action.into === table);
  return tables.find(isMaker) ?? null;
}

/** The columns that a row is known by. The number of the app has none. */
export function columnsOfKey(key: KeyView | null | undefined): readonly string[] {
  return key?.type === "columns" ? key.columns : [];
}

/** The first columns of a table, and later ones that hold the tables together. */
export function shownColumns(table: TableView, key: KeyView | null): ColumnView[] {
  const own = table.relations.flatMap((relation) => relation.columns);
  const important = [...columnsOfKey(key), ...own];
  return table.columns.filter((column, place) => place < MOST_COLUMNS || important.includes(column.id));
}

/** The drawing of a line between two rows. It leaves on the side where the other one is. */
export function linePath(from: Box, to: Box): string {
  const [start, end, out] =
    from.right <= to.left
      ? [from.right, to.left, 1]
      : to.right <= from.left
        ? [from.left, to.right, -1]
        : [from.right, to.right, 0];
  // Tables below each other have the line at their right side.
  const bend = out === 0 ? 28 : Math.max(16, Math.abs(end - start) / 2);
  const first = start + (out === -1 ? -bend : bend);
  const second = out === 0 ? end + bend : end - out * bend;
  const points = [start, from.middle, first, from.middle, second, to.middle, end, to.middle].map(Math.round);
  const [x, y, ...rest] = points;
  return `M${String(x)} ${String(y)}C${rest.join(" ")}`;
}
