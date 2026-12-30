import type { FormulaFault, Problem } from "../api/generated/commands.ts";
import type { Catalog } from "./en.ts";

/** The sentence for a problem. */
export function problemText(t: Catalog, problem: Problem): string {
  switch (problem.code) {
    case "file":
      return t.fileProblems[problem.why];
    case "formula":
      return t.formula.wrong;
    case "destination":
      return t.destinationProblems[problem.why];
    case "helper":
      return t.helperProblems[problem.why];
    case "connection":
      return t.connectionProblems[problem.why];
    case "server":
      return t.serverProblems[problem.why];
    default:
      return t.problems[problem.code];
  }
}

/**
 * The sentence for a mistake in a formula.
 *
 * @param part - The marked part of the formula, or nothing when it cannot be shown.
 */
export function faultText(t: Catalog, fault: FormulaFault, part: string): string {
  const { faults, needs } = t.formula;
  switch (fault.type) {
    case "sign":
    case "unexpected":
    case "unknownFunction":
    case "unknownColumn":
    case "unclear":
      return faults[fault.type](t.common.quoted(part));
    case "parts":
      return faults.parts(fault.least, fault.most);
    case "type": {
      const { needs: need, has } = fault;
      const wanted = need.type === "same" ? needs.same(t.kinds[need.kind.type]) : needs[need.type];
      return has === null ? faults.noValue(wanted) : faults.kind(wanted, t.kinds[has.type]);
    }
    default:
      return faults[fault.type];
  }
}
