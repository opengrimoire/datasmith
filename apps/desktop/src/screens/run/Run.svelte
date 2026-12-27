<!--
  @component
  What a run does, in a sentence whose words can change, and what happened in the last ones.
-->
<script lang="ts">
  import { call } from "../../lib/api/client.ts";
  import type {
    KeyChoice,
    ProjectView,
    RunView,
    Say,
    SavingView,
    TableKeyView,
    TableView,
  } from "../../lib/api/generated/commands.ts";
  import type { System } from "../../lib/api/system.ts";
  import type { Place } from "../../lib/project/place.svelte.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { Attempt } from "../../lib/ui/attempt.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import { dependOn } from "../../lib/ui/depend.ts";
  import { Latest } from "../../lib/ui/latest.svelte.ts";
  import Menu from "../../lib/ui/Menu.svelte";
  import Trouble from "../../lib/ui/Trouble.svelte";
  import TableTrouble from "../clean/TableTrouble.svelte";
  import NewColumns from "../files/NewColumns.svelte";
  import Decision from "./Decision.svelte";
  import { fileName, keyColumns, keyText } from "./words.ts";

  const { project, place }: { project: ProjectView; place: Place } = $props();

  const WORD =
    "rounded font-semibold text-accent underline decoration-dotted underline-offset-4 hover:decoration-solid";
  /** The parts of a count, in the order of the sum. */
  const PARTS = ["saved", "joined", "setAside", "removed"] as const;

  const t = $derived(preferences.t);
  const changes = $derived(project.status.changes);
  const answer = new Latest<SavingView>();
  const saving = $derived(answer.value);
  const database = $derived(saving === null ? "" : fileName(saving.place));
  const tables = $derived(
    (saving?.tables ?? []).flatMap((key) => {
      const table = project.tables.find((table) => table.id === key.table);
      return table === undefined ? [] : { table, key };
    }),
  );
  /** Rows that a key does not tell apart. It is a question before the run starts. */
  const repeats = $derived(tables.some(({ key }) => key.repeated !== null && key.repeated > 0));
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

  let menu = $state.raw<{ table: TableView; anchor: Element } | null>(null);

  $effect(() => {
    dependOn(changes);
    void ask();
  });

  async function ask(): Promise<void> {
    await answer.ask(() => call("saving", {}));
    // The first question starts to look for the keys, and the project says when they are known.
    const tables = answer.value?.tables ?? [];
    if (tables.some((one) => one.key === null && one.problem === null)) {
      await workbench.look();
    }
  }

  /** Starts a run, with what the person says to the question of the last one. */
  function save(say: Say | null): void {
    const number = t.run.numberName;
    const asked = saving?.asked ?? null;
    const answer = say === null || asked === null ? null : { number: asked, say };
    void starting.run(() =>
      workbench.tell(() => call("save", { revision: workbench.revision, answer, number })),
    );
  }

  function choosePlace(): void {
    const now = saving?.place;
    if (now === undefined) return;
    void workbench.choose(
      (system: System) => system.chooseDestination(now),
      (path: string) => workbench.tell(() => call("save_to", { path })),
    );
  }

  function setKey(table: string, key: KeyChoice): void {
    void workbench.change({ type: "setKey", table, key });
  }

  function useNumber(table: string): void {
    setKey(table, { type: "generated", name: t.run.numberName });
  }

  function openMenu(table: TableView, event: MouseEvent): void {
    if (event.currentTarget instanceof Element) menu = { table, anchor: event.currentTarget };
  }

  function pressed(event: KeyboardEvent): void {
    if (event.defaultPrevented || event.key !== "Enter" || !(event.ctrlKey || event.metaKey)) return;
    event.preventDefault();
    if (canSave) save(null);
  }

  /** The columns that a repeated key has, in words. */
  function repeated(table: TableView, key: TableKeyView): string {
    const columns = key.key === null ? [] : keyColumns(table, key.key);
    return t.run.repeated(key.repeated ?? 0, table.name, t.common.list(columns));
  }

  /** Where the rows of a table ended. Parts without rows do not appear. */
  function countText({ count }: RunView["tables"][number]): string {
    // When steps joined all rows into others, no row was saved as it is.
    const parts = PARTS.filter((part) => count[part] > 0 || (part === "saved" && count.joined === 0));
    const texts = [t.common.list(parts.map((part) => t.run.counts[part](count[part]))), t.run.of(count.read)];
    // Steps can make more or fewer rows of the ones in the file.
    if (count.added > 0) texts.push(t.run.counts.added(count.added));
    if (count.rows !== count.saved) texts.push(t.run.became(count.rows));
    return texts.join(", ");
  }
