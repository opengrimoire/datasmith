import { call, problemOf } from "../api/client.ts";
import type { ColumnHead, Problem, StepInput, TrialView } from "../api/generated/commands.ts";
import { type FormKind, finished, lacksOnlyName } from "./input.ts";
import { workbench } from "./workbench.svelte.ts";

/** Time without a change before the app tries the step, in milliseconds. */
const PAUSE = 150;
/** How many times the step is tried when other decisions happen at the same time. */
const MOST_TRIES = 4;

/** The trial that the table can show, with its columns. */
interface Shown {
  number: number;
  heads: readonly ColumnHead[];
}

/**
 * A step that a person writes. The app tries it after each change, so the table shows what it does before it is a
 * decision.
 */
export class StepForm {
  readonly table: string;
  /** The step that changes, or `null` for a new one. */
  readonly step: string | null;
  /** What the form is about. */
  readonly kind: FormKind;
  /** What the table can show, or `null` when there is nothing to try. */
  shown = $state.raw<Shown | null>(null);
  /** The columns that the step can use, or `null` before the first answer. */
  columns = $state.raw<readonly ColumnHead[] | null>(null);
  /** Why the step cannot be tried or used. */
  problem = $state.raw<Problem | null>(null);
  /** Puts a column into the text of the step, where the person writes. Only a step with a formula has one. */
  insert: ((column: string) => void) | null = null;
  /** True until the groups of spellings that a suggestion counted are in the step. */
  joinsSuggested = $state(false);
  /** True to see only the rows that change. */
  onlyTouched = $state(false);
  /** True after the person wanted the step, until it is a decision. */
  accepts = $state(false);

  readonly #start: StepInput;
  #input: StepInput;
  /** The input that the app tried last. */
  #tried = $state.raw<StepInput | null>(null);
  #busy = $state(false);
  #closed = false;
  #timer: ReturnType<typeof setTimeout> | undefined;

  constructor(table: string, step: string | null, input: StepInput, kind: FormKind = input.type) {
    this.table = table;
    this.step = step;
    this.kind = kind;
    this.#start = input;
    this.#input = $state.raw(input);
    void this.#try();
  }

  /** What the person wrote until now. */
  get input(): StepInput {
    return this.#input;
  }

  /** The input that the problem and the trial are about. A person can have written more since then. */
  get tried(): StepInput | null {
    return this.#tried;
  }

  /** The trial of the present input. */
  get trial(): TrialView | null {
    const trial = workbench.project?.trial ?? null;
    const isPresent = !this.#busy && this.#tried === this.#input && trial?.number === this.shown?.number;
    // While a formula has a mistake, the table shows the last one that worked. That one is not what the person wants.
    return isPresent && this.problem?.code !== "formula" ? trial : null;
  }

  /** True when nothing that the step needs is missing, and it is another one than before. */
  get canAccept(): boolean {
    const isOther = this.step === null || JSON.stringify(this.#input) !== JSON.stringify(this.#start);
    return isOther && finished(this.#input) !== null;
  }

  /** True when another decision took the trial away. */
  get isLost(): boolean {
    return !this.#busy && this.shown !== null && workbench.project?.trial?.number !== this.shown.number;
  }

  /** Changes the step. */
  change(input: StepInput): void {
    this.#input = input;
    this.accepts = false;
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => void this.#try(), PAUSE);
  }

  /** Tries the same step again. */
  renew(): void {
    this.#tried = null;
    void this.#try();
  }

  /** Wants the step. It becomes a decision with `decide`, as soon as the app knows what it does. */
  accept(): void {
    if (!this.canAccept) return;
    this.accepts = true;
    if (this.problem !== null) this.#tried = null;
    clearTimeout(this.#timer);
    void this.#try();
  }

  /** Makes the trial a decision. It says whether that worked. */
  async decide(): Promise<boolean> {
    const number = this.trial?.number;
    this.accepts = false;
    if (number === undefined) return false;
    this.#busy = true;
    try {
      await workbench.inTurn("accept_trial", () => ({ number }));
      this.#closed = true;
      return true;
    } catch (error) {
      await workbench.look();
      this.problem = problemOf(error);
      return false;
    } finally {
      this.#busy = false;
      // The person can write also while the app decides.
      if (!this.#closed && this.#tried !== this.#input) void this.#try();
    }
  }

  /** Forgets the step. */
  close(): void {
    clearTimeout(this.#timer);
    if (this.#closed) return;
    this.#closed = true;
    void this.#drop();
  }

  async #try(): Promise<void> {
    if (this.#busy || this.#closed) return;
    this.#busy = true;
    // A person can write while the app works, and only the last text counts.
    while (!this.#hasTried()) {
      const input = this.#input;
      const problem = await this.#send(input);
      if (this.#isClosed()) break;
      this.#tried = input;
      this.problem = problem;
      if (problem === null) continue;
      this.accepts = false;
      const isHere = this.shown !== null && workbench.project?.trial?.number === this.shown.number;
      // The table does not blink while a person writes a formula.
      if (problem.code === "formula" && isHere) continue;
      this.shown = null;
      await this.#drop();
    }
    this.#busy = false;
  }

  #hasTried(): boolean {
    return this.#closed || this.#tried === this.#input;
  }

  /** The person can close the form while the app works. */
  #isClosed(): boolean {
    return this.#closed;
  }

  /** Asks the app to try a step. A decision that crosses it is not a problem, so it is tried again. */
  async #send(input: StepInput): Promise<Problem | null> {
    const { table, step } = this;
    const to = finished(input);
    if (to === null) {
      // The table does not blink while a person writes another name.
      const isHere = workbench.project?.trial?.number === this.shown?.number;
      if (lacksOnlyName(input) && isHere) return null;
      this.shown = null;
      await this.#drop();
      return null;
    }
    for (let left = MOST_TRIES; ; left -= 1) {
      try {
        await workbench.inTurn("try_step", () => ({ revision: workbench.revision, table, step, to }));
        const number = workbench.project?.trial?.number ?? 0;
        const [heads, columns] = await Promise.all([
          call("columns", { table, view: { type: "trial", number, touched: false } }),
          call("trial_columns", { number }),
        ]);
        if (!this.#closed) {
          this.columns = columns;
          this.shown = { number, heads };
        }
        return null;
      } catch (error) {
        const problem = problemOf(error);
        if (problem.code !== "stale" || left <= 1 || this.#closed) return problem;
        await workbench.look();
      }
    }
  }

  /** Takes the trial away. When it is not there any more, there is nothing to say. */
  async #drop(): Promise<void> {
    // The number is read when the turn comes, because an earlier try can still be on its way.
    const number = (): number => workbench.project?.trial?.number ?? 0;
    if (number() === 0 && !this.#busy) return;
    await workbench.inTurn("drop_trial", () => ({ number: number() })).catch(() => null);
  }
}
