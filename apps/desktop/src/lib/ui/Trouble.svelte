<!--
  @component
  A problem in one sentence, in the place where it happened, with a way to go on.
-->
<script lang="ts">
  import type { Problem } from "../api/generated/commands.ts";
  import { preferences } from "../settings/preferences.svelte.ts";
  import { problemText } from "../text/problem.ts";
  import Button from "./Button.svelte";

  /** Every problem has at least one way to go on. */
  type Props = { problem: Problem } & (
    | {
        /** Tries it again. */
        onretry: () => void;
        onclose?: undefined;
      }
    | {
        /** Hides the problem. */
        onclose: () => void;
        onretry?: undefined;
      }
  );

  const { problem, onretry, onclose }: Props = $props();
  const t = $derived(preferences.t);
</script>

<div role="alert" class="flex min-w-0 flex-wrap items-center gap-x-2 text-danger">
  <p class="min-w-0 py-1">{problemText(t, problem)}</p>
  {#if onretry !== undefined}<Button kind="quiet" onclick={onretry}>{t.common.retry}</Button>{/if}
  {#if onclose !== undefined}<Button kind="quiet" onclick={onclose}>{t.common.close}</Button>{/if}
</div>