</script>

<svelte:window onkeydown={pressed} />

<div class="flex h-full flex-col gap-6 overflow-y-auto px-6 pt-5 pb-6">
  {#if answer.problem !== null}
    <Trouble problem={answer.problem} onretry={() => void ask()} />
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
      <p class="text-[0.78125rem] leading-4 break-all text-text-3">{saving.place}</p>
    </header>

    <ul class="max-w-3xl border-t border-rule">
      {#each tables as { table, key } (table.id)}
        <li class="flex flex-col items-start gap-2 border-b border-rule py-2.5">
          <p>
            <span class="font-semibold break-words">{table.name}</span>,
            {#if key.key !== null}
              {key.key.type === "generated" ? t.run.gets : t.run.knownBy}
              <button
                type="button"
                aria-haspopup="menu"
                title={t.run.changeKey(table.name)}
                onclick={(event: MouseEvent) => openMenu(table, event)}
                class={WORD}
              >
                {keyText(t, table, key.key)}
              </button>{#if key.key.type === "generated"}{t.run.getsWhy}{/if}
            {:else if key.problem === null}
              <span class="text-text-2">{t.run.looking}</span>
            {/if}
          </p>
          {#if key.problem !== null}
            <TableTrouble problem={key.problem} {project} {place} />
          {/if}
          {#if key.repeated !== null && key.repeated > 0}
            <div class="flex flex-col items-start gap-2 border-l-2 border-problem pl-3">
              <p>{repeated(table, key)}</p>
              <Button onclick={() => useNumber(table.id)}>{t.run.useNumber}</Button>
            </div>
          {/if}
        </li>
      {/each}
    </ul>

    {#if decision !== null}
      <Decision
        {decision}
        {project}
        {place}
        {database}
        canAnswer={saving.asked !== null}
        onsave={save}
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
          {#each saving.runs as run (run.started)}
            <li class="grid grid-cols-[minmax(10rem,auto)_1fr] gap-x-6 border-b border-rule py-2">
              <time datetime={run.started} class="text-text-2">{preferences.moment(run.started)}</time>
              <div class="min-w-0">
                <p>
                  <span class={run.outcome === "saved" ? "font-semibold" : ""}>
                    {t.run.outcomes[run.outcome]}
                  </span>
                  <span class="break-all text-text-2" title={run.destination}>
                    {fileName(run.destination)}
                  </span>
                </p>
                {#if run.cause !== null}<p class="text-text-2">{t.run.causes[run.cause]}</p>{/if}
                {#if run.outcome === "nothingNew"}<p class="text-text-2">{t.run.nothingNew}</p>{/if}
                {#if run.outcome === "saved"}
                  {#each run.tables as table (table.name)}
                    <p class="text-text-2">{table.name}: {countText(table)}</p>
                  {/each}
                  {#if run.otherForm.length > 0}
                    <p class="text-text-2">{t.run.otherForm(t.common.list(run.otherForm))}</p>
                  {/if}
                {/if}
              </div>
            </li>
          {/each}
        </ul>
      </section>
    {/if}
  {/if}
</div>

{#if menu !== null}
  {const { table, anchor } = $derived(menu)}
  <Menu
    label={t.run.changeKey(table.name)}
    {anchor}
    onclose={() => (menu = null)}
    actions={[
      { label: t.run.number, act: () => useNumber(table.id) },
      ...table.columns.map((column, place) => ({
        label: column.name,
        apart: place === 0,
        act: () => setKey(table.id, { type: "columns", columns: [column.id] }),
      })),
    ]}
  />
{/if}
