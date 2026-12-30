import type { DestinationKind, KeyView, TableView } from "../../lib/api/generated/commands.ts";
import type { Catalog } from "../../lib/text/en.ts";

/** The last part of a place, for both kinds of systems. */
export function fileName(place: string): string {
  return place.split(/[\\/]/).at(-1) ?? place;
}

/** True for a place that keeps its rows between two runs. */
export function isDatabase(kind: DestinationKind): boolean {
  return kind === "sqlite" || kind === "postgres";
}

/** The short name of a place where tables are saved. A server has no path, so its text is already the name. */
export function placeName(kind: DestinationKind, place: string): string {
  return kind === "postgres" ? place : fileName(place);
}

/** The complete place of the page that explains the tables. It is only far from them when they are in a server. */
export function pageOf({ name, folder }: { name: string; folder: string | null }): string {
  if (folder === null) return name;
  const mark = folder.includes("\\") ? "\\" : "/";
  return folder.endsWith(mark) ? `${folder}${name}` : `${folder}${mark}${name}`;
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
