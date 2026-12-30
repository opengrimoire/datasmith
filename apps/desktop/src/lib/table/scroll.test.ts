import { describe, expect, it } from "vitest";
import { LONGEST, areaHeight, clamp, columnEdges, ratio, visibleColumns, visibleRows } from "./scroll.ts";

describe("a long table", () => {
  const view = 600;
  const content = 5_000_000 * 28;

  it("reaches its last row at the end of the scroll bar", () => {
    const end = areaHeight(content) - view;
    const top = clamp(end * ratio({ content, view }), { content, view });
    expect(areaHeight(content)).toBe(LONGEST);
    expect(top).toBeCloseTo(content - view, 3);
    expect(visibleRows(top, view, 28, 5_000_000, 4).end).toBe(5_000_000);
  });

  it("moves pixel by pixel when it fits", () => {
    expect(ratio({ content: 28_000, view })).toBe(1);
    expect(ratio({ content: 100, view })).toBe(1);
  });
});

describe("what is visible", () => {
  it("has some rows more on each side, but none that does not exist", () => {
    expect(visibleRows(280, 280, 28, 1000, 2)).toEqual({ start: 8, end: 22 });
    expect(visibleRows(0, 280, 28, 5, 2)).toEqual({ start: 0, end: 5 });
    expect(visibleRows(0, 280, 28, 0, 2)).toEqual({ start: 0, end: 0 });
  });

  it("has the columns that are visible in part", () => {
    const edges = columnEdges([100, 50, 200, 80]);
    expect(edges).toEqual([0, 100, 150, 350, 430]);
    expect(visibleColumns(edges, 0, 120)).toEqual({ start: 0, end: 2 });
    expect(visibleColumns(edges, 100, 60)).toEqual({ start: 1, end: 3 });
    expect(visibleColumns(edges, 349, 81)).toEqual({ start: 2, end: 4 });
    expect(visibleColumns([0], 0, 100)).toEqual({ start: 0, end: 0 });
  });
});
