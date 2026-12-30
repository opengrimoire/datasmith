<!--
  @component
  A field for a text that can have several lines: a value of the data, or prose. A problem stands below it, in words.
-->
<script lang="ts">
  interface Props {
    label: string;
    value: string;
    disabled?: boolean;
    /** The text is of the person, and not a value of the data. */
    prose?: boolean;
    /** The most letters. */
    most?: number | undefined;
    note?: string | undefined;
    problem?: string | undefined;
    element?: HTMLTextAreaElement | undefined;
    onblur?: () => void;
    onkeydown?: (event: KeyboardEvent) => void;
  }

  let {
    label,
    value = $bindable(),
    disabled = false,
    prose = false,
    most,
    note,
    problem,
    element = $bindable(),
    onblur,
    onkeydown,
  }: Props = $props();

  /** Letters that fit in a line of the narrowest field, and the most lines before it scrolls. */
  const LINE = 32;
  const MOST_LINES = 8;

  const id = $props.id();
  const below = $derived(problem ?? note);
  const rows = $derived.by(() => {
    let rows = 0;
    for (const line of value.split("\n")) {
      rows += Math.max(1, Math.ceil(line.length / LINE));
      if (rows >= MOST_LINES) return MOST_LINES;
    }
    return rows;
  });
</script>

<div class="flex min-w-0 flex-col gap-1">
  <label for={id} class="text-text-2">{label}</label>
  <textarea
    {id}
    {rows}
    {disabled}
    maxlength={most}
    autocomplete="off"
    spellcheck={prose}
    {onblur}
    {onkeydown}
    bind:value
    bind:this={element}
    aria-invalid={problem === undefined ? undefined : "true"}
    aria-describedby={below === undefined ? undefined : `${id}-below`}
    class={[
      "w-full min-w-0 resize-none rounded-md border bg-raised px-2 py-[0.3125rem] leading-5 text-text transition-colors duration-120 focus:border-accent disabled:text-text-3",
      prose ? "" : "font-mono text-[0.8125rem]",
      problem === undefined ? "border-rule-strong" : "border-problem",
    ]}></textarea>
  {#if below !== undefined}
    <p
      id="{id}-below"
      class={["text-[0.78125rem] leading-4", problem === undefined ? "text-text-3" : "text-problem"]}
    >
      {below}
    </p>
  {/if}
</div>
