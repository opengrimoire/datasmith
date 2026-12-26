import { type Locator, type Page, expect, test } from "@playwright/test";
import { en } from "../src/lib/text/en.ts";
import { es } from "../src/lib/text/es.ts";
import { look, prefer } from "./look.ts";
import { file, open, problemsOf } from "./pages.ts";

const texts = { en, es };
type Catalog = (typeof texts)[keyof typeof texts];

/** People in groups. The name of the group stands only in its first row, as in many reports. */
const PEOPLE = file("people.csv", [
  ["Region", "Person", "City", "Amount"],
  ["North", "Ana Mora Paz", "Merida ", "120.50"],
  ["", "Luis Gil", "merida", "80.00"],
  ["", "Eva Sol", "Leon", "95.25"],
  ["South", "Juan Rey Cruz", "Leon", "40.00"],
  ["", "Rosa Luna", "MERIDA", "310.75"],
  ["", "Omar Vega", "Puebla", "12.00"],
]);

/** Adds a step from the list, as a person who writes a part of its name. */
async function addStep(page: Page, t: Catalog, search: string): Promise<Locator> {
  await page.getByRole("button", { name: t.forms.add }).click();
  await page.getByRole("combobox", { name: t.forms.searchSteps }).fill(search);
  await page.keyboard.press("Enter");
  return page.getByRole("complementary");
}

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  test(`a person sees what a step does before it is a decision (${language}, ${theme})`, async ({ page }) => {
    const t = texts[language];
    const name = (screen: string): string => `steps-${screen}-${language}-${theme}`;
    const problems = problemsOf(page);
    // The small windows cover the table with the panel, so the test goes on in a large one.
    const see = async (picture: string): Promise<void> => {
      await look(page, picture);
      await page.setViewportSize({ width: 1440, height: 860 });
    };
    await prefer(page, language, theme);
    await open(page, t.files.choose, PEOPLE);
    await page.getByRole("button", { name: t.files.add(1) }).click();
    const steps = page.getByRole("list", { name: t.steps.label });
    const grid = page.getByRole("grid");
    const header = (column: string): Locator =>
      grid.getByRole("columnheader").filter({ has: page.getByText(column, { exact: true }) });
    const accept = page.getByRole("button", { name: t.forms.accept, exact: true });
    await expect(header("Person")).toBeVisible();

    // The list has a search, and a click on a header chooses the column.
    await page.getByRole("button", { name: t.forms.add }).click();
    await see(name("list"));
    await page.keyboard.press("Escape");
    let panel = await addStep(page, t, t.forms.names.cut);
    await expect(accept).toBeDisabled();
    await header("Person").click();
    await expect(header("Person 2")).toBeVisible();
    await expect(grid).toContainText("Mora Paz");
    await expect(panel.getByRole("list", { name: t.forms.made })).toHaveCount(0);
    await see(name("cut"));
    const last = panel.getByRole("textbox", { name: t.forms.part(2) });
    await last.fill("");
    await expect(accept).toBeDisabled();
    await last.fill("City");
    await expect(panel.getByText(t.problems.name_taken)).toBeVisible();
    expect(problems.splice(0)).toEqual(['/bridge/call/try_step: {"code":"name_taken"}']);
    await last.fill("Family");
    await expect(header("Family")).toBeVisible();
    await accept.click();
    await expect(panel).toHaveCount(0);
    const cut = steps.locator("[data-step]").filter({
      hasText: t.steps.cut("Person", t.common.list(["Person 1", "Family"])),
    });
    await expect(cut).toBeVisible();

    // The step opens again with what it has.
    await cut.click();
    await expect(last).toHaveValue("Family");
    await expect(page.getByRole("button", { name: t.forms.change, exact: true })).toBeDisabled();
    await panel.getByRole("textbox", { name: t.forms.part(1) }).fill("First");
    await page.getByRole("button", { name: t.forms.change, exact: true }).click();
    await expect(panel).toHaveCount(0);
    await expect(header("First")).toBeVisible();

    // The menu of a header knows its column.
    await header("Region").click({ button: "right" });
    await page.getByRole("menuitem", { name: t.forms.add }).click();
    await page.getByRole("combobox", { name: t.forms.searchSteps }).fill(t.forms.names.fill);
    await page.keyboard.press("Enter");
    await expect(panel.getByRole("list", { name: t.forms.changes })).toContainText(t.forms.cells(4));
    await see(name("fill"));
    await panel.getByRole("checkbox", { name: t.forms.onlyTouched }).check();
    await expect(grid).toHaveAttribute("aria-rowcount", "5");
    await accept.click();
    await expect(panel).toHaveCount(0);
    await expect(grid.getByRole("gridcell", { name: "South" })).toHaveCount(3);

    // Extra spaces and capital letters.
    panel = await addStep(page, t, t.forms.names.clean);
    await panel.getByRole("checkbox", { name: "City" }).check();
    await panel.getByRole("combobox", { name: t.forms.case }).click();
    await page.getByRole("option", { name: t.forms.cases.words }).click();
    await expect(panel.getByRole("list", { name: t.forms.changes })).toContainText(t.forms.cells(3));
    await page.setViewportSize({ width: 900, height: 600 });
    await expect(header("City")).toBeInViewport({ ratio: 1 });
    await see(name("clean"));
    await accept.click();
    await expect(panel).toHaveCount(0);

    // A value changes everywhere, and an empty new value means that it is missing.
    panel = await addStep(page, t, t.forms.names.replace);
    await header("City").click();
    await panel.getByRole("textbox", { name: t.forms.pair.from(1), exact: true }).fill("Merida");
    await panel.getByRole("textbox", { name: t.forms.pair.to(1), exact: true }).fill("Progreso");
    await panel.getByRole("textbox", { name: t.forms.pair.from(2), exact: true }).fill("Puebla");
    await expect(panel.getByRole("list", { name: t.forms.changes })).toContainText(t.forms.cells(4));
    await see(name("replace"));
    await accept.click();
    await expect(panel).toHaveCount(0);
    await expect(grid.getByRole("gridcell", { name: "Progreso" })).toHaveCount(3);

    // Escape forgets a step that is not a decision.
    await header("First").click({ button: "right" });
    await page.getByRole("menuitem", { name: t.clean.removeColumn }).click();
    await expect(panel.getByText(t.forms.breaks(1))).toHaveCount(0);
    await see(name("remove"));
    await header("Family").focus();
    await page.keyboard.press("Escape");
    await expect(panel).toHaveCount(0);
    await expect(header("First")).toBeVisible();

    // A step moves with the keyboard and keeps the focus.
    const order = (): Promise<string[]> => steps.locator("[data-step]").allTextContents();
    const before = await order();
    const cleaned = steps.locator("[data-step]").filter({ hasText: t.steps.cleaned.spaces });
    await cleaned.focus();
    await page.keyboard.press("Alt+ArrowUp");
    await expect.poll(order).not.toEqual(before);
    await expect(cleaned).toBeFocused();
    await page.keyboard.press("Control+z");
    await expect.poll(order).toEqual(before);
    await see(name("end"));

    // A step that loses its column says so in its own place, and the way back is one key. Without the step that makes
    // the column, both go.
    const cutText = t.steps.cut("Person", t.common.list(["First", "Family"]));
    const count = await steps.locator("[data-step]").count();
    await addStep(page, t, t.forms.names.copy);
    await header("Family").click();
    await accept.click();
    await expect(panel).toHaveCount(0);
    await expect(steps.locator("[data-step]")).toHaveCount(count + 1);
    await steps.getByRole("button", { name: t.steps.actions(cutText), exact: true }).click();
    await page.getByRole("menuitem", { name: t.steps.turnOff }).click();
    await expect(steps.getByText(t.steps.broken.noColumn)).toBeVisible();
    await see(name("broken"));
    await page.keyboard.press("Control+z");
    await expect(steps.getByText(t.steps.broken.noColumn)).toHaveCount(0);
    await steps.locator("[data-step]").filter({ hasText: cutText }).focus();
    await page.keyboard.press("Delete");
    await expect(steps.locator("[data-step]")).toHaveCount(count - 1);
    await page.keyboard.press("Control+z");
    await expect(steps.locator("[data-step]")).toHaveCount(count + 1);
    expect(problems).toEqual([]);
  });
}

