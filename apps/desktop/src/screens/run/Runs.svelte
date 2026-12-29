<!--
  @component
  The last runs, each with where its rows ended.
-->
<script lang="ts">
  import type { RunView } from "../../lib/api/generated/commands.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { pageOf, placeName } from "./words.ts";

  interface Props {
    title: string;
    /** The newest first. A run of a protected copy says the name of its copy. */
    runs: readonly { run: RunView; copy: string | null }[];
  }

  const { title, runs }: Props = $props();

  /** The parts of a count, in the order of the sum. */
  const PARTS = ["saved", "joined", "setAside", "removed"] as const;
  const CHANGES = ["inserted", "updated", "there"] as const;

  const t = $derived(preferences.t);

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

<section class="max-w-3xl">
  <h2 class="pb-1 text-[0.9375rem] leading-[1.375rem] font-semibold">{title}</h2>
  <ul class="border-t border-rule">
    {#each runs as { run, copy }, index (`${copy ?? ""}\n${run.started}`)}
      <li class="grid grid-cols-[minmax(10rem,auto)_1fr] gap-x-6 border-b border-rule py-2">
        <time datetime={run.started} class="text-text-2">{preferences.moment(run.started)}</time>
        <div class="min-w-0">
          {#if copy !== null}<p class="break-words text-text-2">{t.run.without.folder.runOf(copy)}</p>{/if}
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
