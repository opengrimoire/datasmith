<!--
  @component
  What a run does, in a sentence whose words can change, and what happened in the last ones.
-->
<script lang="ts">
  import { untrack } from "svelte";
  import { call } from "../../lib/api/client.ts";
  import type { Change, ProjectView, Say } from "../../lib/api/generated/commands.ts";
  import type { Place } from "../../lib/project/place.svelte.ts";
  import { Saving, useNumber } from "../../lib/project/saving.svelte.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { Attempt } from "../../lib/ui/attempt.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Trouble from "../../lib/ui/Trouble.svelte";
  import NewColumns from "../files/NewColumns.svelte";
  import Api from "./Api.svelte";
  import Decision from "./Decision.svelte";
  import Folder from "./Folder.svelte";
  import KeyTroubles from "./KeyTroubles.svelte";
  import Runs from "./Runs.svelte";
  import Schedule from "./Schedule.svelte";
  import { Without } from "./without.svelte.ts";
  import { placeName } from "./words.ts";

  const { project, place }: { project: ProjectView; place: Place } = $props();

  const WORD =
    "rounded-md font-semibold text-accent underline decoration-dotted underline-offset-4 hover:decoration-solid";

  const t = $derived(preferences.t);
  const next = new Saving(() => project);
  const saving = $derived(next.view);
  const database = $derived.by(() => {
    if (saving === null) return "";
    return saving.place === "" ? t.database.server.none : placeName(saving.kind, saving.place);
  });
  /** The folder, the schedule and the API. The project and a run change what they say. */
  const without = new Without();
  $effect(() => {
    // The effect reads the revision, so that a change of the project asks again.
    if (project.status.revision >= 0 && !isSaving) untrack(() => void without.ask());
  });
  const appRuns = $derived((saving?.runs ?? []).map((run) => ({ run, copy: null })));

  /** Rows that a key does not tell apart. It is a question before the run starts. */
  const repeats = $derived(next.tables.some(({ key }) => (key.repeated ?? 0) > 0));
  const isSaving = $derived(project.status.work?.saving === true);
  /** Starts a run. The window says that it saves only after the answer. */
  const starting = new Attempt();
  const canSave = $derived(
    saving?.ready === true && project.questions === 0 && !repeats && !isSaving && !starting.busy,
  );
  /** A question that is already visible does not appear two times. */
  const decision = $derived.by(() => {
    const decision = saving?.decision ?? null;
    if (decision === null || decision.type === "questions") return null;
    return decision.type === "key" && repeats ? null : decision;
  });

  /** Lets the person choose another place. A server has a form for it. */
  function choosePlace(): void {
    if (saving?.kind === "postgres") place.tab = "database";
    else next.choosePlace();
  }

  /** Starts a run, with what the person says to the question of the last one. */
  function save(say: Say | null): void {
    const number = t.run.numberName;
    const asked = saving?.asked ?? null;
    const answer = say === null || asked === null ? null : { number: asked, say };
    const language = preferences.shownLanguage;
    void starting.run(() =>
      workbench.tell(() => call("save", { revision: workbench.revision, answer, number, language })),
    );
  }

  /** The revision after an answer that the recipe keeps. The run goes on when its tables are ready. */
  let answered = $state<number | null>(null);

  /** Keeps an answer in the recipe and starts the run again, because the person already wanted to save. */
  async function decide(change: Change): Promise<void> {
    if (await workbench.change(change)) answered = workbench.revision;
  }

  $effect(() => {
    if (answered === null) return;
    if (project.status.revision > answered || project.questions > 0 || repeats) answered = null;
    else if (project.status.revision === answered && decision === null && canSave) {
      answered = null;
      untrack(() => save(null));
    }
  });

  function pressed(event: KeyboardEvent): void {
    if (event.defaultPrevented || event.key !== "Enter" || !(event.ctrlKey || event.metaKey)) return;
    event.preventDefault();
    if (canSave) save(null);
  }
</script>

<svelte:window onkeydown={pressed} />

<div class="flex h-full flex-col gap-6 overflow-y-auto px-6 pt-5 pb-6">
  {#if next.problem !== null}
    <Trouble problem={next.problem} onretry={() => void next.ask()} />
  {/if}
  {#if saving !== null}
    <header>
      <h1 class="text-xl leading-[1.625rem] font-semibold break-words">
        {t.run.title(project.tables.length)}
        <button
          type="button"
          title={t.run.choosePlace}
          onclick={choosePlace}
          class={[WORD, "text-left break-all"]}
        >
          {database}
        </button>
      </h1>
      {#if saving.kind !== "postgres"}
        <p class="text-[0.78125rem] leading-4 break-all text-text-3">{saving.place}</p>
      {/if}
    </header>

    {#if without.isUsable}<Schedule {without} {database} />{/if}
    <KeyTroubles saving={next} {project} {place} />
    {#if next.isLooking}<p class="text-text-2" role="status">{t.run.looking}</p>{/if}

    {#if decision !== null}
      <Decision
        {decision}
        {project}
        {place}
        {database}
        kind={saving.kind}
        canAnswer={saving.asked !== null}
        onsave={save}
        ondecide={(change: Change) => void decide(change)}
        onplace={choosePlace}
        onnumber={useNumber}
      />
    {/if}
    {#if saving.problem !== null}<Trouble problem={saving.problem} onretry={() => save(null)} />{/if}

    <div class="flex flex-wrap items-center gap-3">
      <Button kind="main" title="Ctrl+Enter" disabled={!canSave} onclick={() => save(null)}>
        {t.run.save}
      </Button>
      {#if project.questions > 0}
        <p class="flex items-center">
          <span class="text-problem">{t.run.questions(project.questions)}</span>
          <Button kind="quiet" onclick={() => place.openQuestion()}>{t.run.answer}</Button>
        </p>
      {/if}
      {#if saving.place === ""}
        <Button kind="quiet" onclick={choosePlace}>{t.database.server.choose}</Button>
      {/if}
    </div>

    {#if decision === null}
      {#each project.sources as source (source.id)}
        {#each source.areas as area (area.id)}
          <NewColumns {source} {area} {place} />
        {/each}
      {/each}
    {/if}

    {#if appRuns.length > 0}
      <Runs title={t.run.last} runs={appRuns} />
    {/if}

    {#if without.looking.problem !== null}
      <Trouble problem={without.looking.problem} onretry={() => void without.ask()} />
    {/if}
    {#if without.action.problem !== null}
      <Trouble problem={without.action.problem} onclose={() => (without.action.problem = null)} />
    {/if}
    <Folder {without} shown={appRuns.map(({ run }) => run.started)} />
    {#if without.isUsable}<Api {without} />{/if}
  {/if}
</div>
