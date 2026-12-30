import { describe, expect, it } from "vitest";
import { FUNCTION_NAMES, columnText, piecesFor, usedIn, withPiece, wordAt } from "./formula.ts";

const HEADS = [
  { id: "c1", name: "Unit price" },
  { id: "c2", name: "Pieces" },
  { id: "c3", name: "A]b" },
  { id: "c4", name: "Año" },
];

describe("the word that a person writes", () => {
  it("is the name before the cursor", () => {
    expect(wordAt("2 * Pie", 7)).toEqual({ from: 4, to: 7, text: "Pie", isColumn: false });
    expect(wordAt("2 * Pieces", 6)).toEqual({ from: 4, to: 6, text: "Pi", isColumn: false });
  });

  it("can have spaces in square brackets", () => {
    expect(wordAt("2 * [Unit p", 11)).toEqual({ from: 4, to: 11, text: "Unit p", isColumn: true });
    expect(wordAt("[", 1)).toEqual({ from: 0, to: 1, text: "", isColumn: true });
  });

  it("is not there after a finished name, in a text or in a number", () => {
    expect(wordAt("[Unit price]", 12)).toBeNull();
    expect(wordAt("[]", 2)).toBeNull();
    expect(wordAt("Pieces ", 7)).toBeNull();
    expect(wordAt('"a [Pie', 7)).toBeNull();
    expect(wordAt("12", 2)).toBeNull();
    expect(wordAt("", 0)).toBeNull();
  });
});

describe("the columns of a formula", () => {
  it("are found with and without brackets, one time each", () => {
    expect(usedIn("[unit PRICE] * Pieces + Pieces", HEADS)).toEqual(["c1", "c2"]);
    expect(usedIn("[A]]b] & año", HEADS)).toEqual(["c3", "c4"]);
  });

  it("are not found in a text", () => {
    expect(usedIn('"Pieces" & “[Pieces]”', HEADS)).toEqual([]);
  });

  it("are written so that the formula finds them again", () => {
    for (const { id, name } of HEADS) expect(usedIn(columnText(name), HEADS)).toEqual([id]);
  });
});

describe("what a person can put into a formula", () => {
  it("is everything without a word", () => {
    expect(piecesFor(null, HEADS, "en")).toHaveLength(HEADS.length + FUNCTION_NAMES.length);
  });

  it("starts with the names that start with the word", () => {
    const word = { from: 0, to: 2, text: "an", isColumn: false };
    expect(piecesFor(word, HEADS, "es")[0]).toMatchObject({ type: "column", id: "c4" });
    expect(piecesFor(word, HEADS, "en")).toContainEqual({ type: "function", name: "and" });
  });

  it("is only a column in square brackets", () => {
    const word = { from: 0, to: 3, text: "pi", isColumn: true };
    expect(piecesFor(word, HEADS, "en")).toEqual([{ type: "column", id: "c2", name: "Pieces" }]);
  });
});

describe("a part that goes into a formula", () => {
  const price = { type: "column", id: "c1", name: "Unit price" } as const;

  it("takes the place of the word", () => {
    expect(withPiece("2 * un + 1", { from: 4, to: 6 }, price, "en")).toEqual({
      text: "2 * [Unit price] + 1",
      cursor: 16,
    });
    expect(withPiece("[un]", { from: 0, to: 3 }, price, "en").text).toBe("[Unit price]");
  });

  it("opens the bracket of a function one time", () => {
    const round = { type: "function", name: "round" } as const;
    expect(withPiece("red", { from: 0, to: 3 }, round, "es")).toEqual({ text: "REDONDEAR(", cursor: 10 });
    expect(withPiece("ro(2.5)", { from: 0, to: 2 }, round, "en").text).toBe("ROUND(2.5)");
  });
});
