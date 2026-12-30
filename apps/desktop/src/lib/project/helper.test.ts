import { describe, expect, it } from "vitest";
import type { HelperWay, HelperWayView } from "../api/generated/commands.ts";
import { draftOf, isSameWay, receiver, usualAddress, wayOf, withChoice } from "./helper.ts";

const view: HelperWayView = {
  way: { type: "off" },
  hasKey: false,
  anthropic: "https://api.anthropic.example",
  openAi: "https://api.openai.example/v1",
  local: "http://localhost:11434/v1",
  programs: ["codex"],
  missing: null,
};
const rest = { agent: "codex", command: "", arguments: "" } as const;

describe("the way to a language model", () => {
  it("starts off, without an address", () => {
    expect(draftOf(view)).toEqual({ type: "off", form: "anthropic", address: "", model: "", ...rest });
    expect(wayOf(draftOf(view))).toEqual({ type: "off" });
  });

  it("proposes the address of the chosen service until the person writes one", () => {
    let draft = withChoice(view, draftOf(view), "service", "anthropic");
    expect(draft.address).toBe(view.anthropic);
    draft = withChoice(view, draft, "service", "openAi");
    expect(draft.address).toBe(view.openAi);
    draft = withChoice(view, draft, "local", "openAi");
    expect(draft.address).toBe(usualAddress(view, "local", "openAi"));
    draft = withChoice(view, { ...draft, address: "http://127.0.0.1:8080/v1" }, "service", "openAi");
    expect(draft.address).toBe("http://127.0.0.1:8080/v1");
  });

  it("keeps only what its kind needs", () => {
    const kept = { type: "local", form: "anthropic", address: "http://localhost:1/v1", model: "m" } as const;
    const draft = { ...kept, ...rest };
    expect(wayOf(draft)).toEqual({ type: "local", address: "http://localhost:1/v1", model: "m" });
    expect(wayOf({ ...draft, type: "service" })).toEqual({ ...kept, type: "service" });
    expect(wayOf({ ...draft, type: "paste" })).toEqual({ type: "paste" });
    const service = { ...view, way: wayOf({ ...draft, type: "service" }) };
    expect(draftOf(service)).toEqual({ ...draft, type: "service" });
  });

  it("gives a known program no arguments, and another program the ones of the person", () => {
    const draft = { ...draftOf(view), type: "program", model: " m ", arguments: " acp  --quiet " } as const;
    const known: HelperWay = { type: "program", agent: "codex", command: "", arguments: [], model: "m" };
    expect(wayOf(draft)).toEqual(known);
    expect(wayOf({ ...draft, agent: "antigravity" })).toEqual({ ...known, agent: "antigravity", model: "" });
    const other: HelperWay = {
      type: "program",
      agent: "other",
      command: "/opt/agent",
      arguments: ["acp", "--quiet"],
      model: "",
    };
    expect(wayOf({ ...draft, agent: "other", command: " /opt/agent " })).toEqual(other);
    expect(draftOf({ ...view, way: other }).arguments).toBe("acp --quiet");
    const server = { ...draftOf(view), type: "local", model: "small" } as const;
    expect(withChoice(view, server, "program", "openAi").model).toBe("");
    expect(withChoice(view, server, "service", "openAi").model).toBe("small");
    expect(receiver(known)).toBe("Codex");
    expect(receiver(other)).toBe("agent");
    expect(isSameWay(other, { ...other, arguments: ["acp"] })).toBe(false);
  });

  it("names the computer that gets a request, and nobody when nothing is sent", () => {
    expect(receiver({ type: "off" })).toBeNull();
    expect(receiver({ type: "paste" })).toBeNull();
    expect(receiver({ type: "local", address: "http://localhost:11434/v1", model: "m" })).toBe(
      "localhost:11434",
    );
    const service = { type: "service", form: "openAi", model: "m" } as const;
    expect(receiver({ ...service, address: "https://api.example.org/v1" })).toBe("api.example.org");
    expect(receiver({ ...service, address: "not an address" })).toBe("not an address");
  });

  it("compares two ways by their content, not by the order of their fields", () => {
    const saved = JSON.parse('{"model":"m","address":"http://localhost:1/v1","type":"local"}') as unknown;
    const written = { type: "local", address: "http://localhost:1/v1", model: "m" } as const;
    expect(isSameWay(written, saved as typeof written)).toBe(true);
    expect(isSameWay(written, { ...written, model: "other" })).toBe(false);
    expect(isSameWay(written, { type: "paste" })).toBe(false);
  });
});
