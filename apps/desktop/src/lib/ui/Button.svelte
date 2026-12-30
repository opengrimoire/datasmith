<!--
  @component
  A button with a word. `main` is for the one action that a screen exists for.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";

  interface Props extends Omit<HTMLButtonAttributes, "class" | "children"> {
    kind?: "main" | "normal" | "quiet" | "danger";
    children: Snippet;
    element?: HTMLButtonElement | undefined;
  }

  let { kind = "normal", children, element = $bindable(), ...rest }: Props = $props();

  const looks = {
    main: "border-accent bg-accent text-on-accent hover:brightness-110 disabled:border-rule",
    normal: "border-rule-strong bg-raised text-text hover:bg-hover disabled:border-rule",
    quiet: "border-transparent text-accent hover:bg-hover",
    danger: "border-danger bg-raised text-danger hover:bg-hover disabled:border-rule",
  };
</script>

<button
  type="button"
  {...rest}
  bind:this={element}
  class={[
    "inline-flex h-8 shrink-0 items-center gap-1.5 rounded-md border px-3 whitespace-nowrap transition-colors duration-120",
    "disabled:bg-transparent disabled:text-text-3 disabled:brightness-100",
    looks[kind],
  ]}
>
  {@render children()}
</button>
