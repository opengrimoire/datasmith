import { expect, test } from "vitest";
import { nameOfFile } from "./start.ts";

test("the name of a file has no folder and no ending", () => {
  expect(nameOfFile("/home/somebody/ventas marzo.v2.xlsx")).toBe("ventas marzo.v2");
  expect(nameOfFile("C:\\Datos\\clientes.csv")).toBe("clientes");
  expect(nameOfFile("/data/.hidden")).toBe(".hidden");
  expect(nameOfFile("/data/Sales 1.2")).toBe("Sales 1.2");
});
