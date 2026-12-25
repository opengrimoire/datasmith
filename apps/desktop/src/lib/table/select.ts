/** Moves inside a table, without knowing how it is drawn. */

/** A cell by its place, from 0. */
export interface Place {
  row: number;
  column: number;
}

/** The cells between two places, both included. */
export interface Range {
  from: Place;
  to: Place;
}

/** The size of a table, and the rows that fit in the window. */
export interface Size {
  rows: number;
  columns: number;
  page: number;
}

/** The selected cells: from where the selection started to where the keyboard is. */
export function rangeOf(start: Place, end: Place): Range {
  return {
    from: { row: Math.min(start.row, end.row), column: Math.min(start.column, end.column) },
    to: { row: Math.max(start.row, end.row), column: Math.max(start.column, end.column) },
  };
}

/** True when a cell is selected. */
export function contains({ from, to }: Range, row: number, column: number): boolean {
  return row >= from.row && row <= to.row && column >= from.column && column <= to.column;
}

/** Where a key goes, or `null` when it does not move. */
export function moveInTable(key: string, all: boolean, { row, column }: Place, size: Size): Place | null {
  const last = { row: size.rows - 1, column: size.columns - 1 };
  const moves: Record<string, Place> = {
    ArrowUp: { row: all ? 0 : row - 1, column },
    ArrowDown: { row: all ? last.row : row + 1, column },
    ArrowLeft: { row, column: all ? 0 : column - 1 },
    ArrowRight: { row, column: all ? last.column : column + 1 },
    Home: { row: all ? 0 : row, column: 0 },
    End: { row: all ? last.row : row, column: last.column },
    PageUp: { row: row - size.page, column },
    PageDown: { row: row + size.page, column },
  };
  const next = moves[key];
  if (next === undefined || last.row < 0 || last.column < 0) return null;
  return {
    row: Math.min(Math.max(next.row, 0), last.row),
    column: Math.min(Math.max(next.column, 0), last.column),
  };
}

/** The scroll position that shows a part completely, with the smallest move. */
export function reveal(start: number, end: number, position: number, view: number): number {
  if (start < position) return start;
  return end > position + view ? Math.min(start, end - view) : position;
}
