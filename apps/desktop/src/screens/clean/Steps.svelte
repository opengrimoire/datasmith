<!--
  @component
  The steps of a table with the rows that each one takes. The sum always gives the saved rows.
-->
<script lang="ts">
  import Ellipsis from "@lucide/svelte/icons/ellipsis";
  import PencilLine from "@lucide/svelte/icons/pencil-line";
  import Plus from "@lucide/svelte/icons/plus";
  import X from "@lucide/svelte/icons/x";
  import { tick } from "svelte";
  import type {
    StepView,
    SuggestionView,
    TableView,
    Taken,
    Taker,
  } from "../../lib/api/generated/commands.ts";
  import { editStep } from "../../lib/project/edit.ts";
  import { helper } from "../../lib/project/helper.svelte.ts";
  import { type Addition, additionsOf, isStepKind, startInput } from "../../lib/project/input.ts";
  import { readable } from "../../lib/project/lookup.ts";
  import type { Place } from "../../lib/project/place.svelte.ts";
  import { withoutPartnerText } from "../../lib/project/relations.ts";
  import { openSuggestion, suggestedColumns, suggestionText } from "../../lib/project/suggestions.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { Attempt } from "../../lib/ui/attempt.svelte.ts";
  import Trouble from "../../lib/ui/Trouble.svelte";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { stepText } from "../../lib/text/step.ts";
  import Button from "../../lib/ui/Button.svelte";
  import EditableName from "../../lib/ui/EditableName.svelte";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import Menu from "../../lib/ui/Menu.svelte";
  import Helper from "./Helper.svelte";
  import StepList from "./StepList.svelte";

  interface Props {
    table: TableView;
    /** All tables of the project. */
    tables: readonly TableView[];
    place: Place;
  }

  const { table, tables, place }: Props = $props();

  /** Steps without an effect on the rows that are visible before the list becomes shorter. */
  const MOST_QUIET = 6;

  const t = $derived(preferences.t);
  let asks = $state(false);
  const opening = new Attempt();
  // Without a way that a person chose, nothing shows the help of a model.
  if (helper.view === null) void helper.load().catch(() => undefined);
  /** The steps of an answer that the person did not open yet. They wait while another step is open. */
  const proposed = $derived(
    place.form === null ? helper.waiting(workbench.project?.key ?? "", table.id) : null,
  );
  const quiet = $derived(
    table.steps.filter(
      (step) =>
        step.took === 0 &&
        !makesRows(step) &&
        unclearIn(step, "tie") === 0 &&
        unclearIn(step, "noKey") === 0 &&
        aloneOf(step) === 0 &&
        !step.open &&
        !step.off &&
        step.broken === null,
    ),
  );
  let showsQuiet = $state(false);
  const isShort = $derived(quiet.length > MOST_QUIET && !showsQuiet);
  const steps = $derived(isShort ? table.steps.filter((step) => !quiet.includes(step)) : table.steps);
  const byReading = $derived(table.taken.filter((taken) => taken.by.type === "reading"));
  /** The rows that steps made from others. With them the list is a sum. */
  const made = $derived.by(() => {
    if (table.count === null) return 0;
    const gone = table.taken.reduce((sum, taken) => sum + taken.rows, table.count.joined);
    return table.count.rows - table.count.added + gone - table.count.read;
  });
  const apart = $derived(table.count?.setAside ?? 0);

  function makesRows({ action }: StepView): boolean {
    return action.type === "unpivot" || action.type === "pivot" || action.type === "group";
  }

  /** The rows that other steps set aside, so the results of this step are without them. */
  function missedBy(step: StepView): number {
    const joins = step.action.type === "group" || step.action.type === "pivot";
    if (!joins || step.off || step.broken !== null) return 0;
    return waits(step) ? apart - step.took : apart;
  }
  /** The rows that no step takes: an empty column, or a value that another table does not have. */
  const bySchema = $derived(
    table.taken.filter(({ by }) => by.type === "required" || by.type === "noPartner"),
  );

  let menu = $state.raw<{ step: StepView; anchor: Element } | null>(null);
  let adds = $state(false);
  let addButton = $state<HTMLButtonElement>();
  let list = $state<HTMLOListElement>();

  /** True when the table shows the rows of a taker. */
  function isShown(by: Taker): boolean {
    return place.view.type === "taken" && JSON.stringify(place.view.by) === JSON.stringify(by);
  }

  function waits(step: StepView): boolean {
    return table.taken.some((taken) => taken.by.type === "step" && taken.by.step === step.id && taken.waits);
  }

  /** The rows that wait, because nobody can know which one of them stays, or where their values belong. */
  function unclearIn(step: StepView, type: "tie" | "noKey"): number {
    const unclear = table.taken.find((taken) => taken.by.type === type && taken.by.step === step.id);
    return unclear?.rows ?? 0;
  }

  /** The rows that found nothing in the other table. */
  function aloneOf({ alone }: StepView): number {
    return alone === null ? 0 : alone.withoutValue + alone.withoutPartner;
  }

  /** What a person sees in the panel of a column. */
  const IN_PANEL: readonly StepView["action"]["type"][] = ["rename", "missing", "setType"];

  /** A step opens where a person can change it. Others show the table after them. */
  function look(step: StepView): void {
    const [column] = step.columns;
    const isHere = IN_PANEL.includes(step.action.type) && table.columns.some((one) => one.id === column);
    if (isStepKind(step.action.type)) edit(step);
    else if (isHere && column !== undefined) place.column = column;
    else place.view = { type: "after", step: step.id };
  }

  function canEdit(step: StepView): boolean {
    return isStepKind(step.action.type);
  }

  const writing = $derived({ columns: table.columns, marks: preferences.marks });

  function edit(step: StepView): void {
    editStep(place, { table: table.id, step: step.id });
  }

  function add(kind: Addition): void {
    if (kind === "unite") {
      place.unite(table.id);
      return;
    }
    const columns = place.column === null ? [] : [place.column];
    const input = startInput(
      t,
      kind,
      columns,
      table.columns,
      readable(table, tables),
      preferences.shownLanguage,
    );
    place.write(table.id, null, input, kind);
  }

  function refuse(suggestion: SuggestionView): void {
    const columns = [...suggestedColumns(suggestion)];
    void workbench.change({ type: "refuse", table: table.id, suggestion: suggestion.type, columns });
  }

  /** The place of a step among all steps of the table, also the ones that the short list leaves out. */
  function placeOf(step: StepView): number {
    return table.steps.findIndex((one) => one.id === step.id);
  }

  async function move(step: StepView, by: 1 | -1): Promise<void> {
    const to = placeOf(step) + by;
    if (to < 0 || to >= table.steps.length) return;
    await workbench.change({ type: "moveStep", table: table.id, step: step.id, to });
    // The step can lose the focus when the list has another order.
    await tick();
    list?.querySelector<HTMLElement>(`[data-step="${step.id}"]`)?.focus();
  }

  function remove(step: StepView): void {
    void workbench.change({ type: "removeStep", table: table.id, step: step.id });
  }

  function pressed(event: KeyboardEvent, step: StepView): void {
    if (event.altKey && event.key === "ArrowUp") void move(step, -1);
    else if (event.altKey && event.key === "ArrowDown") void move(step, 1);
    else if (event.key === "Delete") remove(step);
    else return;
    event.preventDefault();
  }

  function nameOf(taken: Taken): string {
    const { by } = taken;
    if (by.type === "reading") return t.steps.byReading[by.choice];
    if (by.type === "noPartner") return withoutPartnerText(t, by.relation, table, tables);
    const column = by.type === "required" ? table.columns.find((one) => one.id === by.column) : undefined;
    return t.steps.required(column?.name ?? "");
  }

  function openProposed(): void {
    const revision = workbench.project?.status.revision;
    if (revision === undefined) return;
    void opening.run(() => helper.openNext(place, revision));
  }

  function openMenu(step: StepView, event: MouseEvent): void {
    if (event.currentTarget instanceof Element) menu = { step, anchor: event.currentTarget };
  }
