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
    /** Saves another name, and says whether it worked. The field stays when it did not. */
    onchange: (value: string) => Promise<boolean>;
    /** The look of the name. */
    look?: string;
  }

  const { label, value, onchange, look = "" }: Props = $props();

  let text = $state<string | null>(null);
  let element = $state<HTMLInputElement>();
  let sends = false;
  /** True when the field had the focus at its end, so the name gets it back. */
  let keepsFocus = false;

  function edit(): void {
    text = value;
  }

  function close(): void {
    keepsFocus = element !== undefined && document.activeElement === element;
    text = null;
  }

  async function finish(): Promise<void> {
    if (text === null || sends) return;
    const name = text.trim();
    sends = true;
    const isDone = name === "" || name === value || (await onchange(name));
    sends = false;
    if (isDone) close();
  }

  function pressed(event: KeyboardEvent): void {
    if (event.key === "Enter" && !event.isComposing) void finish();
    else if (event.key === "Escape") close();
    else return;
    event.stopPropagation();
  }

  function takeFocus(node: HTMLElement): void {
    if (keepsFocus) node.focus();
    keepsFocus = false;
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
    {@attach takeFocus}
    class={[
      "block max-w-full min-w-0 truncate rounded-md text-left hover:underline hover:decoration-dotted hover:underline-offset-4",
      look,
    ]}
  >
    {value}
  </button>
{:else}
  <Field
    {label}
    showLabel={false}
    bind:value={text}
    bind:element
    onblur={() => void finish()}
    onkeydown={pressed}
  />
{/if}
