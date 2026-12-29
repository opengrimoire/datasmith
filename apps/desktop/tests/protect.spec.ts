import { expect, test } from "@playwright/test";
import { en } from "../src/lib/text/en.ts";
import { es } from "../src/lib/text/es.ts";
import { look, prefer } from "./look.ts";
import { type Upload, file, open, problemsOf } from "./pages.ts";

const texts = { en, es };
const NAMES = ["Ana", "Luis", "Marta", "Jorge", "Elena", "Raúl", "Sofía", "Iván", "Rosa", "Pablo"];
const SURNAMES = ["Ortega", "Rivas", "Campos", "Luna", "Paredes", "Solís"];
const CITIES = ["Puebla", "Toluca", "León"];

/** Visits of 60 people to a clinic, three for each one. All values are invented. */
function visits(): Upload {
  const rows = Array.from({ length: 180 }, (_, place) => {
    const person = place % 60;
    const name = `${NAMES[person % 10] ?? ""} ${SURNAMES[Math.floor(person / 10)] ?? ""}`;
    const born = `${String(1950 + ((person * 7) % 50))}-0${String(1 + (person % 9))}-1${String(person % 10)}`;
    const visit = `2025-0${String(1 + ((place * 5) % 9))}-${String(10 + ((place * 11) % 18))}`;
    return [
      `V-${String(5001 + place)}`,
      `P-${String(301 + person)}`,
      name,
      `${name
        .normalize("NFD")
        .replace(/[^A-Za-z]/g, "")
        .toLowerCase()}${String(person)}@example.com`,
      born,
      CITIES[person % CITIES.length] ?? "",
      visit,
      `${String(60 + ((place * 13) % 40))}.5`,
    ];
  });
  const header = ["Visit", "Patient", "Full name", "Email", "Birth date", "City", "Visit date", "Weight"];
  return file("visits.csv", [header, ...rows]);
}

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  test(`a person makes a protected copy (${language}, ${theme})`, async ({ page }) => {
    const t = texts[language].protect;
    const see = (name: string): Promise<void> => look(page, `protect-${name}-${language}-${theme}`);
    const problems = problemsOf(page);
    await prefer(page, language, theme);
    await open(page, texts[language].files.choose, visits());
    await page.getByRole("button", { name: texts[language].files.add(1) }).click();

    await page.getByRole("tab", { name: texts[language].project.protect }).click();
    await expect(page.getByRole("heading", { name: t.firstTitle })).toBeVisible();
    await see("first");
    await page.getByLabel(t.name).fill("For the university");
    await page.getByRole("button", { name: t.make }).click();

    // Nothing is in the copy before the person confirms it.
    const confirm = page.getByRole("button", { name: t.confirm(8) });
    await expect(confirm).toBeEnabled();
    await expect(page.getByText(t.blocks.noColumns())).toBeVisible();
    await see("open");
    await confirm.click();

    const save = page.getByRole("button", { name: t.save, exact: true });
    await expect(save).toBeEnabled();
    await expect(page.getByText(t.limits)).toBeVisible();
    await see("remains");

    await page.getByRole("button", { name: t.improve }).click();
    const use = page.getByRole("button", { name: t.use }).first();
    await expect(use).toBeEnabled();
    await see("better");
    await use.click();
    await expect(use).toHaveCount(0);
    await expect(save).toBeEnabled();

    await save.click();
    await expect(page.getByText(t.ends.saved, { exact: true })).toBeVisible();
    await expect(page.getByRole("heading", { name: t.last })).toBeVisible();
    await see("saved");
    expect(problems).toEqual([]);
  });
}

test("a class that a person changes also changes what happens to the column", async ({ page }) => {
  const t = en.protect;
  await prefer(page, "en", "light");
  await open(page, en.files.choose, visits());
  await page.getByRole("button", { name: en.files.add(1) }).click();
  await expect(page.getByRole("tab", { name: en.project.protect })).toBeVisible();
  await page.keyboard.press("Control+4");
  await page.getByLabel(t.name).fill("For the team");
  await page.getByLabel(t.name).press("Enter");
  await page.getByRole("button", { name: t.confirm(8) }).click();
  await expect(page.getByRole("button", { name: t.save, exact: true })).toBeEnabled();

  // The name of a person only leaves as a whole secret value.
  const happens = page.getByRole("combobox", { name: `Full name: ${t.happens}` });
  await expect(happens).toContainText(t.ways.token);
  await happens.click();
  await expect(page.getByRole("option", { name: t.ways.token })).toBeVisible();
  await expect(page.getByRole("option", { name: t.ways.keep })).toHaveCount(0);
  await page.keyboard.press("Escape");

  // A name that is called a description still has a part of the mail inside, and the button says why it cannot be
  // used.
  const is = page.getByRole("combobox", { name: `Full name: ${t.is}` });
  await is.click();
  await page.getByRole("option", { name: t.classes.describes }).click();
  await happens.click();
  await page.getByRole("option", { name: t.ways.keep }).click();
  await expect(page.getByRole("button", { name: t.why.leftovers(1) })).toBeDisabled();

  await is.click();
  await page.getByRole("option", { name: t.classes.freeText }).click();
  await expect(happens).toContainText(t.ways.remove);
  await expect(page.getByRole("button", { name: t.save, exact: true })).toBeEnabled();
});
