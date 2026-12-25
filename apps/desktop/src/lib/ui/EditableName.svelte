<!--
  @component
  A name that becomes a field when the person chooses it.
-->
<script lang="ts">
  import Field from "./Field.svelte";

  interface Props {
    /** What the name is of, and what a click does. */
    label: string;
    value: string;
    onchange: (value: string) => void;
    /** The look of the name. */
    look?: string;
  }

  const { label, value, onchange, look = "" }: Props = $props();

  let text = $state<string | null>(null);
  let element = $state<HTMLInputElement>();

  function edit(): void {
    text = value;
  }

  function finish(): void {
    const name = text?.trim() ?? "";
    text = null;
    if (name !== "" && name !== value) onchange(name);
  }

  function pressed(event: KeyboardEvent): void {
    if (event.key === "Enter") finish();
    else if (event.key === "Escape") text = null;
    else return;
    event.stopPropagation();
  }

  $effect(() => {
    element?.select();
  });
</script>

{#if text === null}
  <button
    type="button"
    title={label}
    aria-label="{value}. {label}"
    onclick={edit}
    class={[
      "block max-w-full min-w-0 truncate rounded text-left hover:underline hover:decoration-dotted hover:underline-offset-4",
      look,
    ]}
  >
    {value}
  </button>
{:else}
  <Field {label} showLabel={false} bind:value={text} bind:element onblur={finish} onkeydown={pressed} />
{/if}
