/**
 * Pictures and measurements of the real app: `pnpm run shots:app <app> <folder with a wide table> <folder for pictures>`.
 */
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { type Window, withApp } from "./webdriver.ts";

/** Longest time without the rows of a new place, in milliseconds. */
const LONGEST_WAIT = 100;

const [binary, folder, pictures] = process.argv.slice(2);
if (binary === undefined || folder === undefined || pictures === undefined) {
  console.error("Use: pnpm run shots:app <app> <folder with a wide table> <folder for pictures>");
  process.exit(1);
}

/** The memory of a process and its children, in megabytes. Shared memory is divided between the processes that use it. */
function memory(root: number): number {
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
  const open = [root];
  for (let id = open.pop(); id !== undefined; id = open.pop()) {
    open.push(...(parents.get(id) ?? []));
    try {
      const command = readFileSync(`/proc/${id}/comm`, "utf8").trim();
      const match = /^Pss:\s+(\d+)/m.exec(readFileSync(`/proc/${id}/smaps_rollup`, "utf8"));
      if (/^(datasmith|WebKit(Web|Net|GPU))/.test(command) && !command.startsWith("WebKitWebDr")) {
        total += Number(match?.[1] ?? 0) / 1024;
      }
    } catch {
      // The process ended while we were looking.
    }
  }
  return Math.round(total);
}

/** Moves the table and waits until all visible cells have a value. Gives the time of each move and of the frames. */
const MOVE = `
  const [places, wheel] = arguments;
  const grid = document.querySelector('[role=grid]');
  const frame = () => new Promise(requestAnimationFrame);
  const full = () => {
    const cells = [...grid.querySelectorAll('[role=gridcell]')];
    return cells.length > 0 && cells.every((cell) => cell.textContent.trim() !== '');
  };
  return (async () => {
    const waits = [];
    const frames = [];
    for (const place of places) {
      const start = performance.now();
      if (wheel) grid.dispatchEvent(new WheelEvent('wheel', { deltaY: place, bubbles: true, cancelable: true }));
      if (!wheel || grid.scrollHeight < 15900000) {
        if (wheel) grid.scrollTop += place;
        else grid.scrollTop = place * (grid.scrollHeight - grid.clientHeight);
      }
      let last = start;
      do {
        await frame();
        const now = performance.now();
        frames.push(now - last);
        last = now;
      } while (!full() && last - start < 5000);
      waits.push(last - start);
    }
    frames.sort((a, b) => a - b);
    waits.sort((a, b) => a - b);
    const part = (list, share) => Math.round(list[Math.min(list.length - 1, Math.floor(list.length * share))]);
    const last = [...grid.querySelectorAll('[role=row]')].map((row) => Number(row.getAttribute('aria-rowindex')));
    return { middle: part(waits, 0.5), slow: part(waits, 0.95), worst: part(waits, 1), frame: part(frames, 0.95), row: Math.max(...last) - 1 };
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
  console.log(`Memory without a table: ${memory(window.driver)} MB`);
  await window.run("location.hash = encodeURIComponent(arguments[0])", folder);
  await opened(window);
  await window.picture(join(pictures, "table.png"));
  const slow = await window.run(MOVE, Array<number>(300).fill(120), true);
  console.log(`Wheel, 300 moves of about 4 rows: ${JSON.stringify(slow)}`);
  const far = Array.from({ length: 60 }, (_, index) => ((index * 37) % 61) / 61);
  const jumps = await window.run(MOVE, [...far, 1], false);
  console.log(`Scroll bar, 61 jumps to other places: ${JSON.stringify(jumps)}`);
  await window.picture(join(pictures, "table-end.png"));
  console.log(
    `Memory with the table: ${memory(window.driver)} MB. The limit of a wait is ${LONGEST_WAIT} ms.`,
  );
});
