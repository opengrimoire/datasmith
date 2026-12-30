import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { type Page, expect, test } from "@playwright/test";
import { en } from "../src/lib/text/en.ts";
import { es } from "../src/lib/text/es.ts";
import { look, prefer } from "./look.ts";
import { file, open, problemsOf } from "./pages.ts";

const texts = { en, es };
type Catalog = typeof en;

const PEOPLE = file("people.csv", [
  ["Region", "Person", "City", "Amount"],
  ["North", "Ana Mora Paz", "Merida ", "120.50"],
  ["", "Luis Gil", "merida", "80.00"],
  ["", "Eva Sol", "Leon", "95.25"],
  ["South", "Juan Rey Cruz", "Leon", "40.00"],
  ["", "Rosa Luna", "MERIDA", "310.75"],
  ["", "Omar Vega", "Puebla", "12.00"],
]);

/** Chooses a way to a model in the settings, and closes them. */
async function chooseWay(page: Page, t: Catalog, way: string, model?: { address: string }): Promise<void> {
  await page.getByRole("button", { name: t.settings.title }).click();
  const settings = page.getByRole("dialog", { name: t.settings.title });
  await settings.getByRole("combobox", { name: t.settings.helper.way }).click();
  await page.getByRole("option", { name: way, exact: true }).click();
  if (model !== undefined) {
    await settings.getByRole("textbox", { name: t.settings.helper.address }).fill(model.address);
    await settings.getByRole("textbox", { name: t.settings.helper.model }).fill("small-model");
    await settings.getByRole("button", { name: t.settings.save, exact: true }).click();
    await expect(settings.getByRole("button", { name: t.settings.save, exact: true })).toBeDisabled();
  }
}

/**
 * An agent that speaks the Agent Client Protocol. It keeps the text that it gets beside itself, and answers with the
 * text of another file there.
 */
const AGENT = `
const { readFileSync, writeFileSync } = require("node:fs");
const lines = require("node:readline").createInterface({ input: process.stdin });
const say = (message) => process.stdout.write(JSON.stringify({ jsonrpc: "2.0", ...message }) + "\\n");
lines.on("line", (line) => {
  const { id, method, params } = JSON.parse(line);
  if (method === "initialize") say({ id, result: { protocolVersion: 1 } });
  if (method === "session/new") say({ id, result: { sessionId: "one" } });
  if (method !== "session/prompt") return;
  writeFileSync(__filename + ".prompt", params.prompt[0].text);
  const content = { type: "text", text: readFileSync(__filename + ".answer", "utf8") };
  say({ method: "session/update", params: { update: { sessionUpdate: "agent_message_chunk", content } } });
  say({ id, result: { stopReason: "end_turn" } });
});
`;

/** The steps that a model could answer for the request of the test, with the ids that the text gave. */
function answerFor(text: string): string {
  const id = (column: string): string => {
    const found = new RegExp(`- (\\S+) "${column}"`).exec(text);
    if (found?.[1] === undefined) throw new Error(`the text has no column ${column}`);
    return found[1];
  };
  const steps = [
    { type: "clean", columns: [id("City")], spaces: true, accents: false, case: "words" },
    { type: "fill", columns: [id("Region")] },
  ];
  return `Here it is:\n\`\`\`json\n${JSON.stringify({ steps })}\n\`\`\``;
}

