<!--
  @component
  The conditions of a step that takes rows, one below the other.
-->
<script lang="ts">
  import X from "@lucide/svelte/icons/x";
  import type {
    ColumnHead,
    ColumnKind,
    ConditionInput,
    StepInput,
  } from "../../lib/api/generated/commands.ts";
  import { type Test, conditionOf, testsOf, valuesOf, withValue } from "../../lib/project/condition.ts";
  import { withConditionColumn } from "../../lib/project/input.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { testText } from "../../lib/text/step.ts";
  import Button from "../../lib/ui/Button.svelte";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import Select from "../../lib/ui/Select.svelte";
  import ValueField from "./ValueField.svelte";

  type Filter = Extract<StepInput, { type: "filter" }>;
  interface Props {
    input: Filter;
    heads: readonly ColumnHead[];
    onchange: (input: Filter) => void;
  }

  const { input, heads, onchange }: Props = $props();

  const t = $derived(preferences.t);

  function kindOf(column: string): ColumnKind {
    return heads.find((head) => head.id === column)?.kind ?? { type: "raw" };
  }

  function change(index: number, condition: ConditionInput): void {
    onchange({ ...input, conditions: input.conditions.with(index, condition) });
  }
</script>

<Select
  label={t.forms.rows}
  value={input.keep ? "keep" : "remove"}
  options={(["keep", "remove"] as const).map((value) => ({ value, label: t.forms.keeps[value] }))}
  onchange={(value: "keep" | "remove") => onchange({ ...input, keep: value === "keep" })}
/>
{#if input.conditions.length > 1}
  <Select
    label={t.forms.allOrAny}
    showLabel={false}
    value={input.any ? "any" : "all"}
    options={(["all", "any"] as const).map((value) => ({ value, label: t.forms[value] }))}
    onchange={(value: "all" | "any") => onchange({ ...input, any: value === "any" })}
  />
{/if}

{#each input.conditions as condition, index (index)}
  {const kind = $derived(kindOf(condition.column))}
  {const values = $derived(valuesOf(condition))}
  <div
    role="group"
    aria-label={t.forms.condition(index + 1)}
    class={["flex flex-col gap-1", index > 0 && "border-t border-rule pt-4"]}
  >
    <div class="flex items-center gap-1">
      <div class="min-w-0 flex-1">
        <Select
          label={t.forms.column}
          showLabel={false}
          value={condition.column}
          options={heads.map((head) => ({ value: head.id, label: head.name }))}
          onchange={(column: string) => onchange(withConditionColumn(input, index, column, heads))}
        />
      </div>
      {#if input.conditions.length > 1}
        <IconButton
          label={t.forms.dropCondition(index + 1)}
          icon={X}
          onclick={() => onchange({ ...input, conditions: input.conditions.toSpliced(index, 1) })}
        />
      {/if}
    </div>
    {#if condition.column !== ""}
      <Select
        label={t.forms.test}
        showLabel={false}
        value={condition.type}
        options={testsOf(kind).map((value) => ({ value, label: testText(t, value, kind) }))}
        onchange={(test: Test) => change(index, conditionOf(condition.column, test, values))}
      />
      {#if condition.type === "oneOf" && kind.type === "boolean"}
        <Select
          label={t.forms.value(1)}
          showLabel={false}
          value={values[0] ?? ""}
          options={(["true", "false"] as const).map((value) => ({
            value,
            label: value === "true" ? t.values.yes : t.values.no,
          }))}
          onchange={(value: string) => change(index, withValue(condition, 0, value))}
        />
      {:else if "values" in condition}
        <!-- The last field is always empty, for the next value. -->
        {#each [...condition.values, ""] as value, place (place)}
          <div class="flex items-center gap-1">
            <span class="w-5 shrink-0 text-center text-text-2">{place > 0 ? t.forms.or : ""}</span>
            <div class="min-w-0 flex-1">
              <ValueField
                label={t.forms.value(place + 1)}
                {kind}
                {value}
                onchange={(value: string) => change(index, withValue(condition, place, value))}
              />
            </div>
            <span class="w-8 shrink-0">
              {#if place < condition.values.length}
                <IconButton
                  label={t.forms.dropPair(place + 1)}
                  icon={X}
                  onclick={() =>
                    change(index, { ...condition, values: condition.values.toSpliced(place, 1) })}
                />
              {/if}
            </span>
          </div>
        {/each}
      {:else if condition.type !== "empty" && condition.type !== "notEmpty"}
        <ValueField
          label={t.forms.value(1)}
          {kind}
          value={values[0] ?? ""}
          onchange={(value: string) => change(index, withValue(condition, 0, value))}
        />
      {/if}
    {/if}
  </div>
{/each}
<div class="-ml-3">
  <Button
    kind="quiet"
    onclick={() => onchange({ ...input, conditions: [...input.conditions, conditionOf("", "oneOf")] })}
  >
    {t.forms.addCondition}
  </Button>
</div>
