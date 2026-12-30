import { call } from "../api/client.ts";
import type { Language, ServerInput } from "../api/generated/commands.ts";
import { workbench } from "./workbench.svelte.ts";

/** The endings of the files that the app reads. */
const ENDING = /(.)\.(csv|tsv|tab|txt|xlsx|xlsm|xls|ods|db|sqlite|sqlite3|json|ndjson|jsonl)$/i;

/** The name of a file or a folder without its place. In "Sales 1.2" the point starts no ending. */
export function nameOfFile(path: string): string {
  const file = path.split(/[\\/]/).at(-1) ?? path;
  return file.replace(ENDING, "$1").trim();
}

/**
 * Makes a project with files. Its name is the name of the first file, because an unnamed project is hard to find later.
 *
 * @param paths - The files.
 * @param otherwise - The name when the file has none.
 */
export async function startWith(paths: string[], otherwise: string): Promise<void> {
  const [first] = paths;
  if (first === undefined) return;
  await workbench.ask("create_project", { name: nameOfFile(first) || otherwise });
  await workbench.read(paths);
}

/** Makes a project with the tables of a server. A server that does not work leaves no empty project. */
export async function startWithServer(input: ServerInput): Promise<void> {
  await call("try_server", input);
  await workbench.ask("create_project", { name: input.database.trim() });
  await readServer(input);
}

/** Reads the tables of a server for the open project. The number of the draft comes back. */
export async function readServer(input: ServerInput): Promise<number> {
  const draft = await call("read_server", input);
  await workbench.refresh();
  return draft;
}

/** Makes a project with generated messy files. */
export async function startExample(name: string, language: Language): Promise<void> {
  await workbench.ask("example", { name, language });
}
