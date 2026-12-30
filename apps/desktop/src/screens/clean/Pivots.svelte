<!--
  @component
  The values of a column that become columns, and what fills them.
-->
<script lang="ts">
  import { call } from "../../lib/api/client.ts";
  import type { ColumnHead, StepInput, Summary, ValuesView } from "../../lib/api/generated/commands.ts";
  import { SUMMARIES, canSummarize } from "../../lib/project/group.ts";
  import {
    type PivotInput,
    keysFor,
    linesOf,
    withLabels,
    withPivotPicked,
    withPlace,
  } from "../../lib/project/pivot.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { show } from "../../lib/table/format.ts";
  import { summaryText } from "../../lib/text/step.ts";
  import Check from "../../lib/ui/Check.svelte";
  import { dependOn } from "../../lib/ui/depend.ts";
  import Field from "../../lib/ui/Field.svelte";
  import { Latest } from "../../lib/ui/latest.svelte.ts";
  import Select from "../../lib/ui/Select.svelte";
  import Trouble from "../../lib/ui/Trouble.svelte";
  import ColumnPicker from "./ColumnPicker.svelte";

  interface Props {
    input: PivotInput;
    table: string;
    /** The step that changes, or `null` for a new one. */
    step: string | null;
    heads: readonly ColumnHead[];
    /** The rows that would fill the same cells, when the person has to say what counts. */
    shared: number | null;
    onchange: (input: StepInput) => void;
  }

  const { input, table, step, heads, shared, onchange }: Props = $props();

  type Typed = Event & { currentTarget: HTMLInputElement };
  /** The choice that leaves the decision to the person each time. */
  const ASK = "ask";

  const t = $derived(preferences.t);
  const kindOf = (column: string): ColumnHead["kind"] =>
    heads.find((head) => head.id === column)?.kind ?? { type: "raw" };
  const write = $derived((text: string) => show(text, kindOf(input.label), preferences.marks, t.values));

  const found = new Latest<{ column: string; view: ValuesView }>();
  const label = $derived(input.label);
  $effect(() => {
    // The app reads the values in its own time.
    dependOn(workbench.project?.status.changes);
    ask();
  });

  function ask(): void {
    const column = label;
    // A new step is after the others. The column goes away at the moment when the step becomes a decision.
    const now = workbench.project?.tables.find((one) => one.id === table)?.columns;
    const isGone = step === null && now?.some((one) => one.id === column) !== true;
    if (column === "" || isGone) return;
    const where = { table, step, column };
    void found.ask(async () => ({ column, view: await call("values", where) }));
  }

  const answer = $derived(found.value?.column === label && found.value.view.ready ? found.value.view : null);
  const lines = $derived(linesOf(input, answer === null || answer.more ? [] : answer.values));

  /** The column whose values the person already has. A new column starts with all of them. */
  let started = "";
  $effect(() => {
    if (input.to.length > 0) started = label;
    if (answer === null || answer.more || answer.values.length === 0 || started === label) return;
    started = label;
    onchange(withLabels(input, lines, new Set(answer.values), heads, write));
  });

  function use(text: string, isUsed: boolean): void {
    const texts = lines.filter((line) => (line.text === text ? isUsed : line.name !== null));
    onchange(withLabels(input, lines, new Set(texts.map((line) => line.text)), heads, write));
  }

  function rename(text: string, name: string): void {
    onchange({ ...input, to: input.to.map((one) => (one.text === text ? { text, name } : one)) });
  }

  function columnsWithout(other: string): { value: string; label: string; disabled: boolean }[] {
    return heads.map((head) => ({ value: head.id, label: head.name, disabled: head.id === other }));
  }

  const rules = $derived<{ value: Summary | typeof ASK; label: string }[]>([
    { value: ASK, label: t.pivot.ask },
    ...SUMMARIES.filter((what) => canSummarize(what, kindOf(input.value))).map((what) => ({
      value: what,
      label: summaryText(t, what, kindOf(input.value)),
    })),
  ]);
</script>

<Select
  label={t.pivot.label}
  value={input.label}
  options={columnsWithout(input.value)}
  onchange={(column: string) => onchange(withPlace(input, { label: column }, heads))}
/>
<Select
  label={t.pivot.value}
  value={input.value}
  options={columnsWithout(input.label)}
  onchange={(column: string) => onchange(withPlace(input, { value: column }, heads))}
/>
{#if shared !== null || input.several !== null}
  <div class="flex flex-col gap-1">
    <Select
      label={t.pivot.several}
      value={input.several ?? ASK}
      options={rules}
      onchange={(rule: Summary | typeof ASK) => onchange({ ...input, several: rule === ASK ? null : rule })}
    />
    {#if shared !== null && input.several === null}
      <p role="alert" class="text-problem">{t.pivot.shared(shared)}</p>
    {/if}
  </div>
{/if}
{#if found.problem !== null}
  <Trouble problem={found.problem} onretry={ask} />
{:else if answer?.more === true}
  <p class="text-problem">{t.pivot.tooMany(answer.values.length)}</p>
{:else if answer?.values.length === 0}
  <p class="text-problem">{t.pivot.noValues}</p>
{/if}
{#if lines.length > 0}
  <div role="group" aria-label={t.pivot.made} class="flex flex-col gap-1">
    <span class="text-text-2">{t.pivot.made}</span>
    <div class="-ml-1 flex max-h-80 flex-col gap-1 overflow-y-auto">
      {#each lines as line (line.text)}
        {const text = $derived(write(line.text))}
        <div class="flex min-h-8 items-center gap-1">
          <div class="min-w-0 flex-1">
            <Check checked={line.name !== null} onchange={(isUsed: boolean) => use(line.text, isUsed)}>
              <span class="min-w-0 flex-1 truncate" title={text}>{text}</span>
            </Check>
          </div>
          {#if line.name !== null}
            <div class="w-36 shrink-0">
              <Field
                label={t.pivot.nameOf(text)}
                showLabel={false}
                placeholder={t.forms.newName}
                value={line.name}
                oninput={(event: Typed) => rename(line.text, event.currentTarget.value)}
              />
            </div>
          {/if}
        </div>
      {/each}
    </div>
  </div>
{/if}
<ColumnPicker
  label={t.group.columns}
  heads={keysFor(input, heads)}
  chosen={input.columns}
  onpick={(column: string) => onchange(withPivotPicked(input, column, heads))}
/>
