import type { Format } from "../api/generated/commands.ts";

/** True for a file that says itself what its tables and columns are called, such as a database. */
export function hasOwnNames(format: Format): boolean {
  return format.type === "database" || format.type === "json";
}
