<!--
  @component
  How the tables belong together, one sentence for each relation, with what happens to rows that refer to nothing.
-->
<script lang="ts">
  import type { PartnerChoice, RelationView, TableView } from "../../lib/api/generated/commands.ts";
  import type { Place } from "../../lib/project/place.svelte.ts";
  import { choiceTexts, namesOf } from "../../lib/project/relations.ts";
  import { parentOf } from "../../lib/project/structure.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Select from "../../lib/ui/Select.svelte";

  interface Option {
    value: string;
    label: string;
  }

  const { tables, place }: { tables: readonly TableView[]; place: Place } = $props();

  const t = $derived(preferences.t);
  const relations = $derived(
    tables.flatMap((table) => table.relations.map((relation) => ({ table, relation }))),
  );

  /** The answers that a relation allows. Without a decision, the app asks when it happens. */
  function optionsOf(table: TableView, relation: RelationView): Option[] {
    const texts = choiceTexts(t, namesOf(relation, table, tables));
    const options: Option[] = relation.choices.map((choice) => ({ value: choice, label: texts[choice] }));
    return relation.withoutPartner === null ? [{ value: "", label: t.database.ask }, ...options] : options;
  }

  /**
   * True while each row has its partner, because the other table comes from these rows. Steps in the other table can
   * remove partners.
   */
  function isWhole(table: TableView, relation: RelationView): boolean {
    const target = tables.find((one) => one.id === relation.to);
    if (target === undefined || parentOf(target.id, tables)?.id !== table.id) return false;
    return target.steps.length === 0 && relation.withoutPartner === null && (relation.alone ?? 0) === 0;
  }

  function choose(relation: RelationView, value: string): void {
    const choice: PartnerChoice | undefined = relation.choices.find((one) => one === value);
    if (choice === undefined || choice === relation.withoutPartner) return;
    void workbench.change({ type: "setWithoutPartner", relation: relation.id, choice });
  }

  function seeAlone(table: string, relation: string): void {
    place.open(table);
    place.view = { type: "taken", by: { type: "noPartner", relation } };
  }
</script>

{#if relations.length > 0}
  <section class="max-w-3xl">
    <h2 class="pb-1 text-[0.9375rem] leading-[1.375rem] font-semibold">{t.database.relations}</h2>
    <ul class="border-t border-rule">
      {#each relations as { table, relation } (relation.id)}
        {const { columns, to } = $derived(namesOf(relation, table, tables))}
        <li class="flex items-start justify-between gap-4 border-b border-rule py-2.5">
          <div class="flex min-w-0 flex-col items-start gap-1">
            <p class="wrap-break-word">{t.database.relation(table.name, to, t.common.list(columns))}</p>
            {#if relation.broken}
              <p class="text-problem">{t.database.broken}</p>
            {:else if !isWhole(table, relation)}
              <div class="flex flex-wrap items-center gap-x-2">
                <span class="text-text-2">{t.database.without(to)}</span>
                <Select
                  label={t.database.without(to)}
                  showLabel={false}
                  inline
                  value={relation.withoutPartner ?? ""}
                  options={optionsOf(table, relation)}
                  onchange={(value: string) => choose(relation, value)}
                />
              </div>
              {#if relation.alone !== null && relation.alone > 0}
                <p class="flex flex-wrap items-center">
                  <span class="text-text-2">{t.database.alone(relation.alone)}</span>
                  <Button kind="quiet" onclick={() => seeAlone(table.id, relation.id)}>
                    {t.run.seeRows}
                  </Button>
                </p>
              {/if}
            {/if}
          </div>
          <!-- Its text stands on the line of the sentence. -->
          <div class="-my-1.5 shrink-0">
            <Button
              kind="quiet"
              title={t.database.removeRelation(table.name, to)}
              onclick={() => void workbench.change({ type: "unrelate", relation: relation.id })}
            >
              {t.database.remove}
            </Button>
          </div>
        </li>
      {/each}
    </ul>
  </section>
{/if}
