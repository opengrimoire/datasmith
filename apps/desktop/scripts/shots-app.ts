/**
 * Pictures and measurements of the real app: `pnpm run shots:app <app> <folder with a wide table> <folder for pictures>`.
 */
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { type Window, withApp } from "./webdriver.ts";

/** Longest time with empty cells at a new place, in milliseconds. */
const LONGEST_EMPTY = 100;

const [binary, folder, pictures] = process.argv.slice(2);
if (binary === undefined || folder === undefined || pictures === undefined) {
  console.error("Use: pnpm run shots:app <app> <folder with a wide table> <folder for pictures>");
  process.exit(1);
}

/** The memory of a process and its children, in megabytes. Shared memory is divided between the processes that use it. */
function memory(root: number): string {
  const parents = new Map<number, number[]>();
  for (const name of readdirSync("/proc")) {
    if (!/^\d+$/.test(name)) continue;
    try {
      const status = readFileSync(`/proc/${name}/stat`, "utf8");
      const parent = Number(status.slice(status.lastIndexOf(")") + 2).split(" ")[1]);
      parents.set(parent, [...(parents.get(parent) ?? []), Number(name)]);
    } catch {
      // The process ended while we were looking.
    }
  }
  let total = 0;
  const parts: string[] = [];
  const open = [root];
  for (let id = open.pop(); id !== undefined; id = open.pop()) {
    open.push(...(parents.get(id) ?? []));
    try {
      const command = readFileSync(`/proc/${id}/comm`, "utf8").trim();
      const match = /^Pss:\s+(\d+)/m.exec(readFileSync(`/proc/${id}/smaps_rollup`, "utf8"));
      if (/^(datasmith|WebKit(Web|Net|GPU))/.test(command) && !command.startsWith("WebKitWebDr")) {
        const used = Number(match?.[1] ?? 0) / 1024;
        parts.push(`${command} ${Math.round(used)}`);
        total += used;
      }
    } catch {
      // The process ended while we were looking.
    }
  }
  return `${Math.round(total)} MB (${parts.join(", ")})`;
}

/**
 * Moves the table and waits until all visible cells have a value.
 *
 * `empty` is the time that a person sees empty cells: it starts with the first frame that has one. `whole` also has the
 * time that the computer needs to draw, which is long without a graphics card.
 */
const MOVE = `
  const [places, wheel] = arguments;
  const grid = document.querySelector('[role=grid]');
  const frame = () => new Promise(requestAnimationFrame);
  const full = () => {
    const cells = [...grid.querySelectorAll('[role=gridcell]')];
    return cells.length > 0 && cells.every((cell) => cell.textContent.trim() !== '');
  };
  return (async () => {
    const whole = [];
    const empty = [];
    const frames = [];
    for (const place of places) {
      const start = performance.now();
      if (wheel) grid.dispatchEvent(new WheelEvent('wheel', { deltaY: place, bubbles: true, cancelable: true }));
      if (!wheel || grid.scrollHeight < 15900000) {
        if (wheel) grid.scrollTop += place;
        else grid.scrollTop = place * (grid.scrollHeight - grid.clientHeight);
      }
      let last = start;
      let blank;
      let done = false;
      while (!done && last - start < 5000) {
        await frame();
        const now = performance.now();
        frames.push(now - last);
        last = now;
        done = full();
        if (!done && blank === undefined) blank = now;
      }
      whole.push(last - start);
      empty.push(blank === undefined ? 0 : last - blank);
    }
    const sorted = (list) => list.sort((a, b) => a - b);
    const part = (list, share) => Math.round(list[Math.min(list.length - 1, Math.floor(list.length * share))]);
    const parts = (list) => ({ middle: part(sorted(list), 0.5), slow: part(list, 0.95), worst: part(list, 1) });
    const last = [...grid.querySelectorAll('[role=row]')].map((row) => Number(row.getAttribute('aria-rowindex')));
    return { empty: parts(empty), whole: parts(whole), frame: parts(frames), row: Math.max(...last) - 1 };
  })();
`;

/** The time of the command for a page alone, and of a frame without any work. */
const COMMAND = `
  const [rows] = arguments;
  const part = (list, share) => Math.round(list.sort((a, b) => a - b)[Math.min(list.length - 1, Math.floor(list.length * share))]);
  return (async () => {
    const pages = [];
    const frames = [];
    for (let index = 0; index < 40; index += 1) {
      const row = Math.floor((((index * 23) % 41) / 41) * (rows - 100));
      const input = { table: 'wide', row, rows: 100, column: (index % 2) * 16, columns: 16 };
      const start = performance.now();
      await window.__TAURI_INTERNALS__.invoke('call', { name: 'table_page', input });
      pages.push(performance.now() - start);
      const before = performance.now();
      await new Promise(requestAnimationFrame);
      await new Promise(requestAnimationFrame);
      frames.push((performance.now() - before) / 2);
    }
    return { middle: part(pages, 0.5), slow: part(pages, 0.95), worst: part(pages, 1), frame: part(frames, 0.5) };
  })();
`;

/** Waits until the table is on the screen. */
async function opened(window: Window): Promise<void> {
  const end = Date.now() + 30_000;
  while (Date.now() < end) {
    if ((await window.run("return document.querySelectorAll('[role=gridcell]').length")) !== 0) return;
    await new Promise((done) => setTimeout(done, 100));
  }
  throw new Error("The table did not open");
}

await withApp(binary, async (window) => {
  await new Promise((done) => setTimeout(done, 2000));
  console.log(`Memory without a table: ${memory(window.driver)}`);
  await window.run("location.hash = encodeURIComponent(arguments[0])", folder);
  await opened(window);
  await window.picture(join(pictures, "table.png"));
  const rows = await window.run(
    "return Number(document.querySelector('[role=grid]').getAttribute('aria-rowcount')) - 1",
  );
  console.log(
    `Command for 100 rows and 16 columns, 40 places: ${JSON.stringify(await window.run(COMMAND, rows))}`,
  );
  const slow = await window.run(MOVE, Array<number>(300).fill(120), true);
  console.log(`Wheel, 300 moves of about 4 rows: ${JSON.stringify(slow)}`);
  const far = Array.from({ length: 60 }, (_, index) => ((index * 37) % 61) / 61);
  const jumps = await window.run(MOVE, [...far, 1], false);
  console.log(`Scroll bar, 61 jumps to other places: ${JSON.stringify(jumps)}`);
  await window.picture(join(pictures, "table-end.png"));
  console.log(
    `Memory with the table: ${memory(window.driver)}. The limit for empty cells is ${LONGEST_EMPTY} ms.`,
  );
});
