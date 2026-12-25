import { SvelteMap } from "svelte/reactivity";
import type { Span } from "./scroll.ts";

/** Rows and columns of one block. */
const ROWS = 100;
const COLUMNS = 16;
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
 * It asks for one block at a time and always for the last place that the person looked at, so a fast scroll does not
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
        const cells = await this.#read(next);
        this.#blocks.set(key(next.row / ROWS, next.column / COLUMNS), cells);
        this.#forget();
      }
    } catch (error) {
      this.problem = error;
    } finally {
      this.#busy = false;
    }
  }

  #missing(): Block | undefined {
    return this.#wanted.find((block) => !this.#blocks.has(key(block.row / ROWS, block.column / COLUMNS)));
  }

  /** Removes the oldest blocks that are not visible. */
  #forget(): void {
    const visible = this.#wanted.map((block) => key(block.row / ROWS, block.column / COLUMNS));
    for (const name of this.#blocks.keys()) {
      if (this.#blocks.size <= KEPT) return;
      if (!visible.includes(name)) this.#blocks.delete(name);
    }
  }
}

function key(row: number, column: number): string {
  return `${row}:${column}`;
}
