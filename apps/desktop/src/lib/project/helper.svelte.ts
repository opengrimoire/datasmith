import type { HelperStep, HelperWay, HelperWayView } from "../api/generated/commands.ts";
import { call } from "../api/client.ts";
import type { Place } from "./place.svelte.ts";

/** Steps that a model proposed for a table, and how many of them the person already opened. */
interface Proposed {
  project: string;
  table: string;
  /** What the person asked. A value in a step must be in these words. */
  words: string;
  steps: readonly HelperStep[];
  at: number;
}

/** The way to a language model of this computer, and the steps that an answer proposed. */
class Helper {
  /** The way, or `null` before the app said it. */
  view = $state.raw<HelperWayView | null>(null);
  /** The proposed steps that the person did not open yet. */
  proposed = $state.raw<Proposed | null>(null);
  /** True after a proposed step did not fit the table, until the person read it. The other steps are gone then. */
  lost = $state(false);

  /** True when a person chose a way. Without one, nothing shows the help. */
  get isOn(): boolean {
    return this.view !== null && this.view.way.type !== "off";
  }

  /** Asks the app for the way. */
  async load(): Promise<void> {
    this.view = await call("helper_way", {});
  }

  /** Chooses the way. */
  async choose(way: HelperWay): Promise<void> {
    this.view = await call("set_helper_way", way);
    if (!this.isOn) this.forget();
  }

  /** Keeps the steps of an answer for a table. */
  propose(proposed: Omit<Proposed, "at">): void {
    this.proposed = { ...proposed, at: 0 };
    this.lost = false;
  }

  /** Drops the steps that wait. */
  forget(): void {
    this.proposed = null;
    this.lost = false;
  }

  /** Keeps a key for the service of the way, or forgets it with `null`. */
  async keep(key: string | null): Promise<void> {
    this.view = await call("set_helper_key", { key });
  }

  /** The steps that wait for this table. */
  waiting(project: string, table: string): Proposed | null {
    const proposed = this.proposed;
    return proposed?.project === project && proposed.table === table ? proposed : null;
  }

  /**
   * Opens the next proposed step as a step that the person writes. Nothing changes until they accept it. The app
   * writes the step for the table as it is now: a step that needs a column of a step that the person did not accept
   * does not fit, and the steps after it could depend on it, so all of them go.
   */
  async openNext(place: Place, revision: number): Promise<void> {
    const proposed = this.proposed;
    const next = proposed?.steps[proposed.at];
    if (proposed === null || next === undefined) return;
    const { table, words } = proposed;
    const found = await call("helper_step", { revision, table, words, text: next.text });
    if (this.proposed !== proposed) return;
    if (found.step === null) {
      this.proposed = null;
      this.lost = true;
      return;
    }
    const at = proposed.at + 1;
    this.proposed = at < proposed.steps.length ? { ...proposed, at } : null;
    place.write(table, null, found.step);
  }
}

export const helper = new Helper();
