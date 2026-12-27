import { type Page, expect, test } from "@playwright/test";
import { en } from "../src/lib/text/en.ts";
import { es } from "../src/lib/text/es.ts";
import { look, prefer } from "./look.ts";
import { type Upload, file, open, problemsOf } from "./pages.ts";

const texts = { en, es };

const PRODUCTS = [
  ["P-014", "Desk lamp", "310.50"],
  ["P-022", "Office chair", "2450.00"],
  ["P-031", "Bookcase, five shelves", "1899.90"],
  ["P-047", "Standing desk", "7120.00"],
  ["P-058", "Paper tray", "95.00"],
  ["P-063", "Whiteboard", "640.25"],
] as const;
const CITIES = ["Puebla", "Mérida", "Toluca", "León", "Tepic", "Colima", "La Paz"];

/** Sales that repeat what each product is. One sale names a store that the other file does not have. */
function sales(): Upload {
  const rows = Array.from({ length: 60 }, (_, place) => {
    const [code, name, price] =
      PRODUCTS[(place * 7 + Math.floor(place / 5)) % PRODUCTS.length] ?? PRODUCTS[0];
    const store = place === 41 ? "TJ-9" : `S-${String(((place * 5) % CITIES.length) + 1)}`;
    const day = `2026-0${String(1 + (place % 6))}-${String(10 + (place % 17))}`;
    // One sale has another name for the product.
    const said = place === 23 ? `${name} (old)` : name;
    return [String(1001 + place), day, `"${code}"`, `"${said}"`, price, String(1 + (place % 4)), store];
  });
  const header = [
    "Sale number",
    "Date",
    "Product code",
    "Product name",
    "Unit price",
    "Quantity",
    "Store code",
  ];
  return file("sales.csv", [header, ...rows]);
}

function stores(): Upload {
  const rows = CITIES.map((city, place) => [`S-${String(place + 1)}`, city, `Manager ${String(place + 1)}`]);
  return file("stores.csv", [["Store code", "City", "Manager"], ...rows]);
}

/** Adds each file as a table of its own, and answers nothing. */
async function addAll(page: Page, t: typeof en, count: number): Promise<void> {
  for (let left = count; left > 0; left -= 1) {
    await page.getByRole("button", { name: t.files.add(1) }).click();
    await expect(page.getByRole("button", { name: t.files.add(1) })).toHaveCount(left > 1 ? 1 : 0);
  }
}

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  test(`a person decides how the tables belong together (${language}, ${theme})`, async ({ page }) => {
    const t = texts[language];
    const see = (name: string): Promise<void> => look(page, `database-${name}-${language}-${theme}`);
    const problems = problemsOf(page);
    await prefer(page, language, theme);
    await open(page, t.files.choose, sales(), stores());
    await addAll(page, t, 2);

    await page.getByRole("tab", { name: t.project.database }).click();
    const accept = page.getByRole("button", { name: t.database.accept, exact: true });
    await expect(accept.first()).toBeVisible();
    await see("proposals");

    // Every proposal is accepted, also the ones that only appear after another one.
    await expect(async () => {
      if ((await accept.count()) > 0) await accept.first().click({ timeout: 1000 });
      await expect(accept).toHaveCount(0, { timeout: 500 });
      await expect(page.getByText(t.database.looking)).toHaveCount(0, { timeout: 500 });
    }).toPass();
    await expect(page.getByRole("heading", { name: t.database.relations })).toBeVisible();
    await page.getByRole("heading", { name: "sales" }).getByRole("button").click();
    await see("tables");
    expect(problems).toEqual([]);
  });
}

