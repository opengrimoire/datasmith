import { expect, test } from "@playwright/test";
import { en } from "../src/lib/text/en.ts";
import { es } from "../src/lib/text/es.ts";
import { look, prefer } from "./look.ts";
import { file, open, problemsOf } from "./pages.ts";

const texts = { en, es };
/** `scripts/postgres.ts` starts a server and says where it is. */
const {
  DATASMITH_TEST_POSTGRES_PORT: port,
  DATASMITH_TEST_POSTGRES_PASSWORD: password,
  DATASMITH_TEST_POSTGRES_AUTHORITY: authority,
} = process.env;

test.skip(port === undefined, "there is no Postgres server");

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  const t = texts[language];

  test(`the tables are saved in a server (${language}, ${theme})`, async ({ page }) => {
    const problems = problemsOf(page);
    await prefer(page, language, theme);
    const rows = [
      ["Folio", "Shop", "Total"],
      ["F-01", "North", "10.50"],
      ["F-02", "Harbor", "12.00"],
    ];
    await open(page, t.files.choose, file(`tickets ${language}.csv`, rows));
    await page.getByRole("button", { name: t.files.add(1) }).click();
    await expect(page.getByRole("grid")).toHaveAttribute("aria-rowcount", "3");

    await page.getByRole("tab", { name: t.project.database }).click();
    await page.getByRole("combobox", { name: t.database.kind }).click();
    await page.getByRole("option", { name: t.database.kinds.postgres.label }).click();
    const words = t.database.server;
    const write = async (label: string, value: string): Promise<void> => {
      await page.getByRole("textbox", { name: label, exact: true }).fill(value);
    };
    const connect = page.getByRole("button", { name: words.connect });
    await expect(connect).toBeDisabled();
    await look(page, `server-form-${language}-${theme}`);
    await page.setViewportSize({ width: 1440, height: 860 });

    // Without a server nothing can be saved, and the screen leads to it.
    await page.getByRole("tab", { name: t.project.run }).click();
    await expect(page.getByRole("button", { name: t.run.save, exact: true })).toBeDisabled();
    await look(page, `server-none-${language}-${theme}`);
    await page.setViewportSize({ width: 1440, height: 860 });
    await page.getByRole("button", { name: words.choose }).click();

    await write(words.host, "localhost");
    await write(words.port, port ?? "");
    await write(words.database, "postgres");
    await write(words.schema, `shop_${language}`);
    await write(words.user, "postgres");
    await write(words.password, "wrong");
    await connect.click();
    await expect(page.getByText(t.connectionProblems.authority)).toBeVisible();
    await write(words.authority, authority ?? "");
    await look(page, `server-authority-${language}-${theme}`);
    await page.setViewportSize({ width: 1440, height: 860 });
    await connect.click();
    await expect(page.getByText(t.connectionProblems.login)).toBeVisible();
    await write(words.password, password ?? "");
    await connect.click();
    await expect(page.getByText(words.about(`shop_${language}`, "postgres"))).toBeVisible();
    await expect(connect).toBeHidden();
    await expect(page.getByRole("combobox", { name: t.database.how })).toBeVisible();
    await look(page, `server-chosen-${language}-${theme}`);
    await page.setViewportSize({ width: 1440, height: 860 });

    await page.getByRole("tab", { name: t.project.run }).click();
    await expect(async () => {
      await page.getByRole("button", { name: t.run.save, exact: true }).click({ timeout: 1000 });
      await expect(page.getByText(t.run.outcomes.saved, { exact: true })).toBeVisible({ timeout: 5000 });
    }).toPass();
    await expect(page.getByText("postgres (localhost)").first()).toBeVisible();
    await expect(page.getByText(/\/.+\.dictionary\.html/)).toBeVisible();
    await look(page, `server-saved-${language}-${theme}`);
    await page.setViewportSize({ width: 1440, height: 860 });

    // Another project reads the same tables. A wrong password leaves no empty project behind.
    await page.getByRole("button", { name: t.projects.title }).click();
    await page.getByRole("button", { name: t.files.useServer }).click();
    const named = page.getByRole("button", { name: "postgres", exact: true });
    const before = await named.count();
    await write(words.host, "localhost");
    await write(words.port, port ?? "");
    await write(words.database, "postgres");
    await write(words.schema, `shop_${language}`);
    await write(words.user, "postgres");
    await write(words.password, "wrong");
    await connect.click();
    await expect(page.getByText(t.connectionProblems.authority)).toBeVisible();
    await write(words.authority, authority ?? "");
    await connect.click();
    await expect(page.getByText(t.connectionProblems.login)).toBeVisible();
    await expect(named).toHaveCount(before);
    await look(page, `server-source-form-${language}-${theme}`);
    await page.setViewportSize({ width: 1440, height: 860 });
    await write(words.password, password ?? "");
    await connect.click();
    await expect(page.getByRole("button", { name: t.files.add(1) })).toBeVisible();
    await look(page, `server-draft-${language}-${theme}`);
    await page.setViewportSize({ width: 1440, height: 860 });
    await page.getByRole("button", { name: t.files.add(1) }).click();
    await expect(page.getByRole("grid")).toHaveAttribute("aria-rowcount", "3");
    await page.getByRole("tab", { name: t.project.files }).click();
    await expect(page.getByText(words.about(`shop_${language}`, "postgres"))).toBeVisible();
    await page.getByRole("button", { name: t.files.changeServer }).click();
    await expect(page.getByText(words.passwordKept)).toBeVisible();
    await look(page, `server-source-${language}-${theme}`);
    await page.setViewportSize({ width: 1440, height: 860 });
    await connect.click();
    await expect(connect).toBeHidden();
    // The place for more files leads to the same form.
    await page.getByRole("button", { name: t.files.useServer }).click();
    await expect(page.getByRole("heading", { name: t.files.server })).toBeVisible();
    await look(page, `server-another-${language}-${theme}`);

    // The refusals of the server are part of the test.
    expect(problems.filter((one) => !one.includes('"connection"'))).toEqual([]);
  });
}
