<!--
  @component
  A file of the project: where it is, how it is read, and what happens with its doubtful rows.
-->
<script lang="ts">
  import { call } from "../../lib/api/client.ts";
  import type {
    AreaDoubt,
    ProjectView,
    RowChoice,
    ServerInput,
    SourceView,
  } from "../../lib/api/generated/commands.ts";
  import type { System } from "../../lib/api/system.ts";
  import { hasOwnNames } from "../../lib/project/format.ts";
  import type { Place } from "../../lib/project/place.svelte.ts";
  import { readAgain } from "../../lib/project/read-again.ts";
  import ServerForm from "../../lib/project/ServerForm.svelte";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Trouble from "../../lib/ui/Trouble.svelte";
  import Doubts from "./Doubts.svelte";
  import NewColumns from "./NewColumns.svelte";

  const { source, project, place }: { source: SourceView; project: ProjectView; place: Place } = $props();

  const t = $derived(preferences.t);
  let isConnecting = $state(false);
  /** The app does not know where the source is, so it cannot be read. */
  const isNowhere = $derived(source.place === null && source.server === null);
  const isLost = $derived(
    isNowhere || source.areas.some((area) => area.problem?.code === "file" && area.problem.why === "gone"),
  );
  /** A database can be a file or be on a server, and it can move from one to the other. */
  const isDatabase = $derived(source.format.type === "database");

  /** The tables that take the rows of an area. */
  function tablesOf(area: string): { id: string; name: string }[] {
    return project.tables.filter((table) => table.areas.includes(area));
  }

  function choose(): void {
    const { id } = source;
    void workbench.choose(
      async (system: System) =>
        source.files === null ? (await system.chooseFiles())[0] : system.chooseFolder(),
      (path: string) => workbench.act("place_source", { source: id, path }),
    );
  }

  const reading = $derived(
    source.format.type === "text"
      ? `${t.files.separatedBy} ${separatorName(source.format.separator)}, ${t.files.lettersIn} ${t.encodings[source.format.encoding]}`
      : t.files[source.format.type],
  );

  function separatorName(separator: string | null): string {
    if (separator === null) return t.files.oneColumn;
    const names: Record<string, string> = t.files.separators;
    return names[separator] ?? separator;
  }
</script>

<div class="flex h-full flex-col gap-4 overflow-y-auto px-6 pt-5 pb-6">
  <header class="flex flex-wrap items-start justify-between gap-x-6 gap-y-2">
    <div class="min-w-0">
      <h1 class="text-xl leading-[1.625rem] font-semibold break-words">{source.name}</h1>
      <p class="text-text-2 first-letter:uppercase">{reading}</p>
      {#if source.place !== null}
        <p class="text-[0.78125rem] leading-4 break-all text-text-3">{source.place}</p>
      {:else if source.server !== null}
        {const { host, database, schema, user } = $derived(source.server)}
        <p class="text-[0.78125rem] leading-4 break-all text-text-3">
          {database} ({host}). {t.database.server.about(schema, user)}
        </p>
      {/if}
    </div>
    <div class="flex flex-wrap gap-1">
      {#if source.server !== null}
        <Button kind="quiet" aria-expanded={isConnecting} onclick={() => (isConnecting = !isConnecting)}>
          {t.files.changeServer}
        </Button>
      {/if}
      <Button disabled={isNowhere} onclick={() => void readAgain(place, source.id)}>
        {t.files.readAgain}
      </Button>
    </div>
  </header>
  {#if isConnecting}
    <ServerForm
      server={source.server}
      onconnect={async (server: ServerInput) => {
        await call("place_server", { source: source.id, server });
        await workbench.refresh();
        isConnecting = false;
      }}
      oncancel={() => (isConnecting = false)}
    />
  {/if}

  {#if isLost}
    <div class="flex flex-wrap items-center gap-3">
      <p class="text-problem">{source.files === null ? t.files.lost : t.files.lostFolder}</p>
      <Button onclick={choose}>
        {source.files === null ? t.files.choosePlace : t.files.chooseFolderPlace}
      </Button>
      {#if isDatabase && source.server === null && !isConnecting}
        <Button onclick={() => (isConnecting = true)}>{t.files.useServer}</Button>
      {/if}
    </div>
  {/if}

  <ul class="border-t border-rule">
    {#each source.areas as area (area.id)}
      <li class="flex flex-col gap-2 border-b border-rule py-3">
        <div class="flex flex-wrap items-baseline gap-x-3">
          {#if area.sheet !== null}<span class="font-semibold">{area.sheet}</span>{/if}
          {#each tablesOf(area.id) as table (table.id)}
            <button
              type="button"
              onclick={() => place.open(table.id)}
              class="rounded-md font-semibold text-accent underline decoration-dotted underline-offset-4 hover:decoration-solid"
            >
              {table.name}
            </button>
          {/each}
          {#if area.start !== null && source.files === null && !hasOwnNames(source.format)}<span
              class="text-text-2"
            >
              {t.files.startsIn(area.start)}
            </span>{/if}
        </div>
        {#if area.problem !== null && !isLost}
          <Trouble problem={area.problem} onretry={() => void workbench.act("prepare", {})} />
        {/if}
        <Doubts
          open={area.open}
          choices={area.rows}
          counts={null}
          disabled={false}
          onanswer={(doubt: AreaDoubt, choice: RowChoice) =>
            void workbench.change({ type: "answerArea", area: area.id, doubt, choice })}
        />
        <NewColumns {source} {area} {place} />
        {#if area.ignored.length > 0}
          <ul class="flex flex-wrap items-center gap-x-3 text-text-2" aria-label={t.files.notRead}>
            <li>{t.files.notRead}:</li>
            {#each area.ignored as header (header)}
              <li class="flex min-w-0 items-center">
                <span class="min-w-0 break-words">{header}</span>
                <Button
                  kind="quiet"
                  disabled={isNowhere}
                  title={t.files.readColumn(header)}
                  onclick={() => void readAgain(place, source.id, { area: area.id, headers: [header] })}
                >
                  {t.files.read}
                </Button>
              </li>
            {/each}
          </ul>
        {/if}
      </li>
    {/each}
  </ul>

  {#if source.files !== null}
    {const used = $derived(source.files.filter((file) => !file.out).length)}
    <section class="flex max-w-3xl flex-col gap-1">
      <h2 class="font-semibold">{t.files.inFolder(used, source.files.length)}</h2>
      <ul class="border-t border-rule">
        {#each source.files as file (file.name)}
          <li class="flex items-baseline gap-3 border-b border-rule py-1">
            <span class={["min-w-0 flex-1 break-words", file.out && "text-text-2"]}>{file.name}</span>
            <span class="shrink-0 text-text-2">
              {file.out ? t.files.leftOut : t.files.rowsOfFile(file.rows)}
            </span>
          </li>
        {/each}
      </ul>
    </section>
  {/if}
</div>