test("a person builds the same tables by hand", async ({ page }) => {
  const t = en;
  const problems = problemsOf(page);
  const panel = page.getByRole("complementary");
  await prefer(page, "en", "light");
  await open(page, t.files.choose, sales(), stores());
  await addAll(page, t, 2);
  await page.getByRole("tab", { name: t.project.database }).click();
  await page.getByRole("button", { name: t.database.refuse }).first().click();
  await expect(page.getByRole("button", { name: t.database.refuse })).toHaveCount(1);
  await page.getByRole("button", { name: t.database.refuse }).click();
  await expect(page.getByRole("heading", { name: t.database.proposals })).toHaveCount(0);

  // A key that does not tell the rows apart shows them.
  await page.getByRole("heading", { name: "sales" }).getByRole("button").click();
  // The form starts with the present key, so the app must know it.
  await expect(panel.getByText("Sale number", { exact: true })).toBeVisible();
  await panel.getByRole("button", { name: t.database.changeKey }).click();
  await panel.getByRole("checkbox", { name: "Sale number" }).click();
  await panel.getByRole("checkbox", { name: "Store code" }).click();
  await panel.getByRole("checkbox", { name: "Quantity" }).click();
  await look(page, "database-key");
  await panel.getByRole("button", { name: t.database.useColumns }).click();
  const main = page.getByRole("main");
  await main.getByRole("button", { name: t.run.seeRows }).click();
  await expect(page.getByRole("grid")).toContainText("S-1");
  await look(page, "database-same-key");
  await page.getByRole("tab", { name: t.project.database }).click();
  await panel.getByRole("button", { name: t.database.changeKey }).click();
  await panel.getByRole("checkbox", { name: "Store code" }).click();
  await panel.getByRole("checkbox", { name: "Quantity" }).click();
  await panel.getByRole("checkbox", { name: "Sale number" }).click();
  await panel.getByRole("button", { name: t.database.useColumns }).click();
  await expect(main.getByRole("button", { name: t.run.seeRows })).toHaveCount(0);

  // The connection starts with the columns of the same name.
  await panel.getByRole("button", { name: t.database.connect }).click();
  await look(page, "database-connect");
  await panel.getByRole("button", { name: t.database.connectNow, exact: true }).click();
  await expect(main.getByText(t.database.relation("sales", "stores", "Store code"))).toBeVisible();

  // Columns that depend on another one go to a table of their own.
  await panel.getByRole("button", { name: t.database.own }).click();
  await panel.getByRole("textbox", { name: t.database.ownName }).fill("Products");
  await panel.getByRole("checkbox", { name: "Product code" }).first().click();
  const moved = panel.getByRole("group", { name: t.database.ownColumns("Product code") });
  await moved.getByRole("checkbox", { name: "Product name" }).click();
  await moved.getByRole("checkbox", { name: "Unit price" }).click();
  await look(page, "database-own");
  await panel.getByRole("button", { name: t.database.ownNow, exact: true }).click();
  await expect(main.getByRole("heading", { name: "Products" })).toBeVisible();

  // Saving asks what no one decided, one thing at a time.
  await page.getByRole("tab", { name: t.project.run }).click();
  await page.getByRole("button", { name: t.run.save, exact: true }).click();
  await expect(page.getByText(t.run.causes.tables)).toHaveCount(1);
  await look(page, "database-asks-conflicts");
  await page.getByRole("button", { name: t.run.keepCommon }).click();
  const add = page.getByRole("button", { name: t.run.addThere("stores") });
  await expect(async () => {
    if ((await add.count()) === 0)
      await page.getByRole("button", { name: t.run.save, exact: true }).click({ timeout: 1000 });
    await expect(add).toBeVisible({ timeout: 2000 });
  }).toPass();
  await look(page, "database-asks-partner");
  await add.click();
  const saved = page.getByText(t.run.outcomes.saved, { exact: true });
  await expect(async () => {
    if ((await saved.count()) === 0)
      await page.getByRole("button", { name: t.run.save, exact: true }).click({ timeout: 1000 });
    await expect(saved).toHaveCount(1, { timeout: 2000 });
  }).toPass();
  await look(page, "database-saved");
  expect(problems).toEqual([]);
});

test("a wide table shows what holds it together, and the rest when a person asks", async ({ page }) => {
  const t = es;
  const problems = problemsOf(page);
  await prefer(page, "es", "light");
  const header = Array.from({ length: 40 }, (_, place) => `Medida ${String(place + 1)}`);
  const values = Array.from({ length: 30 }, (_, row) => [
    ...header.map((_, place) => String((row * 37 + place * 11) % 900)),
    `S-${String((row % CITIES.length) + 1)}`,
  ]);
  await open(page, t.files.choose, file("mediciones.csv", [[...header, "Store code"], ...values]), stores());
  await addAll(page, t, 2);
  await page.getByRole("tab", { name: t.project.database }).click();
  const all = page.getByRole("button", { name: t.database.allColumns(41) });
  await expect(all).toBeVisible();
  await expect(page.getByRole("button", { name: t.database.accept, exact: true })).toHaveCount(1);
  await look(page, "database-wide");
  await page
    .getByRole("button", { name: t.database.accept, exact: true })
    .or(page.getByRole("button", { name: t.database.acceptAll(1, 1) }))
    .first()
    .click();
  await expect(page.getByRole("button", { name: /Store code/ })).toHaveCount(2);
  await all.click();
  await expect(page.getByRole("button", { name: /Medida 40/ })).toBeVisible();
  await look(page, "database-wide-all");
  expect(problems).toEqual([]);
});
