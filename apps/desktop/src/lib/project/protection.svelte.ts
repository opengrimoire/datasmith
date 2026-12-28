import { call } from "../api/client.ts";
import type {
  Commands,
  ConfirmInput,
  CopyChange,
  CopyIdInput,
  PeopleColumn,
  PeopleTable,
  ProjectView,
  ProtectionView,
  RemainsView,
} from "../api/generated/commands.ts";
import type { System } from "../api/system.ts";
import { preferences } from "../settings/preferences.svelte.ts";
import { dependOn } from "../ui/depend.ts";
import { Latest } from "../ui/latest.svelte.ts";
import { workbench } from "./workbench.svelte.ts";

/** The commands that answer with the screen of protected copies. */
type ProtectionCommand = {
  [Name in keyof Commands]: Commands[Name]["output"] extends ProtectionView ? Name : never;
}[keyof Commands];

/**
 * The protected copies of the open project, and what remains in the one that the person looks at.
 *
 * It asks again after each change of the project. Create it while a component starts, because it lives as long as that
 * component.
 */
export class Protection {
  readonly #answer = new Latest<ProtectionView>();
  /** The last view whose measurement was ready. It stays visible while the app measures again. */
  #measured = $state.raw<ProtectionView | null>(null);
  /** The copy that the person chose, or `null` for the first one. */
  #copy = $state<string | null>(null);

  /** True while the person writes the name of another copy. */
  #isNew = $state(false);

  /**
   * @param project The open project.
   * @param isVisible Tells whether the person looks at the copies. Nothing is measured before that.
   */
  constructor(project: () => ProjectView, isVisible: () => boolean) {
    $effect(() => {
      if (!isVisible()) return;
      dependOn(project().status.changes);
      void this.ask();
    });
  }

  /** The last answer, or `null` before the first one. */
  get view(): ProtectionView | null {
    return this.#answer.value;
  }

  /** Why there is no answer. */
  get problem(): Latest<ProtectionView>["problem"] {
    return this.#answer.problem;
  }

  /** What remains in the copy. While the app measures again, it is what the last measurement said. */
  get remains(): RemainsView | null {
    const view = this.view;
    if (view === null || view.copy === null) return null;
    if (!view.waits) return view.remains;
    return this.#measured?.copy?.id === view.copy.id ? this.#measured.remains : null;
  }

  /** True when the first questions of a copy are visible. */
  get isNew(): boolean {
    return this.#isNew || this.view?.copies.length === 0;
  }

  set isNew(isNew: boolean) {
    this.#isNew = isNew;
  }

  /** Shows another copy. */
  show(copy: string): void {
    this.#isNew = false;
    this.#copy = copy;
    void this.ask();
  }

  /** Asks again. */
  async ask(): Promise<void> {
    await this.#answer.ask(async () => {
      const view = await call("protection", { copy: this.#copy });
      this.#keep(view);
      return view;
    });
    // The first question starts to look at the rows, and the project says when that ends.
    if (this.view?.waits === true && workbench.project?.status.busy !== true) await workbench.look();
  }

  #keep(view: ProtectionView): void {
    if (!view.waits) this.#measured = view;
  }

  /** Runs a command, and then shows the project that it left. */
  #run<Name extends ProtectionCommand>(name: Name, input: () => Commands[Name]["input"]): Promise<boolean> {
    return workbench.tell(async () => {
      const view: ProtectionView = await call(name, input());
      this.#copy = view.copy?.id ?? null;
      if (name === "add_copy") this.#isNew = false;
    });
  }

  #present(): CopyIdInput {
    return { revision: workbench.revision, copy: this.view?.copy?.id ?? "" };
  }

  /** Makes a copy with nothing in it. */
  add(name: string, receiver: ProtectionCopyInput["receiver"]): Promise<boolean> {
    const language = preferences.shownLanguage;
    return this.#run("add_copy", () => ({ revision: workbench.revision, name, receiver, language }));
  }

  /** Changes the visible copy. */
  change(change: CopyChange): Promise<boolean> {
    return this.#run("change_copy", () => ({ ...this.#present(), change }));
  }

  /** Takes the visible copy out of the project. */
  drop(): Promise<boolean> {
    return this.#run("drop_copy", () => this.#present());
  }

  /** Confirms what tables and columns say about people. */
  agree(input: Omit<ConfirmInput, "revision" | "copy">): Promise<boolean> {
    return this.#run("confirm", () => ({ ...this.#present(), ...input }));
  }

  /** Searches for a copy with nobody in a small group. */
  search(): Promise<boolean> {
    return this.#run("search_better", () => this.#present());
  }

  /** Uses what the search found. */
  accept(nearly: boolean): Promise<boolean> {
    return this.#run("accept_better", () => ({ ...this.#present(), nearly }));
  }

  /** Accepts what remains and writes the copy. */
  save(): Promise<boolean> {
    return this.#run("save_copy", () => ({ ...this.#present(), language: preferences.shownLanguage }));
  }

  /** Looks at the rows again after a problem. */
  again(): Promise<boolean> {
    return this.#run("look_again", () => ({}));
  }

  /** Lets the person choose where the copy goes. */
  choosePlace(): void {
    const copy = this.view?.copy;
    if (copy === null || copy === undefined) return;
    void workbench.choose(
      (system: System) => system.chooseDestination(copy.place ?? ""),
      (path: string) => this.#run("copy_to", () => ({ copy: copy.id, path })),
    );
  }

  /** Sends the copy to a server. It throws when the server cannot be used, because the problem stands in its form. */
  async useServer(server: Commands["copy_to_server"]["input"]["server"]): Promise<void> {
    await call("copy_to_server", { copy: this.view?.copy?.id ?? "", server });
    await workbench.refresh();
  }
}

type ProtectionCopyInput = Commands["add_copy"]["input"];

/** True when the app already looked at the table. Before that, nothing is known about its columns. */
export function isLookedAt(table: PeopleTable): boolean {
  return table.columns.some((column) => column.about !== null || column.guess !== null);
}

/** The columns that nobody decided for the visible copy yet. */
export function undecided(table: PeopleTable): PeopleColumn[] {
  if (!isLookedAt(table)) return [];
  return table.columns.filter((column) => column.about === null || column.method === null);
}

/** What the person confirms when they agree with everything that the app proposes. */
export function proposed(tables: readonly PeopleTable[]): Omit<ConfirmInput, "revision" | "copy"> {
  const open = tables.filter((table) => table.who === null && table.guess !== null);
  return {
    people: open.flatMap(({ id, guess }) => (guess === null ? [] : [{ table: id, who: guess }])),
    columns: tables.flatMap((table) =>
      undecided(table).flatMap((column) => {
        // What a person already said about a column is also true for a new copy.
        const says = column.about ?? column.guess;
        if (says === null) return [];
        return [{ table: table.id, column: column.id, class: says.class, identifier: says.identifier }];
      }),
    ),
    links: open
      .filter((table) => table.guessedLinks.length > 0)
      .map((table) => ({ table: table.id, links: table.guessedLinks.map(({ link }) => link) })),
  };
}
