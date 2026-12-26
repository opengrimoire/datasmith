import type { Page } from "@playwright/test";

/** A file that a test gives to the page. */
export interface Upload {
  name: string;
  mimeType: string;
  buffer: Buffer;
}

/** A file with values that are separated by commas. */
export function file(name: string, lines: readonly (readonly string[])[]): Upload {
  const text = lines.map((cells) => `${cells.join(",")}\n`).join("");
  return { name, mimeType: "text/csv", buffer: Buffer.from(text) };
}

/** Chooses files in the first window. */
export async function open(page: Page, choose: string, ...uploads: Upload[]): Promise<void> {
  await page.goto("/");
  const chooser = page.waitForEvent("filechooser");
  await page.getByRole("button", { name: choose }).click();
  await (await chooser).setFiles(uploads);
}

/**
 * Collects everything that a page reports as wrong. A question can cross a decision. Its answer is
 * then that the table is old, or that the new file is not there any more. The page asks again or closes that part, so
 * neither is a problem.
 */
export function problemsOf(page: Page): string[] {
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
