<!--
  @component
  What a table or one of its columns means, in the words of the person. It goes to whoever receives the tables.
-->
<script lang="ts">
  import { preferences } from "../settings/preferences.svelte.ts";
  import TextArea from "../ui/TextArea.svelte";
  import { workbench } from "./workbench.svelte.ts";

  interface Props {
    table: string;
    /** The column, or `null` for the table. */
    column: string | null;
    value: string;
  }

  const { table, column, value }: Props = $props();

  /** The most letters that a recipe keeps for one text. */
  const MOST = 4_000;

  const t = $derived(preferences.t);
  let text = $state<string | null>(null);
  let sends = false;

  async function send(): Promise<void> {
    if (text === null || sends) return;
    const sent = text;
    sends = true;
    const isDone =
      sent.trim() === value ||
      (await workbench.change({ type: "setMeaning", table, column, text: sent.trim() }));
    sends = false;
    if (isDone && text === sent) text = null;
  }

  function pressed(event: KeyboardEvent): void {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) void send();
    else if (event.key === "Escape" && text !== null) text = null;
    else return;
    event.preventDefault();
    event.stopPropagation();
  }
</script>

<TextArea
  label={t.database.meaning}
  note={t.database.meaningNote}
  prose
  most={MOST}
  bind:value={() => text ?? value, (next) => (text = next)}
  onblur={() => void send()}
  onkeydown={pressed}
/>
