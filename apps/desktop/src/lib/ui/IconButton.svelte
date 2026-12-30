<!--
  @component
  A button for an action without room for a word. Its name is in the tooltip and for a screen reader.
-->
<script lang="ts">
  import type { Component } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";
  import { tip } from "./tip.ts";

  interface Props extends Omit<HTMLButtonAttributes, "class" | "children" | "aria-label"> {
    label: string;
    /** The keys that do the same. */
    keys?: string;
    icon: Component<{ size?: number | string; strokeWidth?: number | string; "aria-hidden"?: "true" }>;
  }

  const { label, keys, icon: Icon, ...rest }: Props = $props();
</script>

<button
  type="button"
  {...rest}
  aria-label={label}
  {@attach tip(keys === undefined ? label : `${label} (${keys})`)}
  class="inline-flex size-8 shrink-0 items-center justify-center rounded-md text-text-2 transition-colors duration-120 hover:bg-hover hover:text-text disabled:bg-transparent disabled:text-text-3 disabled:opacity-60"
>
  <Icon size="1rem" strokeWidth={1.75} aria-hidden="true" />
</button>
