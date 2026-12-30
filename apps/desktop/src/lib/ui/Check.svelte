<!--
  @component
  A choice that is on or off, with its label.
-->
<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    checked: boolean;
    onchange: (checked: boolean) => void;
    disabled?: boolean;
    children: Snippet;
  }

  const { checked, onchange, disabled = false, children }: Props = $props();
</script>

<label
  class={[
    "flex min-h-7 min-w-0 items-center gap-2 rounded-md px-1",
    disabled ? "text-text-3" : "cursor-pointer hover:bg-hover",
  ]}
>
  <input
    type="checkbox"
    {checked}
    {disabled}
    onchange={(event) => onchange(event.currentTarget.checked)}
    class="size-4 shrink-0 accent-accent"
  />
  {@render children()}
</label>
