import type { HelperWay, HelperWayView, StepInput } from "../api/generated/commands.ts";
import { call } from "../api/client.ts";
import type { Place } from "./place.svelte.ts";

/** Steps that a model proposed for a table, and how many of them the person already opened. */
interface Proposed {
  project: string;
  table: string;
  steps: readonly StepInput[];
  at: number;
}

/** The way to a language model of this computer, and the steps that an answer proposed. */
class Helper {
  /** The way, or `null` before the app said it. */
  view = $state.raw<HelperWayView | null>(null);
  /** The proposed steps that the person did not open yet. */
  proposed = $state.raw<Proposed | null>(null);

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

  /** Opens the next proposed step as a step that the person writes. Nothing changes until they accept it. */
  openNext(place: Place): void {
    const proposed = this.proposed;
    const step = proposed?.steps[proposed.at];
    if (proposed === null || step === undefined) return;
    const at = proposed.at + 1;
    this.proposed = at < proposed.steps.length ? { ...proposed, at } : null;
    place.write(proposed.table, null, step);
  }
}

export const helper = new Helper();