for (const [language, theme] of [
  ["en", "dark"],
  ["es", "light"],
] as const) {
  test(`a person keeps or removes rows by what they have (${language}, ${theme})`, async ({ page }) => {
    const t = texts[language];
    const problems = problemsOf(page);
    const see = async (screen: string): Promise<void> => {
      await look(page, `rows-${screen}-${language}-${theme}`);
      await page.setViewportSize({ width: 1440, height: 860 });
    };
    await prefer(page, language, theme);
    await open(page, t.files.choose, PEOPLE);
    await page.getByRole("button", { name: t.files.add(1) }).click();
    const steps = page.getByRole("list", { name: t.steps.label });
    const grid = page.getByRole("grid");
    const header = (column: string): Locator =>
      grid.getByRole("columnheader").filter({ has: page.getByText(column, { exact: true }) });
    const accept = page.getByRole("button", { name: t.forms.accept, exact: true });
    const panel = page.getByRole("complementary");
    const condition = (place: number): Locator =>
      panel.getByRole("group", { name: t.forms.condition(place), exact: true });
    const value = (place: number, index: number): Locator =>
      condition(place).getByRole("textbox", { name: t.forms.value(index), exact: true });
    await expect(header("Person")).toBeVisible();

    // The value of a cell is enough to start.
    await grid.getByRole("gridcell", { name: "Puebla" }).click({ button: "right" });
    await see("menu");
    await grid.getByRole("gridcell", { name: "Puebla" }).click({ button: "right" });
    await page.getByRole("menuitem", { name: t.clean.removeValue }).click();
    await expect(value(1, 1)).toHaveValue("Puebla");
    await expect(panel.getByText(t.forms.goes(1))).toBeVisible();
    await value(1, 2).fill("Leon");
    await expect(panel.getByText(t.forms.goes(3))).toBeVisible();
    await expect(grid.getByText(t.table.goes.removed)).toHaveCount(3);
    await see("values");

    // A second condition, on numbers. A text that is no number shows an example and cannot be accepted.
    await panel.getByRole("button", { name: t.forms.addCondition }).click();
    await expect(accept).toBeDisabled();
    await header("Amount").click();
    await condition(2).getByRole("combobox", { name: t.forms.test }).click();
    await page.getByRole("option", { name: t.tests.atLeast }).click();
    await value(2, 1).fill("forty");
    await value(2, 1).blur();
    await expect(condition(2)).toContainText(t.forms.writeLike("").trim());
    await expect(accept).toBeDisabled();
    await see("wrong");
    await value(2, 1).fill("40");
    await expect(condition(2)).not.toContainText(t.forms.writeLike("").trim());
    await expect(panel.getByText(t.forms.goes(2))).toBeVisible();
    await panel.getByRole("checkbox", { name: t.forms.onlyGoing }).check();
    await expect(grid).toHaveAttribute("aria-rowcount", "3");
    await see("two");
    await accept.click();
    await expect(panel).toHaveCount(0);
    await expect(grid).toHaveAttribute("aria-rowcount", "5");

    // The step says what it does, and opens again with its values.
    const amount = `Amount ${t.tests.atLeast} 40.00`;
    const city = `City ${t.tests.oneOf} ${t.common.either([t.common.quoted("Puebla"), t.common.quoted("Leon")])}`;
    const step = steps.locator("[data-step]").filter({
      hasText: t.steps.filter(false, t.common.list([city, amount])),
    });
    await expect(step).toBeVisible();
    await see("end");
    await step.click();
    await expect(value(2, 1)).toHaveValue("40.00");
    await condition(1)
      .getByRole("button", { name: t.forms.dropCondition(1) })
      .click();
    await panel.getByRole("combobox", { name: t.forms.rows }).click();
    await page.getByRole("option", { name: t.forms.keeps.keep }).click();
    await expect(panel.getByText(t.forms.goes(1))).toBeVisible();
    await page.getByRole("button", { name: t.forms.change, exact: true }).click();
    await expect(grid).toHaveAttribute("aria-rowcount", "6");

    // A cell without a value has its own words.
    await grid.getByRole("gridcell", { name: "–" }).first().click({ button: "right" });
    await page.getByRole("menuitem", { name: t.clean.keepMissing }).click();
    await expect(panel.getByText(t.forms.goes(2))).toBeVisible();
    await accept.click();
    await expect(grid).toHaveAttribute("aria-rowcount", "4");
    expect(problems).toEqual([]);
  });
}

