<!--
  @component
  What must be true for a column, and what happens when it is not.
-->
<script lang="ts">
  import { call } from "../../lib/api/client.ts";
  import type {
    ColumnHead,
    ColumnKind,
    Misfits,
    RuleInput,
    RuleKind,
    ShapesView,
    StepInput,
    ValuesView,
  } from "../../lib/api/generated/commands.ts";
  import type { Other } from "../../lib/project/lookup.ts";
  import {
    RULE_KINDS,
    type RuleStep,
    canCheck,
    checkedColumns,
    isAboutRows,
    matchesOf,
    ruleOf,
    withCheckPicked,
    withChecked,
    withWhat,
  } from "../../lib/project/rule.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Check from "../../lib/ui/Check.svelte";
  import { dependOn } from "../../lib/ui/depend.ts";
  import { Latest } from "../../lib/ui/latest.svelte.ts";
  import Select from "../../lib/ui/Select.svelte";
  import SendField from "../../lib/ui/SendField.svelte";
  import Trouble from "../../lib/ui/Trouble.svelte";
  import ColumnPicker from "./ColumnPicker.svelte";
  import ValueField from "./ValueField.svelte";
  import ValueList from "./ValueList.svelte";

  interface Props {
    input: RuleStep;
    table: string;
    /** The step that changes, or `null` for a new one. */
    step: string | null;
    heads: readonly ColumnHead[];
    /** The tables where the rule can look. */
    others: readonly Other[];
    onchange: (input: StepInput) => void;
  }

  const { input, table, step, heads, others, onchange }: Props = $props();

  type Range = Extract<RuleInput, { type: "range" }>;
  type Like = Extract<RuleInput, { type: "like" }>;
  type Found = { type: "list"; view: ValuesView } | { type: "like"; view: ShapesView };
  const MISFITS: readonly Misfits[] = ["setAside", "empty", "stop"];

  const t = $derived(preferences.t);
  const rule = $derived(input.rule);
  const column = $derived(checkedColumns(rule)[0] ?? "");
  const kind = $derived<ColumnKind>(heads.find((head) => head.id === column)?.kind ?? { type: "raw" });
  const other = $derived(rule.type === "exists" ? others.find((one) => one.id === rule.table) : undefined);

  /** What the column has now. A person can start a list from it. */
  const found = new Latest<{ column: string; now: Found }>();
  const wanted = $derived(rule.type === "list" || rule.type === "like" ? rule.type : null);
  $effect(() => {
    // The app reads the values in its own time.
    dependOn(workbench.project?.status.changes);
    ask();
  });

  function ask(): void {
    const [type, asked] = [wanted, column];
    if (type === null || asked === "") return;
    const where = { table, step, column: asked };
    void found.ask(async () => ({
      column: asked,
      now:
        type === "list"
          ? { type, view: await call("values", where) }
          : { type, view: await call("shapes", where) },
    }));
  }

  const now = $derived(found.value?.column === column && found.value.now.view.ready ? found.value.now : null);
  const present = $derived(now?.type === "list" ? now.view : null);
  const shapes = $derived(now?.type === "like" ? now.view : null);
  /** The values of the column that are not in the list. */
  const rest = $derived(
    rule.type === "list" ? (present?.values.filter((value) => !rule.values.includes(value)) ?? []) : [],
  );
  /** The examples of the person that no value of the column has. */
  const own = $derived(
    rule.type === "like" && shapes !== null
      ? rule.shapes.filter((shape) => !shapes.shapes.some((one) => one.shape === shape))
      : [],
  );

  function set(rule: RuleInput): void {
    onchange({ ...input, rule });
  }

  function limit(rule: Range, side: "least" | "most", value: string): void {
    set({ ...rule, [side]: value === "" ? null : value });
  }

  function useShape(rule: Like, shape: string, isUsed: boolean): void {
    const without = rule.shapes.filter((one) => one !== shape);
    set({ ...rule, shapes: isUsed ? [...without, shape] : without });
  }

  function addShape(rule: Like, example: string): Promise<boolean> {
    if (example !== "") useShape(rule, example, true);
    return Promise.resolve(true);
  }

  function look(id: string): void {
    const there = others.filter((one) => one.id === id);
    set(ruleOf("exists", checkedColumns(rule), heads, there));
  }
</script>

