import { describe, expect, it } from "vitest";
import type { DraftFileState, DraftFileView } from "../../lib/api/generated/commands.ts";
import { canChoose, inOrder } from "./folder.ts";

function file(name: string, state: DraftFileState): DraftFileView {
  return { name, state, rows: 3, outside: 0, others: 0, lacks: [], more: [] };
}

describe("the files of a folder", () => {
  const january = file("january.csv", { type: "used" });
  const february = file("february.csv", { type: "out" });
  const copy = file("copy.csv", { type: "repeats", name: "january.csv" });
  const known = file("march.csv", { type: "already", name: "march.csv" });

  it("shows the ones that need a look first, and a choice does not move a file", () => {
    const names = inOrder([january, february, copy, known]).map((one) => one.name);
    expect(names).toEqual(["copy.csv", "march.csv", "january.csv", "february.csv"]);
  });

  it("offers a choice only where it changes something", () => {
    expect([january, february, copy, known].map(canChoose)).toEqual([true, true, false, true]);
  });
});
