<!--
  @component
  A file that is not in the project yet: how the app reads it, in words that can change, and what enters the project.
-->
<script lang="ts">
  import { untrack } from "svelte";
  import { SvelteMap } from "svelte/reactivity";
  import { call } from "../../lib/api/client.ts";
  import type {
    AreaDoubt,
    ChosenTable,
    DraftChange,
    DraftView,
    Encoding,
    ProjectView,
    RawRowView,
    WhyOut,
    RowChoice,
    TableStart,
  } from "../../lib/api/generated/commands.ts";
  import { hasOwnNames } from "../../lib/project/format.ts";
  import type { Place } from "../../lib/project/place.svelte.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Check from "../../lib/ui/Check.svelte";
  import { dependOn } from "../../lib/ui/depend.ts";
  import Field from "../../lib/ui/Field.svelte";
  import Select from "../../lib/ui/Select.svelte";
  import Trouble from "../../lib/ui/Trouble.svelte";
  import { Latest } from "../../lib/ui/latest.svelte.ts";
  import Doubts from "./Doubts.svelte";
  import FolderFiles from "./FolderFiles.svelte";
  import RawRows from "./RawRows.svelte";

  const { id, project, place }: { id: number; project: ProjectView; place: Place } = $props();

  const ENCODINGS = Object.keys(preferences.t.encodings) as Encoding[];
  const SEPARATORS = [",", ";", "\t", "|", ":", " "] as const;
  /** The value of a list that means that there is no separator, or a new table. */
  const NONE = "";
  /** Rows of one page of the file, as Rust gives them. */
  const PAGE = 200;
  /** Rows above the table that are visible at first. */
  const ABOVE = 5;

  const t = $derived(preferences.t);
  const answer = new Latest<DraftView>();
  const raw = new Latest<{ sheet: string | null; rows: RawRowView[] | null }>();
  const lines = $derived(raw.value?.rows ?? null);
  const draft = $derived(answer.value);
  const changes = $derived(project.status.changes);
  const busy = $derived(draft?.busy ?? true);
  const folder = $derived(draft?.folder ?? null);
  /** If each row gets the name of its file. It is `null` until the person says so. */
  let choosesName = $state<boolean | null>(null);
  /** A folder that is in the project keeps what it has. A new one gets the names when they say something. */
  const withName = $derived(
    folder !== null && (choosesName ?? (draft?.again === null ? folder.telling : folder.column !== null)),
  );
  const filesUsed = $derived(folder?.files.filter((file) => file.state.type === "used").length ?? 0);

  /** What the person chose for each table, by its place in the file. */
  const chosen = new SvelteMap<number, ChosenTable | null>();
  let shown = $state(0);
  let from = $state<number | null>(null);
  /** True while the file enters the project. */
  let adds = $state(false);

  /** The tables of the file, and the sheets without one. */
  const parts = $derived.by(() => {
    if (draft === null) return [];
    const tables = draft.tables.map((table, index) => ({
      key: `t${index}`,
      index,
      sheet: table.sheet,
      hidden: draft.sheets.find((sheet) => sheet.name === table.sheet)?.hidden ?? false,
      table,
    }));
    const others = draft.sheets
      .filter((sheet) => !draft.tables.some((table) => table.sheet === sheet.name))
      .map((sheet) => ({
        key: `s${sheet.name ?? ""}`,
        index: null,
        sheet: sheet.name,
        hidden: sheet.hidden,
        table: null,
      }));
    return [...tables, ...others];
  });
  /** True when the file says itself what a table is, so nobody guesses about rows. */
  const isStructured = $derived(draft !== null && draft.format !== null && hasOwnNames(draft.format));
  /** What nobody reads from the file, by its reason. */
  const unread = $derived.by(() => {
    const reasons = new SvelteMap<WhyOut, string[]>();
    for (const { table, column, why } of draft?.leftOut ?? []) {
      const name = column === null ? table : t.files.columnOf(column, table);
      reasons.set(why, [...(reasons.get(why) ?? []), name]);
    }
    return Array.from(reasons, ([why, names]) => t.files.unreadWhy[why](t.common.list(names)));
  });
  const part = $derived(parts[shown] ?? parts[0] ?? null);
  const table = $derived(part?.table ?? null);
  const sheet = $derived(draft?.sheets.find((one) => one.name === part?.sheet) ?? null);
  const first = $derived(
    from ?? Math.max(1, (table === null ? 1 : (table.header?.[0] ?? table.rows[0])) - ABOVE),
  );
  const target = $derived(part === null || part.index === null ? null : entry(part.index));
  const entering = $derived(
    draft?.tables.map((_, index) => entry(index)).filter((one): one is ChosenTable => one !== null) ?? [],
  );
  const verb = $derived.by(() => {
    if (draft !== null && draft.again !== null) return t.files.replace;
    const isBelow = entering.length > 0 && entering.every((one) => one.into !== null);
    return isBelow ? t.files.addRows : t.files.add(entering.length);
  });
  const needsHeader = $derived(
    entering.some((one) => draft?.tables[one.table]?.open.includes("header") === true),
  );
  const similar = $derived(
    target === null ? undefined : table?.similar.find((one) => one.table === target.into),
  );

  $effect(() => {
    dependOn(changes);
    askDraft();
  });

  $effect(() => {
    dependOn(changes);
    askRows();
  });

  function askDraft(): void {
    const input = { draft: id };
    void answer.ask(() => call("draft", input));
  }

  function askRows(): void {
    const sheet = part?.sheet;
    if (sheet === undefined) return;
    const row = first;
    void raw.ask(async () => {
      const rows = await call("raw_rows", { draft: id, sheet, from: row });
      // The question started work, and the workbench follows it until the rows are there.
      if (rows === null) await workbench.refresh();
      const before = raw.value?.sheet === sheet ? raw.value.rows : null;
      return { sheet, rows: rows ?? before };
    });
  }

  /** What happens with a table: the choice of the person, or the proposal. */
  function entry(index: number): ChosenTable | null {
    const choice = chosen.get(index);
    return choice === undefined ? (draft?.proposed.find((one) => one.table === index) ?? null) : choice;
  }

  function include(index: number, isIncluded: boolean): void {
    const name = parts[index]?.sheet ?? draft?.name ?? "";
    const proposal = draft?.proposed.find((one) => one.table === index);
    chosen.set(index, isIncluded ? (proposal ?? { table: index, name, into: null }) : null);
  }

  /** Which tables the file had, or an empty text before it was read. */
  let known = "";
  // A file that changed on the disk can have other tables at the same places.
  $effect(() => {
    if (draft === null || draft.tables.length === 0) return;
    const now = JSON.stringify(
      draft.tables.map(({ sheet, header, columns }) => [sheet, header, columns.map(({ name }) => name)]),
    );
    if (known !== "" && known !== now) untrack(() => chosen.clear());
    known = now;
  });

  /** Another way to read the file can find other tables, so the choices about them start again. */
  function reread(change: DraftChange): void {
    chosen.clear();
    from = null;
    void send(change);
  }

  function send(change: DraftChange): Promise<boolean> {
    return workbench.act("change_draft", { draft: id, change });
  }

  function start(start: TableStart): void {
    if (part !== null) reread({ type: "start", sheet: part.sheet, start });
  }

  async function add(): Promise<void> {
    const before = project.tables.map((table) => table.id);
    const into = entering.find((one) => one.into !== null)?.into ?? null;
    adds = true;
    const column = withName ? (folder?.column ?? t.files.nameOfFile) : null;
    const isDone = await workbench.act("add_draft", {
      draft: id,
      tables: entering,
      column,
      names: t.files.made,
    });
    adds = false;
    if (!isDone) return;
    const now = workbench.project;
    if (now === null || now.drafts.length > 0) return;
    const table = now.tables.find((table) => !before.includes(table.id))?.id ?? into ?? now.tables[0]?.id;
    if (table !== undefined) place.open(table);
  }

  /** The name of a part of the file. A sheet can have several tables. */
  function nameOf(index: number): string {
    const one = parts[index];
    if (one === undefined) return "";
    const same = parts.filter((other) => other.sheet === one.sheet);
    const number = same.indexOf(one) + 1;
    if (one.sheet === null) return isStructured ? (draft?.name ?? "") : t.files.table(number);
    return same.length > 1 ? `${one.sheet} (${preferences.count(number)})` : one.sheet;
  }

  /** The rows that can have the names of the columns, with their first values. */
  const starts = $derived.by(() => {
    if (table === null || isStructured) return null;
    const { header, rows } = table;
    const now = header === null ? `${rows[0]}:0` : `${header[0]}:${header[1] - header[0] + 1}`;
    const near = (lines ?? []).filter((row) => row.number < (header?.[0] ?? rows[0]) + ABOVE);
    const options = near.map((row) => ({
      value: `${row.number}:1`,
      label: t.files.row(row.number),
      note: row.cells
        .filter((cell) => cell !== "")
        .slice(0, 4)
        .join(", "),
    }));
    const other = { value: `${rows[0]}:0`, label: t.files.namesWithout };
    const all = [...options, other];
    if (all.some((option) => option.value === now)) return { now, all };
    const label = header === null ? t.files.namesWithout : t.files.row(header[0]);
    return { now, all: [{ value: now, label }, ...all] };
  });

  function chooseStart(value: string): void {
    const [row = 1, headerRows = 1] = value.split(":").map(Number);
    start({ row, headerRows });
  }
