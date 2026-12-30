import { expect, test } from "vitest";
import type { SpellingGroup } from "../api/generated/commands.ts";
import { linesOf, spellingsOf, visible, withJoined, withMain } from "./spellings.ts";

const GROUPS: SpellingGroup[] = [
  {
    main: "Monterrey",
    cells: 5,
    others: [
      { text: "monterrey", cells: 2, alike: "writing" },
      { text: "Monterey", cells: 1, alike: "letters" },
    ],
    suggested: true,
  },
  { main: "Ana Ruiz", cells: 3, others: [{ text: "Ruiz Ana", cells: 1, alike: "order" }], suggested: true },
];

test("nothing is joined before the person wants it", () => {
  const lines = linesOf([], GROUPS);
  expect(lines.flatMap((line) => line.others.filter((other) => other.joined))).toEqual([]);
  expect(lines.map((line) => line.isSure)).toEqual([false, true]);
});

test("the person joins some values, chooses another main one, and the other groups stay", () => {
  const [first, second] = linesOf([], GROUPS);
  if (first === undefined || second === undefined) throw new Error("two groups");
  let pairs = withJoined([], second, "Ana Ruiz", ["Ruiz Ana"]);
  pairs = withJoined(pairs, first, "Monterrey", ["Monterey"]);
  expect(pairs.map(({ from, to }) => [from, to])).toEqual([
    ["Ruiz Ana", "Ana Ruiz"],
    ["Monterey", "Monterrey"],
  ]);

  const joined = linesOf(pairs, GROUPS)[0];
  if (joined === undefined) throw new Error("a group");
  pairs = withMain(pairs, joined, "Monterey");
  // The value that nobody joined stays as it is.
  expect(pairs.map(({ from, to }) => [from, to])).toEqual([
    ["Ruiz Ana", "Ana Ruiz"],
    ["Monterrey", "Monterey"],
  ]);
  expect(linesOf(pairs, GROUPS)[0]).toMatchObject({
    main: { text: "Monterey", cells: 1 },
    others: [
      { text: "Monterrey", cells: 5, joined: true },
      { text: "monterrey", joined: false },
    ],
  });
  // Another main value for a group that is not joined joins all of it.
  expect(withMain([], first, "monterrey").map(({ from }) => from)).toEqual(["Monterrey", "Monterey"]);
});

test("characters that nobody sees are visible, and only texts have spellings", () => {
  expect(visible(" Ana  Ruiz\u{a0}")).toBe("·Ana··Ruiz·");
  expect(visible("Ana Ruiz")).toBe("Ana Ruiz");
  const heads = [
    { id: "c1", kind: { type: "raw" } },
    { id: "c2", kind: { type: "integer" } },
  ] as const;
  expect(spellingsOf("c1", heads).column).toBe("c1");
  expect(spellingsOf("c2", heads).column).toBe("");
});