/** Orders of some customers. One row is there twice, and Rosa has two rows of the same last day. */
const ORDERS = file("orders.csv", [
  ["Order", "Customer", "Day", "Amount"],
  ["A-1", "Ana Mora", "2026-03-02", "120.50"],
  ["A-2", "Luis Gil", "2026-03-05", "80.00"],
  ["A-1", "Ana Mora", "2026-03-02", "120.50"],
  ["A-3", "Ana Mora", "2026-04-21", "95.25"],
  ["A-4", "Rosa Luna", "2026-04-17", "40.00"],
  ["A-5", "Rosa Luna", "2026-04-17", "310.75"],
  ["A-6", "Luis Gil", "2026-05-30", "12.00"],
]);

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  test(`a person removes rows that say the same (${language}, ${theme})`, async ({ page }) => {
    const t = texts[language];
    const problems = problemsOf(page);
    const see = async (screen: string): Promise<void> => {
      await look(page, `same-${screen}-${language}-${theme}`);
      await page.setViewportSize({ width: 1440, height: 860 });
    };
    await prefer(page, language, theme);
    await open(page, t.files.choose, ORDERS);
    await page.getByRole("button", { name: t.files.add(1) }).click();
    const steps = page.getByRole("list", { name: t.steps.label });
    const grid = page.getByRole("grid");
    const panel = page.getByRole("complementary");
    const header = (column: string): Locator =>
      grid.getByRole("columnheader").filter({ has: page.getByText(column, { exact: true }) });
    const choose = async (label: string, option: string): Promise<void> => {
      await panel.getByRole("combobox", { name: label }).click();
      await page.getByRole("option", { name: option }).click();
    };
    await expect(header("Day")).toBeVisible();

    // Equal rows need no choice.
    await addStep(page, t, t.forms.names.duplicates);
    await expect(panel.getByText(t.forms.goes(1))).toBeVisible();
    await see("equal");
    await page.getByRole("button", { name: t.forms.accept, exact: true }).click();
    await expect(grid).toHaveAttribute("aria-rowcount", "7");

    // The latest row of each customer. Two rows of one day are not clear, so they wait.
    await addStep(page, t, t.forms.names.duplicates);
    await header("Customer").click();
    await expect(panel.getByRole("checkbox", { name: "Customer" })).toBeChecked();
    await choose(t.forms.stays, t.forms.keepsOne.largest);
    await expect(panel.getByRole("combobox", { name: t.forms.by })).toContainText("Day");
    await expect(panel.getByText(t.forms.ties(2))).toBeVisible();
    await expect(panel.getByText(t.forms.goes(2))).toBeVisible();
    await expect(grid.getByText(t.table.goes.setAside)).toHaveCount(2);
    await see("latest");
    await page.getByRole("button", { name: t.forms.accept, exact: true }).click();
    await expect(grid).toHaveAttribute("aria-rowcount", "3");
    const step = steps
      .getByRole("listitem")
      .filter({ hasText: t.steps.duplicates.latest("Customer", "Day") });
    await step.getByTitle(t.steps.setAside).click();
    await expect(grid).toHaveAttribute("aria-rowcount", "3");
    await expect(page.getByText(t.steps.ties)).toBeVisible();
    await expect(grid.getByRole("gridcell", { name: "A-5" })).toBeVisible();
    await see("ties");
    expect(problems).toEqual([]);
  });
}

/** The orders of another month, with one more column. */
const JUNE = file("june.csv", [
  ["Order", "Customer", "Day", "Amount", "Paid"],
  ["B-1", "Ana Mora", "2026-06-02", "20.00", "yes"],
  ["B-2", "Luis Gil", "2026-06-03", "15.50", "no"],
  ["B-3", "Rosa Luna", "2026-06-19", "7.25", "yes"],
]);

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  test(`a person puts two tables together (${language}, ${theme})`, async ({ page }) => {
    const t = texts[language];
    const problems = problemsOf(page);
    const see = async (screen: string): Promise<void> => {
      await look(page, `unite-${screen}-${language}-${theme}`);
      await page.setViewportSize({ width: 1440, height: 860 });
    };
    await prefer(page, language, theme);
    await open(page, t.files.choose, ORDERS, JUNE);
    const grid = page.getByRole("grid");
    const panel = page.getByRole("complementary");
    const tab = (name: string): Locator => page.getByRole("button", { name, exact: true });
    await page.getByRole("button", { name: t.files.add(1) }).click();
    await expect(page.getByText(t.files.similar("orders", 4))).toBeVisible();
    await page.getByRole("button", { name: t.files.add(1) }).click();

    // A step of the other table that does not come with its rows is named.
    await tab("june").click();
    await expect(grid).toHaveAttribute("aria-rowcount", "4");
    await addStep(page, t, t.forms.names.copy);
    await grid.getByRole("columnheader").filter({ hasText: "Paid" }).click();
    await page.getByRole("button", { name: t.forms.accept, exact: true }).click();
    await expect(panel).toHaveCount(0);

    await tab("orders").click();
    await addStep(page, t, t.forms.names.unite);
    await expect(panel.getByText(t.unite.newColumns("june", "Paid"))).toBeVisible();
    await expect(panel.getByText(t.unite.lost("june", 1))).toBeVisible();
    await expect(panel.getByRole("listitem")).toContainText("Paid");
    await see("choice");
    await page.keyboard.press("Escape");
    await expect(panel).toHaveCount(0);
    await addStep(page, t, t.forms.names.unite);
    await panel.getByRole("button", { name: t.unite.accept }).click();
    await expect(panel).toHaveCount(0);
    await expect(grid).toHaveAttribute("aria-rowcount", "11");
    await expect(tab("june")).toHaveCount(0);
    await expect(grid.getByRole("columnheader").filter({ hasText: "Paid" })).toBeVisible();
    await see("done");
    await page.keyboard.press("Control+z");
    await expect(tab("june")).toBeVisible();
    await expect(grid).toHaveAttribute("aria-rowcount", "8");
    expect(problems).toEqual([]);
  });
}

