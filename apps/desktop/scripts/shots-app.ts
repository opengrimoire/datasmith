/**
 * Pictures and measurements of the real app: `pnpm run shots:app <app> <file> <folder for pictures>`.
 */
import { readFileSync, readdirSync } from "node:fs";
import { basename, join } from "node:path";
import { type Window, withApp } from "./webdriver.ts";

/** Longest time with empty cells at a new place, in milliseconds. */
const LONGEST_EMPTY = 100;

const [binary, file, pictures] = process.argv.slice(2);
if (binary === undefined || file === undefined || pictures === undefined) {
  console.error("Use: pnpm run shots:app <app> <file> <folder for pictures>");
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
  const [rows, table, revision] = arguments;
  const part = (list, share) => Math.round(list.sort((a, b) => a - b)[Math.min(list.length - 1, Math.floor(list.length * share))]);
  return (async () => {
    const pages = [];
    const frames = [];
    for (let index = 0; index < 40; index += 1) {
      const row = Math.floor((((index * 23) % 41) / 41) * (rows - 100));
      const input = { revision, table, view: { type: 'all' }, row, rows: 100, column: (index % 2) * 16, columns: 16 };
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

/**
 * Puts the file into a new project, as the buttons do, and says how long each part takes. The first rows are there
 * before the count, so both have a time.
 */
const IMPORT = `
  const [path, name] = arguments;
  const call = (name, input) => window.__TAURI_INTERNALS__.invoke('call', { name, input });
  const pause = () => new Promise((done) => setTimeout(done, 50));
  const start = performance.now();
  const seconds = () => Math.round((performance.now() - start) / 100) / 10;
  return (async () => {
    await call('create_project', { name });
    const [draft] = await call('read_files', { paths: [path] });
    let view = await call('draft', { draft });
    for (; view.busy; view = await call('draft', { draft })) await pause();
    if (view.problem !== null || view.proposed.length === 0) throw new Error('The file has no table');
    const read = seconds();
    let project = await call('add_draft', { draft, tables: view.proposed });
    const page = () => call('table_page', {
      revision: project.status.revision, table: project.tables[0].id, view: { type: 'all' },
      row: 0, rows: 100, column: 0, columns: 16,
    });
    while ((await page()).rows.length === 0) await pause();
    const first = seconds();
    for (; project.status.busy; project = await call('project', {})) await pause();
    const [table] = project.tables;
    const ready = seconds();
    await call('close_project', {});
    return { read, first, ready, count: table.count, table: table.id, problem: project.problem };
  })();
`;

/** What the page answers about the import. */
interface Imported {
  read: number;
  first: number;
  ready: number;
  table: string;
}

function isImported(value: unknown): value is Imported {
  return typeof value === "object" && value !== null && "table" in value && typeof value.table === "string";
}

/** Waits until the page has an element. */
async function has(window: Window, selector: string): Promise<void> {
  const end = Date.now() + 30_000;
  while (Date.now() < end) {
    if ((await window.run("return document.querySelector(arguments[0]) !== null", selector)) === true) return;
    await new Promise((done) => setTimeout(done, 100));
  }
  throw new Error(`The page has no ${selector}`);
}

/** The key Control in the protocol of WebDriver. */
const CONTROL = "\u{e009}";

/** A field outside of the app, to see what the clipboard has. */
const FIELD = `
  const field = document.createElement('textarea');
  field.id = 'pasted';
  field.style.cssText = 'position:fixed;top:0;left:0;z-index:1000';
  document.body.append(field);
`;

/** Copies the first cell with the keys and pastes it into a field. */
async function copied(window: Window): Promise<string> {
  await window.click("[role=gridcell]");
  await window.press(CONTROL, "c");
  await new Promise((done) => setTimeout(done, 1000));
  await window.run(FIELD);
  await window.click("#pasted");
  await window.press(CONTROL, "v");
  await new Promise((done) => setTimeout(done, 500));
  const text = await window.run("return document.querySelector('#pasted').value");
  await window.run("document.querySelector('#pasted').remove()");
  return JSON.stringify(text);
}

/** Clicks the first button with a text. */
const CLICK = `
  const [text] = arguments;
  [...document.querySelectorAll('button')].find((button) => button.textContent.trim() === text).click();
`;

await withApp(binary, async (window) => {
  await new Promise((done) => setTimeout(done, 2000));
  console.log(`Memory without a project: ${memory(window.driver)}`);
  await window.picture(join(pictures, "start.png"));
  const name = basename(file);
  const imported = await window.run(IMPORT, file, name);
  if (!isImported(imported)) throw new Error("The file did not enter the project");
  console.log(`Seconds until the file is read, the first rows and the end: ${JSON.stringify(imported)}`);
  console.log(`Memory after the import: ${memory(window.driver)}`);
  await window.run("location.reload()");
  await has(window, "table button, li button");
  await window.run(CLICK, name);
  await has(window, "[role=gridcell]");
  await window.picture(join(pictures, "table.png"));
  console.log(`The first cell after a copy and a paste: ${await copied(window)}`);
  const rows = await window.run(
    "return Number(document.querySelector('[role=grid]').getAttribute('aria-rowcount')) - 1",
  );
  const revision = await window.run(
    "return window.__TAURI_INTERNALS__.invoke('call', { name: 'status', input: {} }).then((status) => status.revision)",
  );
  const command = await window.run(COMMAND, rows, imported.table, revision);
  console.log(`Command for 100 rows and 16 columns, 40 places: ${JSON.stringify(command)}`);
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
