import type { Problem } from "../api/generated/commands.ts";
import type { Catalog } from "./en.ts";

/** The sentence for a problem. */
export function problemText(t: Catalog, problem: Problem): string {
  return problem.code === "file" ? t.fileProblems[problem.why] : t.problems[problem.code];
}