/** The customers of the orders. One is there twice, and one has no row. */
const CUSTOMERS = file("customers.csv", [
  ["Customer", "City", "Since"],
  ["Ana Mora", "Lima", "2019"],
  ["Luis Gil", "Cusco", "2021"],
  ["Ana Mora", "Quito", "2024"],
  ["Olga Paz", "Lima", "2022"],
]);

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  test(`a person brings columns of another table (${language}, ${theme})`, async ({ page }) => {
    const t = texts[language];
    const problems = problemsOf(page);
    const see = async (screen: string): Promise<void> => {
      await look(page, `lookup-${screen}-${language}-${theme}`);
      await page.setViewportSize({ width: 1440, height: 860 });
    };
    await prefer(page, language, theme);
    await open(page, t.files.choose, ORDERS, CUSTOMERS);
    const grid = page.getByRole("grid");
    const panel = page.getByRole("complementary");
    const steps = page.getByRole("navigation");
    const tab = (name: string): Locator => page.getByRole("button", { name, exact: true });
    const accept = page.getByRole("button", { name: t.forms.accept, exact: true });
    await page.getByRole("button", { name: t.files.add(1) }).click();
    await page.getByRole("button", { name: t.files.add(1) }).click();
    await expect(grid).toHaveAttribute("aria-rowcount", "5");
    await tab("orders").click();
    await expect(grid).toHaveAttribute("aria-rowcount", "8");

    // The column with the same name is already chosen. A row that is there twice stops the step.
    await addStep(page, t, t.forms.names.lookup);
    await expect(panel.getByRole("combobox", { name: t.lookup.there("customers") })).toContainText(
      "Customer",
    );
    await expect(accept).toBeDisabled();
    await panel.getByRole("checkbox", { name: "City" }).click();
    await expect(panel.getByText(t.lookup.repeated("customers", 2))).toBeVisible();
    await expect(accept).toBeDisabled();
    await see("repeated");
    await panel.getByRole("button", { name: t.lookup.chooseOne }).click();
    await expect(grid).toHaveAttribute("aria-rowcount", "5");
    await expect(panel.getByText(t.forms.goes(1))).toBeVisible();
    await accept.click();
    await expect(grid).toHaveAttribute("aria-rowcount", "4");

    await tab("orders").click();
    await addStep(page, t, t.forms.names.lookup);
    await panel.getByRole("checkbox", { name: "City" }).click();
    await panel.getByRole("checkbox", { name: "Since" }).click();
    await expect(panel.getByRole("checkbox", { name: t.lookup.onlyAlone })).toBeVisible();
    await expect(grid.getByRole("gridcell", { name: "Cusco" }).first()).toBeVisible();
    await see("form");
    await panel.getByRole("checkbox", { name: t.lookup.onlyAlone }).click();
    await expect(grid.getByRole("gridcell", { name: "Cusco" })).toHaveCount(0);
    await accept.click();
    await expect(panel).toHaveCount(0);
    await expect(grid.getByRole("columnheader").filter({ hasText: "City" })).toBeVisible();

    // The step says how many rows found nothing, and shows them.
    const step = steps
      .getByRole("listitem")
      .filter({ hasText: t.steps.lookup(t.common.list(["City", "Since"]), "customers") });
    await expect(step).toBeVisible();
    await step.getByRole("button", { name: t.lookup.alone(2) }).click();
    await expect(grid.getByRole("gridcell", { name: "Lima" })).toHaveCount(0);
    await see("alone");
    expect(problems).toEqual([]);
  });
}

/** A column for each month, as in a report. No product has a value in the last one. */
const MONTHS = file("months.csv", [
  ["Product", "Kind", "January", "February", "March", "April"],
  ["Salt", "Food", "1.50", "2.00", "3.10", ""],
  ["Bread", "Food", "4.00", "", "5.25", ""],
  ["Honey", "Food", "", "", "", ""],
  ["Soap", "Home", "7.00", "8.00", "9.00", ""],
]);

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  test(`a person turns columns into rows (${language}, ${theme})`, async ({ page }) => {
    const t = texts[language];
    const problems = problemsOf(page);
    const see = async (screen: string): Promise<void> => {
      await look(page, `rows-${screen}-${language}-${theme}`);
      await page.setViewportSize({ width: 1440, height: 860 });
    };
    await prefer(page, language, theme);
    await open(page, t.files.choose, MONTHS);
    await page.getByRole("button", { name: t.files.add(1) }).click();
    const grid = page.getByRole("grid");
    const panel = page.getByRole("complementary");
    const steps = page.getByRole("navigation");
    const header = (column: string): Locator => grid.getByRole("columnheader").filter({ hasText: column });
    const accept = page.getByRole("button", { name: t.forms.accept, exact: true });
    await expect(grid).toHaveAttribute("aria-rowcount", "5");

    // A column that is rows now is not in the table any more, but the form still has it.
    await addStep(page, t, t.forms.names.unpivot);
    await expect(accept).toBeDisabled();
    await header("January").click();
    await expect(header("January")).toHaveCount(0);
    for (const month of ["February", "March", "April"]) {
      await panel.getByRole("checkbox", { name: month }).click();
      await expect(header(month)).toHaveCount(0);
    }
    await expect(grid).toHaveAttribute("aria-rowcount", "17");
    await expect(panel.getByText(t.forms.becomes(4, 16))).toBeVisible();
    await panel.getByRole("textbox", { name: t.unpivot.label }).fill("Month");
    await panel.getByRole("textbox", { name: t.unpivot.value }).fill("Sales");
    await panel.getByRole("checkbox", { name: t.unpivot.leaveOut }).click();
    await expect(panel.getByText(t.forms.becomes(4, 8))).toBeVisible();
    await expect(panel.getByText(t.unpivot.gone(1))).toBeVisible();
    await expect(header("Sales")).toBeVisible();
    await expect(grid).toHaveAttribute("aria-rowcount", "9");
    await see("form");
    await accept.click();
    await expect(panel).toHaveCount(0);
    await expect(grid).toHaveAttribute("aria-rowcount", "9");
    await expect(steps.getByText(t.steps.newRows)).toBeVisible();
    await see("done");

    // The rows before the step are still there, with a column for each month.
    const text = t.steps.unpivot(4, "Month", "Sales");
    await steps
      .getByRole("listitem")
      .filter({ hasText: text })
      .getByRole("button", { name: /1/ })
      .last()
      .click();
    await expect(grid.getByRole("gridcell", { name: "Honey" })).toBeVisible();
    await expect(header("January")).toBeVisible();
    await see("gone");
    expect(problems).toEqual([]);
  });
}