</script>

<div class="flex h-full flex-col overflow-y-auto">
  <header class="flex flex-wrap items-start justify-between gap-x-6 gap-y-2 px-6 pt-5 pb-3">
    <div class="min-w-0">
      <h1 class="text-xl leading-[1.625rem] font-semibold break-words">{draft?.name ?? ""}</h1>
      {#if draft !== null}
        {const again = $derived(project.sources.find((source) => source.id === draft.again))}
        {#if again !== undefined}
          <p class="text-text-2">{t.files.again(again.name)}</p>
        {:else if draft.already !== null}
          <p class="text-problem">{t.files.already(draft.already)}</p>
        {/if}
      {/if}
    </div>
    {#if draft !== null}
      <div class="flex gap-2">
        <Button kind="quiet" onclick={() => void workbench.act("drop_draft", { draft: id })}>
          {t.files.refuse}
        </Button>
        {#if draft.tables.length > 0}
          <Button
            kind="main"
            disabled={busy || needsHeader || entering.length === 0 || adds}
            onclick={() => void add()}
          >
            {verb}
          </Button>
        {/if}
      </div>
    {/if}
  </header>

  {#if answer.problem !== null}
    <div class="px-6"><Trouble problem={answer.problem} onretry={askDraft} /></div>
  {/if}
  {#if draft !== null}
    {#if draft.problem !== null}
      <div class="px-6">
        <Trouble problem={draft.problem} onretry={() => void send({ type: "again" })} />
      </div>
    {/if}

    {#if folder !== null}
      <div class="flex flex-col items-start gap-2 px-6 pb-3">
        <div class="w-full max-w-3xl">
          <FolderFiles
            {folder}
            disabled={busy}
            onuse={(name: string, uses: boolean) => void send({ type: "file", name, uses })}
          />
        </div>
        <div class="-ml-1">
          <Check checked={withName} disabled={adds} onchange={(isOn: boolean) => (choosesName = isOn)}>
            {t.files.withName}
          </Check>
        </div>
      </div>
    {/if}

    {#if parts.length > 1}
      <div class="flex shrink-0 flex-wrap gap-x-5 border-b border-rule px-6">
        {#each parts as one, index (one.key)}
          <div
            class={[
              "-mb-px flex h-9 items-center gap-1.5 border-b-2",
              part === one ? "border-accent" : "border-transparent",
            ]}
          >
            {#if one.index !== null}
              {const place = $derived(one.index)}
              <input
                type="checkbox"
                aria-label={nameOf(index)}
                checked={entry(place) !== null}
                disabled={busy}
                onchange={(event) => include(place, event.currentTarget.checked)}
                class="size-4 accent-accent"
              />
            {/if}
            <button
              type="button"
              aria-current={part === one ? "true" : undefined}
              onclick={() => {
                shown = index;
                from = null;
              }}
              class={[
                "max-w-48 truncate rounded-md",
                part === one ? "font-semibold" : "text-text-2 hover:text-text",
              ]}
            >
              {nameOf(index)}{#if one.hidden}<span class="text-text-3">
                  &nbsp;({t.files.hiddenSheet})
                </span>{/if}{#if one.table !== null && one.table.open.length > 0}<span class="text-problem">
                  &nbsp;?
                </span>{/if}
            </button>
          </div>
        {/each}
      </div>
    {/if}

    <div class="flex flex-col gap-3 px-6 py-3">
      <p class="leading-6">
        {#if starts !== null}
          {t.files.namesIn}
          <Select
            inline
            label={t.files.startHere}
            value={starts.now}
            options={starts.all}
            disabled={busy}
            onchange={chooseStart}
          />{#if draft.format?.type === "text"},{:else}.{/if}
        {:else if table === null && draft.format !== null && !busy}
          {t.files.noTables}
        {/if}
        {#if draft.format?.type === "text"}
          {const { encoding, separator } = $derived(draft.format)}
          {t.files.separatedBy}
          <Select
            inline
            label={t.files.separator}
            value={separator ?? NONE}
            options={[
              ...SEPARATORS.map((value) => ({ value, label: t.files.separators[value] })),
              ...(separator === null || (SEPARATORS as readonly string[]).includes(separator)
                ? []
                : [{ value: separator, label: separator }]),
              { value: NONE, label: t.files.oneColumn },
            ]}
            disabled={busy}
            onchange={(value: string) =>
              reread({ type: "text", encoding, separator: value === NONE ? null : value })}
          />,
          {t.files.lettersIn}
          <Select
            inline
            label={t.files.letters}
            value={encoding}
            options={ENCODINGS.map((value) => ({ value, label: t.encodings[value] }))}
            disabled={busy}
            onchange={(value: Encoding) => reread({ type: "text", encoding: value, separator })}
          />.
        {/if}
        {#if table !== null}
          <span class="text-text-2">
            {#if isStructured}
              {t.files.rowsOfData(table.count)}.
            {:else if folder === null}
              {t.files.data(table.count, table.rows[0], table.rows[1])}.
            {:else}
              {t.files.dataOfFiles(table.count, filesUsed)}.
            {/if}
            {#if table.totals > 0}{t.files.totals(table.totals)}.{/if}
          </span>
        {/if}
      </p>

      {#if table !== null && part?.index !== null && part !== null}
        {const index = $derived(part.index)}
        <Doubts
          open={table.open}
          choices={table.choices}
          counts={table}
          disabled={busy}
          onanswer={(doubt: AreaDoubt, choice: RowChoice) =>
            void send({ type: "answer", table: index, doubt, choice })}
        />
        {#if target !== null && draft.again === null}
          <div class="flex flex-wrap items-end gap-3">
            {#if project.tables.length > 0}
              <div class="w-56">
                <Select
                  label={t.files.target}
                  value={target.into ?? NONE}
                  options={[
                    ...table.similar.map((one) => ({
                      value: one.table,
                      label: one.name,
                      note: t.files.sameColumns(one.same),
                    })),
                    { value: NONE, label: t.files.newTable },
                  ]}
                  onchange={(value: string) =>
                    chosen.set(index, { ...target, into: value === NONE ? null : value })}
                />
              </div>
            {/if}
            {#if target.into === null}
              <div class="w-56">
                <Field
                  label={t.files.nameOfTable}
                  bind:value={() => target.name, (name) => chosen.set(index, { ...target, name })}
                />
              </div>
            {/if}
          </div>
          {const nearest = $derived(table.similar[0])}
          {#if target.into === null && nearest !== undefined}
            <div class="flex flex-wrap items-center gap-1 text-text-2">
              <p>{t.files.similar(nearest.name, nearest.same)}</p>
              <Button kind="quiet" onclick={() => chosen.set(index, { ...target, into: nearest.table })}>
                {t.files.addThere}
              </Button>
            </div>
          {:else if similar !== undefined}
            <div class="flex flex-col gap-1 text-text-2">
              {#if similar.new.length > 0}<p>{t.files.newColumns(t.common.list(similar.new))}</p>{/if}
              {#if similar.gone.length > 0}<p>{t.files.goneColumns(t.common.list(similar.gone))}</p>{/if}
              {#if similar.otherWays.length > 0}
                <p class="text-problem">{t.files.otherWays(t.common.list(similar.otherWays))}</p>
              {/if}
            </div>
          {/if}
        {/if}
      {/if}

      {#if unread.length > 0}
        <div class="text-text-2">
          <p>{t.files.unread}</p>
          <ul>
            {#each unread as reason (reason)}
              <li class="break-words">{reason}</li>
            {/each}
          </ul>
        </div>
      {/if}

      {#if sheet !== null && sheet.outside > 0}
        <div class="text-text-2">
          <p>{t.files.outside(sheet.outside)}</p>
          <ul class="font-mono text-[0.8125rem]">
            {#each sheet.first.slice(0, 3) as row (row.number)}
              <li class="truncate">
                <span class="mr-2 font-sans text-text-3">{row.number}</span>{row.cells
                  .filter((cell) => cell !== "")
                  .join("  ")}
              </li>
            {/each}
          </ul>
        </div>
      {/if}
    </div>

    {#if raw.problem !== null && draft.problem === null}
      <div class="px-6"><Trouble problem={raw.problem} onretry={askRows} /></div>
    {:else if lines !== null}
      {#if folder?.model != null && filesUsed > 1}
        <p class="px-6 pb-2 text-text-2">{t.files.shownFile(folder.model)}</p>
      {/if}
      <RawRows
        label={t.files.rawRows}
        rows={lines}
        {table}
        disabled={busy}
        onstart={isStructured ? null : start}
      />
      {#if first > 1 || lines.length === PAGE}
        <div class="flex gap-2 px-3 py-2">
          <Button kind="quiet" disabled={first <= 1} onclick={() => (from = Math.max(1, first - PAGE))}>
            {t.files.before}
          </Button>
          <Button
            kind="quiet"
            disabled={lines.length < PAGE}
            onclick={() => (from = (lines.at(-1)?.number ?? first) + 1)}
          >
            {t.files.after}
          </Button>
        </div>
      {/if}
    {/if}
  {/if}
</div>
