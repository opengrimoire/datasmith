import { expect, test } from "vitest";
import { portOf } from "./server.ts";

test("a port is a whole number that a computer can have", () => {
  expect(portOf(" 5432 ")).toBe(5432);
  expect(portOf("65535")).toBe(65_535);
  for (const text of ["", "0", "65536", "54.32", "-1", "1e3", "port"]) {
    expect(portOf(text)).toBeNull();
  }
});
