import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { type Page, expect, test } from "@playwright/test";
import { en } from "../src/lib/text/en.ts";
import { es } from "../src/lib/text/es.ts";
import { look, prefer } from "./look.ts";
import { problemsOf } from "./pages.ts";

const texts = { en, es };

/** The sales of one month. */
function month(letter: string, number: number, rows: number, header = "Order;Day;Amount"): string {
  const lines = Array.from({ length: rows }, (_, row) => {
    const day = String(13 + (row % 15)).padStart(2, "0");
    return `${letter}-${String(row + 1).padStart(3, "0")};${day}/${String(number).padStart(2, "0")}/2026;${String(row * 7 + 3)},50`;
  });
  return `${[header, ...lines].join("\n")}\n`;
}

const FILES = new Map([
  ["2026-01 January.csv", month("J", 1, 24)],
  ["2026-02 February.csv", month("F", 2, 31)],
  ["2026-02 February copy.csv", month("F", 2, 31)],
  ["2026-03 March.csv", month("M", 3, 18, "Order;Day;Amount;Seller")],
  ["phones.csv", "Phone;Owner\n5550001;Ana\n5550002;Luis\n5550003;Eva\n"],
  ["notes.pdf", "Not a table"],
]);

/** Chooses a folder in the first window. */
async function openFolder(page: Page, choose: string, folder: string): Promise<void> {
  await page.goto("/");
  const chooser = page.waitForEvent("filechooser");
  await page.getByRole("button", { name: choose }).click();
  await (await chooser).setFiles(folder);
}

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  test(`a folder is one table (${language}, ${theme})`, async ({ page }) => {
    const t = texts[language];
    const problems = problemsOf(page);
    const see = async (screen: string): Promise<void> => {
      await look(page, `folder-${screen}-${language}-${theme}`);
      await page.setViewportSize({ width: 1440, height: 860 });
    };
    const home = mkdtempSync(join(tmpdir(), "folder-test-"));
    const sales = join(home, "Sales 1.2");
    mkdirSync(sales);
    for (const [name, text] of FILES) writeFileSync(join(sales, name), text);
    await prefer(page, language, theme);
    await openFolder(page, t.files.chooseFolder, sales);

    // The list says why a file does not enter. A person can leave one out and take it back.
    const files = page.getByRole("listitem");
    const same = t.files.states.repeats("2026-02 February.csv");
    const january = page.getByRole("checkbox", { name: "2026-01 January.csv" });
    await expect(january).toBeChecked();
    rmSync(home, { recursive: true });
    await expect(files.filter({ hasText: "copy" })).toContainText(same);
    await expect(page.getByRole("checkbox", { name: t.files.withName })).toBeChecked();
    await expect(page.getByRole("cell", { name: "J-001" })).toBeVisible();
    await see("draft");
    await january.click();
    await expect(january).not.toBeChecked();
    await january.click();
    await expect(january).toBeChecked();
    await page.getByRole("button", { name: t.files.add(1) }).click();

    // Each row knows its file.
    const grid = page.getByRole("grid");
    await expect(grid).toHaveAttribute("aria-rowcount", "74");
    await expect(grid.getByRole("columnheader").filter({ hasText: t.files.nameOfFile })).toBeVisible();
    await expect(grid.getByRole("gridcell", { name: "2026-01 January.csv" }).first()).toBeVisible();
    await see("clean");

    // The place of the folder is a copy that the development bridge made.
    await page.getByRole("tab", { name: t.project.files }).click();
    await expect(page.getByText(t.files.leftOut).first()).toBeVisible();
    await see("source");
    const place = await page.getByText(/^\/.*Sales 1\.2$/).textContent();
    if (place === null) throw new Error("the folder has no place");

    await page.getByRole("tab", { name: t.project.run }).click();
    await page.getByRole("button", { name: t.run.save, exact: true }).click();
    await expect(page.getByText(t.run.outcomes.saved, { exact: true })).toHaveCount(1);

    // A new file of something else is a question about that file only.
    writeFileSync(join(place, "suppliers.csv"), "Supplier;Town\nNorte;Lima\nSur;Cusco\nEste;Quito\n");
    await page.getByRole("button", { name: t.run.save, exact: true }).click();
    const leave = page.getByRole("button", { name: t.run.withoutFile });
    await expect(leave).toBeVisible();
    await expect(page.getByText(t.run.newFile.noTable("suppliers.csv"))).toBeVisible();
    await see("question");
    await leave.click();
    // Without the new file, the database already has everything.
    await expect(page.getByText(t.run.outcomes.nothingNew, { exact: true })).toHaveCount(1);

    // A file that is gone is a question too.
    rmSync(join(place, "2026-01 January.csv"));
    await page.getByRole("button", { name: t.run.save, exact: true }).click();
    const without = page.getByRole("button", { name: t.run.withoutGone });
    await expect(without).toBeVisible();
    await see("gone");
    await without.click();
    await expect(page.getByText(t.run.outcomes.saved, { exact: true })).toHaveCount(2);
    expect(problems).toEqual([]);
  });
}
