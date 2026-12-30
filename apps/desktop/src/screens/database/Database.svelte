<!--
  @component
  The tables that the database gets, how they belong together, and what the app proposes about them.
-->
<script lang="ts">
  import type { ProjectView } from "../../lib/api/generated/commands.ts";
  import type { Place } from "../../lib/project/place.svelte.ts";
  import { Saving } from "../../lib/project/saving.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Trouble from "../../lib/ui/Trouble.svelte";
  import KeyTroubles from "../run/KeyTroubles.svelte";
  import { placeName } from "../run/words.ts";
  import Details from "./Details.svelte";
  import How from "./How.svelte";
  import Proposals from "./Proposals.svelte";
  import Relations from "./Relations.svelte";
  import Spaces from "./Spaces.svelte";
  import Structure from "./Structure.svelte";

  const { project, place }: { project: ProjectView; place: Place } = $props();

  const t = $derived(preferences.t);
  const saving = new Saving(() => project);
  const keys = $derived(saving.view?.tables ?? []);
  /** True while a person writes another server. */
  let isConnecting = $state(false);
  const chosen = $derived(place.isDetailed ? place.table : null);

  function show(table: string): void {
    place.choose(table);
    place.isDetailed = true;
  }

  /** Shows a column where its name and its type can change. */
  function showColumn(table: string, column: string): void {
    place.open(table);
    place.view = { type: "all" };
    place.column = column;
  }
</script>

<div class="@container/work relative flex h-full min-h-0">
  <div class="flex min-w-0 flex-1 flex-col gap-7 overflow-y-auto px-6 pt-5 pb-6">
    {#if saving.problem !== null}
      <Trouble problem={saving.problem} onretry={() => void saving.ask()} />
    {/if}
    <Proposals {project} />
    <Spaces {project} {place} />
    <KeyTroubles {saving} {project} {place} />
    <section>
      <div class="flex flex-wrap items-baseline justify-between gap-x-4 pb-2">
        <h2 class="text-[0.9375rem] leading-[1.375rem] font-semibold">{t.database.tables}</h2>
        <!-- It has a place of its own, so the page does not move when the search ends. -->
        {#if project.status.suggests || saving.isLooking}
          <p class="text-text-2" role="status">{t.database.looking}</p>
        {/if}
      </div>
      <Structure
        tables={project.tables}
        {keys}
        chosen={chosen?.id ?? null}
        onchoose={show}
        oncolumn={showColumn}
      />
    </section>
    <Relations tables={project.tables} {place} />
    {#if saving.view !== null}
      {const { kind, place: saved, server } = $derived(saving.view)}
      <section>
        <h2 class="text-[0.9375rem] leading-[1.375rem] font-semibold">{t.database.where}</h2>
        {#if saved !== ""}
          <button
            type="button"
            title={t.run.choosePlace}
            onclick={() => (kind === "postgres" ? (isConnecting = true) : saving.choosePlace())}
            class="rounded-md text-left font-semibold break-all text-accent underline decoration-dotted underline-offset-4 hover:decoration-solid"
          >
            {placeName(kind, saved)}
          </button>
          <p class="text-[0.78125rem] leading-4 break-all text-text-3">
            {server === null ? saved : t.database.server.about(server.schema, server.user)}
          </p>
        {/if}
        <How view={saving.view} tables={saving.tables} onkey={show} bind:isConnecting />
      </section>
    {/if}
  </div>
  {#if chosen !== null}
    {#key chosen.id}
      <Details table={chosen} tables={project.tables} {keys} onclose={() => (place.isDetailed = false)} />
    {/key}
  {/if}
</div>
