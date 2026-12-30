import { expect, test } from "@playwright/test";
import { look, prefer } from "./look.ts";

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  test(`the pieces look right in ${language} and ${theme}`, async ({ page }) => {
    await prefer(page, language, theme);
    await page.goto("/gallery.html");
    await look(page, `pieces-${theme}`);
    await page.setViewportSize({ width: 1100, height: 860 });
    await page.getByRole("button", { name: "Open menu" }).click();
    await look(page, `pieces-${theme}-menu`);
  });
}

test("a select works with the keyboard", async ({ page }) => {
  await prefer(page, "en", "light");
  await page.goto("/gallery.html");
  const select = page.getByRole("combobox", { name: "Separator" });
  await expect(select).toHaveAccessibleName("Separator semicolon");
  await select.focus();
  await page.keyboard.press("Enter");
  await page.keyboard.press("ArrowDown");
  await expect(page.getByRole("option", { name: "comma" })).toBeVisible();
  // The last option cannot be chosen, so the selection goes to the start.
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("c");
  await page.keyboard.press("Enter");
  await expect(select).toHaveText("comma");
  await expect(select).toBeFocused();
  await page.keyboard.press("Enter");
  await page.keyboard.press("Escape");
  await expect(page.getByRole("listbox")).toHaveCount(0);
});

test("a menu gives the focus back", async ({ page }) => {
  await prefer(page, "en", "light");
  await page.goto("/gallery.html");
  const opener = page.getByRole("button", { name: "Open menu" });
  await opener.click();
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog", { name: "Delete this key?" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await opener.click();
  await page.keyboard.press("Escape");
  await expect(opener).toBeFocused();
});
