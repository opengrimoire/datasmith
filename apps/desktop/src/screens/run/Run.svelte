<!--
  @component
  What a run does, in a sentence whose words can change, and what happened in the last ones.
-->
<script lang="ts">
  import { untrack } from "svelte";
  import { call } from "../../lib/api/client.ts";
  import type { Change, ProjectView, RunView, Say } from "../../lib/api/generated/commands.ts";
  import type { Place } from "../../lib/project/place.svelte.ts";
  import { Saving, useNumber } from "../../lib/project/saving.svelte.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { Attempt } from "../../lib/ui/attempt.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Trouble from "../../lib/ui/Trouble.svelte";
  import NewColumns from "../files/NewColumns.svelte";
  import Decision from "./Decision.svelte";
  import KeyTroubles from "./KeyTroubles.svelte";
  import { pageOf, placeName } from "./words.ts";

  const { project, place }: { project: ProjectView; place: Place } = $props();

  const WORD =
    "rounded font-semibold text-accent underline decoration-dotted underline-offset-4 hover:decoration-solid";
  /** The parts of a count, in the order of the sum. */
  const PARTS = ["saved", "joined", "setAside", "removed"] as const;
  const CHANGES = ["inserted", "updated", "there"] as const;

  const t = $derived(preferences.t);
  const next = new Saving(() => project);
  const saving = $derived(next.view);
  const database = $derived.by(() => {
    if (saving === null) return "";
    return saving.place === "" ? t.database.server.none : placeName(saving.kind, saving.place);
  });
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

  /** Where the rows of a table ended. Parts without rows do not appear. */
  function countText({ count, changed }: RunView["tables"][number]): string {
    // When steps joined all rows into others, no row was saved as it is.
    const parts = PARTS.filter((part) => count[part] > 0 || (part === "saved" && count.joined === 0));
    const ends = t.common.list(parts.map((part) => t.run.counts[part](count[part])));
    const texts = [`${ends} ${t.run.of(count.read)}`];
    // Steps can make more or fewer rows of the ones in the file.
    if (count.added > 0) texts.push(t.run.counts.added(count.added));
    if (changed === null && count.rows !== count.saved + count.added) texts.push(t.run.became(count.rows));
    return texts.join(", ");
  }

  /** What changed in a database that keeps its rows. */
  function changedText(changed: NonNullable<RunView["tables"][number]["changed"]>): string {
    const parts = CHANGES.filter((part) => changed[part] > 0 || part === "inserted");
    const text = t.run.inDatabase(
      t.common.list(parts.map((part) => t.run.changes[part](changed[part]))),
      changed.total,
    );
    return changed.kept > 0 ? `${text}. ${t.run.keeps(changed.kept)}` : text;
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

    {#if saving.runs.length > 0}
      <section class="max-w-3xl">
        <h2 class="pb-1 text-[0.9375rem] leading-[1.375rem] font-semibold">{t.run.last}</h2>
        <ul class="border-t border-rule">
          {#each saving.runs as run, index (run.started)}
            <li class="grid grid-cols-[minmax(10rem,auto)_1fr] gap-x-6 border-b border-rule py-2">
              <time datetime={run.started} class="text-text-2">{preferences.moment(run.started)}</time>
              <div class="min-w-0">
                <p>
                  <span class={run.outcome === "saved" ? "font-semibold" : ""}>
                    {t.run.outcomes[run.outcome]}
                  </span>
                  <span class="break-all text-text-2" title={run.destination}>
                    {placeName(run.kind, run.destination)}
                  </span>
                </p>
                {#if run.cause !== null}<p class="text-text-2">{t.run.causes[run.cause]}</p>{/if}
                {#if run.outcome === "nothingNew"}<p class="text-text-2">{t.run.nothingNew}</p>{/if}
                {#if run.outcome === "saved"}
                  {#each run.tables as table (table.name)}
                    <p class="text-text-2">{table.name}: {countText(table)}</p>
                    {#if table.changed !== null}
                      <p class="text-text-2">{changedText(table.changed)}</p>
                    {/if}
                    {#if table.newNumbers}
                      <p class="text-text-2">
                        {t.run.newNumbers}
                      </p>
                    {/if}
                    {#if table.guarded > 0}
                      <p class="text-text-2">{t.run.guarded(table.guarded)}</p>
                    {/if}
                    {#if table.asText.length > 0}
                      <p class="text-text-2">{t.run.asText(t.common.list(table.asText))}</p>
                    {/if}
                  {/each}
                  {#if run.otherForm.length > 0}
                    <p class="text-text-2">{t.run.otherForm(t.common.list(run.otherForm))}</p>
                  {/if}
                {/if}
                {#if run.dictionary?.type === "failed"}
                  <p class="text-problem">{t.run.noDictionary}</p>
                {:else if run.dictionary?.type === "written" && index === 0}
                  <p class="text-text-2">{t.run.dictionary(pageOf(run.dictionary))}</p>
                {/if}
              </div>
            </li>
          {/each}
        </ul>
      </section>
    {/if}
  {/if}
</div>
