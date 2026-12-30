<!--
  @component
  The group size, the secret of the codes and the place of a copy.
-->
<script lang="ts">
  import type {
    CopyCard,
    CopyView,
    DestinationKind,
    Language,
    ServerInput,
  } from "../../lib/api/generated/commands.ts";
  import type { Protection } from "../../lib/project/protection.svelte.ts";
  import ServerForm from "../../lib/project/ServerForm.svelte";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Check from "../../lib/ui/Check.svelte";
  import Select from "../../lib/ui/Select.svelte";
  import SendField from "../../lib/ui/SendField.svelte";
  import { placeName } from "../run/words.ts";

  interface Props {
    copy: CopyView;
    /** All copies of the project. */
    copies: readonly CopyCard[];
    protection: Protection;
    /** Asks before the copy leaves the project. */
    ondrop: () => void;
  }

  const { copy, copies, protection, ondrop }: Props = $props();

  const KINDS: readonly DestinationKind[] = ["sqlite", "postgres", "excel", "csv", "parquet"];
  const LANGUAGES: readonly Language[] = ["en", "es"];
  /** The entry for a new secret, which is an action and not a state. */
  const FRESH = "new";
  const t = $derived(preferences.t);
  let isConnecting = $state(false);

  const kinds = $derived(KINDS.map((value) => ({ value, ...t.database.kinds[value] })));
  const languages = $derived(LANGUAGES.map((value) => ({ value, label: t.protect.languages[value] })));
  const shared = $derived(copy.key.type === "kept" ? copy.key.shared : []);
  /** The other copies whose secret this one does not have yet. */
  const others = $derived(copies.filter(({ id }) => id !== copy.id && !shared.includes(id)));
  const keys = $derived([
    ...(copy.key.type === "once" ? [] : [{ value: copy.key.type, label: t.protect.keys[copy.key.type] }]),
    { value: "once", label: t.protect.keys.once },
    ...others.map(({ id, name }) => ({ value: id, label: t.protect.keys.same(name) })),
    { value: FRESH, label: copy.key.type === "once" ? t.protect.keys.kept : t.protect.keys.fresh },
  ]);
  const keyNote = $derived(
    copy.key.type === "kept" ? t.protect.keyNotes.kept(copy.key.copies) : t.protect.keyNotes[copy.key.type],
  );

  function useKey(value: string): void {
    if (value === copy.key.type) return;
    if (value === FRESH) void protection.change({ type: "key", key: { type: "new" } });
    else if (value === "once") void protection.change({ type: "key", key: { type: "once" } });
    else void protection.change({ type: "key", key: { type: "same", copy: value } });
  }

  async function useGroup(text: string): Promise<boolean> {
    const group = /^\d{1,7}$/.test(text.trim()) ? Number(text) : 0;
    return group >= 2 && protection.change({ type: "group", group });
  }
</script>

<section class="flex flex-col gap-3">
  <h2 class="text-[0.9375rem] leading-[1.375rem] font-semibold">{t.protect.where}</h2>
  <Select
    label={t.protect.kind}
    value={copy.kind}
    options={kinds}
    onchange={(kind: DestinationKind) => {
      if (kind !== copy.kind) void protection.change({ type: "kind", kind });
    }}
  />
  {#if copy.kind === "postgres" && (copy.server === null || isConnecting)}
    <ServerForm
      server={copy.server}
      isDestination
      onconnect={async (server: ServerInput) => {
        await protection.useServer(server);
        isConnecting = false;
      }}
      oncancel={copy.server === null ? undefined : () => (isConnecting = false)}
    />
  {:else}
    {#if copy.place !== null}
      <p class="break-all text-text-2" title={copy.place}>
        {copy.kind === "postgres" ? placeName(copy.kind, copy.place) : copy.place}
      </p>
    {/if}
    <div>
      <Button
        onclick={() => {
          if (copy.kind === "postgres") isConnecting = true;
          else protection.choosePlace();
        }}
      >
        {t.protect.choosePlace}
      </Button>
    </div>
  {/if}
</section>

<section class="flex flex-col gap-3">
  <h2 class="text-[0.9375rem] leading-[1.375rem] font-semibold">{t.protect.settings}</h2>
  <SendField
    label={t.protect.group}
    value={String(copy.group)}
    inputmode="numeric"
    note={t.protect.groupNote(copy.offered)}
    onsend={useGroup}
  />
  <Check
    checked={copy.leavesOut}
    onchange={(leaves: boolean) => void protection.change({ type: "leaveOut", leaves })}
  >
    {t.protect.leaveOut}
  </Check>
  <div>
    <Select label={t.protect.key} value={copy.key.type} options={keys} onchange={useKey} />
    <p
      class={[
        "mt-1 text-[0.78125rem] leading-4",
        copy.key.type === "missing" ? "text-problem" : "text-text-2",
      ]}
    >
      {keyNote}
    </p>
  </div>
  <Select
    label={t.protect.language}
    value={copy.language}
    options={languages}
    onchange={(language: Language) => {
      if (language !== copy.language) void protection.change({ type: "language", language });
    }}
  />
  <div class="-ml-3"><Button kind="quiet" onclick={ondrop}>{t.protect.drop}</Button></div>
</section>
