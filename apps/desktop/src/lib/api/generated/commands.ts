// Written by a test of the crate `ds-app`. Do not edit it: run `pnpm run types`.

/**
 * The working data and the table to open.
 */
export type OpenTable = { 
/**
 * The folder with the working data.
 */
folder: string, 
/**
 * The file of the engine in this folder.
 */
file: string, 
/**
 * The table.
 */
table: string, };

/**
 * Why a command did not work. It never has values, names or paths.
 */
export type Problem = { "code": "request" } | { "code": "nothing_open" } | { "code": "storage" } | { "code": "resources" } | { "code": "internal" };

/**
 * Cells of a table, column by column. A missing value is `null`.
 */
export type TablePage = { 
/**
 * For each column, the cells of its rows.
 */
cells: Array<Array<string | null>>, };

/**
 * Which cells the screen needs.
 */
export type TablePageInput = { 
/**
 * The table.
 */
table: string, 
/**
 * The first row, from 0.
 */
row: number, 
/**
 * Number of rows.
 */
rows: number, 
/**
 * The first column, from 0.
 */
column: number, 
/**
 * Number of columns.
 */
columns: number, };

/**
 * The size of a table.
 */
export type TableShape = { 
/**
 * Number of rows.
 */
rows: number, };

/** Every command, with its input and its output. */
export interface Commands {
  /** Opens a table of the working data. */
  open_table: { input: OpenTable; output: TableShape };
  /** Reads some cells of the open table. */
  table_page: { input: TablePageInput; output: TablePage };
}
