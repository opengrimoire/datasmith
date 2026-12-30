import { call } from "../../lib/api/client.ts";
import type {
  ApiRight,
  ApiView,
  PipelineSide,
  PipelineView,
  ScheduleView,
  StartView,
} from "../../lib/api/generated/commands.ts";
import type { System } from "../../lib/api/system.ts";
import { workbench } from "../../lib/project/workbench.svelte.ts";
import { preferences } from "../../lib/settings/preferences.svelte.ts";
import { Attempt } from "../../lib/ui/attempt.svelte.ts";

/**
 * What runs the open project without the app: its folder, the schedule of the folder and its local API. The app asks
 * each time, because a terminal and the system can change all three while the app is closed.
 */
export class Without {
  /** The folder. Nothing until the first answer. */
  pipeline = $state.raw<PipelineView | null>(null);
  /** The schedule, as the system has it. */
  schedule = $state.raw<ScheduleView | null>(null);
  /** The local API of the folder. */
  api = $state.raw<ApiView | null>(null);
  /**
   * A token that was made now. The folder keeps only its mark, so the app has the token until the person hides it or
   * leaves the screen.
   */
  token = $state<string | null>(null);
  /** Looks at the three. */
  readonly looking = new Attempt();
  /** Changes one of them. */
  readonly action = new Attempt();

  /** True when the folder is there and the app can read it. */
  get isUsable(): boolean {
    const state = this.pipeline?.state;
    return state !== undefined && state !== "none" && state !== "gone" && state !== "problem";
  }

  /** Asks for the folder, its schedule and its API again. */
  ask(): Promise<boolean> {
    const language = preferences.shownLanguage;
    return this.looking.run(async () => {
      const [pipeline, schedule, api] = await Promise.all([
        call("pipeline", { language }),
        call("schedule", { language }),
        call("local_api", { language }),
      ]);
      this.pipeline = pipeline;
      this.schedule = schedule;
      this.api = api;
    });
  }

  /** Does one action. The parts that it did not answer are asked again, because the folder changed. */
  async #act(work: (language: typeof preferences.shownLanguage) => Promise<void>): Promise<void> {
    if (await this.action.run(() => work(preferences.shownLanguage))) await this.ask();
  }

  /** Asks the person for a place, and writes a new folder there. */
  create(): void {
    const start = this.pipeline?.proposed ?? "";
    void workbench.choose(
      (system: System) => system.chooseDestination(start),
      (path: string) => this.write(path, null),
    );
  }

  /** Writes the folder, or renews it. Without a place, the folder stays where it is. */
  write(path: string | null, keep: PipelineSide | null): Promise<void> {
    return this.#act(async (language) => {
      this.pipeline = await call("export_pipeline", { path, language, keep });
    });
  }

  /** Writes the passwords and keys that the app has into the folder. */
  putSecrets(): Promise<void> {
    return this.#act(async (language) => {
      this.pipeline = await call("put_pipeline_secrets", { language });
    });
  }

  /** Gives an answer to the open question of the folder. */
  answer(word: string, question: string): Promise<void> {
    return this.#act(async (language) => {
      this.pipeline = await call("answer_pipeline", { word, question, language });
    });
  }

  /** Installs the schedule for this user. */
  setSchedule(start: StartView): Promise<void> {
    return this.#act(async (language) => {
      this.schedule = await call("set_schedule", { start, language });
    });
  }

  /** Removes the schedule from the system and from the project. */
  removeSchedule(): Promise<void> {
    return this.#act(async (language) => {
      this.schedule = await call("remove_schedule", { language });
    });
  }

  /** Makes a token. It is visible until the person hides it. */
  async newToken(right: ApiRight): Promise<void> {
    const language = preferences.shownLanguage;
    await this.action.run(async () => {
      const api = await call("new_api_token", { right, language });
      // The token lives in one place only, so that hiding it removes it from the memory of the screen.
      this.api = { ...api, token: null };
      if (api.token !== null) this.token = api.token;
    });
  }

  /** Removes all tokens of the folder. */
  async removeTokens(): Promise<void> {
    const language = preferences.shownLanguage;
    await this.action.run(async () => {
      this.api = await call("remove_api_tokens", { language });
      this.token = null;
    });
  }
}
