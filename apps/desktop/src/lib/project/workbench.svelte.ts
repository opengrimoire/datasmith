import type {
  Change,
  Commands,
  Problem,
  ProjectView,
  RepairInput,
  Status,
  WorkView,
} from "../api/generated/commands.ts";
import { call, problemOf } from "../api/client.ts";
import { type System, system } from "../api/system.ts";
import { Attempt } from "../ui/attempt.svelte.ts";

/** Time between two questions about the work, in milliseconds. */
const PAUSE = 120;
/** Time before a question without an answer is asked again, in milliseconds. */
const RETRY = 1000;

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
  /** Why something beside the decisions did not work, such as a copy or a window of the system. */
  aside = $state.raw<Problem | null>(null);

  #follows = false;
  #closes = false;
  #chooses = false;
  #question: Promise<Status> | null = null;
  /** The end of the last decision. The next one starts there, so a quick person never loses one. */
  #turn: Promise<unknown> = Promise.resolve();
  #waiting = 0;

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
  act<Name extends ProjectCommand>(name: Name, input: Commands[Name]["input"]): Promise<boolean> {
    return this.#decide(() => this.ask(name, input));
  }

  /**
   * Runs a command that changes the open project and answers with something else, and asks for the project after it. A
   * problem stands in `attempt`.
   */
  tell(work: () => Promise<unknown>): Promise<boolean> {
    return this.#decide(async () => {
      await work();
      await this.refresh();
    });
  }

  /** A decision about the project. */
  change(change: Change): Promise<boolean> {
    return this.#decide(() => this.ask("change", { revision: this.revision, change }));
  }

  /**
   * Runs a command after the earlier decisions. It throws when it does not work, because the problem stands next to
   * what the person does. The input is made when its turn comes.
   */
  inTurn<Name extends ProjectCommand>(name: Name, input: () => Commands[Name]["input"]): Promise<void> {
    return this.#inTurn(() => this.ask(name, input()));
  }

  /**
   * Another value for a cell, and for every equal cell of its column. It has the revision that the person looked at. It
   * throws when it does not work, because the problem stands next to the cell.
   */
  repair(repair: RepairInput): Promise<void> {
    return this.inTurn("repair", () => repair);
  }

  /**
   * Asks the person something in a window of the system, and goes on with the answer. Other decisions can happen in the
   * meantime, so the answer is not part of their queue.
   */
  async choose<Answer>(
    question: (system: System) => Promise<Answer | null | undefined>,
    then: (answer: Answer) => Promise<unknown>,
  ): Promise<void> {
    if (this.#chooses) return;
    this.#chooses = true;
    let answer: Answer | null | undefined;
    await this.beside(async () => {
      answer = await question(await system);
    });
    this.#chooses = false;
    if (answer !== null && answer !== undefined) await then(answer);
  }

  /** Does something that decides nothing. A problem stands in `aside`. */
  async beside(work: () => Promise<unknown>): Promise<void> {
    this.aside = null;
    try {
      await work();
    } catch (error) {
      this.aside = problemOf(error);
    }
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

  /** Asks for the project again when no person waits for it. A problem stands in `attempt`. */
  async look(): Promise<void> {
    try {
      await this.refresh();
    } catch (error) {
      if (this.project !== null && !this.#closes) this.attempt.problem = problemOf(error);
    }
  }

  /** Goes back to the list of projects, also when the project could not close well. The list says it then. */
  async close(): Promise<void> {
    await this.#turn;
    this.#closes = true;
    // A question about a closed project would be a problem that nobody has.
    await this.#question?.catch(() => null);
    let problem: Problem | null = null;
    try {
      await call("close_project", {});
    } catch (error) {
      problem = problemOf(error);
    }
    this.project = null;
    this.work = null;
    this.aside = null;
    this.attempt.problem = problem;
    this.#closes = false;
  }

  /** Waits for the earlier decisions, and then does the work. */
  #inTurn<Result>(work: () => Promise<Result>): Promise<Result> {
    const mine = this.#turn.then(work);
    this.#turn = mine.catch(() => null);
    return mine;
  }

  async #decide(work: () => Promise<unknown>): Promise<boolean> {
    // The problem of a decision stays when another one was already waiting behind it.
    const isAlone = this.#waiting === 0;
    this.#waiting += 1;
    return this.#inTurn(async () => {
      const before = isAlone ? null : this.attempt.problem;
      const worked = await this.attempt.run(work);
      if (this.attempt.problem?.code === "stale") await this.look();
      this.attempt.problem ??= before;
      this.#waiting -= 1;
      return worked;
    });
  }

  #show(project: ProjectView): void {
    // An answer can be late. The count of changes says which one is newer.
    const now = this.project;
    if (now?.key === project.key && now.status.changes > project.status.changes) return;
    // What the list said about the last project is not about this one.
    if (now === null) this.attempt.problem = null;
    this.project = project;
    this.#take(project.status);
    void this.#follow();
  }

  #take(status: Status): void {
    this.work = status.busy ? status.work : null;
  }

  /** Asks how the work goes until there is none. A question without an answer is asked again. */
  async #follow(): Promise<void> {
    if (this.#follows) return;
    this.#follows = true;
    let problem: Problem | null = null;
    while (this.project?.status.busy === true || this.project?.status.suggests === true) {
      await new Promise((resolve) => setTimeout(resolve, problem === null ? PAUSE : RETRY));
      // The person can close the project during the pause.
      const shown = this.project as ProjectView | null;
      if (shown === null || this.#closes) break;
      try {
        this.#question = call("status", {});
        const status = await this.#question;
        this.#take(status);
        const { changes, busy, suggests } = shown.status;
        if (status.changes !== changes || status.busy !== busy || status.suggests !== suggests) {
          this.#show(await call("project", {}));
        }
        if (problem !== null && this.attempt.problem === problem) this.attempt.problem = null;
        problem = null;
      } catch (error) {
        if (problem !== null || (this.project as ProjectView | null) === null) continue;
        problem = problemOf(error);
        this.attempt.problem = problem;
      }
    }
    this.#follows = false;
  }
}

/** The project of this window. */
export const workbench = new Workbench();
