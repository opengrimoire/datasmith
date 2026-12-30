import { untrack } from "svelte";
import { SvelteMap } from "svelte/reactivity";
import { problemOf } from "../api/client.ts";
import type { CellState, PageCell, PageRow, Problem, TablePage } from "../api/generated/commands.ts";
import type { Span } from "./scroll.ts";

/** Rows and columns of one block. */
const ROWS = 100;
const COLUMNS = 16;
/** Most rows and columns of one request. They are below the limits of a page in Rust. */
const MOST_ROWS = 5 * ROWS;
const MOST_COLUMNS = 6 * COLUMNS;
/** Blocks that stay in memory. */
const KEPT = 120;
/** The first and the longest pause before the same question, in milliseconds. */
const PAUSE = 120;
const LONGEST_PAUSE = 2000;

/** The part of a table that a request asks for. */
export interface Block {
  row: number;
  rows: number;
  column: number;
  columns: number;
}

/** Reads some cells of a table. */
export type ReadPage = (block: Block) => Promise<TablePage>;

/** A cell that is calculated. */
export type ReadyCell = PageCell & { state: CellState };

function isReady(cell: PageCell): cell is ReadyCell {
  return cell.state !== null;
}

/** Cells that are here, and the decisions that they are from. */
interface Kept {
  round: number;
  rows: PageRow[];
}

/**
 * Keeps the cells near the visible ones.
 *
 * It has one request at a time, and always for the last place that the person looked at, so a fast scroll does not
 * leave a queue of old requests. After a decision, the old cells stay until the new ones come.
 */
export class Cells {
  /** Why the last request did not work. `retry` clears it. */
  problem = $state.raw<Problem | null>(null);
  /** All rows, or `null` while nobody knows. */
  total = $state<number | null>(null);

  readonly #blocks = new SvelteMap<string, Kept>();
  readonly #read: ReadPage;
  #wanted: Block[] = [];
  #round = 0;
  #busy = false;
  #pause = PAUSE;
  #closed = false;
  #wake: (() => void) | undefined;

  constructor(read: ReadPage) {
    this.#read = read;
  }

  /** A cell, or `undefined` if it is not here yet, or if the app still calculates it. */
  at(row: number, column: number): ReadyCell | undefined {
    const cell = this.#row(row, column)?.cells[column % COLUMNS];
    return cell !== undefined && isReady(cell) ? cell : undefined;
  }

  /** The file and the line of a row, or `undefined` if it is not here yet. */
  place(row: number, column: number): Pick<PageRow, "part" | "line" | "file" | "goes"> | undefined {
    return this.#row(row, column);
  }

  #row(row: number, column: number): PageRow | undefined {
    const block = this.#blocks.get(key(Math.floor(row / ROWS), Math.floor(column / COLUMNS)));
    return block?.rows[row % ROWS];
  }

  /** Says which cells are visible. */
  want(rows: Span, columns: Span): void {
    this.#wanted = blocksOf(rows, columns);
    this.#go();
  }

  /** True when all these cells are here, also when they are from before the last decision. */
  has(rows: Span, columns: Span): boolean {
    return blocksOf(rows, columns).every((block) => this.#blocks.has(nameOf(block)));
  }

  /** Asks for everything again after a decision. */
  renew(): void {
    this.#round += 1;
    this.retry();
  }

  /** Tries again after a failure, or before the end of a pause. */
  retry(): void {
    this.problem = null;
    this.#pause = PAUSE;
    this.#wake?.();
    this.#go();
  }

  /** Stops asking. */
  close(): void {
    this.#closed = true;
    this.#wake?.();
  }

  /** Works without making an effect that calls it depend on the cells. */
  #go(): void {
    untrack(() => void this.#work());
  }

  async #work(): Promise<void> {
    if (this.#busy) return;
    this.#busy = true;
    this.#pause = PAUSE;
    try {
      for (let next = this.#missing(); next !== undefined && !this.#closed; next = this.#missing()) {
        const round = this.#round;
        const page = await this.#ask(next);
        if (page !== null) {
          this.#keep(next, page, round);
          this.#forget();
          if (page.settled) {
            this.#pause = PAUSE;
            continue;
          }
        }
        const pause = this.#pause;
        this.#pause = Math.min(pause * 2, LONGEST_PAUSE);
        await this.#wait(pause);
      }
    } catch (error) {
      this.problem = problemOf(error);
    } finally {
      this.#busy = false;
    }
  }

  /** Asks for a page. A decision that happened at the same time is not a failure: the next answer is about it. */
  async #ask(block: Block): Promise<TablePage | null> {
    try {
      return await this.#read(block);
    } catch (error) {
      if (problemOf(error).code === "stale") return null;
      throw error;
    }
  }

  #wait(time: number): Promise<void> {
    return new Promise((done) => {
      const timer = setTimeout(done, time);
      this.#wake = () => {
        clearTimeout(timer);
        done();
      };
    });
  }

  /**
   * The next cells to ask for. One request has as many missing blocks as it can, because a jump to another place needs
   * a few of them and a person waits for all.
   */
  #missing(): Block | undefined {
    if (this.problem !== null) return undefined;
    const missing = this.#wanted.filter((block) => this.#blocks.get(nameOf(block))?.round !== this.#round);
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

  /** Divides the cells of a request into blocks. Rows that are not settled are shown and asked for again. */
  #keep({ row, rows, column, columns }: Block, page: TablePage, round: number): void {
    if (page.settled || page.total !== null) this.total = page.total;
    if (!page.settled && page.rows.length === 0) return;
    for (let down = 0; down < rows; down += ROWS) {
      for (let right = 0; right < columns; right += COLUMNS) {
        const part = page.rows
          .slice(down, down + ROWS)
          .map((line) => ({ ...line, cells: line.cells.slice(right, right + COLUMNS) }));
        this.#blocks.set(key((row + down) / ROWS, (column + right) / COLUMNS), {
          round: page.settled ? round : -1,
          rows: part,
        });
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

/** The blocks that have these cells. */
function blocksOf(rows: Span, columns: Span): Block[] {
  const blocks: Block[] = [];
  // The first page also says how many rows there are, so it is necessary for an empty table too.
  const end = Math.max(rows.end, rows.start + 1);
  for (let row = Math.floor(rows.start / ROWS); row * ROWS < end; row += 1) {
    for (let column = Math.floor(columns.start / COLUMNS); column * COLUMNS < columns.end; column += 1) {
      blocks.push({ row: row * ROWS, rows: ROWS, column: column * COLUMNS, columns: COLUMNS });
    }
  }
  return blocks;
}

function nameOf(block: Block): string {
  return key(block.row / ROWS, block.column / COLUMNS);
}

function key(row: number, column: number): string {
  return `${row}:${column}`;
}
