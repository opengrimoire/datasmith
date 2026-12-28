import { describe, expect, it } from "vitest";
import { messageProblems } from "./commit-messages.ts";
import { claimProblems, dataFileProblem, fileProblems } from "./repository-rules.ts";

describe("commit messages", () => {
  it("accepts one conventional line", () => {
    expect(messageProblems("feat(import): read files with a semicolon\n")).toEqual([]);
  });

  it("refuses a trailer, a missing prefix and a long line", () => {
    expect(messageProblems("feat: read\n\nCo-authored-by: Somebody")).toHaveLength(1);
    expect(messageProblems("Read files")).toHaveLength(1);
    expect(messageProblems(`feat: ${"a".repeat(120)}`)).toHaveLength(1);
  });
});

describe("repository rules", () => {
  it("finds a color outside the tokens", () => {
    expect(fileProblems("apps/desktop/src/App.svelte", "<style>\np { color: #ff0000; }</style>")).toEqual([
      { file: "apps/desktop/src/App.svelte", line: 2, message: "Use a color token: #ff0000" },
    ]);
    expect(fileProblems("apps/desktop/src/lib/styles/tokens.css", "a: #ff0000;")).toEqual([]);
  });

  it("finds a claim whose test does not exist", () => {
    const code = [
      "#[test]\nfn a_key_is_secret() {}\n\n#[test]\n#[cfg(unix)]\nfn only_one_user_reads() {}\n\nfn not_a_real_test() {}",
    ];
    const page = "A key is secret. (`a_key_is_secret`, `only_one_user_reads`)\nNot true. (`not_a_real_test`)";
    expect(claimProblems(page, code)).toEqual([
      { file: "docs/protection.md", line: 2, message: "No test has this name: not_a_real_test" },
    ]);
  });

  it("refuses a data file", () => {
    expect(dataFileProblem("tests/ventas.csv")).toHaveLength(1);
    expect(dataFileProblem("tests/ventas.ts")).toEqual([]);
  });
});
