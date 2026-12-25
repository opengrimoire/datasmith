import { type Page, expect, test } from "@playwright/test";
import { en } from "../src/lib/text/en.ts";
import { es } from "../src/lib/text/es.ts";
import { look, prefer } from "./look.ts";

const texts = { en, es };
type Language = keyof typeof texts;
/** The names of the example tables in both languages. */
const SALES = /^(sales|ventas)$/;
const CUSTOMERS = /^(customers|clientes)$/;

/**
 * Collects everything that a page reports as wrong. A question can cross a decision. Its answer is
 * then that the table is old, or that the new file is not there any more. The page asks again or closes that part, so
 * neither is a problem.
 */
function problemsOf(page: Page): string[] {
  const problems: string[] = [];
  page.on("pageerror", (error) => problems.push(error.message));
  page.on("console", (message) => {
    // The answers below say more than this line of the browser.
    const isWrong = message.type() === "error" || message.type() === "warning";
    if (isWrong && !message.text().startsWith("Failed to load resource")) {
      problems.push(message.text());
    }
  });
  page.on("response", async (response) => {
    if (response.status() < 400) return;
    const text = await response.text();
    const { pathname } = new URL(response.url());
    const isOld = text.includes('"stale"');
    const isAdded = text.includes('"not_there"') && /\/(draft|raw_rows)$/.test(pathname);
    if (!isOld && !isAdded) problems.push(`${pathname}: ${text}`);
  });
  return problems;
}

/** The last number of the list of steps, which are the saved rows. */
const saved = (count: number): RegExp => new RegExp(`(To save|Se van a guardar)\\s*${String(count)}$`);

/** Answers the two questions of the example with the proposal of the app, and stays where the project is saved. */
async function answerAll(page: Page, t: (typeof texts)[Language]): Promise<void> {
  for (const count of [2, 1]) {
    await expect(page.getByText(t.run.questions(count))).toBeVisible();
    await page.getByRole("button", { name: t.run.answer }).click();
    await page.getByRole("complementary").getByRole("button", { name: t.column.confirm }).click();
    await page.getByRole("tab", { name: t.project.run }).click();
  }
}

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  test(`a person goes from files to a corrected table (${language}, ${theme})`, async ({ page }) => {
    const t = texts[language];
    const name = (screen: string): string => `path-${screen}-${language}-${theme}`;
    const problems = problemsOf(page);
    await page.context().grantPermissions(["clipboard-read", "clipboard-write"]);
    await prefer(page, language, theme);
    await page.goto("/");
    await page.getByRole("button", { name: t.projects.example }).waitFor();
    await look(page, name("start"));

    // Each file waits for the person. The first one shows where its names are.
    await page.getByRole("button", { name: t.projects.example }).click();
    const add = page.getByRole("button", { name: t.files.add(1) });
    const title = page.getByRole("heading", { level: 1 });
    await expect(title).toHaveText(SALES);
    await expect(page.getByRole("cell", { name: "00001" })).toBeVisible();
    await look(page, name("files"));
    await add.click();
    await expect(title).toHaveText(CUSTOMERS);
    await add.click();

    // The last table opens. The other one has rows that are set aside, and the count balances.
    const steps = page.getByRole("list", { name: t.steps.label });
    const grid = page.getByRole("grid");
    await expect(steps).toContainText(saved(24));
    await page.getByRole("button", { name: SALES }).click();
    await expect(steps).toContainText(saved(157));
    await expect(steps).toContainText("161");
    await expect(grid).toContainText("00001");
    await look(page, name("clean"));

    // The arrows move a cell, Shift makes the selection larger, and a copy is what a spreadsheet expects.
    await grid.getByRole("gridcell", { name: "00001" }).click();
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Shift+ArrowDown");
    await page.keyboard.press("Shift+End");
    await page.keyboard.press("Shift+Home");
    await page.keyboard.press("Control+c");
    const copied = (): Promise<string> => page.evaluate(() => navigator.clipboard.readText());
    await expect.poll(copied).toMatch(/^00002\r?\n00003(\r?\n)?$/);
    await page.keyboard.press("Control+End");
    await expect(grid).toContainText("160");
    await expect(grid.getByRole("gridcell", { selected: true })).toHaveCount(1);
    await page.keyboard.press("Control+Home");
    await expect(grid.getByRole("gridcell", { name: "00001" })).toHaveAttribute("aria-selected", "true");

    // A step about a column opens it.
    await steps.getByRole("button", { name: /^(Quantity|Cantidad):/ }).click();
    const panel = page.getByRole("complementary");
    await expect(panel).toBeVisible();
    await look(page, name("column"));

    // A click on a number shows its rows. A repair saves them, and undo takes it back.
    await page.setViewportSize({ width: 1440, height: 860 });
    await steps.getByRole("button", { name: "−2" }).click();
    const wrong = grid.getByRole("gridcell", { name: /pcs|pzas/ });
    await expect(wrong).toHaveCount(2);
    await wrong.first().click();
    await page.keyboard.press("F2");
    const editor = page.getByRole("dialog", { name: t.clean.edit });
    await editor.getByRole("textbox").fill("7");
    await expect(editor).toContainText(t.editor.becomes("7"));
    await look(page, name("repair"));
    await editor.getByRole("button", { name: t.editor.save }).click();
    await expect(steps).toContainText(saved(158));
    await expect(wrong).toHaveCount(1);
    await page.getByRole("button", { name: t.common.undo }).click();
    await expect(steps).toContainText(saved(157));
    await page.getByRole("button", { name: t.common.redo }).click();
    await expect(steps).toContainText(saved(158));
    await expect(wrong).toHaveCount(1);
    await look(page, name("repaired"));

    // The project is the same when it opens again.
    await page.getByRole("button", { name: t.projects.title }).click();
    const project = page.getByRole("button", { name: t.projects.exampleName, exact: true }).first();
    await project.waitFor();
    await look(page, name("projects"));
    await project.click();
    await page.getByRole("button", { name: SALES }).click();
    await expect(steps).toContainText(saved(158));

    // The words of the sentence are proposals. A run saves both tables, and says where their rows ended.
    await page.getByRole("tab", { name: t.project.run }).click();
    const save = page.getByRole("button", { name: t.run.save, exact: true });

    // Two questions are open. Each answer keeps the proposal of the app.
    await expect(save).toBeDisabled();
    await answerAll(page, t);
    await expect(save).toBeEnabled();
    await look(page, name("run"));
    await page.keyboard.press("Control+Enter");
    const done = page.getByText(t.run.outcomes.saved, { exact: true });
    await expect(done).toHaveCount(1);
    const main = page.getByRole("main");
    await expect(main).toContainText(t.run.counts.saved(158));
    await expect(main).toContainText(t.run.counts.saved(24));
    await expect(save).toBeEnabled();
    await look(page, name("saved"));

    // The next run replaces the database of the first one without a question.
    await save.click();
    await expect(done).toHaveCount(2);
    expect(problems).toEqual([]);
  });
}

