import { describe, expect, it } from "vitest";
import { messageProblems } from "./commit-messages.ts";
import { dataFileProblem, fileProblems } from "./repository-rules.ts";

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

  it("refuses a data file", () => {
    expect(dataFileProblem("tests/ventas.csv")).toHaveLength(1);
    expect(dataFileProblem("tests/ventas.ts")).toEqual([]);
  });
});
