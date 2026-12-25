import type { Problem } from "../api/generated/commands.ts";
import type { Catalog } from "./en.ts";

/** The sentence for a problem. */
export function problemText(t: Catalog, problem: Problem): string {
  switch (problem.code) {
    case "file":
      return t.fileProblems[problem.why];
    case "destination":
      return t.destinationProblems[problem.why];
    default:
      return t.problems[problem.code];
  }
}