for (const [language, theme] of [
  ["en", "light"],
  ["es", "dark"],
] as const) {
  test(`a person asks a model for steps and decides each one (${language}, ${theme})`, async ({ page }) => {
    const t = texts[language];
    const name = (screen: string): string => `helper-${screen}-${language}-${theme}`;
    const problems = problemsOf(page);
    const see = async (picture: string): Promise<void> => {
      await look(page, picture);
      await page.setViewportSize({ width: 1440, height: 860 });
    };
    // A model on this computer, which gets the text and answers in the chat form.
    const got: string[] = [];
    const server = createServer((request, response) => {
      let body = "";
      request.on("data", (chunk: Buffer) => (body += chunk.toString()));
      request.on("end", () => {
        const sent = (JSON.parse(body) as { messages: { content: string }[] }).messages[0]?.content ?? "";
        got.push(sent);
        const content = answerFor(sent);
        response.setHeader("Content-Type", "application/json");
        response.end(
          JSON.stringify({ choices: [{ message: { role: "assistant", content }, finish_reason: "stop" }] }),
        );
      });
    });
    await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
    const host = `127.0.0.1:${(server.address() as AddressInfo).port}`;
    const address = `http://${host}/v1`;

    await prefer(page, language, theme);
    // The tests share one home, and a test that stopped early can leave its way there.
    await page.request.post("/bridge/call/set_helper_way", { data: JSON.stringify({ type: "off" }) });
    await open(page, t.files.choose, PEOPLE);
    await page.getByRole("button", { name: t.files.add(1) }).click();
    const grid = page.getByRole("grid");
    await expect(grid).toContainText("Luis Gil");
    const ask = page.getByRole("button", { name: t.helper.open, exact: true });
    const accept = page.getByRole("button", { name: t.forms.accept, exact: true });
    const steps = page.getByRole("list", { name: t.steps.label }).getByRole("listitem");

    // Nothing about a model shows until a person chooses a way.
    await expect(ask).toHaveCount(0);
    await chooseWay(page, t, t.settings.helper.ways.paste);
    await expect(page.getByText(t.settings.helper.contacts.paste)).toBeVisible();
    await see(name("settings"));
    await page.keyboard.press("Escape");

    // Copy and paste: the exact text, and an answer that is more than steps is refused with its reason.
    await ask.click();
    const dialog = page.getByRole("dialog", { name: t.helper.open });
    const words =
      language === "en"
        ? "Tidy the cities and fill the regions"
        : "Arregla las ciudades y rellena las regiones";
    await dialog.getByRole("textbox", { name: t.helper.words }).fill(words);
    const shown = dialog.getByRole("textbox", { name: t.helper.text });
    await expect(shown).toHaveValue(new RegExp(words));
    const text = await shown.inputValue();
    expect(text).toContain('"City"');
    for (const value of ["Luis Gil", "Merida", "MERIDA", "Leon", "120.50", "North"])
      expect(text).not.toContain(value);
    await see(name("text"));
    const answer = dialog.getByRole("textbox", { name: t.helper.answer });
    await answer.fill('{"steps":[{"type":"sql","text":"DROP TABLE people"}]}');
    await dialog.getByRole("button", { name: t.helper.read, exact: true }).click();
    await expect(dialog.getByText(t.helper.refusals.unknownStep)).toBeVisible();
    await answer.fill(answerFor(text));
    await dialog.getByRole("button", { name: t.helper.read, exact: true }).click();
    await expect(dialog.getByText(t.helper.proposed(2))).toBeVisible();
    await see(name("answer"));

    // Each step opens as one of the person. The first is accepted, the second waits in the panel.
    const before = await steps.count();
    await dialog.getByRole("button", { name: t.helper.look, exact: true }).click();
    await expect(dialog).toHaveCount(0);
    await expect(accept).toBeEnabled();
    await see(name("step"));
    await accept.click();
    await expect(steps).toHaveCount(before + 1);
    const next = page.getByRole("button", { name: t.helper.next(t.forms.names.fill, 2, 2), exact: true });
    await expect(next).toBeVisible();
    await see(name("waiting"));
    // The person does not want the second one.
    await page.getByRole("button", { name: t.helper.drop, exact: true }).click();
    await expect(next).toHaveCount(0);
    await expect(steps).toHaveCount(before + 1);

    // A step that needs a column of a step that the person did not accept never opens on another column.
    await ask.click();
    await dialog.getByRole("textbox", { name: t.helper.words }).fill(words);
    await expect(shown).toHaveValue(new RegExp(words));
    const city = /- (\S+) "City"/.exec(await shown.inputValue())?.[1];
    const chain = [
      { type: "copy", column: city, name: "Copia" },
      { type: "remove", columns: ["new:Copia"] },
    ];
    await answer.fill(JSON.stringify({ steps: chain }));
    await dialog.getByRole("button", { name: t.helper.read, exact: true }).click();
    await dialog.getByRole("button", { name: t.helper.look, exact: true }).click();
    await expect(accept).toBeEnabled();
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: t.helper.next(t.forms.names.remove, 2, 2), exact: true }).click();
    const lost = page.getByText(t.helper.lost);
    await expect(lost).toBeVisible();
    await see(name("lost"));
    await lost.locator("..").getByRole("button", { name: t.common.close, exact: true }).click();
    await expect(lost).toHaveCount(0);
    await expect(steps).toHaveCount(before + 1);

    // A server on this computer gets exactly the text that the person read.
    await chooseWay(page, t, t.settings.helper.ways.local, { address });
    await expect(page.getByText(t.settings.helper.contacts.sends(host))).toBeVisible();
    await see(name("local"));
    await page.keyboard.press("Escape");
    await ask.click();
    await dialog.getByRole("textbox", { name: t.helper.words }).fill(words);
    await expect(shown).toHaveValue(new RegExp(words));
    const read = await shown.inputValue();
    await dialog.getByRole("button", { name: t.helper.send(host), exact: true }).click();
    await expect(dialog.getByText(t.helper.proposed(2))).toBeVisible();
    expect(got).toEqual([read]);
    await dialog.getByRole("button", { name: t.common.cancel, exact: true }).click();

    // A program of the person gets the same text. The app starts it, and has no key for it.
    if (process.platform !== "win32") {
      const agent = join(mkdtempSync(join(tmpdir(), "datasmith-agent-")), "agent");
      writeFileSync(agent, `#!${process.execPath}\n${AGENT}`, { mode: 0o700 });
      const ways = t.settings.helper;
      await page.getByRole("button", { name: t.settings.title }).click();
      const settings = page.getByRole("dialog", { name: t.settings.title });
      const save = settings.getByRole("button", { name: t.settings.save, exact: true });
      await settings.getByRole("combobox", { name: ways.way }).click();
      await page.getByRole("option", { name: ways.ways.program, exact: true }).click();
      await settings.getByRole("combobox", { name: new RegExp(`^${ways.agent} `) }).click();
      await page.getByRole("option", { name: ways.agents.codex, exact: true }).click();
      await expect(settings.getByText(ways.signIn("codex login"))).toBeVisible();
      await see(name("program"));
      await settings.getByRole("combobox", { name: new RegExp(`^${ways.agent} `) }).click();
      await page.getByRole("option", { name: ways.agents.other, exact: true }).click();
      await settings.getByRole("textbox", { name: ways.otherCommand }).fill("no-such-program-of-datasmith");
      await save.click();
      await expect(settings.getByText(t.helperProblems.noProgram)).toBeVisible();
      await settings.getByRole("textbox", { name: ways.otherCommand }).fill(agent);
      await settings.getByRole("textbox", { name: ways.arguments }).fill("acp");
      await save.click();
      await expect(save).toBeDisabled();
      await expect(settings.getByText(t.helperProblems.noProgram)).toHaveCount(0);
      await expect(page.getByText(ways.contacts.program("agent"))).toBeVisible();
      await page.keyboard.press("Escape");
      await ask.click();
      await dialog.getByRole("textbox", { name: t.helper.words }).fill(words);
      await expect(shown).toHaveValue(new RegExp(words));
      const given = await shown.inputValue();
      await expect(dialog.getByText(t.helper.programNote)).toBeVisible();
      writeFileSync(`${agent}.answer`, answerFor(given));
      await dialog.getByRole("button", { name: t.helper.send("agent"), exact: true }).click();
      await expect(dialog.getByText(t.helper.proposed(2))).toBeVisible();
      expect(readFileSync(`${agent}.prompt`, "utf8")).toBe(given);
      await dialog.getByRole("button", { name: t.common.cancel, exact: true }).click();
    }

    // Off again: the next test starts as a new computer does.
    await chooseWay(page, t, t.settings.helper.ways.off);
    await page.keyboard.press("Escape");
    await expect(ask).toHaveCount(0);
    await new Promise<void>((resolve) => server.close(() => resolve()));
    expect(problems.splice(0)).toEqual([]);
  });
}
