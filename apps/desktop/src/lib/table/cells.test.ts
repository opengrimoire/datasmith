import { expect, it, vi } from "vitest";
import { CommandError } from "../api/client.ts";
import type { TablePage } from "../api/generated/commands.ts";
import { type Block, Cells } from "./cells.svelte.ts";

/** Waits until all promises that are ready have run. */
const settle = (): Promise<void> => new Promise((done) => setTimeout(done, 0));

/** A page whose cells say their place. */
const page = (block: Block, mark = "", settled = true): TablePage => ({
  total: 1_000_000,
  settled,
  rows: Array.from({ length: block.rows }, (_, down) => ({
    part: 0,
    file: null,
    goes: null,
    line: block.row + down + 1,
    cells: Array.from({ length: block.columns }, (_, right) => ({
      text: `${block.row + down}/${block.column + right}${mark}`,
      state: "value",
      before: null,
    })),
  })),
});

it("reads all visible cells with one request and never twice", async () => {
  const asked: Block[] = [];
  const cells = new Cells((block) => {
    asked.push(block);
    return Promise.resolve(page(block));
  });
  cells.want({ start: 90, end: 110 }, { start: 14, end: 18 });
  expect(cells.at(105, 17)).toBeUndefined();
  await settle();
  cells.want({ start: 95, end: 115 }, { start: 10, end: 20 });
  await settle();
  for (const [row, column] of [
    [99, 15],
    [99, 16],
    [100, 15],
    [115, 19],
  ] as const) {
    expect(cells.at(row, column)?.text).toBe(`${row}/${column}`);
  }
  expect(cells.place(115, 19)?.line).toBe(116);
  expect(cells.total).toBe(1_000_000);
  expect(asked).toEqual([{ row: 0, rows: 200, column: 0, columns: 32 }]);
});

it("divides a very large window into requests that Rust accepts", async () => {
  const asked: Block[] = [];
  const cells = new Cells((block) => {
    asked.push(block);
    return Promise.resolve(page(block));
  });
  cells.want({ start: 0, end: 700 }, { start: 0, end: 120 });
  await settle();
  expect(cells.at(699, 119)?.text).toBe("699/119");
  expect(asked.every((block) => block.rows <= 1000 && block.columns <= 100)).toBe(true);
  expect(asked).toHaveLength(4);
});

it("forgets the places that the person passed while a request was running", async () => {
  const asked: number[] = [];
  let answer = (): void => undefined;
  const cells = new Cells((block) => {
    asked.push(block.row);
    return new Promise((done) => {
      answer = () => {
        done(page(block));
      };
    });
  });
  for (const row of [0, 5000, 10_000, 900_000])
    cells.want({ start: row, end: row + 20 }, { start: 0, end: 1 });
  answer();
  await settle();
  answer();
  await settle();
  expect(asked).toEqual([0, 900_000]);
  expect(cells.at(900_010, 0)?.text).toBe("900010/0");
});

it("shows a failure and can try again", async () => {
  let works = false;
  const cells = new Cells((block) =>
    works ? Promise.resolve(page(block)) : Promise.reject(new CommandError({ code: "storage" })),
  );
  cells.want({ start: 0, end: 10 }, { start: 0, end: 1 });
  await settle();
  expect(cells.problem).toEqual({ code: "storage" });
  works = true;
  cells.retry();
  await settle();
  expect(cells.problem).toBeNull();
  expect(cells.at(3, 0)?.text).toBe("3/0");
});

it("keeps the old cells after a decision until the new ones come", async () => {
  vi.useFakeTimers();
  const answers = [
    (block: Block) => page(block),
    (): never => {
      throw new CommandError({ code: "stale" });
    },
    () => ({ total: null, settled: false, rows: [] }),
    (block: Block) => page(block, " soon", false),
    (block: Block) => page(block, " new"),
  ];
  const cells = new Cells((block) => Promise.resolve().then(() => (answers.shift() ?? page)(block)));
  cells.want({ start: 0, end: 10 }, { start: 0, end: 1 });
  await vi.advanceTimersByTimeAsync(0);
  expect(cells.at(3, 0)?.text).toBe("3/0");
  cells.renew();
  await vi.advanceTimersByTimeAsync(0);
  expect(cells.at(3, 0)?.text).toBe("3/0");
  await vi.advanceTimersByTimeAsync(120);
  expect(cells.at(3, 0)?.text).toBe("3/0");
  expect(cells.total).toBe(1_000_000);
  await vi.advanceTimersByTimeAsync(240);
  expect(cells.at(3, 0)?.text).toBe("3/0 soon");
  await vi.advanceTimersByTimeAsync(480);
  expect(cells.at(3, 0)?.text).toBe("3/0 new");
  expect(cells.problem).toBeNull();
  await vi.advanceTimersByTimeAsync(10_000);
  expect(answers).toHaveLength(0);
  vi.useRealTimers();
});

it("asks no more when nobody looks at the table", async () => {
  vi.useFakeTimers();
  let asked = 0;
  const cells = new Cells(() => {
    asked += 1;
    return Promise.resolve({ total: null, settled: false, rows: [] });
  });
  cells.want({ start: 0, end: 0 }, { start: 0, end: 1 });
  await vi.advanceTimersByTimeAsync(0);
  cells.close();
  await vi.advanceTimersByTimeAsync(10_000);
  expect(asked).toBe(1);
  vi.useRealTimers();
});

it("says when all cells of a place are here", async () => {
  const cells = new Cells((block) => Promise.resolve(page(block)));
  const [rows, columns] = [
    { start: 90, end: 110 },
    { start: 0, end: 4 },
  ];
  expect(cells.has(rows, columns)).toBe(false);
  cells.want(rows, columns);
  await settle();
  expect(cells.has(rows, columns)).toBe(true);
  expect(cells.has({ start: 190, end: 210 }, columns)).toBe(false);
  cells.renew();
  expect(cells.has(rows, columns)).toBe(true);
});