const SALES = file("sales.csv", [
  ["Order", "Region", "Day", "Amount"],
  ["A-01", "North", "2026-01-05", "10.50"],
  ["A-02", "South", "2026-01-06", "20.00"],
  ["A-03", "North", "2026-02-07", "5.25"],
  ["A-04", "", "2026-02-08", "7.00"],
  ["A-05", "South", "2026-03-09", "1.00"],
  ["A-06", "North", "2026-03-10", "4.25"],
  ["A-07", "South", "2026-03-11", "3.00"],
]);

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  test(`a person gets one row for each group (${language}, ${theme})`, async ({ page }) => {
    const t = texts[language];
    const problems = problemsOf(page);
    const see = async (screen: string): Promise<void> => {
      await look(page, `groups-${screen}-${language}-${theme}`);
      await page.setViewportSize({ width: 1440, height: 860 });
    };
    await prefer(page, language, theme);
    await open(page, t.files.choose, SALES);
    await page.getByRole("button", { name: t.files.add(1) }).click();
    const grid = page.getByRole("grid");
    const panel = page.getByRole("complementary");
    const steps = page.getByRole("navigation");
    const header = (column: string): Locator => grid.getByRole("columnheader").filter({ hasText: column });
    const accept = page.getByRole("button", { name: t.forms.accept, exact: true });
    const list = (label: string): Locator => panel.getByRole("combobox", { name: new RegExp(`^${label} `) });
    const choose = async (label: string, option: string): Promise<void> => {
      await list(label).click();
      await page.getByRole("option", { name: option, exact: true }).click();
    };
    await expect(grid).toHaveAttribute("aria-rowcount", "8");

    await addStep(page, t, t.forms.names.group);
    await expect(accept).toBeDisabled();
    await header("Region").click();
    // Rows without a region are one group.
    await expect(panel.getByText(t.forms.becomes(7, 3))).toBeVisible();
    await expect(header(t.group.start.rows)).toBeVisible();
    // The table has one column with numbers, so the sum is about it.
    await panel.getByRole("button", { name: t.group.add }).click();
    await expect(header(t.group.start.sum("Amount"))).toBeVisible();
    await panel.getByRole("button", { name: t.group.add }).click();
    await choose(t.group.whatAt(3), t.group.summaries.largest);
    await choose(t.group.ofAt(3), "Day");
    await expect(list(t.group.whatAt(3))).toContainText(t.group.days.largest);
    await expect(grid).toHaveAttribute("aria-rowcount", "4");
    await expect(header(t.group.start.latest("Day"))).toBeVisible();
    await expect(grid.getByRole("gridcell", { name: "2026-03-11" })).toBeVisible();
    await see("form");
    await accept.click();
    await expect(panel).toHaveCount(0);
    await expect(grid).toHaveAttribute("aria-rowcount", "4");
    await expect(grid.getByRole("gridcell", { name: "24.00" })).toBeVisible();
    await expect(steps.getByText(t.steps.joined)).toBeVisible();
    await see("done");
    expect(problems).toEqual([]);
  });
}

/** One row for each product and month. One month is there twice, and one row has no month. */
const BY_MONTH = file("by_month.csv", [
  ["Product", "Month", "Sales"],
  ["Pan", "January", "120.50"],
  ["Pan", "February", "80.00"],
  ["Leche", "January", "95.25"],
  ["Leche", "February", "40.00"],
  ["Leche", "February", "2.00"],
  ["Queso", "March", "12.00"],
  ["Queso", "", "7.00"],
]);

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  test(`the values of a column become columns (${language}, ${theme})`, async ({ page }) => {
    const t = texts[language];
    const problems = problemsOf(page);
    const see = async (screen: string): Promise<void> => {
      await look(page, `pivot-${screen}-${language}-${theme}`);
      await page.setViewportSize({ width: 1440, height: 860 });
    };
    await prefer(page, language, theme);
    await open(page, t.files.choose, BY_MONTH);
    await page.getByRole("button", { name: t.files.add(1) }).click();
    const grid = page.getByRole("grid");
    const panel = page.getByRole("complementary");
    const steps = page.getByRole("navigation");
    const header = (column: string): Locator => grid.getByRole("columnheader").filter({ hasText: column });
    const cell = (text: string): Locator => grid.getByRole("gridcell", { name: text, exact: true });
    const accept = page.getByRole("button", { name: t.forms.accept, exact: true });
    await expect(grid).toHaveAttribute("aria-rowcount", "8");

    await addStep(page, t, t.forms.names.pivot);
    await expect(accept).toBeDisabled();
    await header("Month").click();
    // Each month has a name, and two rows fill the same cell.
    await expect(panel.getByRole("textbox", { name: t.pivot.nameOf("March") })).toHaveValue("March");
    await expect(panel.getByRole("alert")).toHaveText(t.pivot.shared(2));
    await expect(accept).toBeDisabled();
    // The person decides beside the rows that the step has now.
    await expect(grid).toHaveAttribute("aria-rowcount", "8");
    await expect(cell("120.50")).toBeVisible();
    await see("question");
    await panel.getByRole("combobox", { name: new RegExp(`^${t.pivot.several} `) }).click();
    await page.getByRole("option", { name: t.group.summaries.sum, exact: true }).click();
    await expect(cell("42.00")).toBeVisible();
    await expect(grid).toHaveAttribute("aria-rowcount", "4");
    await expect(panel.getByText(t.forms.becomes(7, 3))).toBeVisible();
    await expect(panel.getByText(t.group.partial(1))).toBeVisible();

    // A month without a column is a row that waits.
    const march = panel.getByRole("checkbox", { name: "March" });
    await march.uncheck();
    await expect(panel.getByText(t.group.partial(2))).toBeVisible();
    await expect(header("March")).toHaveCount(0);
    await march.check();
    await panel.getByRole("textbox", { name: t.pivot.nameOf("March") }).fill("Marzo");
    await expect(header("Marzo")).toBeVisible();
    await expect(cell("12.00")).toBeVisible();
    await see("form");
    await accept.click();
    await expect(panel).toHaveCount(0);
    await expect(grid).toHaveAttribute("aria-rowcount", "4");
    await expect(cell("42.00")).toBeVisible();

    // The step says how many rows wait, and a click shows them.
    const step = steps.getByRole("listitem").filter({ hasText: t.steps.pivot("Month", "Sales") });
    await step.getByRole("button", { name: "\u22121" }).click();
    await expect(cell("7.00")).toBeVisible();
    await see("waiting");
    await step.locator("[data-step]").click();
    await expect(panel.getByRole("textbox", { name: t.pivot.nameOf("March") })).toHaveValue("Marzo");
    // The table can ask for the rows before the app knows that the step cannot give them.
    expect(problems.filter((problem) => !/table_page.*"several"/.test(problem))).toEqual([]);
  });
}