test("the database of another project is replaced only after an answer", async ({ page }) => {
  const t = en;
  const problems = problemsOf(page);
  await prefer(page, "en", "light");
  const save = page.getByRole("button", { name: t.run.save, exact: true });
  const done = page.getByText(t.run.outcomes.saved, { exact: true });

  for (const isFirst of [true, false]) {
    await page.goto("/");
    await page.getByRole("button", { name: t.projects.example }).click();
    const title = page.getByRole("heading", { level: 1 });
    const add = page.getByRole("button", { name: t.files.add(1) });
    await expect(title).toHaveText(SALES);
    await expect(page.getByRole("cell", { name: "00001" })).toBeVisible();
    await add.click();
    await expect(title).toHaveText(CUSTOMERS);
    await expect(page.getByRole("cell", { name: "C001" })).toBeVisible();
    await add.click();
    await expect(page.getByRole("list", { name: t.steps.label })).toContainText(saved(24));
    await page.getByRole("tab", { name: t.project.run }).click();
    await answerAll(page, t);

    // A person chooses the same place for both projects.
    await page.getByTitle(t.run.choosePlace).click();
    const path = page.getByRole("textbox", { name: "Path" });
    await path.fill((await path.inputValue()).replace(/[^/]+$/, "shared.sqlite"));
    await path.press("Enter");
    await expect(title).toContainText("shared.sqlite");
    await save.click();
    if (isFirst) {
      await expect(done).toHaveCount(1);
      continue;
    }
    await expect(page.getByText(t.run.otherDatabase("shared.sqlite"))).toBeVisible();
    await expect(page.getByText(t.run.causes.destination)).toBeVisible();
    await look(page, "decision-en-light");
    await page.getByRole("button", { name: t.run.replace }).click();
    await expect(done).toHaveCount(1);
    await expect(page.getByText(t.run.otherDatabase("shared.sqlite"))).toBeHidden();
  }
  expect(problems).toEqual([]);
});

/** A file of a month, with invented payments. */
function month(
  name: string,
  number: number,
  days: number,
  extra: string,
): { name: string; mimeType: string; buffer: Buffer } {
  const lines = Array.from({ length: days }, (_, day) => {
    const date = `2026-0${number}-${String(day + 1).padStart(2, "0")}`;
    return `${date},Payment ${day + 1},${(day * 7.25 + number).toFixed(2)}${extra === "" ? "" : ",Card"}`;
  });
  const text = [`Date,Concept,Amount${extra}`, ...lines, ""].join("\n");
  return { name, mimeType: "text/csv", buffer: Buffer.from(text) };
}

