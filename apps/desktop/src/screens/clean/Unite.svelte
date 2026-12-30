<!--
  @component
  Puts the rows of another table of the project below the rows of this one.
-->
<script lang="ts">
  import { call } from "../../lib/api/client.ts";
  import type { ProjectView, TableView, UnionsView } from "../../lib/api/generated/commands.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { stepText } from "../../lib/text/step.ts";
  import Button from "../../lib/ui/Button.svelte";
  import { dependOn } from "../../lib/ui/depend.ts";
  import { Latest } from "../../lib/ui/latest.svelte.ts";
  import Panel from "../../lib/ui/Panel.svelte";
  import Select from "../../lib/ui/Select.svelte";
  import Trouble from "../../lib/ui/Trouble.svelte";

  interface Props {
    project: ProjectView;
    table: TableView;
    onclose: () => void;
  }

  const { project, table, onclose }: Props = $props();

  const t = $derived(preferences.t);
  const found = new Latest<UnionsView>();
  $effect(() => {
    // The app learns about the columns while it reads the files.
    dependOn(project.status.changes);
    ask();
  });

  function ask(): void {
    const input = { table: table.id };
    void found.ask(() => call("unions", input));
  }

  const tables = $derived(found.value?.tables ?? []);
  let wanted = $state<string | null>(null);
  const chosen = $derived(tables.find((union) => union.other.table === wanted) ?? tables[0] ?? null);
  /** The steps that go, with the names that their own table has. */
  const lost = $derived.by(() => {
    const other = project.tables.find((one) => one.id === chosen?.other.table);
    if (other === undefined || chosen === null) return [];
    const writing = { columns: other.columns, marks: preferences.marks };
    const steps = other.steps.filter((step) => chosen.steps.includes(step.id));
    return steps.map((step) => ({ id: step.id, text: stepText(t, step, writing) }));
  });
  let works = $state(false);

  async function unite(): Promise<void> {
    if (chosen === null || works) return;
    works = true;
    const input = { revision: project.status.revision, table: chosen.other.table, into: table.id };
    const worked = await workbench.act("unite", input);
    works = false;
    if (worked) onclose();
  }
</script>

<Panel title={t.forms.names.unite} beside {onclose}>
  <div class="flex flex-col gap-4">
    {#if found.problem !== null}
      <Trouble problem={found.problem} onretry={ask} />
    {:else if chosen !== null}
      {const other = $derived(chosen.other)}
      <Select
        label={t.unite.which}
        value={other.table}
        options={tables.map((union) => ({ value: union.other.table, label: union.other.name }))}
        onchange={(id: string) => (wanted = id)}
      />
      <div class="flex flex-col gap-2" aria-live="polite">
        <p>{t.unite.what(other.name, table.name)}</p>
        {#if other.new.length > 0}
          <p class="text-text-2">{t.unite.newColumns(other.name, t.common.list(other.new))}</p>
        {/if}
        {#if other.gone.length > 0}
          <p class="text-text-2">{t.unite.goneColumns(table.name, t.common.list(other.gone))}</p>
        {/if}
        {#if other.otherWays.length > 0}
          <p class="text-problem">{t.unite.otherWays(t.common.list(other.otherWays))}</p>
        {/if}
        {#if lost.length > 0}
          <div class="text-problem">
            <p>{t.unite.lost(other.name, lost.length)}</p>
            <ul class="mt-1 list-disc pl-4">
              {#each lost as step (step.id)}<li class="wrap-break-word">{step.text}</li>{/each}
            </ul>
          </div>
        {/if}
      </div>
      <div class="flex gap-2">
        <Button kind="main" disabled={works} onclick={() => void unite()}>{t.unite.accept}</Button>
        <Button kind="quiet" onclick={onclose}>{t.common.cancel}</Button>
      </div>
    {:else if found.value !== null}
      <p class="text-text-2">{found.value.ready ? t.unite.none : t.unite.waits}</p>
    {/if}
  </div>
</Panel>
