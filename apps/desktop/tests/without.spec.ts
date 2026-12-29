import { existsSync, readFileSync } from "node:fs";
import { type Page, expect, test } from "@playwright/test";
import { en } from "../src/lib/text/en.ts";
import { es } from "../src/lib/text/es.ts";
import { look, prefer } from "./look.ts";
import { open, problemsOf } from "./pages.ts";

const texts = { en, es };
const ROWS = ["Folio;Shop;Total", "W-01;Pier;10.50", "W-02;Harbor;12.00", "W-03;Old Mill;7.25"];

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  const t = texts[language];
  const words = t.run.without;
  const see = async (page: Page, name: string): Promise<void> => {
    await look(page, `without-${name}-${language}-${theme}`);
    await page.setViewportSize({ width: 1440, height: 860 });
  };

  test(`a person makes the folder, a schedule and a token (${language}, ${theme})`, async ({ page }) => {
    const problems = problemsOf(page);
    await prefer(page, language, theme);
    const name = `alone receipts ${language}`;
    const buffer = Buffer.from(`${ROWS.join("\n")}\n`);
    await open(page, t.files.choose, { name: `${name}.csv`, mimeType: "text/csv", buffer });
    await page.getByRole("button", { name: t.files.add(1) }).click();
    await expect(page.getByRole("grid")).toHaveAttribute("aria-rowcount", "4");
    await page.getByRole("tab", { name: t.project.run }).click();
    await page.getByRole("button", { name: t.run.save, exact: true }).click();
    await expect(page.getByText(t.run.outcomes.saved, { exact: true })).toHaveCount(1);

    // Without a folder there is no schedule and no API.
    await expect(page.getByText(words.folder.about)).toBeVisible();
    await expect(page.getByRole("heading", { name: words.api.title })).toHaveCount(0);
    await see(page, "none");
    await page.getByRole("button", { name: words.folder.create }).click();
    const path = page.getByRole("textbox", { name: "Path" });
    const folder = await path.inputValue();
    expect(folder).toMatch(/-pipeline$/);
    await path.press("Enter");
    await expect(page.getByText(words.folder.states.current)).toBeVisible();
    expect(existsSync(`${folder}/recipe.datasmith.json`)).toBe(true);

    // The sentence installs the schedule when a word changes.
    const kind = page.getByRole("combobox", { name: words.schedule.label });
    await expect(kind).toHaveText(words.schedule.kinds.off);
    await kind.click();
    await page.getByRole("option", { name: words.schedule.kinds.week }).click();
    await expect(page.getByRole("combobox", { name: words.schedule.day })).toHaveText(
      words.schedule.days.monday,
    );
    await page.getByRole("combobox", { name: words.schedule.hour }).click();
    await page.getByRole("option", { name: "17", exact: true }).click();
    await expect(page.getByRole("combobox", { name: words.schedule.hour })).toHaveText("17");
    await expect(page.getByText(words.schedule.does)).toBeVisible();
    await see(page, "schedule");

    // A token is on the screen one time, and the folder keeps only its mark.
    await expect(page.getByText(words.api.tokens(0))).toBeVisible();
    await page.getByRole("button", { name: words.api.newRead, exact: true }).click();
    const shown = page.locator("[data-token]");
    await expect(shown).toHaveText(/^ds_[0-9a-f]{64}$/);
    const token = await shown.innerText();
    await expect(page.getByText(words.api.tokens(1))).toBeVisible();
    expect(readFileSync(`${folder}/state/tokens.json`, "utf8")).not.toContain(token);
    await see(page, "token");
    await page.getByRole("button", { name: words.api.hide }).click();
    await expect(shown).toHaveCount(0);
    await expect(page.getByText(token)).toHaveCount(0);

    // The schedule and the tokens go away again.
    await page.getByRole("combobox", { name: words.schedule.label }).click();
    await page.getByRole("option", { name: words.schedule.kinds.off }).click();
    await expect(page.getByRole("combobox", { name: words.schedule.hour })).toHaveCount(0);
    await page.getByRole("button", { name: words.api.removeAll }).click();
    await expect(page.getByText(words.api.tokens(0))).toBeVisible();
    expect(problems).toEqual([]);
  });
}
