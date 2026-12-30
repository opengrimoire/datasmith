import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

const SUBJECT = /^(?:feat|fix|refactor|ci|docs|build|test|chore|style|perf)(?:\([a-z0-9-]+\))?: \S.*$/u;
const LONGEST_SUBJECT = 100;

/**
 * Returns what is wrong with a commit message, or nothing.
 *
 * @param message - The complete message, with the comments that Git adds.
 */
export function messageProblems(message: string): string[] {
  const lines = message
    .split("\n")
    .filter((line) => !line.startsWith("#"))
    .join("\n")
    .trim()
    .split("\n");
  const subject = lines[0] ?? "";
  const problems: string[] = [];
  if (!SUBJECT.test(subject)) problems.push("needs a conventional prefix, such as `feat(import): `");
  if (subject.length > LONGEST_SUBJECT) problems.push(`is longer than ${LONGEST_SUBJECT} characters`);
  if (lines.length > 1) problems.push("must be one line, without body or trailers");
  if (/\u2014|(?<=\s)--(?=\s)/u.test(subject))
    problems.push("has a dash that the writing rules do not allow");
  return problems;
}

/** Commits of this branch that are not in `dev`. */
function branchMessages(): string[] {
  const output = execFileSync("git", ["log", "--format=%B%x00", "origin/dev..HEAD"], { encoding: "utf8" });
  return output
    .split("\0")
    .map((message) => message.trim())
    .filter((message) => message !== "");
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const file = process.argv[2];
  const messages = file === undefined ? branchMessages() : [readFileSync(file, "utf8")];
  let failed = false;
  for (const message of messages) {
    for (const problem of messageProblems(message)) {
      failed = true;
      console.error(`Commit message "${message.split("\n")[0] ?? ""}" ${problem}.`);
    }
  }
  if (failed) process.exit(1);
}