</script>

{#snippet taken(by: Taker, rows: number, isAside: boolean)}
  <button
    type="button"
    aria-pressed={isShown(by)}
    title={isAside ? t.steps.setAside : undefined}
    onclick={() => (place.view = { type: "taken", by })}
    class={[
      "shrink-0 rounded-md text-right underline decoration-dotted underline-offset-4 hover:decoration-solid",
      isShown(by) && "font-semibold",
      isAside ? "text-problem" : "text-text-2",
    ]}
  >
    {preferences.change(-rows)}
  </button>
{/snippet}

<div class="px-5 pb-6">
  <EditableName
    label={t.clean.rename}
    value={table.name}
    look="font-semibold"
    onchange={(name: string) => workbench.change({ type: "renameTable", table: table.id, name })}
  />
  <ol bind:this={list} class="mt-2 flex flex-col" aria-label={t.steps.label}>
    <li class="flex min-h-8 items-center justify-between gap-2">
      <span class="text-text-2">{t.steps.read}</span>
      {#if table.count !== null}<span>{preferences.count(table.count.read)}</span>{/if}
    </li>
    {#each byReading as one (JSON.stringify(one.by))}
      <li class="flex min-h-8 items-center justify-between gap-2 py-1">
        <span class="line-clamp-2 min-w-0 wrap-break-word">{nameOf(one)}</span>
        {@render taken(one.by, one.rows, one.waits)}
      </li>
    {/each}
    {#each steps as step (step.id)}
      {const text = $derived(stepText(t, step, writing))}
      <li class="group -mx-2 flex min-h-8 flex-wrap items-center gap-x-1 rounded-md px-2 hover:bg-hover">
        <button
          type="button"
          title={text}
          data-step={step.id}
          aria-current={place.form?.step === step.id ? "true" : undefined}
          onclick={() => look(step)}
          onkeydown={(event) => pressed(event, step)}
          class={[
            "my-1 line-clamp-2 min-w-0 flex-1 rounded-md text-left wrap-break-word",
            place.form?.step === step.id && "font-semibold",
            step.off && "text-text-3 line-through",
          ]}
        >
          {text}
        </button>
        {#if step.open}
          <span class="font-semibold text-problem" title={t.table.question} aria-label={t.table.question}>
            ?
          </span>
        {/if}
        {#if step.off}<span class="text-[0.78125rem] text-text-3">{t.steps.off}</span>{/if}
        <span class="opacity-0 group-focus-within:opacity-100 group-hover:opacity-100">
          <IconButton
            label={t.steps.actions(text)}
            icon={Ellipsis}
            aria-haspopup="menu"
            onclick={(event: MouseEvent) => openMenu(step, event)}
          />
        </span>
        {#if step.took > 0}
          {@render taken({ type: "step", step: step.id }, step.took, waits(step))}
        {/if}
        {#each ["tie", "noKey"] as const as type (type)}
          {#if unclearIn(step, type) > 0}
            {@render taken({ type, step: step.id }, unclearIn(step, type), true)}
          {/if}
        {/each}
        {#if aloneOf(step) > 0}
          {const isShown = $derived(place.view.type === "alone" && place.view.step === step.id)}
          <p class="mb-1.5 basis-full text-[0.78125rem]">
            <button
              type="button"
              aria-pressed={isShown}
              onclick={() => (place.view = { type: "alone", step: step.id })}
              class={[
                "rounded-md text-left text-text-2 underline decoration-dotted underline-offset-4 hover:decoration-solid",
                isShown && "font-semibold",
              ]}
            >
              {t.lookup.alone(aloneOf(step))}
            </button>
          </p>
        {/if}
        {#if missedBy(step) > 0}
          <p class="mb-1.5 basis-full text-[0.78125rem] text-text-2">{t.group.without(missedBy(step))}</p>
        {/if}
        {#if step.broken !== null}
          <p class="mb-1.5 basis-full text-[0.78125rem] text-problem">{t.steps.broken[step.broken]}</p>
        {/if}
      </li>
    {/each}
    {#if quiet.length > MOST_QUIET}
      <li>
        <button
          type="button"
          aria-expanded={showsQuiet}
          onclick={() => (showsQuiet = !showsQuiet)}
          class="min-h-8 rounded-md text-left text-text-2 underline decoration-dotted underline-offset-4 hover:decoration-solid"
        >
          {showsQuiet ? t.steps.hideQuiet : t.steps.quiet(quiet.length)}
        </button>
      </li>
    {/if}
    {#each bySchema as one (JSON.stringify(one.by))}
      <li class="flex min-h-8 items-center justify-between gap-2 py-1">
        <span class="line-clamp-2 min-w-0 wrap-break-word">{nameOf(one)}</span>
        {@render taken(one.by, one.rows, one.waits)}
      </li>
    {/each}
    {#if table.count !== null && table.count.joined > 0}
      <li class="flex min-h-8 items-center justify-between gap-2">
        <span>{t.steps.joined}</span>
        <span class="text-text-2">{preferences.change(-table.count.joined)}</span>
      </li>
    {/if}
    {#if made > 0}
      <li class="flex min-h-8 items-center justify-between gap-2">
        <span>{t.steps.newRows}</span>
        <span class="text-text-2">{preferences.change(made)}</span>
      </li>
    {/if}
    {#if table.count !== null && table.count.added > 0}
      <li class="flex min-h-8 items-center justify-between gap-2">
        <span>{t.steps.added}</span>
        <span class="text-text-2">{preferences.change(table.count.added)}</span>
      </li>
    {/if}
    {#if table.count !== null}
      <li
        class="mt-1 flex min-h-9 items-center justify-between gap-2 border-t border-rule-strong font-semibold"
      >
        <span>{t.steps.saved}</span>
        <span>{preferences.count(table.count.rows)}</span>
      </li>
    {/if}
  </ol>
  <div class="mt-2 -ml-3">
    <Button
      kind="quiet"
      bind:element={addButton}
      aria-haspopup="listbox"
      aria-expanded={adds}
      onclick={() => (adds = !adds)}
    >
      <Plus size="1rem" strokeWidth={1.75} aria-hidden="true" />
      {t.forms.add}
    </Button>
    {#if helper.isOn}
      <Button kind="quiet" aria-haspopup="dialog" onclick={() => (asks = true)}>
        <PencilLine size="1rem" strokeWidth={1.75} aria-hidden="true" />
        {t.helper.open}
      </Button>
    {/if}
  </div>
  {#if proposed !== null}
    {const next = $derived(proposed.steps[proposed.at])}
    {#if next !== undefined}
      <div class="-mx-2 mt-2 flex min-h-8 items-center gap-x-1 rounded-md pl-2 hover:bg-hover">
        <button
          type="button"
          disabled={opening.busy}
          onclick={openProposed}
          class="my-1 min-w-0 flex-1 rounded-md text-left wrap-break-word text-accent"
        >
          {t.helper.next(t.forms.names[next.seen.type], proposed.at + 1, proposed.steps.length)}
        </button>
        <IconButton label={t.helper.drop} icon={X} onclick={() => helper.forget()} />
      </div>
      {#if opening.problem !== null}
        <Trouble problem={opening.problem} onretry={openProposed} />
      {/if}
    {/if}
  {:else if helper.lost}
    <div class="-mx-2 mt-2 flex items-start gap-x-1 pl-2">
      <p class="my-1 min-w-0 flex-1 wrap-break-word text-text-2">{t.helper.lost}</p>
      <IconButton label={t.common.close} icon={X} onclick={() => helper.forget()} />
    </div>
  {/if}
  {#if table.suggestions.length > 0}
    <ul class="mt-4 flex flex-col text-text-2" aria-label={t.suggestions.label}>
      {#each table.suggestions as suggestion (JSON.stringify(suggestion))}
        {const text = $derived(suggestionText(t, suggestion, table.columns))}
        <li class="-mx-2 flex min-h-8 items-center gap-x-1 rounded-md pl-2 hover:bg-hover">
          <button
            type="button"
            onclick={() => openSuggestion(t, place, table, suggestion)}
            class="my-1 min-w-0 flex-1 rounded-md text-left wrap-break-word"
          >
            {text}
          </button>
          <IconButton label={t.suggestions.refuse(text)} icon={X} onclick={() => refuse(suggestion)} />
        </li>
      {/each}
    </ul>
  {/if}
</div>

{#if asks}<Helper {table} {place} onclose={() => (asks = false)} />{/if}

{#if adds && addButton !== undefined}
  <StepList
    anchor={addButton}
    kinds={additionsOf(table, tables)}
    onchoose={add}
    onclose={() => (adds = false)}
  />
{/if}

{#if menu !== null}
  {const { step, anchor } = $derived(menu)}
  <Menu
    label={t.steps.actions(stepText(t, step, writing))}
    {anchor}
    onclose={() => (menu = null)}
    actions={[
      ...(canEdit(step) ? [{ label: t.steps.edit, act: () => edit(step) }] : []),
      { label: t.steps.see, act: () => (place.view = { type: "after", step: step.id }) },
      {
        label: t.steps.up,
        keys: "Alt+↑",
        disabled: placeOf(step) === 0,
        act: () => void move(step, -1),
      },
      {
        label: t.steps.down,
        keys: "Alt+↓",
        disabled: placeOf(step) === table.steps.length - 1,
        act: () => void move(step, 1),
      },
      {
        label: step.off ? t.steps.turnOn : t.steps.turnOff,
        act: () => void workbench.change({ type: "setOff", table: table.id, step: step.id, off: !step.off }),
      },
      {
        label: t.steps.remove,
        keys: "Del",
        apart: true,
        act: () => remove(step),
      },
    ]}
  />
{/if}
