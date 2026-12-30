import { type Catalog, en } from "../text/en.ts";
import { es } from "../text/es.ts";
import { type Marks, marksOf } from "../table/format.ts";

const LANGUAGES = ["en", "es"] as const;
const THEMES = ["light", "dark"] as const;

/** A language of the interface. */
export type Language = (typeof LANGUAGES)[number];
/** A color theme. */
export type Theme = (typeof THEMES)[number];
/** A choice of the person, or what the system says. */
export type Choice<Value> = Value | "system";

const CATALOGS: Record<Language, Catalog> = { en, es };
/** The region gives the format of numbers and dates. */
const REGIONS: Record<Language, string> = { en: "en-US", es: "es-MX" };

/** Accepts a stored text only when it is one of the known values. */
function known<Value extends string>(values: readonly Value[], text: string | null): Choice<Value> {
  return values.find((value) => value === text) ?? "system";
}

/** The first language of the system that has a catalog. */
export function systemLanguage(languages: readonly string[]): Language {
  for (const language of languages) {
    const short = language.toLowerCase().split("-")[0];
    const found = LANGUAGES.find((known) => known === short);
    if (found !== undefined) return found;
  }
  return "en";
}

/** The language and the theme of this computer. They are not a part of a project. */
export class Preferences {
  #store: Storage | undefined;
  #system: Language;
  #dark = $state(false);
  #language = $state<Choice<Language>>("system");
  #theme = $state<Choice<Theme>>("system");

  readonly shownLanguage = $derived(this.#language === "system" ? this.#systemLanguage() : this.#language);
  readonly shownTheme = $derived(this.#theme === "system" ? (this.#dark ? "dark" : "light") : this.#theme);
  readonly region = $derived(REGIONS[this.shownLanguage]);
  /** The texts of the interface. */
  readonly t = $derived(CATALOGS[this.shownLanguage]);
  /** The marks of numbers in this region. */
  readonly marks: Marks = $derived(marksOf(this.region));
  readonly #integer = $derived(new Intl.NumberFormat(this.region));
  readonly #change = $derived(new Intl.NumberFormat(this.region, { signDisplay: "exceptZero" }));
  readonly #moment = $derived(
    new Intl.DateTimeFormat(this.region, { dateStyle: "medium", timeStyle: "short" }),
  );

  constructor(store?: Storage, languages: readonly string[] = [], dark?: MediaQueryList) {
    this.#store = store;
    this.#system = systemLanguage(languages);
    this.#language = known(LANGUAGES, store?.getItem("language") ?? null);
    this.#theme = known(THEMES, store?.getItem("theme") ?? null);
    this.#dark = dark?.matches ?? false;
    dark?.addEventListener("change", (event) => (this.#dark = event.matches));
  }

  #systemLanguage(): Language {
    return this.#system;
  }

  get language(): Choice<Language> {
    return this.#language;
  }

  set language(value: Choice<Language>) {
    this.#language = value;
    this.#store?.setItem("language", value);
  }

  get theme(): Choice<Theme> {
    return this.#theme;
  }

  set theme(value: Choice<Theme>) {
    this.#theme = value;
    this.#store?.setItem("theme", value);
  }

  /** A whole number in the format of the language. */
  count(value: number): string {
    return this.#integer.format(value);
  }

  /** A change of a count, with the real sign for minus. */
  change(value: number): string {
    return this.#change.format(value).replace("-", "\u2212");
  }

  /** A moment such as `2026-03-01T10:00:00Z`, in the time of this computer. A text in another form stays as it is. */
  moment(iso: string): string {
    const moment = Date.parse(iso);
    return Number.isNaN(moment) ? iso : this.#moment.format(moment);
  }
}

/** The preferences of this window. */
export const preferences =
  typeof window === "undefined"
    ? new Preferences()
    : new Preferences(window.localStorage, navigator.languages, matchMedia("(prefers-color-scheme: dark)"));
