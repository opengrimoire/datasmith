import { expect, it } from "vitest";
import { type Block, Cells } from "./cells.svelte.ts";

/** Waits until all promises that are ready have run. */
const settle = (): Promise<void> => new Promise((done) => setTimeout(done, 0));

const text = (block: Block): string[][] =>
  Array.from({ length: block.columns }, (_, column) =>
    Array.from({ length: block.rows }, (_, row) => `${block.row + row}/${block.column + column}`),
  );

it("reads the visible blocks one time", async () => {
  const asked: Block[] = [];
  const cells = new Cells((block) => {
    asked.push(block);
    return Promise.resolve(text(block));
  });
  cells.want({ start: 90, end: 110 }, { start: 0, end: 3 });
  expect(cells.at(105, 2)).toBeUndefined();
  await settle();
  cells.want({ start: 95, end: 115 }, { start: 0, end: 3 });
  await settle();
  expect(cells.at(105, 2)).toBe("105/2");
  expect(asked.map((block) => block.row)).toEqual([0, 100]);
});

it("forgets the places that the person passed while a request was running", async () => {
  const asked: number[] = [];
  let answer = (): void => undefined;
  const cells = new Cells((block) => {
    asked.push(block.row);
    return new Promise((done) => {
      answer = () => {
        done(text(block));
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
  expect(cells.at(900_010, 0)).toBe("900010/0");
});

it("shows a failure and can try again", async () => {
  let works = false;
  const cells = new Cells((block) =>
    works ? Promise.resolve(text(block)) : Promise.reject(new Error("no")),
  );
  cells.want({ start: 0, end: 10 }, { start: 0, end: 1 });
  await settle();
  expect(cells.problem).toBeInstanceOf(Error);
  works = true;
  cells.retry();
  await settle();
  expect(cells.problem).toBeNull();
  expect(cells.at(3, 0)).toBe("3/0");
});
