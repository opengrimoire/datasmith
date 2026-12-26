<!--
  @component
  Says that another table has more than one row for the same thing, so a step cannot know which one counts.
-->
<script lang="ts">
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";

  interface Props {
    /** The name of the other table. */
    table: string;
    rows: number;
    /** Lets the person say which row stays there. */
    onchoose: () => void;
  }

  const { table, rows, onchoose }: Props = $props();
  const t = $derived(preferences.t);
</script>

<div role="alert" class="flex min-w-0 flex-col items-start gap-1 py-1">
  <p class="text-problem">{t.lookup.repeated(table, rows)}</p>
  <Button onclick={onchoose}>{t.lookup.chooseOne}</Button>
</div>
