import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { type Page, expect, test } from "@playwright/test";
import { en } from "../src/lib/text/en.ts";
import { es } from "../src/lib/text/es.ts";
import { look, prefer } from "./look.ts";
import { open, problemsOf } from "./pages.ts";

const texts = { en, es };
const ROWS = [
  "Folio;Shop;Total",
  "D-01;Pier <b>;10.50",
  "D-02;Harbor;12.00",
  "D-03;Old Mill;7.25",
  "D-04;Harbor;9.75",
];
const TABLE = "One row for each receipt.\nThe office checks them on Fridays.";
const COLUMN = "With taxes, in pesos <MXN>";

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  const t = texts[language];
  const see = async (page: Page, name: string): Promise<void> => {
    await look(page, `dictionary-${name}-${language}-${theme}`);
    await page.setViewportSize({ width: 1440, height: 860 });
  };

  test(`a person says what the tables are (${language}, ${theme})`, async ({ page }) => {
    const problems = problemsOf(page);
    await prefer(page, language, theme);
    const name = `explained receipts ${language}`;
    const buffer = Buffer.from(`${ROWS.join("\n")}\n`);
    await open(page, t.files.choose, { name: `${name}.csv`, mimeType: "text/csv", buffer });
    await page.getByRole("button", { name: t.files.add(1) }).click();
    await expect(page.getByRole("grid")).toHaveAttribute("aria-rowcount", "5");

    const panel = page.getByRole("complementary");
    const meaning = panel.getByRole("textbox", { name: t.database.meaning });
    await page.getByRole("columnheader", { name: "Total" }).click();
    await meaning.fill(COLUMN);
    await see(page, "column");
    await meaning.press("Control+Enter");
    await page.getByRole("tab", { name: t.project.database }).click();
    await page.getByRole("heading", { level: 3 }).getByRole("button", { name }).click();
    await meaning.fill("Not this");
    // Escape forgets the text, and does not close the panel.
    await meaning.press("Escape");
    await expect(meaning).toHaveValue("");
    await meaning.fill(TABLE);
    await see(page, "table");

    // Going to another place keeps what the person wrote.
    await page.getByRole("tab", { name: t.project.run }).click();
    await page.getByRole("button", { name: t.run.save, exact: true }).click();
    await expect(page.getByText(t.run.outcomes.saved, { exact: true })).toHaveCount(1);
    const file = `${name.replaceAll(" ", "_")}.sqlite.dictionary.html`;
    await expect(page.getByText(t.run.dictionary(file))).toBeVisible();
    await see(page, "saved");
    const database = await page
      .getByTitle(/\.sqlite$/)
      .last()
      .getAttribute("title");
    if (database === null) throw new Error("the database has no place");
    const data = readFileSync(`${database}.dictionary.json`, "utf8");
    expect(data).not.toContain("Harbor");
    expect(problems).toEqual([]);

    await page.emulateMedia({ colorScheme: theme });
    await page.goto(pathToFileURL(`${database}.dictionary.html`).href);
    await expect(page.getByText(COLUMN)).toBeVisible();
    await expect(page.getByText(TABLE)).toHaveCSS("white-space-collapse", "preserve-breaks");
    expect(await page.evaluate(() => document.documentElement.lang)).toBe(language);
    await see(page, "page");
  });
}