/** One city and one person, written in several ways. */
const SPELLINGS = file("visits.csv", [
  ["Visit", "City", "Person"],
  ["1", "Monterrey", "Ana Mora"],
  ["2", "monterrey", "Ana Mora"],
  ["3", "Monterey", "Mora Ana"],
  ["4", "Monterrey", "Luis Gil"],
  ["5", "MÉRIDA", "Luis Gil"],
  ["6", "Mérida", "Eva  Sol"],
  ["7", "Mérida", "Eva Sol"],
  ["8", "León", "Eva Sol"],
  ["9", "Leon", "Rosa Luna"],
  ["10", "León", "Omar Vega"],
]);

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  test(`similar spellings become one, group by group (${language}, ${theme})`, async ({ page }) => {
    const t = texts[language];
    const problems = problemsOf(page);
    const see = async (screen: string): Promise<void> => {
      await look(page, `spellings-${screen}-${language}-${theme}`);
      await page.setViewportSize({ width: 1440, height: 860 });
    };
    await prefer(page, language, theme);
    await open(page, t.files.choose, SPELLINGS);
    await page.getByRole("button", { name: t.files.add(1) }).click();
    const grid = page.getByRole("grid");
    const panel = page.getByRole("complementary");
    const cell = (text: string): Locator => grid.getByRole("gridcell", { name: text, exact: true });
    const header = (column: string): Locator => grid.getByRole("columnheader").filter({ hasText: column });
    const box = (text: string): Locator =>
      panel.getByRole("checkbox", { name: new RegExp(`^${text} \\d+$`) });
    const accept = page.getByRole("button", { name: t.forms.accept, exact: true });
    await expect(grid).toHaveAttribute("aria-rowcount", "11");

    await addStep(page, t, t.forms.names.spellings);
    await header("City").click();
    await expect(box("Monterrey")).not.toBeChecked();
    await expect(box("Monterey")).not.toBeChecked();
    await expect(accept).toBeDisabled();
    await see("groups");
    // The groups with the same letters go together. The one with another letter needs its own look.
    await panel.getByRole("button", { name: t.spellings.joinSure(2) }).click();
    await expect(cell("Leon")).toHaveCount(0);
    await expect(box("Mérida")).toBeChecked();
    await expect(box("Monterey")).not.toBeChecked();
    await box("Monterrey").click();
    await box("Monterey").click();
    await expect(box("Monterrey")).not.toBeChecked();
    await expect(box("monterrey")).toBeChecked();
    await expect(cell("Monterey")).toHaveCount(1);
    await panel.getByRole("button", { name: t.spellings.use("MÉRIDA") }).click();
    // A cell that changes shows its old value too.
    await expect(grid.getByRole("gridcell").filter({ hasText: /MÉRIDA/ })).toHaveCount(3);
    await see("joined");
    await accept.click();
    await expect(panel).toHaveCount(0);
    await expect(cell("MÉRIDA")).toHaveCount(3);
    await expect(cell("Mérida")).toHaveCount(0);
    await expect(grid).toHaveAttribute("aria-rowcount", "11");

    // The other column has spaces that nobody sees and words in another order.
    await addStep(page, t, t.forms.names.spellings);
    await header("City").click();
    await expect(box("Monterrey")).not.toBeChecked();
    await expect(box("Mérida")).toHaveCount(0);
    await header("Person").click();
    await expect(box("Mora Ana")).toBeVisible();
    await expect(box("Monterrey")).toHaveCount(0);
    await header("Visit").click();
    await expect(box("Mora Ana")).toBeVisible();
    await see("order");
    expect(problems).toEqual([]);
  });
}

