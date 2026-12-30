import { AxeBuilder } from "@axe-core/playwright";
import { type Page, expect } from "@playwright/test";

/** The folder for pictures. Without it no picture is taken. */
const PICTURES = process.env["SHOTS"];
const WIDTHS = [1440, 1100, 900];
const HEIGHTS = new Map([[900, 600]]);

/** Chooses the language and the theme before the page opens. */
export async function prefer(page: Page, language: "en" | "es", theme: "light" | "dark"): Promise<void> {
  await page.addInitScript(
    ([language, theme]) => {
      localStorage.setItem("language", language);
      localStorage.setItem("theme", theme);
    },
    [language, theme] as const,
  );
}

/** Checks a screen with axe in each width, and that nothing is wider than the window. Takes pictures when asked. */
export async function look(page: Page, name: string): Promise<void> {
  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: HEIGHTS.get(width) ?? 860 });
    await page.evaluate(() => document.fonts.ready.then(() => undefined));
    if (PICTURES !== undefined) await page.screenshot({ path: `${PICTURES}/${name}-${width}.png` });
    const spare = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
    expect(spare, `${name} is wider than ${width}`).toBeLessThanOrEqual(0);
  }
  const { violations } = await new AxeBuilder({ page }).analyze();
  const serious = violations.filter(({ impact }) => impact === "serious" || impact === "critical");
  expect(
    serious.map(({ id, nodes }) => `${id}: ${nodes.map((node) => node.html).join(" ")}`),
    name,
  ).toEqual([]);
}
