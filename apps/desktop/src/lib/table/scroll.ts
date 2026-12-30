/**
 * The arithmetic of a long table.
 *
 * A web view cannot show an element of any height: above about 33 million pixels, rows disappear. So the scroll area has
 * a limit, and above it a pixel of the scroll bar stands for more than a pixel of the table.
 */

/** The largest height of the scroll area, in pixels. */
export const LONGEST = 16_000_000;

/** The sizes of a table and of the space where it is seen, in pixels. */
export interface Extent {
  /** Height of all rows. */
  content: number;
  /** Height of the visible part. */
  view: number;
}

/** The height of the scroll area. */
export function areaHeight(content: number): number {
  return Math.min(content, LONGEST);
}

/** How many pixels of the table one pixel of the scroll bar moves. It is 1 for a table that fits in the limit. */
export function ratio({ content, view }: Extent): number {
  const area = areaHeight(content) - view;
  return area <= 0 ? 1 : Math.max(1, (content - view) / area);
}

/** Keeps a position of the table inside its limits. */
export function clamp(top: number, { content, view }: Extent): number {
  return Math.min(Math.max(top, 0), Math.max(0, content - view));
}

/** A range of rows or columns. The end is not included. */
export interface Span {
  start: number;
  end: number;
}

/** The rows that are visible, with some more on each side. */
export function visibleRows(top: number, view: number, height: number, count: number, extra: number): Span {
  const start = Math.max(0, Math.floor(top / height) - extra);
  const end = Math.min(count, Math.ceil((top + view) / height) + extra);
  return { start: Math.min(start, end), end };
}

/** The left side of each column, and the total width as the last number. */
export function columnEdges(widths: readonly number[]): number[] {
  const edges = [0];
  let edge = 0;
  for (const width of widths) {
    edge += width;
    edges.push(edge);
  }
  return edges;
}

/** The columns that are visible, even in part. */
export function visibleColumns(edges: readonly number[], left: number, view: number): Span {
  const count = edges.length - 1;
  let start = 0;
  while (start < count - 1 && (edges[start + 1] ?? 0) <= left) start += 1;
  let end = start;
  while (end < count && (edges[end] ?? 0) < left + view) end += 1;
  return { start, end };
}
