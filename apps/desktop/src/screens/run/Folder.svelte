<!--
  @component
  The folder that runs the project without the app: where it is, how it stands to the project, what it still needs,
  and the question that it waits for.
-->
<script lang="ts">
  import type { SecretView } from "../../lib/api/generated/commands.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Runs from "./Runs.svelte";
  import type { Without } from "./without.svelte.ts";

  interface Props {
    without: Without;
    /** When the runs that the app already shows started. An export gives them to the folder. */
    shown: readonly string[];
  }

  const { without, shown }: Props = $props();

  const words = $derived(preferences.t.run.without.folder);
  const view = $derived(without.pipeline);
  const question = $derived(view?.question ?? null);
  const runs = $derived(
    (view?.runs ?? []).filter(({ copy, run }) => copy !== null || !shown.includes(run.started)),
  );
  const busy = $derived(without.action.busy);
  /** The secrets that the app has and the folder does not have as the app would write them. */
  const canPut = $derived(
    view?.secrets.some((secret) => secret.canWrite && secret.state !== "ready") === true,
  );

  function secretName({ of, name, isKey }: SecretView): string {
    if (of === "destination") return words.secrets.destination;
    if (of === "source") return words.secrets.source(name ?? "");
    return isKey ? words.secrets.key(name ?? "") : words.secrets.copy(name ?? "");
  }

  function secretPlace({ file, variable }: SecretView): string {
    const places = [];
    if (file !== null) places.push(words.secrets.file(file));
    if (variable !== null) places.push(words.secrets.variable(variable));
    return preferences.t.common.list(places);
  }
</script>

{#if view !== null}
  <section class="flex max-w-3xl flex-col gap-2">
    <h2 class="text-[0.9375rem] leading-[1.375rem] font-semibold">{words.title}</h2>
    {#if view.state === "none"}
      <p class="text-text-2">{words.about}</p>
    {:else}
      <div>
        <p class="break-all">{view.folder}</p>
        <p class={view.state === "current" ? "text-text-2" : ""}>{words.states[view.state]}</p>
        {#if view.page !== null && view.state !== "gone" && view.state !== "problem"}
          <p class="text-text-2">{words.page(view.page)}</p>
        {/if}
      </div>
    {/if}
    {#if view.problem !== null}<p class="text-problem" role="alert">{view.problem}</p>{/if}
    {#if view.said !== null}<p role="status">{view.said}</p>{/if}

    {#if view.taken.length > 0}
      <div>
        <h3 class="font-semibold">{words.taken}</h3>
        <ul>
          {#each view.taken as taken, index (index)}
            <li class="break-words text-text-2">
              {taken.text} <span class="text-text">{taken.answer}</span>
            </li>
          {/each}
        </ul>
      </div>
    {/if}

    <div class="flex flex-wrap items-center gap-2">
      {#if view.state === "none"}
        <Button disabled={busy} onclick={() => without.create()}>{words.create}</Button>
      {:else if view.state === "both"}
        <Button disabled={busy} onclick={() => void without.write(null, "folder")}>{words.keepFolder}</Button>
        <Button disabled={busy} onclick={() => void without.write(null, "app")}>{words.keepApp}</Button>
      {:else}
        {#if view.state !== "current"}
          <Button disabled={busy} onclick={() => void without.write(null, null)}>
            {view.state === "gone" || view.state === "problem" ? words.writeAgain : words.update}
          </Button>
        {/if}
        <Button kind="quiet" disabled={busy} onclick={() => without.create()}>{words.other}</Button>
      {/if}
    </div>

    {#if question !== null}
      <div class="flex flex-col gap-1 border-l-2 border-problem pl-3">
        <h3 class="font-semibold">{words.question}</h3>
        {#if question.copy !== null}<p class="break-words text-text-2">{words.runOf(question.copy)}</p>{/if}
        <p class="break-words whitespace-pre-line">{question.text}</p>
        {#if question.answers.length === 0}
          <p class="text-text-2">{words.noAnswers}</p>
        {:else}
          <div class="flex flex-wrap gap-2">
            {#each question.answers as answer (answer.word)}
              <Button disabled={busy} onclick={() => void without.answer(answer.word, question.mark)}>
                {answer.text}
              </Button>
            {/each}
          </div>
        {/if}
      </div>
    {/if}

    {#if view.secrets.length > 0}
      <div class="flex flex-col gap-1">
        <h3 class="font-semibold">{words.secrets.title}</h3>
        <ul class="border-t border-rule">
          {#each view.secrets as secret, index (index)}
            <li class="grid grid-cols-[minmax(10rem,auto)_1fr] gap-x-6 border-b border-rule py-1.5">
              <span class="break-words">{secretName(secret)}</span>
              <span class="min-w-0">
                <span class={secret.state === "ready" ? "text-text-2" : "text-problem"}>
                  {words.secrets.states[secret.state]}
                </span>
                <span class="block break-all text-text-2">{secretPlace(secret)}</span>
              </span>
            </li>
          {/each}
        </ul>
        {#if canPut}
          <div class="flex flex-wrap items-center gap-x-3">
            <Button disabled={busy} onclick={() => void without.putSecrets()}>{words.secrets.write}</Button>
            <p class="text-text-2">{words.secrets.warning}</p>
          </div>
        {/if}
      </div>
    {/if}
  </section>

  {#if runs.length > 0}
    <Runs title={words.runs} {runs} />
  {/if}
{/if}
