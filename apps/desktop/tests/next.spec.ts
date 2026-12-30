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

/** Thirty sales with a state and a day with a short year. */
function states(change: { words?: string[]; size?: number; day?: (row: number) => string }): string {
  const { words = ["Paid", "Open"], size = 1, day = inShortYears } = change;
  const lines = Array.from({ length: 30 }, (_, row) => {
    const amount = ((row % 23) + 10) * size;
    return `V-${String(row + 1).padStart(3, "0")};${day(row)};${String(amount)}.50;${words[row % 2] ?? ""}`;
  });
  return `${["Order;Day;Amount;State", ...lines].join("\n")}\n`;
}

const FIRST = ["Álvaro", "Lucía", "José", "Inés", "Raúl", "Sofía"];
const LAST = ["Peña", "Ibáñez", "Núñez", "García", "Muñoz"];

/** Thirty sales with the name of a person. Some of them are returns, below zero. */
function clients(change: { sign?: string; returns?: string; person?: (name: string) => string }): string {
  const { sign = "", returns = "-", person = (name: string): string => name } = change;
  const lines = Array.from({ length: 30 }, (_, row) => {
    const name = `${FIRST[row % 6] ?? ""} ${LAST[row % 5] ?? ""}`;
    const below = row % 4 === 0 ? returns : "";
    return `V-${String(row + 1).padStart(3, "0")};${person(name)};${below}${sign}${String(row + 10)}.50`;
  });
  return `${["Order;Client;Amount", ...lines].join("\n")}\n`;
}

