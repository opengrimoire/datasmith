import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { type Page, expect, test } from "@playwright/test";
import { en } from "../src/lib/text/en.ts";
import { es } from "../src/lib/text/es.ts";
import { look, prefer } from "./look.ts";
import { open, problemsOf } from "./pages.ts";

const texts = { en, es };
const ROWS = [
  "Folio;Shop;Total",
  "F-01;=North;10.50",
  "F-02;Harbor;12.00",
  "F-03;Old Mill;7.25",
  "F-04;North;9.75",
];

for (const [language, theme] of [
  ["en", "dark"],
  ["es", "light"],
] as const) {
  const t = texts[language];
  const see = async (page: Page, name: string): Promise<void> => {
    await look(page, `kinds-${name}-${language}-${theme}`);
    await page.setViewportSize({ width: 1440, height: 860 });
  };

  test(`the tables are saved as files (${language}, ${theme})`, async ({ page }) => {
    const problems = problemsOf(page);
    await prefer(page, language, theme);
    // The name is too long for a sheet of a workbook.
    const name = `receipts of the shops of the year ${language}`;
    const buffer = Buffer.from(`${ROWS.join("\n")}\n`);
    await open(page, t.files.choose, { name: `${name}.csv`, mimeType: "text/csv", buffer });
    await page.getByRole("button", { name: t.files.add(1) }).click();
    await expect(page.getByRole("grid")).toHaveAttribute("aria-rowcount", "5");

    const kind = page.getByRole("combobox", { name: t.database.kind });
    const save = page.getByRole("button", { name: t.run.save, exact: true });
    const saved = page.getByText(t.run.outcomes.saved, { exact: true });
    const choose = async (to: keyof typeof t.database.kinds): Promise<void> => {
      await page.getByRole("tab", { name: t.project.database }).click();
      await kind.click();
      await page.getByRole("option", { name: t.database.kinds[to].label }).click();
      await expect(kind).toContainText(t.database.kinds[to].label);
    };

    // Each kind says what it makes. Only a database has ways to change it.
    await page.getByRole("tab", { name: t.project.database }).click();
    await kind.click();
    await expect(page.getByText(t.database.kinds.parquet.note)).toBeVisible();
    await see(page, "list");
    await page.keyboard.press("Escape");
    await expect(page.getByRole("combobox", { name: t.database.how })).toBeVisible();
    await choose("csv");
    await expect(page.getByRole("combobox", { name: t.database.how })).toBeHidden();
    const place = await page.getByText(/^\/.*receipts_of_the_shops[^.]*$/).textContent();
    if (place === null) throw new Error("the folder has no place");

    // A file of another program is a question, and it stays.
    mkdirSync(place);
    writeFileSync(join(place, "notes.txt"), "mine");
    await page.getByRole("tab", { name: t.project.run }).click();
    await save.click();
    const folder = place.split("/").at(-1) ?? "";
    await expect(page.getByText(t.run.strangeFile(folder, "notes.txt"))).toBeVisible();
    await see(page, "strange");
    await page.getByTitle(t.run.choosePlace).click();
    const path = page.getByRole("textbox", { name: "Path" });
    await path.fill(`${place}_csv`);
    await path.press("Enter");
    await expect(page.getByRole("heading", { level: 1 })).toContainText(`${folder}_csv`);
    await save.click();
    await expect(saved).toHaveCount(1);
    await expect(page.getByText(t.run.guarded(1))).toBeVisible();
    await see(page, "saved");
    const text = readFileSync(join(`${place}_csv`, `${name.replaceAll(" ", "_")}.csv`), "utf8");
    expect(text).toContain("F-01,'=North,10.50\r\n");

    // A workbook has less space for names.
    await choose("excel");
    await page.getByRole("tab", { name: t.project.run }).click();
    await save.click();
    await expect(page.getByText(t.run.notInExcel(name, "name", ""))).toBeVisible();
    await see(page, "sheet");
    await page.getByRole("button", { name: t.clean.rename }).click();
    await page.getByRole("complementary").getByRole("button", { name: t.clean.rename }).click();
    const field = page.getByRole("textbox", { name: t.clean.rename });
    await field.fill("Receipts");
    await field.press("Enter");
    await page.getByRole("tab", { name: t.project.run }).click();
    await expect(async () => {
      await save.click({ timeout: 1000 });
      await expect(saved).toHaveCount(2, { timeout: 2000 });
    }).toPass();
    expect(readFileSync(`${place}_csv.xlsx`).subarray(0, 2).toString()).toBe("PK");
    expect(problems).toEqual([]);
  });
}