test("a second file with the same columns goes to the same table", async ({ page }) => {
  const t = en;
  const problems = problemsOf(page);
  await prefer(page, "en", "light");
  await page.goto("/");

  // One file makes the project and its table.
  const choose = page.getByRole("button", { name: t.files.choose });
  let chooser = page.waitForEvent("filechooser");
  await choose.click();
  await (await chooser).setFiles([month("january.csv", 1, 31, "")]);
  const add = page.getByRole("button", { name: t.files.add(1) });
  await add.click();
  const steps = page.getByRole("list", { name: t.steps.label });
  await expect(steps).toContainText(saved(31));

  // The next file has one column more. The app says which table is similar, and then the difference.
  await page.getByRole("tab", { name: t.project.files }).click();
  chooser = page.waitForEvent("filechooser");
  await choose.click();
  await (await chooser).setFiles([month("february.csv", 2, 28, ",Method")]);
  await expect(page.getByText(t.files.similar("january", 3))).toBeVisible();
  await look(page, "similar-en-light");
  await page.getByRole("button", { name: t.files.addThere }).click();
  await expect(page.getByLabel(t.files.target)).toContainText("january");
  await expect(page.getByText(t.files.newColumns("Method"))).toBeVisible();
  await expect(page.getByRole("cell", { name: "Payment 28" })).toBeAttached();
  await look(page, "same-en-light");
  await page.getByRole("button", { name: t.files.addRows, exact: true }).click();
  await expect(steps).toContainText(saved(59));
  const grid = page.getByRole("grid");
  await expect(grid).toContainText("Method");
  await look(page, "joined-en-light");
  expect(problems).toEqual([]);
});

test("each question about a column keeps its own answer, also when the person is quick", async ({ page }) => {
  const t = en;
  const problems = problemsOf(page);
  await prefer(page, "en", "light");
  await page.goto("/");

  // Nobody can know the order of these dates, or the century of these years.
  const dates = ["04/05/33", "06/07/56", "08/09/99", "10/11/05"];
  const lines = Array.from({ length: 24 }, (_, row) => `N-${row + 101},${dates[row % 4]}`);
  const text = ["Folio,Registered", ...lines, ""].join("\n");
  const chooser = page.waitForEvent("filechooser");
  await page.getByRole("button", { name: t.files.choose }).click();
  await (await chooser).setFiles([{ name: "members.csv", mimeType: "text/csv", buffer: Buffer.from(text) }]);
  await page.getByRole("button", { name: t.files.add(1) }).click();
  const steps = page.getByRole("list", { name: t.steps.label });
  await steps.getByRole("button", { name: /^Registered:/ }).click();
  const panel = page.getByRole("complementary");
  await expect(panel.getByText(t.asks.dateOrder({ type: "dateOrder" }))).toBeVisible();
  await expect(panel.getByText(t.asks.century({ type: "century" }))).toBeVisible();
  await expect(panel.getByRole("button", { name: t.column.confirm })).toHaveCount(0);

  // Three decisions without a pause: all of them stay, and only the question about the order has an answer.
  await panel.getByLabel(t.column.name).fill("Date");
  await page.keyboard.press("Enter");
  await panel.getByRole("button", { name: t.formats.monthFirst }).click();
  await panel.getByLabel(t.column.firstYear).focus();
  await expect(panel.getByText(t.asks.dateOrder({ type: "dateOrder" }))).toHaveCount(0);
  await expect(panel.getByText(t.asks.century({ type: "century" }))).toBeVisible();
  await expect(panel.getByLabel(t.column.name)).toHaveValue("Date");
  await expect(panel.getByLabel(t.column.order)).toContainText(t.formats.monthFirst);
  await expect(steps).toContainText("Date");
  await look(page, "century-en-light");

  // After an undo the question is there again.
  await page.getByRole("button", { name: t.common.undo }).click();
  await expect(panel.getByText(t.asks.dateOrder({ type: "dateOrder" }))).toBeVisible();
  await page.getByRole("button", { name: t.common.redo }).click();
  await expect(panel.getByText(t.asks.dateOrder({ type: "dateOrder" }))).toHaveCount(0);

  await panel.getByLabel(t.column.firstYear).fill("1933");
  await page.keyboard.press("Enter");
  await expect(panel.getByText(t.asks.century({ type: "century" }))).toHaveCount(0);
  await expect(panel.getByLabel(t.column.firstYear)).toHaveValue("1933");
  await expect(steps).toContainText(saved(24));
  expect(problems).toEqual([]);
});
