import { expect, it } from "vitest";
import { Preferences, systemLanguage } from "./preferences.svelte.ts";
import { en } from "../text/en.ts";
import { es } from "../text/es.ts";

/** A store in memory, with only what the preferences use. */
function store(values: Record<string, string>): Storage {
  const map = new Map(Object.entries(values));
  return {
    get length() {
      return map.size;
    },
    clear: () => map.clear(),
    getItem: (key) => map.get(key) ?? null,
    key: (index) => [...map.keys()][index] ?? null,
    removeItem: (key) => void map.delete(key),
    setItem: (key, value) => void map.set(key, value),
  };
}

it("follows the system until the person chooses", () => {
  expect(systemLanguage(["fr-FR", "es-MX", "en"])).toBe("es");
  expect(systemLanguage(["fr"])).toBe("en");
  const kept = store({ language: "xx" });
  const preferences = new Preferences(kept, ["es-MX"]);
  expect(preferences.language).toBe("system");
  expect(preferences.t).toBe(es);
  preferences.language = "en";
  expect(preferences.t).toBe(en);
  expect(new Preferences(kept, ["es-MX"]).t).toBe(en);
});

it("writes numbers in the format of the language", () => {
  const preferences = new Preferences(undefined, ["es"]);
  expect(preferences.count(10214)).toBe("10,214");
  expect(preferences.change(-1201)).toBe("\u22121,201");
  expect(preferences.change(3)).toBe("+3");
  expect(preferences.change(0)).toBe("0");
});

/** All texts of a catalog with their path. A function gives its result for small and large counts. */
function texts(part: unknown, path = ""): [string, string][] {
  if (typeof part === "string") return [[path, part]];
  if (typeof part !== "object" || part === null) return [];
  return Object.entries(part).flatMap(([name, value]) => texts(value, `${path}.${name}`));
}

/** The only text with the word "anonymous": it explains why the app does not say it. */
const EXPLAINS = ".protect.limits";

it("has good texts in both languages", () => {
  const spanish = new Map(texts(es));
  for (const [path, text] of texts(en)) {
    expect(text.trim(), path).not.toBe("");
    expect(spanish.get(path)?.trim(), path).toBeTruthy();
    const both = `${text}${spanish.get(path) ?? ""}`;
    expect(both, path).not.toMatch(/\u2014/u);
    if (path !== EXPLAINS) expect(both, path).not.toMatch(/\banonym|\banónim/iu);
  }
  expect(en.protect.limits).toContain("never calls a copy anonymous");
  expect(es.protect.limits).toContain("nunca dice que una copia es anónima");
});
