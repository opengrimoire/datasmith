import { type Locator, type Page, expect, test } from "@playwright/test";
import { en } from "../src/lib/text/en.ts";
import { prefer } from "./look.ts";
import { problemsOf } from "./pages.ts";

/** More times than any screen of this path needs. */
const MOST_TABS = 80;

/** Moves the focus with Tab until a control has it, as a person without a mouse. */
async function reach(page: Page, control: Locator): Promise<void> {
  await expect(control).toBeEnabled();
  for (let tabs = 0; tabs < MOST_TABS; tabs += 1) {
    if (await control.evaluate((element) => element === document.activeElement)) return;
    await page.keyboard.press("Tab");
  }
  throw new Error(`the focus does not reach ${control.toString()}`);
}

/** Presses a button that the focus can reach. */
async function press(page: Page, name: string): Promise<void> {
  await reach(page, page.getByRole("button", { name, exact: true }).first());
  await page.keyboard.press("Enter");
}

test("a person who only uses the keyboard completes a project", async ({ page }) => {
  const t = en;
  const problems = problemsOf(page);
  await prefer(page, "en", "light");
  await page.goto("/");
  const title = page.getByRole("heading", { level: 1 });
  const steps = page.getByRole("list", { name: t.steps.label });
  const panel = page.getByRole("complementary");

  // Two files become tables.
  await press(page, t.projects.example);
  await expect(title).toHaveText("sales");
  await expect(page.getByRole("cell", { name: "00001" })).toBeVisible();
  await press(page, t.files.add(1));
  await expect(title).toHaveText("customers");
  await expect(page.getByRole("cell", { name: "C001" })).toBeVisible();
  await press(page, t.files.add(1));
  await expect(steps).toContainText("24");

  // A step takes a column away.
  const count = await steps.locator("[data-step]").count();
  await press(page, t.forms.add);
  await expect(page.getByRole("combobox", { name: t.forms.searchSteps })).toBeFocused();
  await page.keyboard.type(t.forms.names.remove);
  await page.keyboard.press("Enter");
  const column = panel.getByRole("checkbox").last();
  await reach(page, column);
  await page.keyboard.press("Space");
  await expect(column).toBeChecked();
  await press(page, t.forms.accept);
  await expect(steps.locator("[data-step]")).toHaveCount(count + 1);

  // The open questions are answered, and the database is saved.
  for (const left of [2, 1]) {
    await page.keyboard.press("Control+Enter");
    await expect(page.getByText(t.run.questions(left))).toBeVisible();
    await press(page, t.run.answer);
    await reach(page, panel.getByRole("button", { name: t.column.confirm }));
    await page.keyboard.press("Enter");
  }
  await page.keyboard.press("Control+Enter");
  await reach(page, page.getByTitle(t.run.choosePlace));
  await page.keyboard.press("Enter");
  const path = page.getByRole("textbox", { name: "Path" });
  await expect(path).toBeFocused();
  // Other tests save the same example, each in its own place.
  await page.keyboard.press("Control+a");
  await page.keyboard.type((await path.inputValue()).replace(/[^/]+$/, "keyboard.sqlite"));
  await page.keyboard.press("Enter");
  await expect(title).toContainText("keyboard.sqlite");
  await expect(page.getByRole("button", { name: t.run.save, exact: true })).toBeEnabled();
  await page.keyboard.press("Control+Enter");
  await expect(page.getByText(t.run.outcomes.saved, { exact: true })).toBeVisible();
  expect(problems).toEqual([]);
});
