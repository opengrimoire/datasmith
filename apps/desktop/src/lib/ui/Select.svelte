<!--
  @component
  A choice from a short list. `inline` shows it as a word inside a sentence.
-->
<script lang="ts" generics="Value extends string | number">
  import Check from "@lucide/svelte/icons/check";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import { floating, outside } from "./floating.ts";
  import { moveInList } from "./list.ts";

  interface Option {
    value: Value;
    label: string;
    note?: string;
    disabled?: boolean;
  }

  interface Props {
    label: string;
    value: Value;
    options: readonly Option[];
    onchange: (value: Value) => void;
    showLabel?: boolean;
    inline?: boolean;
    disabled?: boolean;
  }

  const {
    label,
    value,
    options,
    onchange,
    showLabel = true,
    inline = false,
    disabled = false,
  }: Props = $props();

  const id = $props.id();
  let button = $state<HTMLButtonElement>();
  let surface = $state<HTMLElement>();
  let open = $state(false);
  let active = $state(-1);
  const chosen = $derived(options.find((option) => option.value === value));

  function show(): void {
    active = options.findIndex((option) => option.value === value);
    open = true;
  }

  function choose(index: number): void {
    const option = options[index];
    if (option === undefined || option.disabled === true) return;
    open = false;
    if (option.value !== value) onchange(option.value);
  }

  function pressed(event: KeyboardEvent): void {
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    if (!open) {
      if (["ArrowDown", "ArrowUp", "Enter", " "].includes(event.key)) {
        event.preventDefault();
        show();
      }
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      open = false;
    } else if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      choose(active);
    } else if (event.key === "Tab") {
      open = false;
    } else {
      const next = moveInList(event.key, options, active);
      if (next === null) return;
      event.preventDefault();
      active = next;
      surface?.children.item(next)?.scrollIntoView({ block: "nearest" });
    }
  }

  $effect(() => {
    if (open)
      return outside(
        () => [button, surface],
        () => (open = false),
      );
  });
</script>

<div class={["relative", inline ? "inline-block" : "flex min-w-0 flex-col gap-1"]}>
  <span id="{id}-label" class={showLabel && !inline ? "text-text-2" : "sr-only"}>{label}</span>
  <button
    bind:this={button}
    type="button"
    role="combobox"
    aria-haspopup="listbox"
    aria-expanded={open}
    aria-controls="{id}-list"
    aria-labelledby="{id}-label {id}-value"
    aria-activedescendant={open && active >= 0 ? `${id}-${active}` : undefined}
    {disabled}
    onclick={() => (open ? (open = false) : show())}
    onkeydown={pressed}
    class={inline
      ? "inline-flex items-center gap-0.5 rounded-md font-semibold text-accent underline decoration-dotted underline-offset-4 hover:decoration-solid disabled:text-text-3 disabled:no-underline"
      : "flex h-8 w-full min-w-0 items-center justify-between gap-2 rounded-md border border-rule-strong bg-raised px-2 text-left transition-colors duration-120 hover:bg-hover disabled:border-rule disabled:text-text-3"}
  >
    <span id="{id}-value" class="truncate">{chosen?.label ?? "–"}</span>
    {#if !inline}<ChevronDown
        size="1rem"
        strokeWidth={1.75}
        class="shrink-0 text-text-2"
        aria-hidden="true"
      />{/if}
  </button>

  {#if open && button !== undefined}
    <div
      bind:this={surface}
      {@attach floating(button, "bottom-start", !inline)}
      id="{id}-list"
      role="listbox"
      aria-labelledby="{id}-label"
      class="fixed m-0 max-w-96 overflow-y-auto rounded-lg border border-rule bg-raised py-1 text-text shadow-float"
    >
      {#each options as option, index (option.value)}
        <!-- The keyboard is handled by the button, which keeps the focus. -->
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus -->
        <div
          id="{id}-{index}"
          role="option"
          aria-selected={option.value === value}
          aria-disabled={option.disabled}
          onclick={() => choose(index)}
          onpointermove={() => (active = index)}
          class={[
            "flex min-h-8 items-start gap-2 py-1.5 pr-3 pl-2",
            index === active && option.disabled !== true && "bg-hover",
            option.disabled === true && "text-text-3",
          ]}
        >
          <span class="flex h-5 w-4 shrink-0 items-center text-accent">
            {#if option.value === value}<Check size="1rem" strokeWidth={2} aria-hidden="true" />{/if}
          </span>
          <span class="min-w-0">
            {option.label}
            {#if option.note !== undefined}
              <span class="block text-[0.78125rem] leading-4 text-text-3">{option.note}</span>
            {/if}
          </span>
        </div>
      {/each}
    </div>
  {/if}
</div>
