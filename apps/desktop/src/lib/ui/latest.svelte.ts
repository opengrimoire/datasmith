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

  #last: Promise<void> = Promise.resolve();

  /** Asks a question. It ends when the last question has its answer, also when that is a later one. */
  ask(question: () => Promise<Value>): Promise<void> {
    const mine: Promise<void> = this.#answer(question, () => mine === this.#last).then(() =>
      mine === this.#last ? undefined : this.#last,
    );
    this.#last = mine;
    return mine;
  }

  async #answer(question: () => Promise<Value>, isLast: () => boolean): Promise<void> {
    try {
      const value = await question();
      if (!isLast()) return;
      this.value = value;
      this.problem = null;
    } catch (error) {
      if (isLast()) this.problem = problemOf(error);
    }
  }
}