const BOXES = file("boxes.csv", [
  ["Order", "Unit price", "Pieces", "Boxes"],
  ["A-1", "120.50", "3", "1"],
  ["A-2", "80.00", "12", "4"],
  ["A-3", "95.25", "7", "0"],
  ["A-4", "40.00", "10", "5"],
  ["A-5", "310.75", "2", "1"],
]);

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  test(`a formula shows its result and the place of a mistake (${language}, ${theme})`, async ({ page }) => {
    const t = texts[language];
    const problems = problemsOf(page);
    const see = async (screen: string): Promise<void> => {
      await look(page, `formula-${screen}-${language}-${theme}`);
      await page.setViewportSize({ width: 1440, height: 860 });
    };
    /** Takes out the answers about mistakes, which the test wants. */
    const mistakes = (): number => {
      const others = problems.filter((problem) => !problem.includes("formula"));
      const count = problems.length - others.length;
      problems.splice(0, problems.length, ...others);
      return count;
    };
    await prefer(page, language, theme);
    await open(page, t.files.choose, BOXES);
    await page.getByRole("button", { name: t.files.add(1) }).click();
    const grid = page.getByRole("grid");
    const panel = page.getByRole("complementary");
    const cell = (text: string): Locator => grid.getByRole("gridcell", { name: text, exact: true });
    const header = (column: string): Locator => grid.getByRole("columnheader").filter({ hasText: column });
    const formula = panel.getByRole("textbox", { name: t.formula.label });
    const name = panel.getByRole("textbox", { name: t.forms.newName });
    const mark = panel.locator("[data-mark]");
    const accept = page.getByRole("button", { name: t.forms.accept, exact: true });
    await expect(grid).toHaveAttribute("aria-rowcount", "6");

    await addStep(page, t, t.forms.names.formula);
    await expect(formula).toBeFocused();
    await expect(accept).toBeDisabled();
    await expect(name).toHaveValue(t.formula.start);
    await see("empty");

    // A click on a header writes the column, and the person goes on where they were.
    await header("Unit price").click();
    await expect(formula).toHaveValue("[Unit price]");
    await expect(formula).toBeFocused();
    await page.keyboard.type(" * pie");
    await expect(panel.getByRole("option")).toHaveCount(1);
    await page.keyboard.press("Enter");
    await expect(formula).toHaveValue("[Unit price] * [Pieces]");
    await expect(cell("361.50")).toBeVisible();
    await expect(header(t.formula.start)).toHaveCount(1);
    await expect(accept).toBeEnabled();
    await see("result");

    // While there is a mistake, the last result stays, but nobody can use it.
    await page.keyboard.type(" * Boxs + 1");
    await expect(mark).toHaveText("Boxs");
    await expect(panel.getByText(t.formula.faults.unknownColumn(t.common.quoted("Boxs")))).toBeVisible();
    await expect(accept).toBeDisabled();
    await expect(cell("361.50")).toBeVisible();
    await see("mistake");
    await formula.press("Enter");
    await expect(panel).toHaveCount(1);

    // A row without a result is counted before the step is a decision.
    await formula.fill("[Pieces] / [Boxes]");
    await expect(panel.getByText(t.formula.aside(1))).toBeVisible();
    await expect(mark).toHaveCount(0);
    await see("aside");
    const word = language === "en" ? "IF" : "SI";
    await formula.fill(`${word}(Boxes = 0, 0, Pieces / Boxes`);
    await expect(panel.getByText(t.formula.faults.open)).toBeVisible();
    await expect(accept).toBeDisabled();
    await formula.press("End");
    await page.keyboard.type(")");
    await expect(accept).toBeEnabled();
    await expect(panel.getByText(t.formula.aside(1))).toHaveCount(0);
    await name.fill("");
    await expect(accept).toBeDisabled();
    await name.fill("Each");
    await accept.click();
    await expect(panel).toHaveCount(0);
    await expect(header("Each")).toHaveCount(1);
    await expect(grid).toHaveAttribute("aria-rowcount", "6");
    expect(mistakes()).toBeGreaterThan(0);

    // The step opens with the same words.
    await page.getByRole("button", { name: t.steps.formula("Each"), exact: true }).click();
    await page.getByRole("complementary").waitFor();
    await expect(formula).toHaveValue(`${word}([Boxes] = 0, 0, [Pieces] / [Boxes])`);
    await expect(name).toHaveValue("Each");
    mistakes();
    expect(problems).toEqual([]);
  });
}

const VISITS = file("orders.csv", [
  ["Order", "City", "Amount"],
  ["A-101", "Lima", "120.50"],
  ["A-102", "Cusco", "80.00"],
  ["A-103", "Limma", "95.25"],
  ["B7", "Cusco", "9000.00"],
  ["A-105", "Lima", "310.75"],
  ["A-106", "Cusco", "44.10"],
]);
const PLACES = file("cities.csv", [
  ["City", "People"],
  ["Lima", "10092000"],
  ["Cusco", "428450"],
  ["Tacna", "286240"],
]);

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  test(`a rule says which rows do not pass, and can stop a run (${language}, ${theme})`, async ({ page }) => {
    const t = texts[language];
    const problems = problemsOf(page);
    const see = async (screen: string): Promise<void> => {
      await look(page, `rule-${screen}-${language}-${theme}`);
      await page.setViewportSize({ width: 1440, height: 860 });
    };
    await prefer(page, language, theme);
    await open(page, t.files.choose, VISITS, PLACES);
    const grid = page.getByRole("grid");
    const panel = page.getByRole("complementary");
    const header = (column: string): Locator => grid.getByRole("columnheader").filter({ hasText: column });
    const accept = page.getByRole("button", { name: t.forms.accept, exact: true });
    const choose = async (label: string, option: string): Promise<void> => {
      await panel.getByRole("combobox", { name: new RegExp(`^${label} `, "u") }).click();
      await page.getByRole("option", { name: option, exact: true }).click();
    };
    const fails = panel.getByText(t.rules.fails(1), { exact: true });
    await page.getByRole("button", { name: t.files.add(1) }).click();
    await page.getByRole("button", { name: t.files.add(1) }).click();
    await expect(grid).toHaveAttribute("aria-rowcount", "4");
    await page.getByRole("button", { name: "orders", exact: true }).click();
    await expect(grid).toHaveAttribute("aria-rowcount", "7");

    // Limits. The value that is too high becomes empty, and the row stays.
    await addStep(page, t, t.forms.names.rule);
    await header("Amount").click();
    await expect(panel.getByText(t.rules.allPass)).toBeVisible();
    await choose(t.rules.what, t.rules.kinds.range);
    await expect(accept).toBeDisabled();
    await panel.getByRole("textbox", { name: t.rules.most }).fill("1000");
    await expect(fails).toBeVisible();
    await see("range");
    await choose(t.rules.otherwise, t.column.misfitChoices.empty);
    await expect(grid.locator("del")).toHaveText("9,000.00");
    await expect(accept).toBeEnabled();
    await accept.click();
    await expect(panel).toHaveCount(0);
    await expect(grid).toHaveAttribute("aria-rowcount", "7");
    const range = t.rules.texts.range("Amount", null, "1,000.00");
    await expect(page.getByRole("button", { name: range, exact: true })).toBeVisible();

    // Another table. The app starts with the column that has the same name.
    await addStep(page, t, t.forms.names.rule);
    await header("City").click();
    await choose(t.rules.what, t.rules.kinds.exists);
    await expect(fails).toBeVisible();
    await expect(panel.getByRole("combobox", { name: t.lookup.there("cities") })).toContainText("City");
    await see("exists");
    await panel.getByRole("checkbox", { name: t.rules.onlyFailing }).click();
    await expect(grid).toHaveAttribute("aria-rowcount", "2");
    await expect(grid.getByRole("gridcell", { name: "Limma" })).toBeVisible();

    // A list starts from the values of the column.
    await choose(t.rules.what, t.rules.kinds.list);
    await panel.getByRole("button", { name: t.rules.takeValues(3) }).click();
    await expect(panel.getByText(t.rules.allPass)).toBeVisible();
    await panel.getByRole("button", { name: t.forms.dropPair(3), exact: true }).click();
    await expect(panel.getByText(t.rules.allPass)).toHaveCount(0);
    await see("list");

    // The way to write an order comes from the column. This rule stops the run.
    await header("Order").click();
    await choose(t.rules.what, t.rules.kinds.like);
    await panel.getByRole("checkbox", { name: "A-101" }).click();
    await expect(fails).toBeVisible();
    await choose(t.rules.otherwise, t.column.misfitChoices.stop);
    await expect(fails).toBeVisible();
    await see("like");
    await expect(accept).toBeEnabled();
    await accept.click();
    await expect(panel).toHaveCount(0);
    const like = t.rules.texts.like("Order");
    await page.getByRole("tab", { name: t.project.run }).click();
    const save = page.getByRole("button", { name: t.run.save, exact: true });
    await save.click();
    await expect(page.getByText(t.rules.stopped("orders", 1, like))).toBeVisible();
    await see("stopped");
    await page.getByRole("button", { name: t.run.seeRows }).click();
    await expect(grid).toHaveAttribute("aria-rowcount", "2");
    await expect(grid.getByRole("gridcell", { name: "B7" })).toBeVisible();

    // The person changes what happens, and the next run saves.
    await page.getByRole("button", { name: like, exact: true }).click();
    await expect(panel.getByRole("checkbox", { name: "A-101" })).toBeChecked();
    await choose(t.rules.otherwise, t.column.misfitChoices.setAside);
    const change = page.getByRole("button", { name: t.forms.change, exact: true });
    await expect(change).toBeEnabled();
    await change.click();
    await expect(panel).toHaveCount(0);
    await page.getByRole("tab", { name: t.project.run }).click();
    await save.click();
    await expect(page.getByText(t.run.outcomes.saved, { exact: true })).toHaveCount(1);
    await expect(page.getByRole("main")).toContainText(t.run.counts.setAside(1));
    expect(problems).toEqual([]);
  });
}

