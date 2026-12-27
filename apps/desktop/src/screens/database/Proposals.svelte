<!--
  @component
  What the app proposes about the tables. Each proposal has its evidence and its exceptions, and waits for the person.
-->
<script lang="ts">
  import type { ProjectView, ProposalKind } from "../../lib/api/generated/commands.ts";
  import { proposalText } from "../../lib/project/proposal.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";

  const { project }: { project: ProjectView } = $props();

  const t = $derived(preferences.t);
  const certain = $derived(project.proposals.filter((proposal) => proposal.certain));
  let works = $state(false);

  async function decide(how: "accept_proposals" | "refuse_proposals", proposals: number[]): Promise<void> {
    if (works) return;
    works = true;
    await workbench.act(how, { revision: project.status.revision, proposals });
    works = false;
  }

  /** What a proposal is about, which stays the same while other proposals come and go. */
  function idOf(what: ProposalKind): string {
    return JSON.stringify([what.type, what.table, "columns" in what ? what.columns : what.into]);
  }
</script>

{#if project.proposals.length > 0}
  <section class="max-w-3xl">
    <div class="flex min-h-8 flex-wrap items-center justify-between gap-x-4 gap-y-1 pb-1">
      <h2 class="text-[0.9375rem] leading-[1.375rem] font-semibold">{t.database.proposals}</h2>
      {#if certain.length > 1}
        <Button
          disabled={works}
          onclick={() =>
            void decide(
              "accept_proposals",
              certain.map((proposal) => proposal.number),
            )}
        >
          {t.database.acceptAll(certain.length, project.proposals.length)}
        </Button>
      {/if}
    </div>
    <ul class="border-t border-rule">
      {#each project.proposals as { number, what } (idOf(what))}
        {const text = $derived(proposalText(t, what, project.tables))}
        <li class="flex flex-col items-start gap-2 border-b border-rule py-3">
          <div class="flex max-w-[68ch] flex-col gap-1">
            <p class="wrap-break-word">{text.says}</p>
            {#if text.evidence !== null}
              <p class="wrap-break-word text-text-2">{text.evidence}</p>
            {/if}
            {#each text.exceptions as exception (exception)}
              <p class="wrap-break-word text-problem">{exception}</p>
            {/each}
          </div>
          <div class="flex flex-wrap gap-2">
            <Button disabled={works} onclick={() => void decide("accept_proposals", [number])}>
              {t.database.accept}
            </Button>
            <Button kind="quiet" disabled={works} onclick={() => void decide("refuse_proposals", [number])}>
              {t.database.refuse}
            </Button>
          </div>
        </li>
      {/each}
    </ul>
  </section>
{/if}
