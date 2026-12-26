<!--
  @component
  The files of a folder that is not in the project yet. Each one enters, or says why it does not.
-->
<script lang="ts">
  import type { DraftFileView, DraftFolderView } from "../../lib/api/generated/commands.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { canChoose, inOrder } from "./folder.ts";

  interface Props {
    folder: DraftFolderView;
    disabled: boolean;
    /** Takes a file, or leaves it out. */
    onuse: (name: string, uses: boolean) => void;
  }

  const { folder, disabled, onuse }: Props = $props();
  const t = $derived(preferences.t);
  const files = $derived(inOrder(folder.files));
  const used = $derived(folder.files.filter((file) => file.state.type === "used").length);

  /** Why a file does not enter, or `null` when nothing is wrong with it. */
  function trouble(file: DraftFileView): string | null {
    const { state } = file;
    switch (state.type) {
      case "used":
      case "out":
        return null;
      case "repeats":
        return t.files.states.repeats(state.name);
      case "already":
        return t.files.states.already(state.name);
      case "unreadable":
        return t.fileProblems[state.why];
      case "otherWay":
        return t.files.states.otherWay(t.common.list(state.columns));
      default:
        return t.files.states[state.type];
    }
  }

  /** What a file that enters does not have, or has and nobody reads. */
  function notes(file: DraftFileView): string[] {
    if (file.state.type !== "used") return [];
    return [
      file.lacks.length > 0 ? t.files.lacks(t.common.list(file.lacks)) : null,
      file.more.length > 0 ? t.files.more(t.common.list(file.more)) : null,
      file.others > 0 ? t.files.moreTables(file.others) : null,
      file.outside > 0 ? t.files.moreRows(file.outside) : null,
    ].filter((note) => note !== null);
  }
</script>

<section class="flex flex-col gap-1">
  <h2 class="font-semibold">{t.files.inFolder(used, folder.files.length)}</h2>
  <ul class="max-h-56 overflow-y-auto border-y border-rule">
    {#each files as file (file.name)}
      {const why = $derived(trouble(file))}
      {const isUsed = $derived(file.state.type === "used")}
      <li class="border-b border-rule last:border-b-0">
        <label class="flex min-h-7 items-baseline gap-2 px-1 py-1">
          <input
            type="checkbox"
            checked={isUsed}
            disabled={disabled || !canChoose(file)}
            onchange={(event) => onuse(file.name, event.currentTarget.checked)}
            class="size-4 shrink-0 translate-y-0.5 accent-accent"
          />
          <span class="min-w-0 flex-1">
            <span class={["break-words", !isUsed && "text-text-2"]}>{file.name}</span>
            {#if why !== null}<span class="block text-problem">{why}</span>{/if}
            {#each notes(file) as note (note)}<span class="block text-text-2">{note}</span>{/each}
          </span>
          {#if isUsed}<span class="shrink-0 text-text-2">{t.files.rowsOfFile(file.rows)}</span>{/if}
        </label>
      </li>
    {/each}
  </ul>
  {#if folder.others > 0}<p class="text-text-2">{t.files.otherFiles(folder.others)}</p>{/if}
  {#if folder.unnamed > 0}<p class="text-problem">{t.files.unnamed(folder.unnamed)}</p>{/if}
</section>
