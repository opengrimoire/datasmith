import { expect, test } from "vitest";
import { asWritten, inField } from "./lines.ts";

test("a changed value keeps the line breaks that it had", () => {
  expect(inField("a\r\nb\rc\nd")).toBe("a\nb\nc\nd");
  expect(asWritten("a\nx", "a\r\nb")).toBe("a\r\nx");
  expect(asWritten("a\nx", "a\nb")).toBe("a\nx");
  expect(asWritten("a\nx", "ab")).toBe("a\nx");
});
