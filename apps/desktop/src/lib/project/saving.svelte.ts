import { call } from "../api/client.ts";
import type {
  KeyChoice,
  ProjectView,
  SavingView,
  TableKeyView,
  TableView,
} from "../api/generated/commands.ts";
import type { System } from "../api/system.ts";
import { preferences } from "../settings/preferences.svelte.ts";
import { dependOn } from "../ui/depend.ts";
import { Latest } from "../ui/latest.svelte.ts";
import { workbench } from "./workbench.svelte.ts";

/**
 * What the app knows about the next database: its place, and what each row of a table is known by.
 *
 * It asks again after each change of the project. Create it while a component starts, because it lives as long as that
 * component.
 */
export class Saving {
  readonly #answer = new Latest<SavingView>();
  readonly #project: () => ProjectView;

  constructor(project: () => ProjectView) {
    this.#project = project;
    $effect(() => {
      dependOn(project().status.changes);
      void this.ask();
    });
  }

  /** The last answer, or `null` before the first one. */
  get view(): SavingView | null {
    return this.#answer.value;
  }

  /** Why there is no answer. */
  get problem(): Latest<SavingView>["problem"] {
    return this.#answer.problem;
  }

  /** The tables that still exist, with what their rows are known by. */
  get tables(): { table: TableView; key: TableKeyView }[] {
    const { tables } = this.#project();
    return (this.view?.tables ?? []).flatMap((key) => {
      const table = tables.find((table) => table.id === key.table);
      return table === undefined ? [] : { table, key };
    });
  }

  /** Asks again. */
  async ask(): Promise<void> {
    await this.#answer.ask(() => call("saving", {}));
    // The first question starts to look for the keys, and the project says when they are known.
    if (this.isLooking) await workbench.look();
  }

  /** True while the app looks for what tells the rows of a table apart. */
  get isLooking(): boolean {
    return (this.view?.tables ?? []).some((one) => one.key === null && one.problem === null);
  }

  /** Lets the person choose where the database is saved. */
  choosePlace(): void {
    const now = this.view?.place;
    if (now === undefined) return;
    void workbench.choose(
      (system: System) => system.chooseDestination(now),
      (path: string) => workbench.tell(() => call("save_to", { path })),
    );
  }
}

/** Decides what each row of a table is known by. */
export function setKey(table: string, key: KeyChoice): Promise<boolean> {
  return workbench.change({ type: "setKey", table, key });
}

/** Gives each row of a table a number. */
export function useNumber(table: string): void {
  void setKey(table, { type: "generated", name: preferences.t.run.numberName });
}