<Select
  label={t.rules.what}
  value={rule.type}
  options={RULE_KINDS.map((value) => ({
    value,
    label: t.rules.kinds[value],
    disabled: value === "exists" && others.length === 0,
  }))}
  onchange={(what: RuleKind) => onchange(withWhat(input, what, heads, others))}
/>

{#if rule.type === "unique"}
  <div class="flex flex-col gap-1">
    <ColumnPicker
      {heads}
      chosen={rule.columns}
      onpick={(id: string) => onchange(withCheckPicked(input, id, heads, others))}
    />
    {#if rule.columns.length > 1}
      <p class="text-[0.78125rem] leading-4 text-text-2">{t.rules.together}</p>
    {/if}
  </div>
{:else}
  <Select
    label={t.forms.column}
    value={column}
    options={heads.map((head) => ({
      value: head.id,
      label: head.name,
      disabled: !canCheck(rule.type, head.kind),
    }))}
    onchange={(id: string) => onchange(withChecked(input, [id], heads, others))}
  />
{/if}

{#if rule.type === "range" && column !== ""}
  <div class="flex gap-2">
    {#each ["least", "most"] as const as side (side)}
      <div class="min-w-0 flex-1">
        <ValueField
          label={t.rules[side]}
          showLabel
          {kind}
          value={rule[side] ?? ""}
          onchange={(value: string) => limit(rule, side, value)}
        />
      </div>
    {/each}
  </div>
{:else if rule.type === "list" && column !== ""}
  <div role="group" aria-label={t.rules.values} class="flex flex-col gap-1">
    <span class="text-text-2">{t.rules.values}</span>
    <ValueList {kind} values={rule.values} onchange={(values: string[]) => set({ ...rule, values })} />
    {#if present?.more === true}
      <p class="text-[0.78125rem] leading-4 text-text-2">{t.rules.tooMany(present.values.length)}</p>
    {:else if rest.length > 0}
      <div class="-ml-3">
        <Button
          kind="quiet"
          onclick={() => set({ ...rule, values: [...rule.values.filter((value) => value !== ""), ...rest] })}
        >
          {rule.values.length > 0 ? t.rules.takeOthers(rest.length) : t.rules.takeValues(rest.length)}
        </Button>
      </div>
    {/if}
  </div>
{:else if rule.type === "like" && column !== ""}
  <div role="group" aria-label={t.rules.shapes} class="flex flex-col gap-1">
    <span class="text-text-2">{t.rules.shapes}</span>
    <div class="-mx-1 flex max-h-60 flex-col overflow-y-auto">
      {#each own as shape (shape)}
        <Check checked onchange={() => useShape(rule, shape, false)}>
          <span class="min-w-0 flex-1 truncate font-mono text-[0.8125rem]" title={shape}>{shape}</span>
        </Check>
      {/each}
      {#each shapes?.shapes ?? [] as { shape, example, cells } (shape)}
        <Check
          checked={rule.shapes.includes(shape)}
          onchange={(isUsed: boolean) => useShape(rule, shape, isUsed)}
        >
          <span class="min-w-0 flex-1 truncate font-mono text-[0.8125rem]" title={example}>{example}</span>
          <span class="shrink-0 text-text-2">{t.forms.cells(cells)}</span>
        </Check>
      {/each}
    </div>
    {#if shapes?.more === true}
      <p class="text-[0.78125rem] leading-4 text-text-2">{t.rules.moreShapes}</p>
    {/if}
  </div>
  <SendField
    label={t.rules.example}
    note={t.rules.exampleNote}
    data
    value=""
    onsend={(text: string) => addShape(rule, text)}
  />
{:else if rule.type === "exists"}
  <Select
    label={t.lookup.table}
    value={rule.table}
    options={others.map(({ id, name }) => ({ value: id, label: name }))}
    onchange={look}
  />
  <Select
    label={t.lookup.there(other?.name ?? "")}
    value={rule.there}
    options={matchesOf(column, heads, other)}
    onchange={(there: string) => set({ ...rule, there })}
  />
{/if}
{#if found.problem !== null && wanted !== null}<Trouble problem={found.problem} onretry={ask} />{/if}

<Select
  label={t.rules.otherwise}
  value={input.otherwise}
  options={MISFITS.map((value) => ({
    value,
    label: t.column.misfitChoices[value],
    disabled: value === "empty" && isAboutRows(rule.type),
  }))}
  onchange={(otherwise: Misfits) => onchange({ ...input, otherwise })}
/>
