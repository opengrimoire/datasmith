<!--
  @component
  A step that a person writes. The table beside it shows what the step does, before it is a decision.
-->
<script lang="ts">
  import X from "@lucide/svelte/icons/x";
  import type { Separator, Side, StepInput, TableView, TrialView } from "../../lib/api/generated/commands.ts";
  import type { StepForm } from "../../lib/project/form.svelte.ts";
  import {
    MOST_PARTS,
    columnsOf,
    partName,
    withColumns,
    withPair,
    withPicked,
  } from "../../lib/project/input.ts";
  import type { LookupInput } from "../../lib/project/lookup.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { readingText, stepText } from "../../lib/text/step.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Check from "../../lib/ui/Check.svelte";
  import Field from "../../lib/ui/Field.svelte";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import Panel from "../../lib/ui/Panel.svelte";
  import Select from "../../lib/ui/Select.svelte";
  import Trouble from "../../lib/ui/Trouble.svelte";
  import ColumnPicker from "./ColumnPicker.svelte";
  import Conditions from "./Conditions.svelte";
  import Duplicates from "./Duplicates.svelte";
  import Figures from "./Figures.svelte";
  import Formula from "./Formula.svelte";
  import Lookup from "./Lookup.svelte";
  import Pivots from "./Pivots.svelte";
  import Repeated from "./Repeated.svelte";
  import Rules from "./Rules.svelte";
  import Spellings from "./Spellings.svelte";

  interface Props {
    form: StepForm;
    table: TableView;
    /** The tables where the step can look. */
    others: readonly TableView[];
    onclose: () => void;
    /** Says which rows stay in the other table, when it has more than one for the same thing. */
    onrepeated: (input: LookupInput) => void;
  }

  const { form, table, others, onclose, onrepeated }: Props = $props();

  type Case = Extract<StepInput, { type: "clean" }>["case"];
  type Typed = Event & { currentTarget: HTMLInputElement };
  const CASES = ["same", "lower", "upper", "words"] as const;
  const SEPARATORS: readonly Separator[] = [
    "space",
    "comma",
    "semicolon",
    "dash",
    "slash",
    "point",
    "colon",
    "underscore",
    "bar",
    "line",
  ];
  const SIDES: readonly Side[] = ["start", "end"];

  const t = $derived(preferences.t);
  const input = $derived(form.input);
  const heads = $derived(form.columns ?? table.columns.map((column) => ({ ...column, change: null })));
  const chosen = $derived(columnsOf(input, heads));
  /** Only texts can be cut. */
  const usable = $derived(
    input.type === "cut" ? heads.filter(({ kind }) => kind.type === "raw" || kind.type === "text") : heads,
  );

  /** What the last finished trial says. It stays until the next one is ready, so the numbers do not blink. */
  let last = $state.raw<TrialView | null>(null);
  $effect(() => {
    const trial = form.trial;
    if (form.shown === null || hasMistake) last = null;
    else if (trial !== null && (isFinished(trial) || trial.problem !== null)) last = trial;
  });
  /** True when the formula has a mistake. It stands at the formula, and the table shows the last one that worked. */
  const hasMistake = $derived(form.problem?.code === "formula");
  /** The column that a formula makes. */
  const result = $derived(
    input.type === "formula" && !hasMistake
      ? form.shown?.heads.find(({ change }) => change === "new")
      : undefined,
  );
  /** True for the steps that change cells and make no columns. The app counts these cells at the end. */
  const isInPlace = $derived(
    input.type === "clean" ||
      input.type === "replace" ||
      input.type === "fill" ||
      (input.type === "rule" && input.otherwise === "empty"),
  );
  /** The name of the table where the step looks. */
  const from = $derived(
    input.type === "lookup" ? (others.find((one) => one.id === input.table)?.name ?? "") : "",
  );
  /** The rows there that the step cannot tell apart. They need a decision before the step can work. */
  const repeated = $derived(last?.problem?.code === "not_unique" ? last.problem.rows : null);
  /** The rows that would fill the same cells of the new columns. They need a rule. */
  const shared = $derived(last?.problem?.code === "several" ? last.problem.rows : null);
  /** The rows that find nothing there. */
  const alone = $derived(last?.alone ?? null);
  /** True when the step cannot be used as it is, and another try would say the same. */
  const isBlocked = $derived(
    hasMistake || repeated !== null || shared !== null || last?.problem?.code === "result_too_large",
  );
  /** True for the steps about any number of columns. */
  const hasPicker = $derived(
    ["remove", "clean", "fill", "join", "unpivot", "group"].some((type) => type === input.type),
  );
  /** True for the steps that make other rows from the ones of the table. */
  const makesRows = $derived(input.type === "unpivot" || input.type === "pivot" || input.type === "group");
  /** The rows before and after a step that makes others, and the ones that became none. */
  const made = $derived.by(() => {
    const [before, after] = [table.count?.rows, last?.count?.rows];
    if (!makesRows || before === undefined || after === undefined) return null;
    return { before, after, gone: last?.gone?.removed ?? 0, apart: last?.count?.setAside ?? 0 };
  });
  /** The rows that the step takes. */
  const gone = $derived(makesRows ? null : (last?.gone ?? null));
  const pickerLabel = $derived.by(() => {
    if (input.type === "unpivot") return t.unpivot.columns;
    return input.type === "group" ? t.group.columns : t.forms.columns;
  });
  const cells = $derived(last?.changed?.filter((column) => column.cells > 0) ?? null);
  const saved = $derived.by(() => {
    const [before, after] = [table.count?.saved, last?.count?.saved];
    // The rows that go say it already.
    if (gone !== null) return null;
    return before === undefined || after === undefined || before === after ? null : { before, after };
  });
  const writing = $derived({ columns: table.columns, marks: preferences.marks });
  const breaks = $derived(table.steps.filter((step) => last?.breaks.includes(step.id)));

  // Another decision takes the trial away, and the form goes on with the project as it is then.
  $effect(() => {
    if (form.isLost) form.renew();
  });
  $effect(() => {
    if (form.accepts && form.trial?.ready === true) void decide();
  });

  function isFinished(trial: TrialView): boolean {
    if (isInPlace) return trial.changed !== null;
    if (["filter", "duplicates", "formula", "rule"].includes(input.type)) return trial.gone !== null;
    return input.type === "lookup" ? trial.alone !== null : trial.count !== null;
  }

  async function decide(): Promise<void> {
    if (await form.decide()) onclose();
  }

  function nameOf(column: string): string {
    return heads.find((head) => head.id === column)?.name ?? "";
  }

  function pick(column: string): void {
    form.change(withPicked(t, input, column, heads, others));
  }

  function choose(column: string): void {
    form.change(withColumns(t, input, [column], heads));
  }
