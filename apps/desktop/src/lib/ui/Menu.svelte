<!--
  @component
  A list of actions next to an element or the pointer. It exists only while it is open.
-->
<script lang="ts">
  import { type Anchor, floating, outside } from "./floating.ts";
  import { moveInList } from "./list.ts";

  interface Action {
    label: string;
    act: () => void;
    /** The keys that do the same. */
    keys?: string;
    disabled?: boolean;
    danger?: boolean;
    /** True to draw a line above. */
    apart?: boolean;
  }

  interface Props {
    label: string;
    anchor: Anchor;
    actions: readonly Action[];
    onclose: () => void;
  }

  const { label, anchor, actions, onclose }: Props = $props();

  let surface = $state<HTMLElement>();
  let active = $state(-1);

  /** Takes the focus while the menu exists, and gives it back. */
  function focus(node: HTMLElement): () => void {
    const before = document.activeElement;
    node.focus();
    return () => {
      const lost = document.activeElement === document.body || document.activeElement === null;
      if (lost && before instanceof HTMLElement) before.focus();
    };
  }

  function run(index: number): void {
    const action = actions[index];
    if (action === undefined || action.disabled === true) return;
    onclose();
    action.act();
  }

  function pressed(event: KeyboardEvent): void {
    event.stopPropagation();
    if (event.key === "Escape" || event.key === "Tab") {
      event.preventDefault();
      onclose();
    } else if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      run(active);
    } else {
      const next = moveInList(event.key, actions, active);
      if (next === null) return;
      event.preventDefault();
      active = next;
    }
  }

  const id = $props.id();
  $effect(() => outside(() => [surface, anchor instanceof Element ? anchor : undefined], onclose));
</script>

<div
  bind:this={surface}
  {@attach floating(anchor, "bottom-start")}
  {@attach focus}
  role="menu"
  aria-label={label}
  aria-activedescendant={active >= 0 ? `${id}-${active}` : undefined}
  tabindex="-1"
  onkeydown={pressed}
  class="fixed m-0 min-w-48 max-w-96 overflow-y-auto rounded-md border border-rule bg-raised py-1 text-text shadow-float focus-visible:outline-none"
>
  {#each actions as action, index (action.label)}
    {#if action.apart === true}<div role="separator" class="my-1 border-t border-rule"></div>{/if}
    <!-- The keyboard is handled by the menu, which keeps the focus. -->
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <div
      id="{id}-{index}"
      role="menuitem"
      tabindex="-1"
      aria-disabled={action.disabled}
      onclick={() => run(index)}
      onpointermove={() => (active = index)}
      class={[
        "flex h-8 items-center justify-between gap-6 px-3 whitespace-nowrap",
        index === active && action.disabled !== true && "bg-hover",
        action.disabled === true ? "text-text-3" : action.danger === true && "text-danger",
      ]}
    >
      <span class="truncate">{action.label}</span>
      {#if action.keys !== undefined}<span class="text-[0.78125rem] text-text-3">{action.keys}</span>{/if}
    </div>
  {/each}
</div>
