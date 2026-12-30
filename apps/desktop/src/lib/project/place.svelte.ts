import { SvelteMap } from "svelte/reactivity";
import type { ProjectView, SourceView, StepInput, TableView, View } from "../api/generated/commands.ts";
import { StepForm } from "./form.svelte.ts";
import type { FormKind } from "./input.ts";

/** The parts of a project that the window can show. */
export type Tab = "files" | "clean" | "database" | "protect" | "run";
/** A file: one that is not in the project yet, or one that is. */
export type Chosen =
  | { type: "draft"; id: number }
  | { type: "source"; id: string }
  /** No file yet: the form for the address of a server. */
  | { type: "server" };

const ALL: View = { type: "all" };

/**
 * What the person looks at in the open project.
 *
 * The project can change at any moment, so this class keeps only the choices, and finds the things that still exist.
 */
export class Place {
  /** The width of each column that the person changed, by its id. */
  readonly widths = new SvelteMap<string, number>();

  readonly #project: () => ProjectView;
  #tab = $state<Tab | null>(null);
  #file = $state.raw<Chosen | null>(null);
  #table = $state<string | null>(null);
  #column = $state<string | null>(null);
  /** The columns whose repeated values are visible. */
  #key = $state.raw<readonly string[]>([]);
  #view = $state.raw<View>(ALL);
  #form = $state.raw<StepForm | null>(null);
  #unites = $state<string | null>(null);
  /** True while the details of the visible table are open beside the database. */
  isDetailed = $state(false);

  constructor(project: () => ProjectView) {
    this.#project = project;
  }

  /** The visible part. New files come first, because they wait for the person. */
  get tab(): Tab {
    const { drafts, tables } = this.#project();
    if (tables.length === 0) return "files";
    return this.#tab ?? (drafts.length > 0 ? "files" : "clean");
  }

  set tab(tab: Tab) {
    this.#tab = tab;
  }

  /** The visible file, or the first one. */
  get file(): Chosen | null {
    const { drafts, sources } = this.#project();
    const chosen = this.#file;
    if (chosen?.type === "server") return chosen;
    const exists =
      chosen?.type === "draft"
        ? drafts.some((draft) => draft.id === chosen.id)
        : sources.some((source) => source.id === chosen?.id);
    if (chosen !== null && exists) return chosen;
    const [draft] = drafts;
    if (draft !== undefined) return { type: "draft", id: draft.id };
    const [source] = sources;
    return source === undefined ? null : { type: "source", id: source.id };
  }

  set file(file: Chosen | null) {
    this.#file = file;
  }

  /** The visible file when it is in the project. */
  get source(): SourceView | null {
    const file = this.file;
    return this.#project().sources.find((source) => file?.type === "source" && source.id === file.id) ?? null;
  }

  /** The visible table, or the first one. */
  get table(): TableView | null {
    const { tables } = this.#project();
    return tables.find((table) => table.id === this.#table) ?? tables[0] ?? null;
  }

  /** The column whose details are open. */
  get column(): string | null {
    return this.table?.columns.some((column) => column.id === this.#column) === true ? this.#column : null;
  }

  set column(column: string | null) {
    this.closeForm();
    this.#column = column;
  }

  /** The step that the person writes. Its table or the step itself can disappear. */
  get form(): StepForm | null {
    const form = this.#form;
    const table = this.table;
    if (form === null || form.table !== table?.id) return null;
    return form.step === null || table.steps.some((step) => step.id === form.step) ? form : null;
  }

  /** Opens a step to write it. `null` makes a new one. The form can be about more than the step says. */
  write(table: string, step: string | null, input: StepInput, kind: FormKind = input.type): StepForm {
    this.closeForm();
    this.open(table);
    this.#column = null;
    this.#view = ALL;
    const form = new StepForm(table, step, input, kind);
    this.#form = form;
    return form;
  }

  /** True while the person chooses another table, whose rows go below the visible one. */
  get unites(): boolean {
    return this.#unites !== null && this.#unites === this.table?.id && this.#project().tables.length > 1;
  }

  /** Lets the person choose a table whose rows go below another one. */
  unite(table: string): void {
    this.closeForm();
    this.open(table);
    this.#column = null;
    this.#view = ALL;
    this.#unites = table;
  }

  /** Forgets the step that the person writes, or the choice of another table. */
  closeForm(): void {
    this.#form?.close();
    this.#form = null;
    this.#unites = null;
  }

  /** The visible rows. A step or a column that they are about can disappear. */
  get view(): View {
    const table = this.table;
    return table !== null && exists(table, this.#view) ? this.#view : ALL;
  }

  set view(view: View) {
    this.closeForm();
    this.#view = view;
  }

  /** Makes a table the visible one, and stays where the person is. */
  choose(table: string): void {
    if (table !== this.table?.id) {
      this.closeForm();
      this.#column = null;
      this.#view = ALL;
    }
    this.#table = table;
  }

  /** Shows a table from its beginning. */
  open(table: string): void {
    this.choose(table);
    this.#tab = "clean";
  }

  /** Shows the rows that a key does not tell apart. */
  showSameKey(table: string, key: readonly string[]): void {
    this.open(table);
    this.view = { type: "sameKey" };
    this.#key = key;
  }

  /** The columns that the visible rows are about, in the order of the table. */
  get about(): string[] {
    const { table, view } = this;
    let columns: readonly string[] = [];
    if (view.type === "sameKey") columns = this.#key;
    if (view.type === "taken" && view.by.type === "noPartner") {
      const { relation } = view.by;
      columns = table?.relations.find((one) => one.id === relation)?.columns ?? [];
    }
    return (table?.columns ?? []).flatMap(({ id }) => (columns.includes(id) ? [id] : []));
  }

  /** Shows what the first open question is about. */
  openQuestion(): void {
    const { sources, tables } = this.#project();
    const source = sources.find((source) => source.areas.some((area) => area.open.length > 0));
    if (source !== undefined) {
      this.#file = { type: "source", id: source.id };
      this.#tab = "files";
      return;
    }
    for (const table of tables) {
      const step = table.steps.find((step) => step.open && !step.off);
      if (step === undefined) continue;
      this.open(table.id);
      this.closeForm();
      this.#view = ALL;
      this.#column = step.columns[0] ?? null;
      return;
    }
  }
}

/** True when a table still has what a view is about. */
function exists(table: TableView, view: View): boolean {
  const hasStep = (id: string): boolean => table.steps.some((step) => step.id === id);
  const hasColumn = (id: string): boolean => table.columns.some((column) => column.id === id);
  const hasRelation = (id: string): boolean => table.relations.some((relation) => relation.id === id);
  switch (view.type) {
    case "all":
    case "sameKey":
      return true;
    case "trial":
      return false;
    case "after":
    case "alone":
      return hasStep(view.step);
    case "cells":
      return hasColumn(view.column);
    case "taken":
      switch (view.by.type) {
        case "reading":
          return true;
        case "step":
        case "tie":
        case "noKey":
          return hasStep(view.by.step);
        case "required":
          return hasColumn(view.by.column);
        case "noPartner":
          return hasRelation(view.by.relation);
      }
  }
}