</script>

{#snippet columnSelect()}
  <Select
    label={t.forms.column}
    value={chosen[0] ?? ""}
    options={usable.map((head) => ({ value: head.id, label: head.name }))}
    onchange={choose}
  />
{/snippet}

{#snippet separator(value: Separator, set: (value: Separator) => void, label: string, all: boolean)}
  <Select
    {label}
    {value}
    options={(all ? (["nothing", ...SEPARATORS] as const) : SEPARATORS).map((one) => ({
      value: one,
      label: t.forms.separators[one],
    }))}
    onchange={set}
  />
{/snippet}

<!-- A person who sees only these rows can always go back to all of them. -->
{#snippet onlyTouched(some: boolean, label: string)}
  {#if some || form.onlyTouched}
    <div class="-mx-1">
      <Check checked={form.onlyTouched} onchange={(only: boolean) => (form.onlyTouched = only)}>
        {label}
      </Check>
    </div>
  {/if}
{/snippet}

<Panel beside title={t.forms.names[form.kind]} {onclose}>
  <form
    class="flex flex-col gap-4"
    onsubmit={(event) => {
      event.preventDefault();
      form.accept();
    }}
  >
    {#if hasPicker}
      <ColumnPicker label={pickerLabel} {heads} {chosen} onpick={pick} ordered={input.type === "join"} />
    {/if}

    {#if input.type === "filter"}
      <Conditions {input} {heads} onchange={(next: StepInput) => form.change(next)} />
    {:else if input.type === "duplicates"}
      <Duplicates {input} {heads} onpick={pick} onchange={(next: StepInput) => form.change(next)} />
    {:else if input.type === "lookup"}
      <Lookup {input} {heads} {others} onchange={(next: StepInput) => form.change(next)} />
    {:else if input.type === "unpivot"}
      <Field
        label={t.unpivot.label}
        value={input.label}
        oninput={(event: Typed) => form.change({ ...input, label: event.currentTarget.value })}
      />
      <Field
        label={t.unpivot.value}
        value={input.value}
        oninput={(event: Typed) => form.change({ ...input, value: event.currentTarget.value })}
      />
      <div class="-mx-1">
        <Check checked={input.leaveOut} onchange={(leaveOut: boolean) => form.change({ ...input, leaveOut })}>
          {t.unpivot.leaveOut}
        </Check>
      </div>
    {:else if input.type === "pivot"}
      <Pivots
        {input}
        table={table.id}
        step={form.step}
        {heads}
        {shared}
        onchange={(next: StepInput) => form.change(next)}
      />
    {:else if input.type === "group"}
      <Figures {input} {heads} onchange={(next: StepInput) => form.change(next)} />
    {:else if input.type === "formula"}
      <Formula {form} {input} {heads} />
      <Field
        label={t.forms.newName}
        value={input.name}
        oninput={(event: Typed) => form.change({ ...input, name: event.currentTarget.value })}
      />
    {:else if input.type === "rule"}
      <Rules
        {input}
        table={table.id}
        step={form.step}
        {heads}
        {others}
        onchange={(next: StepInput) => form.change(next)}
      />
    {:else if input.type === "clean"}
      <div class="-mx-1">
        <Check checked={input.spaces} onchange={(spaces: boolean) => form.change({ ...input, spaces })}>
          {t.forms.spaces}
        </Check>
        <Check checked={input.accents} onchange={(accents: boolean) => form.change({ ...input, accents })}>
          {t.forms.accents}
        </Check>
      </div>
      <Select
        label={t.forms.case}
        value={input.case ?? "same"}
        options={CASES.map((value) => ({ value, label: t.forms.cases[value] }))}
        onchange={(value: NonNullable<Case> | "same") =>
          form.change({ ...input, case: value === "same" ? null : value })}
      />
    {:else if input.type === "fill"}
      <p class="text-[0.78125rem] leading-4 text-text-2">{t.forms.fillNote}</p>
    {:else if input.type === "copy"}
      {@render columnSelect()}
      <Field
        label={t.forms.newName}
        value={input.name}
        oninput={(event: Typed) => form.change({ ...input, name: event.currentTarget.value })}
      />
    {:else if input.type === "join"}
      {@render separator(
        input.between,
        (between) => form.change({ ...input, between }),
        t.forms.between,
        true,
      )}
      <Field
        label={t.forms.newName}
        value={input.name}
        oninput={(event: Typed) => form.change({ ...input, name: event.currentTarget.value })}
      />
    {:else if input.type === "cut"}
      {@render columnSelect()}
      {@render separator(input.at, (at) => form.change({ ...input, at }), t.forms.cutAt, false)}
      <Select
        label={t.forms.rest}
        value={input.from}
        options={SIDES.map((value) => ({ value, label: t.forms.rests[value] }))}
        onchange={(from: Side) => form.change({ ...input, from })}
      />
      <div role="group" aria-label={t.forms.parts} class="flex flex-col gap-1">
        <span class="text-text-2">{t.forms.parts}</span>
        {#each input.names as name, index (index)}
          <div class="flex items-center gap-1">
            <div class="min-w-0 flex-1">
              <Field
                label={t.forms.part(index + 1)}
                showLabel={false}
                value={name}
                oninput={(event: Typed) =>
                  form.change({ ...input, names: input.names.with(index, event.currentTarget.value) })}
              />
            </div>
            {#if input.names.length > 2}
              <IconButton
                label={t.forms.dropPart(index + 1)}
                icon={X}
                onclick={() => form.change({ ...input, names: input.names.toSpliced(index, 1) })}
              />
            {/if}
          </div>
        {/each}
        {#if input.names.length < MOST_PARTS}
          <div class="-ml-3">
            <Button
              kind="quiet"
              onclick={() =>
                form.change({
                  ...input,
                  names: [...input.names, partName(input, input.names.length, heads)],
                })}
            >
              {t.forms.addPart}
            </Button>
          </div>
        {/if}
      </div>
    {:else if input.type === "replace" && form.kind === "spellings"}
      <Spellings {form} {input} table={table.id} {heads} onchange={(next: StepInput) => form.change(next)} />
    {:else if input.type === "replace"}
      {@render columnSelect()}
      <div role="group" aria-label={t.forms.pairs} class="flex flex-col gap-1">
        <div class="flex gap-1 text-text-2">
          <span class="flex-1">{t.forms.from}</span><span class="flex-1">{t.forms.to}</span>
          <span class="w-8"></span>
        </div>
        <!-- The last line is always empty, for the next pair. -->
        {#each [...input.pairs, null] as pair, index (index)}
          <div class="flex items-center gap-1">
            {#each ["from", "to"] as const as side (side)}
              <div class="min-w-0 flex-1">
                <Field
                  label={t.forms.pair[side](index + 1)}
                  showLabel={false}
                  data
                  value={pair?.[side] ?? ""}
                  placeholder={side === "to" && pair !== null ? t.forms.toMissing : undefined}
                  oninput={(event: Typed) => {
                    const text = event.currentTarget.value;
                    const change = side === "from" ? { from: text } : { to: text === "" ? null : text };
                    form.change({ ...input, pairs: withPair(input.pairs, index, change) });
                  }}
                />
              </div>
            {/each}
            <span class="w-8">
              {#if pair !== null}
                <IconButton
                  label={t.forms.dropPair(index + 1)}
                  icon={X}
                  onclick={() => form.change({ ...input, pairs: input.pairs.toSpliced(index, 1) })}
                />
              {/if}
            </span>
          </div>
        {/each}
      </div>
    {/if}

    <div class="flex flex-col gap-3" aria-live="polite">
      {#if form.problem !== null && !hasMistake}
        <Trouble problem={form.problem} onretry={() => form.renew()} />
      {:else if repeated !== null && input.type === "lookup"}
        <Repeated table={from} rows={repeated} onchoose={() => onrepeated(input)} />
      {:else if last?.problem != null && shared === null}
        <Trouble problem={last.problem} onretry={() => form.renew()} />
      {/if}
      <!-- The names stand above. Only a type that is not text says something new. -->
      {#if last?.made.some((column) => column.open || column.to.type !== "text") === true}
        <ul class="flex flex-col gap-1" aria-label={t.forms.made}>
          {#each last.made as column (column.id)}
            <li class="flex items-baseline justify-between gap-2">
              <span class="min-w-0 truncate" title={column.name}>{column.name}</span>
              <span class="shrink-0 text-text-2">
                {readingText(t, column.to)}
                {#if column.open}
                  <span
                    class="font-semibold text-problem"
                    title={t.table.question}
                    aria-label={t.table.question}
                  >
                    ?
                  </span>
                {/if}
              </span>
            </li>
          {/each}
        </ul>
      {/if}
      {#if cells !== null && isInPlace}
        {#if cells.length === 0}
          <p class="text-text-2">{t.forms.nothingChanges}</p>
        {:else}
          <ul class="flex flex-col gap-1" aria-label={t.forms.changes}>
            {#each cells as one (one.column)}
              <li class="flex items-baseline justify-between gap-2">
                <span class="min-w-0 truncate" title={nameOf(one.column)}>{nameOf(one.column)}</span>
                <span class="shrink-0 text-text-2">{t.forms.cells(one.cells)}</span>
              </li>
            {/each}
          </ul>
        {/if}
        {@render onlyTouched(cells.length > 0, t.forms.onlyTouched)}
      {/if}
      {#if result !== undefined}
        <p class="flex items-baseline justify-between gap-2">
          <span class="min-w-0 truncate" title={result.name}>{result.name}</span>
          <span class="shrink-0 text-text-2">{t.kinds[result.kind.type]}</span>
        </p>
      {/if}
      {#if gone !== null && input.type === "formula"}
        {#if gone.setAside > 0}<p class="text-problem">{t.formula.aside(gone.setAside)}</p>{/if}
        {@render onlyTouched(gone.setAside > 0, t.formula.onlyAside)}
      {:else if gone !== null && input.type === "rule"}
        {#if gone.setAside > 0}
          <p class="text-problem">{t.rules.fails(gone.setAside)}</p>
        {:else}
          <p>{t.rules.allPass}</p>
        {/if}
        {@render onlyTouched(gone.setAside > 0, t.rules.onlyFailing)}
      {:else if gone !== null}
        {#if gone.removed > 0 || gone.setAside === 0}
          <p>{gone.removed === 0 ? t.forms.nothingGoes : t.forms.goes(gone.removed)}</p>
        {/if}
        {#if gone.setAside > 0}<p class="text-problem">{t.forms.ties(gone.setAside)}</p>{/if}
        {@render onlyTouched(gone.removed + gone.setAside > 0, t.forms.onlyGoing)}
      {/if}
      {#if alone !== null}
        {#if alone.withoutPartner > 0}<p>{t.lookup.withoutPartner(alone.withoutPartner, from)}</p>{/if}
        {#if alone.withoutValue > 0}<p>{t.lookup.withoutValue(alone.withoutValue)}</p>{/if}
        {#if alone.withoutPartner + alone.withoutValue === 0}<p>{t.lookup.allFound(from)}</p>{/if}
        {@render onlyTouched(alone.withoutPartner + alone.withoutValue > 0, t.lookup.onlyAlone)}
      {/if}
      {#if made !== null}
        <p>{t.forms.becomes(made.before, made.after)}</p>
        {#if input.type !== "unpivot"}
          {#if made.apart > 0}<p class="text-problem">{t.group.partial(made.apart)}</p>{/if}
        {:else if made.gone > 0}
          <p>{t.unpivot.gone(made.gone)}</p>
        {/if}
      {:else if saved !== null}
        <p>{t.forms.saved(saved.before, saved.after)}</p>
      {/if}
      {#if breaks.length > 0}
        <div class="text-problem">
          <p>{t.forms.breaks(breaks.length)}</p>
          <ul class="mt-1 list-disc pl-4">
            {#each breaks as step (step.id)}<li class="wrap-break-word">
                {stepText(t, step, writing)}
              </li>{/each}
          </ul>
        </div>
      {/if}
    </div>

    <div class="flex gap-2">
      <Button kind="main" type="submit" disabled={!form.canAccept || form.accepts || isBlocked}>
        {form.step === null ? t.forms.accept : t.forms.change}
      </Button>
      <Button kind="quiet" onclick={onclose}>{t.common.cancel}</Button>
    </div>
  </form>
</Panel>
