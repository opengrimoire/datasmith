<!--
  @component
  The last times that the copy was saved, and the page that explains it.
-->
<script lang="ts">
  import type { RunView } from "../../lib/api/generated/commands.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { pageOf, placeName } from "../run/words.ts";

  const { runs }: { runs: readonly RunView[] } = $props();
  const t = $derived(preferences.t);
</script>

<section class="max-w-3xl">
  <h2 class="pb-1 text-[0.9375rem] leading-[1.375rem] font-semibold">{t.protect.last}</h2>
  <ul class="border-t border-rule">
    {#each runs as run, index (run.started)}
      <li class="grid grid-cols-[minmax(10rem,auto)_1fr] gap-x-6 border-b border-rule py-2">
        <time datetime={run.started} class="text-text-2">{preferences.moment(run.started)}</time>
        <div class="min-w-0">
          <p>
            <span class={run.outcome === "saved" ? "font-semibold" : ""}>{t.run.outcomes[run.outcome]}</span>
            <span class="break-all text-text-2" title={run.destination}>
              {placeName(run.kind, run.destination)}
            </span>
          </p>
          {#if run.cause !== null}<p class="text-text-2">{t.run.causes[run.cause]}</p>{/if}
          {#if index === 0 && run.report?.type === "written"}
            <p class="wrap-anywhere text-text-2">{t.protect.report(pageOf(run.report))}</p>
          {:else if run.report?.type === "failed" || run.dictionary?.type === "failed"}
            <p class="text-problem">{t.run.noDictionary}</p>
          {/if}
        </div>
      </li>
    {/each}
  </ul>
</section>
