import type { HelperForm, HelperWay, HelperWayView } from "../api/generated/commands.ts";

/** A way as a person writes it in the settings. Every field keeps its text when the way changes. */
export interface WayDraft {
  type: HelperWay["type"];
  form: HelperForm;
  address: string;
  model: string;
}

/** The address where the service of a form is, or where a server on this computer usually listens. */
export function usualAddress(view: HelperWayView, type: HelperWay["type"], form: HelperForm): string {
  if (type === "local") return view.local;
  return form === "anthropic" ? view.anthropic : view.openAi;
}

/** What the settings show for a way. */
export function draftOf(view: HelperWayView): WayDraft {
  const way = view.way;
  switch (way.type) {
    case "service":
      return { type: way.type, form: way.form, address: way.address, model: way.model };
    case "local":
      return { type: way.type, form: "openAi", address: way.address, model: way.model };
    default:
      return { type: way.type, form: "anthropic", address: "", model: "" };
  }
}

/**
 * The draft after the person chose another way or another kind of service. An address that the person did not write
 * follows the choice.
 */
export function withChoice(
  view: HelperWayView,
  draft: WayDraft,
  type: HelperWay["type"],
  form: HelperForm,
): WayDraft {
  const usual = [view.anthropic, view.openAi, view.local, ""];
  const address = usual.includes(draft.address.trim()) ? usualAddress(view, type, form) : draft.address;
  return { ...draft, type, form, address };
}

/** The way that a draft describes. */
export function wayOf(draft: WayDraft): HelperWay {
  const { type, form, address, model } = draft;
  switch (type) {
    case "service":
      return { type, form, address, model };
    case "local":
      return { type, address, model };
    default:
      return { type };
  }
}

/** The computer that gets a request of this way, as a person reads it. Nothing when the way sends nothing. */
export function receiver(way: HelperWay): string | null {
  if (way.type !== "service" && way.type !== "local") return null;
  try {
    return new URL(way.address).host;
  } catch {
    return way.address;
  }
}

/** Says if two ways are the same. The order of their fields means nothing. */
export function isSameWay(one: HelperWay, other: HelperWay): boolean {
  const parts = (way: HelperWay): readonly string[] => {
    switch (way.type) {
      case "service":
        return [way.type, way.form, way.address, way.model];
      case "local":
        return [way.type, way.address, way.model];
      default:
        return [way.type];
    }
  };
  const [first, second] = [parts(one), parts(other)];
  return first.length === second.length && first.every((part, at) => part === second[at]);
}