/** A table with something to clean of several kinds. */
const UNTIDY = file("clients.csv", [
  ["Client", "City", "Notes", "Amount"],
  ["Ana Mora", "Monterrey", "", "120"],
  ["Luis Gil", "monterrey", "", "80"],
  ["Eva  Sol", "Monterrey", "", "95"],
  ["Omar Vega", "Merida", "", "40"],
  ["Rosa Luna", "MERIDA", "", "310"],
  ["Juan Rey", "Merida", "", "12"],
  ["Sara Paz", "Puebla", "", "55"],
  ["Sara Paz", "Puebla", "", "55"],
]);

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  const t = texts[language];

  test(`suggestions open a form and never apply themselves (${language}, ${theme})`, async ({ page }) => {
    const problems = problemsOf(page);
    const see = async (screen: string): Promise<void> => {
      await look(page, `suggestions-${screen}-${language}-${theme}`);
      await page.setViewportSize({ width: 1440, height: 900 });
    };
    await prefer(page, language, theme);
    await open(page, t.files.choose, UNTIDY);
    await page.getByRole("button", { name: t.files.add(1) }).click();
    const grid = page.getByRole("grid");
    const panel = page.getByRole("complementary");
    const list = page.getByRole("list", { name: t.suggestions.label });
    const suggestion = (text: string): Locator => list.getByRole("button", { name: text, exact: true });
    const accept = panel.getByRole("button", { name: t.forms.accept, exact: true });
    await expect(grid).toHaveAttribute("aria-rowcount", "9");

    const spaces = t.suggestions.spaces(1);
    const empty = t.suggestions.emptyOne("Notes");
    const names = t.suggestions.spellings(2, "City");
    const copies = t.suggestions.copies(1);
    await expect(list.getByRole("listitem")).toHaveCount(4);
    for (const text of [spaces, empty, names, copies]) await expect(suggestion(text)).toBeVisible();
    await see("list");

    // The groups that the sentence counted are already in the step, and the table shows them.
    await suggestion(names).click();
    await expect(grid.locator("del")).toHaveCount(2);
    await see("spellings");
    await expect(accept).toBeEnabled();
    await accept.click();
    await expect(panel).toHaveCount(0);
    await expect(suggestion(copies)).toBeVisible();
    await expect(suggestion(names)).toHaveCount(0);

    await suggestion(copies).click();
    await expect(accept).toBeEnabled();
    await see("copies");
    await accept.click();
    await expect(panel).toHaveCount(0);
    await expect(grid).toHaveAttribute("aria-rowcount", "8");
    await expect(suggestion(empty)).toBeVisible();
    await expect(suggestion(copies)).toHaveCount(0);

    // A person who does not want one does not see it again. The keys can take that back.
    await list.getByRole("button", { name: t.suggestions.refuse(empty) }).click();
    await expect(suggestion(empty)).toHaveCount(0);
    await expect(suggestion(spaces)).toBeVisible();
    await page.keyboard.press("Control+z");
    await expect(suggestion(empty)).toBeVisible();

    await suggestion(empty).click();
    await expect(accept).toBeEnabled();
    await accept.click();
    await expect(panel).toHaveCount(0);
    await expect(grid.getByRole("columnheader").filter({ hasText: "Notes" })).toHaveCount(0);
    await suggestion(spaces).click();
    await expect(grid.locator("del")).toHaveCount(1);
    await expect(accept).toBeEnabled();
    await accept.click();
    await expect(list).toHaveCount(0);
    expect(problems).toEqual([]);
  });
}
