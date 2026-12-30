<!--
  @component
  How the last save of the copy ended.
-->
<script lang="ts">
  import type { CopyEnd } from "../../lib/api/generated/commands.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Trouble from "../../lib/ui/Trouble.svelte";
  import { textOf } from "./words.ts";

  interface Props {
    end: CopyEnd;
    /** Where the copy went, when the screen knows it. */
    place: string | null;
    onretry: () => void;
  }

  const { end, place, onretry }: Props = $props();
  const t = $derived(preferences.t);
</script>

{#if end.type === "failed"}
  <Trouble problem={end.problem} {onretry} />
{:else if end.type === "blocked"}
  <div role="status" class="text-problem">
    <p>{t.protect.ends.blocked}</p>
    <ul>
      {#each end.blocks as block, index (index)}<li>{textOf(t.protect.blocks, block)}</li>{/each}
    </ul>
  </div>
{:else if end.type === "saved"}
  <p role="status" class="break-all">{t.protect.ends.saved(place)}</p>
{:else}
  <p role="status" class="text-problem">{t.protect.ends[end.type]}</p>
{/if}
