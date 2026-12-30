import type { HelperAgent, HelperForm, HelperWay, HelperWayView } from "../api/generated/commands.ts";

/** A way as a person writes it in the settings. Every field keeps its text when the way changes. */
export interface WayDraft {
  type: HelperWay["type"];
  form: HelperForm;
  address: string;
  model: string;
  agent: HelperAgent;
  /** The name or the place of the program. */
  command: string;
  /** What starts another program as an agent, in one line. */
  arguments: string;
}

/** The names of the known programs. They are names of products, the same in every language. */
export const PROGRAMS = {
  claude: { name: "Claude Code", command: "claude", signIn: "claude auth login" },
  codex: { name: "Codex", command: "codex", signIn: "codex login" },
  antigravity: { name: "Antigravity", command: "agy", signIn: "agy login" },
} as const satisfies Record<Exclude<HelperAgent, "other">, { name: string; command: string; signIn: string }>;

/** True for a program that lets the app choose its model. */
export function hasModel(agent: HelperAgent): boolean {
  return agent === "claude" || agent === "codex";
}

/** The parts of a line that spaces separate. */
function parts(line: string): string[] {
  return line.split(/\s+/u).filter((part) => part !== "");
}

/** The address where the service of a form is, or where a server on this computer usually listens. */
export function usualAddress(view: HelperWayView, type: HelperWay["type"], form: HelperForm): string {
  if (type === "local") return view.local;
  return form === "anthropic" ? view.anthropic : view.openAi;
}

/** What the settings show for a way. */
export function draftOf(view: HelperWayView): WayDraft {
  const way = view.way;
  const empty: WayDraft = {
    type: way.type,
    form: "anthropic",
    address: "",
    model: "",
    agent: view.programs[0] ?? "claude",
    command: "",
    arguments: "",
  };
  switch (way.type) {
    case "service":
      return { ...empty, form: way.form, address: way.address, model: way.model };
    case "local":
      return { ...empty, form: "openAi", address: way.address, model: way.model };
    case "program":
      return {
        ...empty,
        agent: way.agent,
        command: way.command,
        arguments: way.arguments.join(" "),
        model: way.model,
      };
    default:
      return empty;
  }
}

/**
 * The draft after the person chose another way or another kind of service. An address that the person did not write
 * follows the choice. The model of a server is not a model of a program, so it does not go from one to the other.
 */
export function withChoice(
  view: HelperWayView,
  draft: WayDraft,
  type: HelperWay["type"],
  form: HelperForm,
): WayDraft {
  const usual = [view.anthropic, view.openAi, view.local, ""];
  const address = usual.includes(draft.address.trim()) ? usualAddress(view, type, form) : draft.address;
  const model = (type === "program") === (draft.type === "program") ? draft.model : "";
  return { ...draft, type, form, address, model };
}

/** The way that a draft describes. */
export function wayOf(draft: WayDraft): HelperWay {
  const { type, form, address, model, agent, command } = draft;
  switch (type) {
    case "service":
      return { type, form, address, model };
    case "local":
      return { type, address, model };
    case "program":
      return {
        type,
        agent,
        command: command.trim(),
        arguments: agent === "other" ? parts(draft.arguments) : [],
        model: hasModel(agent) ? model.trim() : "",
      };
    default:
      return { type };
  }
}

/** Who gets a request of this way, as a person reads it. Nothing when the way sends nothing. */
export function receiver(way: HelperWay): string | null {
  switch (way.type) {
    case "program":
      // The name of the file says enough, and its folders can be long.
      return way.agent === "other"
        ? (way.command.split(/[\\/]/u).at(-1) ?? way.command)
        : PROGRAMS[way.agent].name;
    case "service":
    case "local":
      try {
        return new URL(way.address).host;
      } catch {
        return way.address;
      }
    default:
      return null;
  }
}

/** Says if two ways are the same. The order of their fields means nothing. */
export function isSameWay(one: HelperWay, other: HelperWay): boolean {
  const content = (way: HelperWay): readonly string[] => {
    switch (way.type) {
      case "service":
        return [way.type, way.form, way.address, way.model];
      case "local":
        return [way.type, way.address, way.model];
      case "program":
        return [way.type, way.agent, way.command, way.model, ...way.arguments];
      default:
        return [way.type];
    }
  };
  const [first, second] = [content(one), content(other)];
  return first.length === second.length && first.every((part, at) => part === second[at]);
}
