<!--
  @component
  The columns that a file has now and that the project does not read. A person adds them, or says that nobody wants
  them.
-->
<script lang="ts">
  import type { AreaView, SourceView } from "../../lib/api/generated/commands.ts";
  import type { Place } from "../../lib/project/place.svelte.ts";
  import { readAgain } from "../../lib/project/read-again.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";

  const { source, area, place }: { source: SourceView; area: AreaView; place: Place } = $props();

  const t = $derived(preferences.t);
  const count = $derived(area.newColumns.length);
  const name = $derived(area.sheet === null ? source.name : `${source.name}, ${area.sheet}`);

  function never(): void {
    const { id, newColumns } = area;
    void workbench.change({ type: "ignoreColumns", area: id, headers: newColumns });
  }
</script>

{#if count > 0}
  <div class="flex max-w-3xl flex-col items-start gap-2">
    <p class="break-words">{t.files.columnsWaiting(name, t.common.list(area.newColumns), count)}</p>
    <div class="flex flex-wrap gap-2">
      <Button
        disabled={source.place === null && source.server === null}
        onclick={() => void readAgain(place, source.id, { area: area.id, headers: area.newColumns })}
      >
        {t.files.addColumns(count)}
      </Button>
      <Button onclick={never}>{t.files.neverRead(count)}</Button>
    </div>
  </div>
{/if}
