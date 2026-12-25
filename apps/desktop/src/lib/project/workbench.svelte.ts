import type {
  Change,
  Commands,
  ProjectView,
  RepairInput,
  Status,
  WorkView,
} from "../api/generated/commands.ts";
import { call, problemOf } from "../api/client.ts";
import { Attempt } from "../ui/attempt.svelte.ts";

/** Time between two questions about the work, in milliseconds. */
const PAUSE = 120;

/** The commands that answer with the open project. */
type ProjectCommand = {
  [Name in keyof Commands]: Commands[Name]["output"] extends ProjectView ? Name : never;
}[keyof Commands];

/**
 * The open project as the window shows it.
 *
 * Rust has the project. This class asks for it again when something changed, and only while there is work.
 */
export class Workbench {
  /** The project, or `null` when the list of projects is on the screen. */
  project = $state.raw<ProjectView | null>(null);
  /** The present work, which changes more often than the project. */
  work = $state.raw<WorkView | null>(null);
  /** The last decision of the person. */
  readonly attempt = new Attempt();

  #follows = false;
  #closes = false;
  #question: Promise<Status> | null = null;

  /** The number that a command needs to know what the person saw. */
  get revision(): number {
    return this.project?.status.revision ?? 0;
  }

  /** Runs a command that answers with the project. It throws when the command does not work. */
  async ask<Name extends ProjectCommand>(name: Name, input: Commands[Name]["input"]): Promise<void> {
    const project: ProjectView = await call(name, input);
    this.#show(project);
  }

  /** Runs a command for the open project. A problem stands in `attempt`. */
  async act<Name extends ProjectCommand>(name: Name, input: Commands[Name]["input"]): Promise<boolean> {
    const worked = await this.attempt.run(() => this.ask(name, input));
    if (this.attempt.problem?.code === "stale") await this.refresh();
    return worked;
  }

  /**
   * Runs a command that changes the open project and answers with something else, and asks for the project after it. A
   * problem stands in `attempt`.
   */
  async tell(work: () => Promise<unknown>): Promise<boolean> {
    const worked = await this.attempt.run(async () => {
      await work();
      await this.refresh();
    });
    if (this.attempt.problem?.code === "stale") await this.refresh();
    return worked;
  }

  /** A decision about the project. */
  change(change: Change): Promise<boolean> {
    return this.act("change", { revision: this.revision, change });
  }

  /** Another value for a cell, and for every equal cell of its column. */
  repair(cell: Omit<RepairInput, "revision">): Promise<boolean> {
    return this.act("repair", { revision: this.revision, ...cell });
  }

  /** Reads files that are not in the project yet. Their numbers come back. */
  async read(paths: string[]): Promise<number[]> {
    const drafts = await call("read_files", { paths });
    await this.refresh();
    return drafts;
  }

  /** Asks for the project again. */
  async refresh(): Promise<void> {
    this.#show(await call("project", {}));
  }

  /** Asks for the project again without closing the buttons, because no person waits for it. */
  async look(): Promise<void> {
    try {
      await this.refresh();
    } catch (error) {
      if (this.project !== null && !this.#closes) this.attempt.problem = problemOf(error);
    }
  }

  /** Goes back to the list of projects. */
  async close(): Promise<void> {
    this.#closes = true;
    try {
      // A question about a closed project would be a problem that nobody has.
      await this.#question?.catch(() => null);
      await call("close_project", {});
      this.project = null;
      this.work = null;
      this.attempt.problem = null;
    } finally {
      this.#closes = false;
      void this.#follow();
    }
  }

  #show(project: ProjectView): void {
    // An answer can be late. The count of changes says which one is newer.
    const now = this.project;
    if (now?.key === project.key && now.status.changes > project.status.changes) return;
    this.project = project;
    this.#take(project.status);
    void this.#follow();
  }

  #take(status: Status): void {
    this.work = status.busy ? status.work : null;
  }

  /** Asks how the work goes until there is none. */
  async #follow(): Promise<void> {
    if (this.#follows) return;
    this.#follows = true;
    try {
      while (this.project?.status.busy === true) {
        await new Promise((resolve) => setTimeout(resolve, PAUSE));
        // The person can close the project during the pause.
        const shown = this.project as ProjectView | null;
        if (shown === null || this.#closes) return;
        this.#question = call("status", {});
        const status = await this.#question;
        this.#take(status);
        if (status.changes !== shown.status.changes || status.busy !== shown.status.busy) {
          this.#show(await call("project", {}));
        }
      }
    } catch (error) {
      if (this.project !== null && !this.#closes) this.attempt.problem = problemOf(error);
    } finally {
      this.#follows = false;
    }
  }
}

/** The project of this window. */
export const workbench = new Workbench();
