<!--
  @component
  A text field that sends its text with Enter, or when the person leaves it. The text stays until it was sent.
-->
<script lang="ts">
  import Field from "./Field.svelte";

  interface Props {
    label: string;
    /** What the field shows while nobody writes. */
    value: string;
    note?: string | undefined;
    data?: boolean;
    inputmode?: "text" | "numeric";
    /** Gets the text without spaces around it, and says whether the text is not needed anymore. */
    onsend: (text: string) => Promise<boolean>;
  }

  const { label, value, note, data = false, inputmode = "text", onsend }: Props = $props();

  let text = $state<string | null>(null);
  let sends = false;

  async function send(): Promise<void> {
    if (text === null || sends) return;
    const sent = text;
    sends = true;
    const isDone = sent.trim() === value || (await onsend(sent.trim()));
    sends = false;
    if (isDone && text === sent) text = null;
  }

  function pressed(event: KeyboardEvent): void {
    if (event.key === "Enter" && !event.isComposing) void send();
    else if (event.key === "Escape") text = null;
  }
</script>

<Field
  {label}
  {data}
  {inputmode}
  {note}
  bind:value={() => text ?? value, (next) => (text = next)}
  onblur={() => void send()}
  onkeydown={pressed}
/>
