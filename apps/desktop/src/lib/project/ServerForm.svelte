<!--
  @component
  The address of a Postgres server, for tables that come from it or go to it. The app tries the connection before it
  uses the server.
-->
<script lang="ts">
  import type { ProtectionChoice, ServerInput, ServerView } from "../api/generated/commands.ts";
  import { preferences } from "../settings/preferences.svelte.ts";
  import { problemText } from "../text/problem.ts";
  import { Attempt } from "../ui/attempt.svelte.ts";
  import Button from "../ui/Button.svelte";
  import Field from "../ui/Field.svelte";
  import Select from "../ui/Select.svelte";
  import { portOf } from "./server.ts";

  interface Props {
    /** The server that is used now, or `null` before somebody chose one. */
    server: ServerView | null;
    /** True when the tables go to the server. Then its schema can be missing. */
    isDestination?: boolean;
    /** Uses the server. It fails when that is not possible. */
    onconnect: (input: ServerInput) => Promise<void>;
    /** Closes the form, when it can be closed without a server. */
    oncancel?: (() => void) | undefined;
  }

  const { server, isDestination = false, onconnect, oncancel }: Props = $props();

  const PROTECTIONS: readonly ProtectionChoice[] = ["checked", "unchecked", "off"];
  const PORT = 5432;
  /** The problems that a file with the authority of the server can solve, or that it causes. */
  const OF_AUTHORITY: readonly string[] = ["authority", "authorityFile"];

  // The form starts from the server and then belongs to the person.
  // svelte-ignore state_referenced_locally
  const first = server;
  let host = $state(first?.host ?? "");
  let port = $state(String(first?.port ?? PORT));
  let database = $state(first?.database ?? "");
  let schema = $state(first?.schema ?? "public");
  let user = $state(first?.user ?? "");
  let password = $state("");
  let protection = $state<ProtectionChoice>(first?.protection ?? "checked");
  let authority = $state(first?.authority ?? "");

  const t = $derived(preferences.t);
  const texts = $derived(t.database.server);
  const connecting = new Attempt();
  const protections = $derived(PROTECTIONS.map((value) => ({ value, ...texts.protections[value] })));
  const number = $derived(portOf(port));
  /** The kept password is of one user of one database, so another one needs its own. */
  const hasPassword = $derived(
    first?.hasPassword === true &&
      first.host.toLowerCase() === host.trim().toLowerCase() &&
      first.port === number &&
      first.database === database.trim() &&
      first.user === user.trim(),
  );
  const isComplete = $derived(
    number !== null && [host, database, schema, user].every((text) => text.trim() !== ""),
  );
  /** Most servers need no file, so the field waits until one is necessary. */
  const needsAuthority = $derived(
    protection === "checked" &&
      (authority !== "" ||
        (connecting.problem?.code === "connection" && OF_AUTHORITY.includes(connecting.problem.why))),
  );

  async function connect(): Promise<void> {
    if (number === null || !isComplete) return;
    const input = {
      host,
      port: number,
      database,
      schema,
      user,
      protection,
      authority: protection === "checked" && authority.trim() !== "" ? authority.trim() : null,
      // Without a new password the app uses the one that it has.
      password: password === "" ? null : password,
    };
    await connecting.run(() => onconnect(input));
  }
</script>

<form
  class="flex max-w-xl flex-col gap-3 pt-2 pb-3"
  onsubmit={(event) => {
    event.preventDefault();
    void connect();
  }}
>
  <div class="grid grid-cols-[1fr_7rem] gap-3">
    <Field label={texts.host} bind:value={host} data readonly={connecting.busy} />
    <Field
      label={texts.port}
      bind:value={port}
      data
      inputmode="numeric"
      problem={number === null ? texts.badPort : undefined}
      readonly={connecting.busy}
    />
  </div>
  <div class="grid grid-cols-2 gap-3">
    <Field label={texts.database} bind:value={database} data readonly={connecting.busy} />
    <Field
      label={texts.schema}
      bind:value={schema}
      data
      note={isDestination ? texts.schemaNote : undefined}
      readonly={connecting.busy}
    />
    <Field label={texts.user} bind:value={user} data readonly={connecting.busy} />
    <Field
      label={texts.password}
      bind:value={password}
      type="password"
      autocomplete="new-password"
      note={hasPassword ? texts.passwordKept : texts.passwordNote}
      readonly={connecting.busy}
    />
  </div>
  <div class="flex flex-wrap items-center gap-x-2">
    <span class="text-text-2">{texts.protection}</span>
    <Select
      label={texts.protection}
      showLabel={false}
      inline
      value={protection}
      options={protections}
      onchange={(value: ProtectionChoice) => (protection = value)}
    />
  </div>
  {#if needsAuthority}
    <Field label={texts.authority} bind:value={authority} data readonly={connecting.busy} />
  {/if}
  {#if connecting.problem !== null}
    <p role="alert" class="text-danger">{problemText(t, connecting.problem)}</p>
  {/if}
  <div class="flex items-center gap-2">
    <Button type="submit" disabled={!isComplete} aria-busy={connecting.busy}>
      {connecting.busy ? texts.connecting : texts.connect}
    </Button>
    {#if oncancel !== undefined}
      <Button kind="quiet" disabled={connecting.busy} onclick={oncancel}>{t.common.cancel}</Button>
    {/if}
  </div>
</form>
