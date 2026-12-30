import type { Commands, Problem } from "./generated/commands.ts";
import { system } from "./system.ts";

/** A command that did not work. The interface shows a text for its code. */
export class CommandError extends Error {
  readonly problem: Problem;

  constructor(problem: Problem) {
    super(problem.code);
    this.name = "CommandError";
    this.problem = problem;
  }
}

/** Accepts only the shape that Rust sends. Everything else is a mistake of the program. */
function asProblem(value: unknown): Problem {
  if (typeof value === "object" && value !== null && "code" in value && typeof value.code === "string") {
    return value as Problem;
  }
  return { code: "internal" };
}

/** The problem inside of anything that a function can throw. */
export function problemOf(error: unknown): Problem {
  return error instanceof CommandError ? error.problem : { code: "internal" };
}

/**
 * Runs a command in Rust.
 *
 * @param name - The name of the command.
 * @param input - Its input.
 * @returns Its output.
 * @throws {@link CommandError} when the command does not work.
 */
export async function call<Name extends keyof Commands>(
  name: Name,
  input: Commands[Name]["input"],
): Promise<Commands[Name]["output"]> {
  try {
    return (await (await system).call(name, input)) as Commands[Name]["output"];
  } catch (error) {
    throw new CommandError(asProblem(error));
  }
}
