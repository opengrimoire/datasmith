<!--
  @component
  The values of a column that look like the same thing. The person joins them group by group.
-->
<script lang="ts">
  import ArrowUp from "@lucide/svelte/icons/arrow-up";
  import { call } from "../../lib/api/client.ts";
  import type { ColumnHead, PairInput, SpellingsView, StepInput } from "../../lib/api/generated/commands.ts";
  import {
    type Line,
    type ReplaceInput,
    hasSpellings,
    linesOf,
    spellingsOf,
    visible,
    withAll,
    withJoined,
    withMain,
  } from "../../lib/project/spellings.ts";
  import type { StepForm } from "../../lib/project/form.svelte.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Check from "../../lib/ui/Check.svelte";
  import { dependOn } from "../../lib/ui/depend.ts";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import { Latest } from "../../lib/ui/latest.svelte.ts";
  import Select from "../../lib/ui/Select.svelte";
  import Trouble from "../../lib/ui/Trouble.svelte";

  interface Props {
    form: StepForm;
    input: ReplaceInput;
    table: string;
    heads: readonly ColumnHead[];
    onchange: (input: StepInput) => void;
  }

  const { form, input, table, heads, onchange }: Props = $props();

  const t = $derived(preferences.t);
  const column = $derived(input.column);
  const found = new Latest<{ column: string; view: SpellingsView }>();
  $effect(() => {
    // The app compares the values in its own time.
    dependOn(workbench.project?.status.changes);
    ask();
  });

  function ask(): void {
    const wanted = column;
    if (wanted === "") return;
    void found.ask(async () => ({
      column: wanted,
      view: await call("spellings", { table, column: wanted }),
    }));
  }

  const answer = $derived(found.value?.column === column && found.value.view.ready ? found.value.view : null);
  const lines = $derived(answer === null ? [] : linesOf(input.pairs, answer.groups));
  /** The groups where only the way to write is different. A person can join them together. */
  const sure = $derived(lines.filter((line) => line.isSure));

  function write(pairs: PairInput[]): void {
    onchange({ ...input, pairs });
  }

  function join(line: Line, texts: readonly string[]): void {
    write(withJoined(input.pairs, line, line.main.text, texts));
  }

  function joinOne(line: Line, text: string, joined: boolean): void {
    const texts = line.others.filter((other) => (other.text === text ? joined : other.joined));
    join(
      line,
      texts.map((other) => other.text),
    );
  }

  function joinSure(): void {
    write(withAll(input.pairs, sure));
  }

  $effect(() => {
    if (!form.joinsSuggested || answer === null) return;
    form.joinsSuggested = false;
    write(
      withAll(
        [],
        linesOf(
          [],
          answer.groups.filter((group) => group.suggested),
        ),
      ),
    );
  });
</script>

<Select
  label={t.forms.column}
  value={column}
  options={heads.filter(hasSpellings).map((head) => ({ value: head.id, label: head.name }))}
  onchange={(next: string) => onchange(spellingsOf(next, heads))}
/>
{#if found.problem !== null}
  <Trouble problem={found.problem} onretry={ask} />
{:else if answer !== null}
  {#if lines.length === 0}
    <p class="text-text-2">{t.spellings.none}</p>
  {:else}
    <div role="group" aria-label={t.spellings.groups} class="flex flex-col gap-1">
      {#if sure.length > 1}
        <div class="-ml-3">
          <Button
            kind="quiet"
            disabled={sure.every((line) => line.others.every((other) => other.joined))}
            onclick={joinSure}
          >
            {t.spellings.joinSure(sure.length)}
          </Button>
        </div>
      {/if}
      <ul class="-ml-1 flex max-h-96 flex-col gap-2 overflow-y-auto">
        {#each lines as line, index (index)}
          {const main = $derived(visible(line.main.text))}
          <li>
            <Check
              checked={line.others.every((other) => other.joined)}
              onchange={(all: boolean) => join(line, all ? line.others.map((other) => other.text) : [])}
            >
              <span class="min-w-0 flex-1 truncate font-semibold" title={main}>{main}</span>
              <span class="pr-8 text-text-2">{preferences.count(line.main.cells)}</span>
            </Check>
            {#each line.others as other (other.text)}
              {const text = $derived(visible(other.text))}
              <div class="flex items-center pl-6">
                <div class="min-w-0 flex-1">
                  <Check
                    checked={other.joined}
                    onchange={(joined: boolean) => joinOne(line, other.text, joined)}
                  >
                    <span class="min-w-0 flex-1 truncate" title={text}>{text}</span>
                    <span class="text-text-2">{preferences.count(other.cells)}</span>
                  </Check>
                </div>
                <IconButton
                  label={t.spellings.use(text)}
                  icon={ArrowUp}
                  onclick={() => write(withMain(input.pairs, line, other.text))}
                />
              </div>
            {/each}
          </li>
        {/each}
      </ul>
    </div>
    {#if answer.more}<p class="text-text-2">{t.spellings.more}</p>{/if}
  {/if}
  {#if answer.leftOut}<p class="text-text-2">{t.spellings.leftOut}</p>{/if}
{/if}
