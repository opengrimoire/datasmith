import type { Problem } from "../api/generated/commands.ts";
import { problemOf } from "../api/client.ts";

/**
 * The answer to the last question. Answers of earlier questions are ignored, and the present one stays until the next
 * one is here, so that nothing disappears for a moment.
 */
export class Latest<Value> {
  /** The answer, or `null` before the first one. */
  value = $state.raw<Value | null>(null);
  /** Why the last question has no answer. */
  problem = $state.raw<Problem | null>(null);

  #asked = 0;

  /** Asks a question. */
  async ask(question: () => Promise<Value>): Promise<void> {
    this.#asked += 1;
    const mine = this.#asked;
    try {
      const value = await question();
      if (mine !== this.#asked) return;
      this.value = value;
      this.problem = null;
    } catch (error) {
      if (mine === this.#asked) this.problem = problemOf(error);
    }
  }
}