const HEADER = "Order;Day;Amount";
const inDays = (row: number): string => `${String(13 + (row % 15))}/01/2026`;
const inShortYears = (row: number): string => inDays(row).replace("2026", "26");
const inWords = (row: number): string => (row < 9 ? `week ${String(row + 1)}` : inDays(row));
const inTwoWays = (row: number): string => `${String(1 + (row % 12)).padStart(2, "0")}/03/2026`;
const inMonths = (row: number): string => `02/${String(13 + (row % 15))}/2026`;
const withYearFirst = (row: number): string => `2026-02-${String(13 + (row % 15))}`;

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

    // Dates in another way to write them.
    writeFileSync(place, month(HEADER, withYearFirst));
    await save.click();
    const readToo = page.getByRole("button", { name: t.run.readThemToo.dates });
    await expect(readToo).toBeVisible();
    await see("year-first");
    await readToo.click();
    await expect(saved).toHaveCount(3);

    // Another name for a column.
    writeFileSync(place, month("Order;Date of sale;Amount", inDays));
    await save.click();
    const same = page.getByRole("button", { name: t.run.isSame });
    await expect(same).toBeVisible();
    await see("name");
    await same.click();
    await expect(saved).toHaveCount(4);

    // The other order of the date.
    writeFileSync(place, month(HEADER, inMonths));
    await save.click();
    const other = page.getByRole("button", { name: t.run.readOtherWay });
    await expect(other).toBeVisible();
    await see("order");
    await other.click();
    await expect(saved).toHaveCount(5);

    // The same file again.
    await save.click();
    await expect(page.getByText(t.run.outcomes.nothingNew, { exact: true })).toBeVisible();
    await expect(page.getByText(t.run.nothingNew)).toBeVisible();
    await expect(saved).toHaveCount(5);
    await see("nothing");

    // Every date can be read in two ways. The column is read with the month first now.
    writeFileSync(place, month(HEADER, inTwoWays));
    await save.click();
    await expect(other).toBeVisible();
    await see("two-ways");
    await other.click();
    await expect(saved).toHaveCount(6);

    // Codes in another form.
    writeFileSync(place, month(HEADER, inTwoWays).replaceAll("V-", "V/"));
    await save.click();
    await expect(page.getByText(/V\/001/)).toBeVisible();
    await see("codes");
    await anyway.click();
    await expect(saved).toHaveCount(7);
    expect(problems).toEqual([]);
  });
}

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  test(`values that fit and changed all at once are a question (${language}, ${theme})`, async ({ page }) => {
    const t = texts[language];
    const problems = problemsOf(page);
    await prefer(page, language, theme);
    const buffer = Buffer.from(states({}));
    await open(page, t.files.choose, { name: "sales.csv", mimeType: "text/csv", buffer });
    await page.getByRole("button", { name: t.files.add(1) }).click();
    await expect(page.getByRole("grid")).toHaveAttribute("aria-rowcount", "31");
    await page.getByRole("tab", { name: t.project.files }).click();
    const place = await page.getByText(/^\/.*sales\.csv$/).textContent();
    if (place === null) throw new Error("the file has no place");
    await page.getByRole("tab", { name: t.project.run }).click();
    const save = page.getByRole("button", { name: t.run.save, exact: true });
    const saved = page.getByText(t.run.outcomes.saved, { exact: true });
    await save.click();
    await expect(saved).toHaveCount(1);

    const file = "sales";
    const changes = [
      ["words", states({ words: ["PAID", "OPEN"] }), t.run.newWords(file, "State", "OPEN")],
      ["size", states({ size: 1000 }), t.run.larger(file, "Amount", "32000.5")],
      ["empty", states({ words: [""] }), t.run.emptied(file, "State")],
      [
        "years",
        states({ day: (row) => `26/01/${inDays(row).slice(0, 2)}` }),
        /(from|de) 20\d\d (to|a) 20\d\d/,
      ],
    ] as const;
    let count = 1;
    for (const [name, content, sentence] of changes) {
      writeFileSync(place, content);
      await save.click();
      const anyway = page.getByRole("button", { name: t.run.treatAsBefore });
      await expect(anyway).toBeVisible();
      await expect(page.getByText(sentence)).toBeVisible();
      await look(page, `next-${name}-${language}-${theme}`);
      await page.setViewportSize({ width: 1440, height: 860 });
      await anyway.click();
      count += 1;
      await expect(saved).toHaveCount(count);
      // Back to the usual values, which are a question too when the column had others.
      if (name === "words" || name === "size") {
        writeFileSync(place, states({}));
        await save.click();
        await expect(anyway).toBeVisible();
        await anyway.click();
        count += 1;
        await expect(saved).toHaveCount(count);
      }
    }
    expect(problems).toEqual([]);
  });

  test(`names and amounts in another form are a question (${language}, ${theme})`, async ({ page }) => {
    const t = texts[language];
    const problems = problemsOf(page);
    await prefer(page, language, theme);
    const buffer = Buffer.from(clients({}));
    await open(page, t.files.choose, { name: "sales.csv", mimeType: "text/csv", buffer });
    await page.getByRole("button", { name: t.files.add(1) }).click();
    await expect(page.getByRole("grid")).toHaveAttribute("aria-rowcount", "31");
    await page.getByRole("tab", { name: t.project.files }).click();
    const place = await page.getByText(/^\/.*sales\.csv$/).textContent();
    if (place === null) throw new Error("the file has no place");
    await page.getByRole("tab", { name: t.project.run }).click();
    const save = page.getByRole("button", { name: t.run.save, exact: true });
    const saved = page.getByText(t.run.outcomes.saved, { exact: true });
    await save.click();
    await expect(saved).toHaveCount(1);

    const changes = [
      ["currency", clients({ sign: "$" }), t.run.readThemToo.numbers],
      ["lost", clients({ returns: "" }), t.run.treatAsBefore],
      ["broken", clients({ person: (name) => Buffer.from(name).toString("latin1") }), t.run.treatAsBefore],
      ["rewritten", clients({ person: (name) => name.toUpperCase() }), t.run.treatAsBefore],
    ] as const;
    let count = 1;
    for (const [name, content, answer] of changes) {
      writeFileSync(place, content);
      await save.click();
      const button = page.getByRole("button", { name: answer });
      await expect(button).toBeVisible();
      await look(page, `next-${name}-${language}-${theme}`);
      await page.setViewportSize({ width: 1440, height: 860 });
      await button.click();
      count += 1;
      await expect(saved).toHaveCount(count);
      // Back to the usual values. After another form of the names, they are a question too.
      if (name === "currency") continue;
      writeFileSync(place, clients({}));
      await save.click();
      count += 1;
      if (name === "rewritten") {
        await expect(button).toBeVisible();
        await button.click();
      }
      await expect(saved).toHaveCount(count);
    }
    expect(problems).toEqual([]);
  });

  test(`a new column waits until a person decides (${language}, ${theme})`, async ({ page }) => {
    const t = texts[language];
    const problems = problemsOf(page);
    const see = async (screen: string): Promise<void> => {
      await look(page, `next-${screen}-${language}-${theme}`);
      await page.setViewportSize({ width: 1440, height: 860 });
    };
    await prefer(page, language, theme);
    const buffer = Buffer.from(month(HEADER, inDays));
    await open(page, t.files.choose, { name: "sales.csv", mimeType: "text/csv", buffer });
    await page.getByRole("button", { name: t.files.add(1) }).click();
    const grid = page.getByRole("grid");
    await expect(grid).toHaveAttribute("aria-colcount", "3");

    await page.getByRole("tab", { name: t.project.files }).click();
    const place = await page.getByText(/^\/.*sales\.csv$/).textContent();
    if (place === null) throw new Error("the file has no place");
    const lines = month(HEADER, inDays).trimEnd().split("\n");
    const wider = lines.map((line, row) => `${line};${row === 0 ? "Seller" : `Ana ${String(row)}`}`);
    writeFileSync(place, `${wider.join("\n")}\n`);
    await page.getByRole("tab", { name: t.project.run }).click();
    await page.getByRole("button", { name: t.run.save, exact: true }).click();
    await expect(page.getByText(t.run.outcomes.saved, { exact: true })).toHaveCount(1);
    const never = page.getByRole("button", { name: t.files.neverRead(1) });
    await expect(never).toBeVisible();
    await see("column");
    await never.click();
    await expect(never).toHaveCount(0);

    // The way back is with the file.
    await page.getByRole("tab", { name: t.project.files }).click();
    await expect(page.getByRole("list", { name: t.files.notRead })).toBeVisible();
    await see("ignored");
    await page.getByRole("button", { name: t.files.read, exact: true }).click();
    await expect(page.getByRole("button", { name: t.files.replace })).toBeVisible();
    await see("wanted");
    await page.getByRole("button", { name: t.files.replace }).click();
    await expect(grid).toHaveAttribute("aria-colcount", "4");
    await expect(page.getByRole("columnheader").filter({ hasText: "Seller" })).toBeVisible();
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
