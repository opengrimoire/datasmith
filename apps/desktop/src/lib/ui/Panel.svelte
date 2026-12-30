<!--
  @component
  The column at the right. In a narrow window it covers the table, and its button says how to go back. When the table
  shows what the panel does, it covers the table only in a window that has no place for both.
  Its parent must be a container with the name `work`.
-->
<script lang="ts">
  import ArrowLeft from "@lucide/svelte/icons/arrow-left";
  import X from "@lucide/svelte/icons/x";
  import type { Snippet } from "svelte";
  import { preferences } from "../settings/preferences.svelte.ts";
  import Button from "./Button.svelte";
  import IconButton from "./IconButton.svelte";

  interface Props {
    title: string;
    /** True when a person needs the table while the panel is open. */
    beside?: boolean;
    onclose: () => void;
    children: Snippet;
  }

  const { title, beside = false, onclose, children }: Props = $props();
</script>

<aside
  aria-label={title}
  class={[
    "absolute inset-0 z-10 flex min-h-0 flex-col overflow-y-auto border-rule bg-surface p-4",
    beside
      ? "@min-[38rem]/work:static @min-[38rem]/work:w-[18.75rem] @min-[38rem]/work:shrink-0 @min-[38rem]/work:border-l"
      : "@min-[53.75rem]/work:static @min-[53.75rem]/work:w-[18.75rem] @min-[53.75rem]/work:shrink-0 @min-[53.75rem]/work:border-l",
  ]}
>
  <div class={["mb-2", beside ? "@min-[38rem]/work:hidden" : "@min-[53.75rem]/work:hidden"]}>
    <Button kind="quiet" onclick={onclose}>
      <ArrowLeft size="1rem" strokeWidth={1.75} aria-hidden="true" />
      {preferences.t.common.back}
    </Button>
  </div>
  <div class="flex items-start justify-between gap-2">
    <h2 class="min-w-0 pt-1 text-[0.9375rem] leading-[1.375rem] font-semibold break-words">{title}</h2>
    <div class={["hidden", beside ? "@min-[38rem]/work:block" : "@min-[53.75rem]/work:block"]}>
      <IconButton label={preferences.t.common.close} keys="Esc" icon={X} onclick={onclose} />
    </div>
  </div>
  <div class="mt-2 min-w-0">{@render children()}</div>
</aside>
