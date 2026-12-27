import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { expect, test } from "@playwright/test";
import { en } from "../src/lib/text/en.ts";
import { es } from "../src/lib/text/es.ts";
import { look, prefer } from "./look.ts";
import { type Upload, open, problemsOf } from "./pages.ts";

const texts = { en, es };

/** The names do not say that a visit belongs to a room. Only the database says it. */
const SCHEMA = `
  CREATE TABLE rooms (nr INTEGER PRIMARY KEY, label TEXT, picture BLOB);
  CREATE TABLE visits (code TEXT PRIMARY KEY, place INTEGER REFERENCES rooms(nr), day TEXT, people INTEGER);
  CREATE TABLE drafts (id INTEGER PRIMARY KEY, body TEXT);
  CREATE VIEW used AS SELECT label, count(*) AS visits FROM rooms JOIN visits ON place = nr GROUP BY nr;
  INSERT INTO rooms VALUES (7, 'Garden', randomblob(300)), (3, 'Library', NULL), (12, 'Workshop', NULL);
  INSERT INTO visits
    WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 40)
    SELECT printf('V-%03d', i), CASE i % 3 WHEN 0 THEN 3 WHEN 1 THEN 7 ELSE 12 END, printf('2026-03-%02d', i % 28 + 1), i % 9 + 1
    FROM n;
`;

function database(): Upload {
  const folder = mkdtempSync(join(tmpdir(), "datasmith-"));
  const place = join(folder, "rooms.db");
  const made = new DatabaseSync(place);
  made.exec(SCHEMA);
  made.close();
  const buffer = readFileSync(place);
  rmSync(folder, { recursive: true });
  return { name: "rooms.db", mimeType: "application/vnd.sqlite3", buffer };
}

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  test(`a database is read with its relations (${language}, ${theme})`, async ({ page }) => {
    const t = texts[language];
    const see = (name: string): Promise<void> => look(page, `source-${name}-${language}-${theme}`);
    const problems = problemsOf(page);
    await prefer(page, language, theme);
    await open(page, t.files.choose, database());

    await expect(page.getByText(t.files.unread)).toBeVisible();
    await expect(page.getByText(t.files.unreadWhy.view("used"))).toBeVisible();
    await expect(page.getByText(t.files.unreadWhy.empty("drafts"))).toBeVisible();
    await expect(page.getByRole("cell", { name: "Garden" })).toBeVisible();
    // The database says what the names are, so nobody has to choose their row.
    await expect(page.getByRole("combobox", { name: t.files.startHere })).toHaveCount(0);
    await see("draft");

    await page.getByRole("button", { name: t.files.add(2) }).click();
    await expect(page.getByRole("gridcell", { name: "Garden" })).toBeVisible();
    await page.getByRole("tab", { name: t.project.files }).click();
    await expect(page.getByRole("button", { name: t.files.readAgain })).toBeVisible();
    await see("added");

    await page.getByRole("tab", { name: t.project.database }).click();
    await expect(page.getByRole("button", { name: t.database.accept, exact: true })).toHaveCount(1);
    await see("proposals");
    expect(problems).toEqual([]);
  });
}

/** No order says who it is, so its place in the file names it. */
const ORDERS = `[
  {"day": "2026-03-01", "client": {"name": "Ana", "city": "Tepic"}, "total": 120.5,
   "lines": [{"what": "Paint", "count": 2}, {"what": "Brush", "count": 1}], "tags": ["new", "paid"]},
  {"day": "2026-03-02", "client": {"name": "Rosa", "city": "Colima"}, "total": 80, "route": [[{"stop": 1}]],
   "lines": [{"what": "Rope", "count": 5}], "tags": []},
  {"day": "2026-03-04", "client": {"name": "Iván", "city": "Tepic"}, "total": 33.25,
   "lines": [{"what": "Paint", "count": 1}, {"what": "Tape", "count": 3}], "tags": ["paid"]}
]`;

for (const [language, theme] of [
  ["en", "dark"],
  ["es", "light"],
] as const) {
  test(`lists of a JSON file are related tables (${language}, ${theme})`, async ({ page }) => {
    const t = texts[language];
    const see = (name: string): Promise<void> => look(page, `source-${name}-${language}-${theme}`);
    const problems = problemsOf(page);
    await prefer(page, language, theme);
    const buffer = Buffer.from(ORDERS);
    await open(page, t.files.choose, { name: "orders.json", mimeType: "application/json", buffer });

    await expect(page.getByText(t.files.unreadWhy.lists("route"))).toBeVisible();
    await expect(page.getByRole("cell", { name: "Tepic" }).first()).toBeVisible();
    await expect(page.getByRole("combobox", { name: t.files.startHere })).toHaveCount(0);
    await see("json-draft");

    await page.getByRole("button", { name: t.files.add(3) }).click();
    await expect(page.getByRole("gridcell", { name: "Colima" })).toBeVisible();
    await see("json-clean");
    await page.getByRole("tab", { name: t.project.files }).click();
    await expect(page.getByRole("button", { name: t.files.readAgain })).toBeVisible();
    await see("json-added");

    await page.getByRole("tab", { name: t.project.database }).click();
    await expect(page.getByRole("button", { name: t.database.accept, exact: true }).first()).toBeVisible();
    await see("json-proposals");
    expect(problems).toEqual([]);
  });
}
