import { writeFileSync } from "node:fs";
import { expect, test } from "@playwright/test";
import { en } from "../src/lib/text/en.ts";
import { es } from "../src/lib/text/es.ts";
import { look, prefer } from "./look.ts";
import { type Upload, addStep, open, problemsOf } from "./pages.ts";

const texts = { en, es };

/** The sales of a month with 30 rows. */
function month(header: string, day: (row: number) => string): string {
  const lines = Array.from({ length: 30 }, (_, row) => {
    return `V-${String(row + 1).padStart(3, "0")};${day(row)};${String(row * 7 + 3)},50`;
  });
  return `${[header, ...lines].join("\n")}\n`;
}

const HEADER = "Order;Day;Amount";
const inDays = (row: number): string => `${String(13 + (row % 15))}/01/2026`;
const inWords = (row: number): string => (row < 9 ? `week ${String(row + 1)}` : inDays(row));
const inMonths = (row: number): string => `02/${String(13 + (row % 15))}/2026`;

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  test(`the file of the next month is a question when it changed (${language}, ${theme})`, async ({
    page,
  }) => {
    const t = texts[language];
    const problems = problemsOf(page);
    const see = async (screen: string): Promise<void> => {
      await look(page, `next-${screen}-${language}-${theme}`);
      await page.setViewportSize({ width: 1440, height: 860 });
    };
    await prefer(page, language, theme);
    const buffer = Buffer.from(month(HEADER, inDays));
    const upload: Upload = { name: "sales.csv", mimeType: "text/csv", buffer };
    await open(page, t.files.choose, upload);
    await page.getByRole("button", { name: t.files.add(1) }).click();
    await expect(page.getByRole("grid")).toHaveAttribute("aria-rowcount", "31");

    // The place of the file is a copy that the development bridge made.
    await page.getByRole("tab", { name: t.project.files }).click();
    const place = await page.getByText(/^\/.*sales\.csv$/).textContent();
    if (place === null) throw new Error("the file has no place");
    await page.getByRole("tab", { name: t.project.run }).click();
    const save = page.getByRole("button", { name: t.run.save, exact: true });
    const saved = page.getByText(t.run.outcomes.saved, { exact: true });
    await save.click();
    await expect(saved).toHaveCount(1);

    // Values that are no dates.
    writeFileSync(place, month(HEADER, inWords));
    await save.click();
    const anyway = page.getByRole("button", { name: t.run.treatAsBefore });
    await expect(anyway).toBeVisible();
    await expect(page.getByText(/week 1, week 2/)).toBeVisible();
    await see("values");
    await anyway.click();
    await expect(saved).toHaveCount(2);

    // Another name for a column.
    writeFileSync(place, month("Order;Date of sale;Amount", inDays));
    await save.click();
    const same = page.getByRole("button", { name: t.run.isSame });
    await expect(same).toBeVisible();
    await see("name");
    await same.click();
    await expect(saved).toHaveCount(3);

    // The other order of the date.
    writeFileSync(place, month(HEADER, inMonths));
    await save.click();
    const other = page.getByRole("button", { name: t.run.readOtherWay });
    await expect(other).toBeVisible();
    await see("order");
    await other.click();
    await expect(saved).toHaveCount(4);

    // The same file again.
    await save.click();
    await expect(page.getByText(t.run.outcomes.nothingNew, { exact: true })).toBeVisible();
    await expect(page.getByText(t.run.nothingNew)).toBeVisible();
    await expect(saved).toHaveCount(4);
    await see("nothing");
    expect(problems).toEqual([]);
  });
}

/** The sales of four products, with a column for each month. */
function wide(months: readonly string[]): string {
  const lines = ["Salt", "Bread", "Honey", "Soap"].map((name, row) => {
    return [name, ...months.map((_, place) => `${String(row * 3 + place + 1)},50`)].join(";");
  });
  return `${[["Product", ...months].join(";"), ...lines].join("\n")}\n`;
}

for (const [language, theme] of [
  ["en", "dark"],
  ["es", "light"],
] as const) {
  test(`a new month becomes rows after a question (${language}, ${theme})`, async ({ page }) => {
    const t = texts[language];
    const problems = problemsOf(page);
    const see = async (screen: string): Promise<void> => {
      await look(page, `next-${screen}-${language}-${theme}`);
      await page.setViewportSize({ width: 1440, height: 860 });
    };
    await prefer(page, language, theme);
    const buffer = Buffer.from(wide(["January", "February", "March"]));
    await open(page, t.files.choose, { name: "sales.csv", mimeType: "text/csv", buffer });
    await page.getByRole("button", { name: t.files.add(1) }).click();
    const grid = page.getByRole("grid");
    await expect(grid).toHaveAttribute("aria-rowcount", "5");

    const panel = await addStep(page, t, t.forms.names.unpivot);
    for (const month of ["January", "February", "March"]) {
      await panel.getByRole("checkbox", { name: month }).click();
    }
    await panel.getByRole("textbox", { name: t.unpivot.label }).fill("Month");
    await panel.getByRole("textbox", { name: t.unpivot.value }).fill("Sales");
    await expect(grid).toHaveAttribute("aria-rowcount", "13");
    await panel.getByRole("button", { name: t.forms.accept, exact: true }).click();
    await expect(panel).toHaveCount(0);

    await page.getByRole("tab", { name: t.project.files }).click();
    const place = await page.getByText(/^\/.*sales\.csv$/).textContent();
    if (place === null) throw new Error("the file has no place");
    await page.getByRole("tab", { name: t.project.run }).click();
    const save = page.getByRole("button", { name: t.run.save, exact: true });
    const saved = page.getByText(t.run.outcomes.saved, { exact: true });
    await save.click();
    await expect(saved).toHaveCount(1);

    // One month is gone and another one is new.
    writeFileSync(place, wide(["February", "March", "April"]));
    await save.click();
    const without = page.getByRole("button", { name: t.run.withoutColumns(1) });
    await expect(without).toBeVisible();
    await see("gone");
    await without.click();
    const rows = page.getByRole("button", { name: t.run.toRows });
    await expect(rows).toBeVisible();
    await see("month");
    await rows.click();
    await expect(saved).toHaveCount(2);

    // Two new ones are one question.
    writeFileSync(place, wide(["March", "April", "May", "June"]));
    await save.click();
    await without.click();
    const all = page.getByRole("button", { name: t.run.allToRows });
    await expect(all).toBeVisible();
    await see("months");
    await all.click();
    await expect(saved).toHaveCount(3);
    expect(problems).toEqual([]);
  });
}
