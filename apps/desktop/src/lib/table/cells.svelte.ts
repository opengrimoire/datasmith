import { SvelteMap } from "svelte/reactivity";
import type { Span } from "./scroll.ts";

/** Rows and columns of one block. */
const ROWS = 100;
const COLUMNS = 16;
/** Most rows and columns of one request. They are below the limits of a page in Rust. */
const MOST_ROWS = 5 * ROWS;
const MOST_COLUMNS = 6 * COLUMNS;
/** Blocks that stay in memory. */
const KEPT = 120;

/** The part of a table that a block has. */
export interface Block {
  row: number;
  rows: number;
  column: number;
  columns: number;
}

/** Reads the cells of a block, column by column. */
export type ReadBlock = (block: Block) => Promise<(string | null)[][]>;

/**
 * Keeps the cells near the visible ones.
 *
 * It has one request at a time, and always for the last place that the person looked at, so a fast scroll does not
 * leave a queue of old requests.
 */
export class Cells {
  /** A failure of the last request. `retry` clears it. */
  problem = $state<unknown>(null);

  readonly #blocks = new SvelteMap<string, (string | null)[][]>();
  readonly #read: ReadBlock;
  #wanted: Block[] = [];
  #busy = false;

  constructor(read: ReadBlock) {
    this.#read = read;
  }

  /** The text of a cell, `null` if it is empty, or `undefined` if it is not here yet. */
  at(row: number, column: number): string | null | undefined {
    const block = this.#blocks.get(key(Math.floor(row / ROWS), Math.floor(column / COLUMNS)));
    return block?.[column % COLUMNS]?.[row % ROWS];
  }

  /** Says which cells are visible. */
  want(rows: Span, columns: Span): void {
    this.#wanted = [];
    for (let row = Math.floor(rows.start / ROWS); row * ROWS < rows.end; row += 1) {
      for (let column = Math.floor(columns.start / COLUMNS); column * COLUMNS < columns.end; column += 1) {
        this.#wanted.push({ row: row * ROWS, rows: ROWS, column: column * COLUMNS, columns: COLUMNS });
      }
    }
    void this.#work();
  }

  /** Tries again after a failure. */
  retry(): void {
    this.problem = null;
    void this.#work();
  }

  async #work(): Promise<void> {
    if (this.#busy) return;
    this.#busy = true;
    try {
      for (let next = this.#missing(); next !== undefined && this.problem === null; next = this.#missing()) {
        this.#keep(next, await this.#read(next));
        this.#forget();
      }
    } catch (error) {
      this.problem = error;
    } finally {
      this.#busy = false;
    }
  }

  /**
   * The next cells to ask for. One request has as many missing blocks as it can, because a jump to another place needs
   * a few of them and a person waits for all.
   */
  #missing(): Block | undefined {
    const missing = this.#wanted.filter((block) => !this.#blocks.has(nameOf(block)));
    const first = missing[0];
    if (first === undefined) return undefined;
    const near = missing.filter(
      ({ row, column }) =>
        row >= first.row &&
        row < first.row + MOST_ROWS &&
        column >= first.column &&
        column < first.column + MOST_COLUMNS,
    );
    return {
      ...first,
      rows: Math.max(...near.map((block) => block.row)) + ROWS - first.row,
      columns: Math.max(...near.map((block) => block.column)) + COLUMNS - first.column,
    };
  }

  /** Divides the cells of a request into blocks. */
  #keep({ row, rows, column, columns }: Block, cells: (string | null)[][]): void {
    for (let down = 0; down < rows; down += ROWS) {
      for (let right = 0; right < columns; right += COLUMNS) {
        const block = cells.slice(right, right + COLUMNS).map((values) => values.slice(down, down + ROWS));
        this.#blocks.set(key((row + down) / ROWS, (column + right) / COLUMNS), block);
      }
    }
  }

  /** Removes the oldest blocks that are not visible. */
  #forget(): void {
    const visible = this.#wanted.map(nameOf);
    for (const name of this.#blocks.keys()) {
      if (this.#blocks.size <= KEPT) return;
      if (!visible.includes(name)) this.#blocks.delete(name);
    }
  }
}

function nameOf(block: Block): string {
  return key(block.row / ROWS, block.column / COLUMNS);
}

function key(row: number, column: number): string {
  return `${row}:${column}`;
}
