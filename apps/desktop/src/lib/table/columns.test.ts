import { expect, it } from "vitest";
import { gutterWidth } from "./columns.ts";

it("gives long line numbers enough space", () => {
  expect(gutterWidth(0)).toBe(64);
  expect(gutterWidth(99_999)).toBe(64);
  // Seven digits and the space around them.
  expect(gutterWidth(1_000_000)).toBeGreaterThanOrEqual(7 * 8 + 16);
});
