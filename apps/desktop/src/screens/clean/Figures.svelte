<!--
  @component
  What a step calculates for each group of rows. Each result is a new column.
-->
<script lang="ts">
  import X from "@lucide/svelte/icons/x";
  import type { ColumnHead, StepInput } from "../../lib/api/generated/commands.ts";
  import {
    type Figure,
    type GroupInput,
    SUMMARIES,
    type Summary,
    canSummarize,
    withAnotherFigure,
    withFigure,
  } from "../../lib/project/group.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { summaryText } from "../../lib/text/step.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Field from "../../lib/ui/Field.svelte";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import Select from "../../lib/ui/Select.svelte";

  interface Props {
    input: GroupInput;
    heads: readonly ColumnHead[];
    onchange: (input: StepInput) => void;
  }

  const { input, heads, onchange }: Props = $props();

  type Typed = Event & { currentTarget: HTMLInputElement };
  /** The value of the choice that is about the rows and not about a column. */
  const ROWS = "";

  const t = $derived(preferences.t);

  function change(index: number, next: Partial<Pick<Figure, "what" | "column">>): void {
    onchange(withFigure(t, input, index, next, heads));
  }

  function rename(index: number, name: string): void {
    onchange({
      ...input,
      figures: input.figures.map((figure, place) => (place === index ? { ...figure, name } : figure)),
    });
  }

  /** What a table can say about its groups. A table without numbers has no sum. */
  function summariesOf(figure: Figure): { value: Summary; label: string; disabled: boolean }[] {
    const kind = heads.find((head) => head.id === figure.column)?.kind;
    return SUMMARIES.map((what) => ({
      value: what,
      label: summaryText(t, what, kind),
      disabled: !heads.some((head) => canSummarize(what, head.kind)),
    }));
  }

  function columnsFor(what: Summary): { value: string; label: string; disabled?: boolean }[] {
    const columns = heads.map((head) => ({
      value: head.id,
      label: head.name,
      disabled: !canSummarize(what, head.kind),
    }));
    return what === "count" ? [{ value: ROWS, label: t.group.allRows }, ...columns] : columns;
  }
</script>

<div role="group" aria-label={t.group.figures} class="flex flex-col gap-4">
  {#each input.figures as figure, index (index)}
    <div class="flex items-end gap-1">
      <div class="flex min-w-0 flex-1 flex-col gap-1">
        <Select
          label={index === 0 ? t.group.what : t.group.whatAt(index + 1)}
          showLabel={index === 0}
          value={figure.what}
          options={summariesOf(figure)}
          onchange={(what: Summary) => change(index, { what })}
        />
        <Select
          label={t.group.ofAt(index + 1)}
          showLabel={false}
          value={figure.column ?? ROWS}
          options={columnsFor(figure.what)}
          onchange={(column: string) => change(index, { column: column === ROWS ? null : column })}
        />
        <Field
          label={t.group.nameAt(index + 1)}
          showLabel={false}
          placeholder={t.forms.newName}
          value={figure.name}
          oninput={(event: Typed) => rename(index, event.currentTarget.value)}
        />
      </div>
      {#if input.figures.length > 1}
        <IconButton
          label={t.group.drop(index + 1)}
          icon={X}
          onclick={() => onchange({ ...input, figures: input.figures.toSpliced(index, 1) })}
        />
      {/if}
    </div>
  {/each}
  <div class="-mt-3 -ml-3">
    <Button kind="quiet" onclick={() => onchange(withAnotherFigure(t, input, heads))}>{t.group.add}</Button>
  </div>
</div>
