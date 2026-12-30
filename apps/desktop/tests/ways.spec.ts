import { writeFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import { type Page, expect, test } from "@playwright/test";
import { en } from "../src/lib/text/en.ts";
import { es } from "../src/lib/text/es.ts";
import { look, prefer } from "./look.ts";
import { type Upload, open, problemsOf } from "./pages.ts";

const texts = { en, es };

/** Sales from one number to another. */
function sales(from: number, to: number, client: (sale: number) => string, header = "Client"): string {
  const lines = Array.from({ length: to - from + 1 }, (_, row) => {
    const sale = from + row;
    return `V-${String(sale).padStart(3, "0")};${client(sale)};${String((sale % 23) + 10)}.50`;
  });
  return `${[`Sale;${header};Amount`, ...lines].join("\n")}\n`;
}

const CLIENTS = ["Northwind", "Harbor Tea", "Blue Finch", "Old Mill"];
const usual = (sale: number): string => CLIENTS[sale % CLIENTS.length] ?? "";

/** Opens the file as a project and gives the places of the file and of its database. */
async function start(page: Page, t: typeof en, name: string): Promise<{ file: string; database: string }> {
  const buffer = Buffer.from(sales(1, 40, usual));
  const upload: Upload = { name, mimeType: "text/csv", buffer };
  await open(page, t.files.choose, upload);
  await page.getByRole("button", { name: t.files.add(1) }).click();
  await expect(page.getByRole("grid")).toHaveAttribute("aria-rowcount", "41");
  await page.getByRole("tab", { name: t.project.files }).click();
  const file = await page.getByText(new RegExp(`^/.*${name}$`)).textContent();
  await page.getByRole("tab", { name: t.project.database }).click();
  const database = await page.getByText(/^\/.*\.sqlite$/).textContent();
  if (file === null || database === null) throw new Error("a file has no place");
  return { file, database };
}

/** Changes a database as another program does it. */
function change(place: string, sql: string): void {
  const database = new DatabaseSync(place);
  database.exec(sql);
  database.close();
}

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  const t = texts[language];
  const see = async (page: Page, name: string): Promise<void> => {
    await look(page, `ways-${name}-${language}-${theme}`);
    await page.setViewportSize({ width: 1440, height: 860 });
  };

  test(`a database gets new rows and new values (${language}, ${theme})`, async ({ page }) => {
    const problems = problemsOf(page);
    await prefer(page, language, theme);
    const { file } = await start(page, t, "monthly.csv");
    const save = page.getByRole("button", { name: t.run.save, exact: true });
    const saved = page.getByText(t.run.outcomes.saved, { exact: true });
    const how = page.getByRole("combobox", { name: t.database.how });

    // The choice is on the page of the database, with what each way does.
    await how.click();
    await expect(page.getByText(t.database.ways.update.note)).toBeVisible();
    await see(page, "list");
    await page.keyboard.press("Escape");
    await how.click();
    await page.getByRole("option", { name: t.database.ways.add.label }).first().click();
    await expect(how).toContainText(t.database.ways.add.label);
    await page.getByRole("tab", { name: t.project.run }).click();
    await save.click();
    await expect(saved).toHaveCount(1);

    // Rows that the database has with other values.
    writeFileSync(
      file,
      sales(1, 48, (sale) => (sale === 7 ? "Blue Finch Ltd" : usual(sale))),
    );
    await save.click();
    await expect(page.getByRole("button", { name: t.run.useFiles })).toBeVisible();
    await see(page, "other-values");
    await expect(page.getByRole("cell", { name: "Blue Finch Ltd" })).toBeVisible();
    await page.getByRole("button", { name: t.run.useFiles }).click();
    await expect(page.getByRole("button", { name: t.run.useFiles })).toHaveCount(0);
    await save.click();
    await expect(saved).toHaveCount(2);
    await see(page, "added");

    // The answer is a decision, and a person can change it.
    await page.getByRole("tab", { name: t.project.database }).click();
    await expect(page.getByRole("combobox", { name: t.database.otherValues("monthly") })).toBeVisible();
    await see(page, "answer");

    // An empty cell where the database has a value.
    await how.click();
    await page.getByRole("option", { name: t.database.ways.update.label }).click();
    await expect(how).toContainText(t.database.ways.update.label);
    writeFileSync(
      file,
      sales(1, 48, (sale) => (sale === 9 ? "" : usual(sale))),
    );
    await page.getByRole("tab", { name: t.project.run }).click();
    await save.click();
    await expect(page.getByRole("button", { name: t.run.emptyDatabase })).toBeVisible();
    await see(page, "blank-values");
    await page.getByRole("button", { name: t.run.keepDatabase }).click();
    await expect(page.getByRole("button", { name: t.run.keepDatabase })).toHaveCount(0);
    await save.click();
    await expect(saved).toHaveCount(3);
    expect(problems).toEqual([]);
  });

  test(`what other people made in the database stays (${language}, ${theme})`, async ({ page }) => {
    const problems = problemsOf(page);
    await prefer(page, language, theme);
    const { database } = await start(page, t, "shared.csv");
    const save = page.getByRole("button", { name: t.run.save, exact: true });
    const saved = page.getByText(t.run.outcomes.saved, { exact: true });
    await page.getByRole("tab", { name: t.project.run }).click();
    await save.click();
    await expect(saved).toHaveCount(1);

    change(database, "CREATE VIEW by_client AS SELECT client, count(*) AS sales FROM shared GROUP BY client");
    change(database, "CREATE INDEX of_client ON shared (client)");
    await page.getByRole("tab", { name: t.project.clean }).click();
    await page.getByRole("columnheader", { name: /Client/ }).click();
    const name = page.getByRole("textbox", { name: t.column.name });
    await name.fill("Customer");
    await name.press("Enter");
    await expect(page.getByRole("columnheader", { name: /Customer/ })).toBeVisible();

    await page.getByRole("tab", { name: t.project.run }).click();
    await save.click();
    await expect(page.getByRole("button", { name: t.run.replaceTables })).toBeVisible();
    await see(page, "changed-database");
    await page.getByRole("button", { name: t.run.replaceTables }).click();
    await expect(page.getByText(/by_client.*of_client/)).toBeVisible();
    await see(page, "others");
    await page.getByRole("button", { name: t.run.saveAnyway }).click();
    await expect(saved).toHaveCount(2);
    expect(problems).toEqual([]);
  });
}
