<!--
  @component
  When two rows say the same, and which one of them stays.
-->
<script lang="ts">
  import type { ColumnHead, StepInput } from "../../lib/api/generated/commands.ts";
  import { type DuplicatesInput, decidersOf } from "../../lib/project/input.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Select from "../../lib/ui/Select.svelte";
  import ColumnPicker from "./ColumnPicker.svelte";

  interface Props {
    input: DuplicatesInput;
    heads: readonly ColumnHead[];
    onpick: (column: string) => void;
    onchange: (input: StepInput) => void;
  }

  const { input, heads, onpick, onchange }: Props = $props();

  type Rule = DuplicatesInput["keep"]["type"];
  const SAMES = ["all", "some"] as const;
  const RULES: readonly Rule[] = ["first", "last", "largest", "smallest"];

  const t = $derived(preferences.t);
  const deciders = $derived(decidersOf(input, heads));

  function decideBy(type: Rule, column: string | undefined): void {
    if (type === "first" || type === "last") onchange({ ...input, keep: { type } });
    else if (column !== undefined) onchange({ ...input, keep: { type, column } });
  }
</script>

<Select
  label={t.forms.same}
  value={input.all ? "all" : "some"}
  options={SAMES.map((value) => ({ value, label: t.forms.sames[value] }))}
  onchange={(same: (typeof SAMES)[number]) => onchange({ ...input, all: same === "all" })}
/>
<!-- Equal rows do not differ, so nothing has to say which one stays. -->
{#if !input.all}
  <div class="flex flex-col gap-1">
    <ColumnPicker {heads} chosen={input.columns} {onpick} />
    <p class="text-[0.78125rem] leading-4 text-text-2">{t.forms.sameNote}</p>
  </div>
  <Select
    label={t.forms.stays}
    value={input.keep.type}
    options={RULES.map((value) => ({
      value,
      label: t.forms.keepsOne[value],
      disabled: value !== "first" && value !== "last" && deciders.length === 0,
    }))}
    onchange={(type: Rule) => decideBy(type, "column" in input.keep ? input.keep.column : deciders[0]?.id)}
  />
  {#if "column" in input.keep}
    {const keep = $derived(input.keep)}
    <Select
      label={t.forms.by}
      value={keep.column}
      options={deciders.map((head) => ({ value: head.id, label: head.name }))}
      onchange={(column: string) => decideBy(keep.type, column)}
    />
  {/if}
{/if}
