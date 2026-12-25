import type { KeyView, TableView } from "../../lib/api/generated/commands.ts";
import type { Catalog } from "../../lib/text/en.ts";

/** The last part of a place, for both kinds of systems. */
export function fileName(place: string): string {
  return place.split(/[\\/]/).at(-1) ?? place;
}

/** The names of the columns that a key has. The number of the app has no column of the table. */
export function keyColumns(table: TableView, key: KeyView): string[] {
  if (key.type === "generated") return [];
  return key.columns.flatMap((id) => table.columns.find((column) => column.id === id)?.name ?? []);
}

/** What each row of a table is known by. */
export function keyText(t: Catalog, table: TableView, key: KeyView): string {
  return key.type === "generated" ? t.run.number : t.common.list(keyColumns(table, key));
}
