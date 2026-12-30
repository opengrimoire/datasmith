import type { Problem } from "../api/generated/commands.ts";
import { problemOf } from "../api/client.ts";

/** One action that can fail, with its last problem. The problem stands where the action is. */
export class Attempt {
  /** True while the action works. */
  busy = $state(false);
  /** Why the last one did not work. */
  problem = $state.raw<Problem | null>(null);

  /** Runs the action, unless one is already running. It says whether it worked. */
  async run(work: () => Promise<unknown>): Promise<boolean> {
    if (this.busy) return false;
    this.busy = true;
    this.problem = null;
    try {
      await work();
      return true;
    } catch (error) {
      this.problem = problemOf(error);
      return false;
    } finally {
      this.busy = false;
    }
  }
}
