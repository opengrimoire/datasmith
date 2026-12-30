import { expect, test } from "@playwright/test";
import { en } from "../src/lib/text/en.ts";
import { look, prefer } from "./look.ts";
import { type Upload, file, open } from "./pages.ts";

const t = en;
const COLUMNS = 200;
const ROWS = 60;
const LONG_NAME = "Name of a column that somebody wrote as a complete sentence ".repeat(2).trim();
const LONG_TEXT = "A long note. ".repeat(400).trim();

/** A table that is wide, with a long name, a long text and a column without values. */
function wide(): Upload {
  const names = Array.from({ length: COLUMNS }, (_, place) => `Measure ${place + 1}`);
  names.splice(0, 4, "Code", LONG_NAME, "Note", "Nothing");
  const rows = Array.from({ length: ROWS }, (_, row) =>
    names.map((_, place) => {
      if (place === 0) return `K-${String(row + 1).padStart(3, "0")}`;
      if (place === 2) return row === 0 ? LONG_TEXT : `Note ${row + 1}`;
      return place === 3 ? "" : (row * 1.25 + place).toFixed(2);
    }),
  );
  return file("wide.csv", [names, ...rows]);
}

test("a wide table with long texts stays readable", async ({ page }) => {
  await prefer(page, "en", "light");
  await open(page, t.files.choose, wide());
  await expect(page.getByRole("cell", { name: "K-001" })).toBeVisible();
  await look(page, "hard-wide-files");
  await page.getByRole("button", { name: t.files.add(1) }).click();
  const grid = page.getByRole("grid");
  await expect(grid).toContainText("K-001");
  await look(page, "hard-wide-clean");

  // The column without values and the one with the long name say what they are.
  const panel = page.getByRole("complementary");
  await page.setViewportSize({ width: 1440, height: 860 });
  await grid.getByRole("columnheader", { name: "Nothing" }).click();
  await expect(panel).toContainText("Nothing");
  await look(page, "hard-wide-nothing");
  await page.keyboard.press("Escape");
  await page.setViewportSize({ width: 1440, height: 860 });
  await grid.getByRole("columnheader", { name: LONG_NAME }).click();
  await expect(panel).toContainText(LONG_NAME);
  await look(page, "hard-wide-name");
  await page.keyboard.press("Escape");

  // The keyboard reaches the last cell.
  await page.setViewportSize({ width: 1440, height: 860 });
  await grid.press("Control+Home");
  await expect(grid.getByRole("gridcell", { name: "K-001" })).toBeInViewport();
  await grid.press("Control+End");
  await expect(grid.getByRole("columnheader", { name: `Measure ${COLUMNS}` })).toBeVisible();
  await look(page, "hard-wide-end");
});

test("a protected copy of a wide table stays readable", async ({ page }) => {
  test.slow();
  await prefer(page, "en", "light");
  await open(page, t.files.choose, wide());
  await page.getByRole("button", { name: t.files.add(1) }).click();
  await page.getByRole("tab", { name: t.project.protect }).click();
  await page.getByLabel(t.protect.name).fill(LONG_NAME);
  await page.getByRole("button", { name: t.protect.make }).click();
  const who = page.getByRole("combobox", { name: `wide: ${t.protect.about}` });
  await expect(who).toBeVisible();
  await expect(page.getByText(t.protect.whoAsk)).toBeVisible();
  await look(page, "hard-wide-protect-open");
  await who.click();
  await page.getByRole("option", { name: t.protect.whoNobody }).click();
  await page.getByRole("button", { name: t.protect.confirm(COLUMNS) }).click();
  await expect(page.getByRole("button", { name: t.protect.save, exact: true })).toBeEnabled({
    timeout: 60_000,
  });
  await look(page, "hard-wide-protect");
});

test("text at twice its size loses nothing", async ({ page }) => {
  await prefer(page, "en", "dark");
  await page.addInitScript(() => {
    document.addEventListener("DOMContentLoaded", () => {
      document.documentElement.style.fontSize = "200%";
    });
  });
  await page.goto("/");
  await page.getByRole("button", { name: t.projects.example }).waitFor();
  await look(page, "hard-large-start");
  await page.getByRole("button", { name: t.projects.example }).click();
  await expect(page.getByRole("cell", { name: "00001" })).toBeVisible();
  await look(page, "hard-large-files");
  const add = page.getByRole("button", { name: t.files.add(1) });
  const title = page.getByRole("heading", { level: 1 });
  await add.click();
  await expect(title).toHaveText("customers");
  await expect(page.getByRole("cell", { name: "C001" })).toBeVisible();
  await add.click();
  await expect(page.getByRole("grid")).toContainText("C001");
  await look(page, "hard-large-clean");
  await page.getByRole("tab", { name: t.project.protect }).click();
  await page.getByLabel(t.protect.name).fill("For the team");
  await page.getByRole("button", { name: t.protect.make }).click();
  await expect(page.getByRole("heading", { name: t.protect.remains })).toBeVisible();
  await look(page, "hard-large-protect");
  await page.getByRole("tab", { name: t.project.run }).click();
  await expect(page.getByText(t.run.questions(2))).toBeVisible();
  await look(page, "hard-large-run");
});

test("a file with nothing says so, and one row is enough", async ({ page }) => {
  await prefer(page, "en", "light");
  await open(page, t.files.choose, file("nothing.csv", []));
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("nothing");
  await expect(page.getByText(t.files.noTables)).toBeVisible();
  await look(page, "hard-empty");
  await open(
    page,
    t.files.choose,
    file("one.csv", [
      ["Name", "Amount", "Day"],
      ["Example", "12.50", "2026-03-01"],
    ]),
  );
  await page.getByRole("button", { name: t.files.add(1) }).click();
  await expect(page.getByRole("grid")).toContainText("Example");
  await look(page, "hard-one");
});
