import type { Language } from "../api/generated/commands.ts";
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

/** Makes a project with generated messy files. */
export async function startExample(name: string, language: Language): Promise<void> {
  await workbench.ask("example", { name, language });
}
