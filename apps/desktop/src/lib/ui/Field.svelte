<!--
  @component
  A text field with its label. A problem stands below it, in words.
-->
<script lang="ts">
  import type { HTMLInputAttributes } from "svelte/elements";

  interface Props extends Omit<HTMLInputAttributes, "class" | "id" | "value"> {
    label: string;
    value: string;
    /** False when the label is already visible in another form. */
    showLabel?: boolean;
    note?: string | undefined;
    problem?: string | undefined;
    /** True for values of the data, which need letters that cannot be confused. */
    data?: boolean;
    element?: HTMLInputElement | undefined;
  }

  let {
    label,
    value = $bindable(),
    showLabel = true,
    note,
    problem,
    data = false,
    element = $bindable(),
    ...rest
  }: Props = $props();

  const id = $props.id();
  const below = $derived(problem ?? note);
</script>

<div class="relative flex min-w-0 flex-col gap-1">
  <label for={id} class={showLabel ? "text-text-2" : "sr-only"}>{label}</label>
  <input
    type="text"
    autocomplete="off"
    spellcheck="false"
    {...rest}
    {id}
    bind:value
    bind:this={element}
    aria-invalid={problem === undefined ? undefined : "true"}
    aria-describedby={below === undefined ? undefined : `${id}-below`}
    class={[
      "h-8 w-full min-w-0 rounded-md border bg-raised px-2 text-text transition-colors duration-120 placeholder:text-text-3 focus:border-accent disabled:text-text-3",
      data && "font-mono text-[0.8125rem]",
      problem === undefined ? "border-rule-strong" : "border-problem",
    ]}
  />
  {#if below !== undefined}
    <p
      id="{id}-below"
      class={["text-[0.78125rem] leading-4", problem === undefined ? "text-text-3" : "text-problem"]}
    >
      {below}
    </p>
  {/if}
</div>
