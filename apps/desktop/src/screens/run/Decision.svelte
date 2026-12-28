<!--
  @component
  What the last run needs from the person, with its answers. What was saved before did not change.
-->
<script lang="ts">
  import type {
    AreaDoubt,
    Change,
    ConflictChoice,
    DecisionView,
    DestinationKind,
    MoreView,
    PartnerChoice,
    PortionView,
    ProjectView,
    Say,
  } from "../../lib/api/generated/commands.ts";
  import type { System } from "../../lib/api/system.ts";
  import type { Place } from "../../lib/project/place.svelte.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { editStep } from "../../lib/project/edit.ts";
  import { isStepKind } from "../../lib/project/input.ts";
  import { type RelationNames, choiceTexts, namesOf } from "../../lib/project/relations.ts";
  import { chooseOne, lookedIn } from "../../lib/project/repeated.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { problemText } from "../../lib/text/problem.ts";
  import { stepText } from "../../lib/text/step.ts";
  import { isNumber, show } from "../../lib/table/format.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Differences from "./Differences.svelte";

  interface Props {
    decision: DecisionView;
    project: ProjectView;
    place: Place;
    /** The name of the file, or of the folder of the files. */
    database: string;
    /** True when the answer of the person starts another run. */
    canAnswer: boolean;
    /** Starts another run, with an answer or as before. */
    onsave: (say: Say | null) => void;
    /** Keeps an answer in the recipe and goes on with the run. */
    ondecide: (change: Change) => void;
    /** What the run makes. */
    kind: DestinationKind;
    /** Chooses another place for the result. */
    onplace: () => void;
    /** Gives each row of a table a number. */
    onnumber: (table: string) => void;
  }

  const { decision, canAnswer, project, place, database, kind, onsave, ondecide, onplace, onnumber }: Props =
    $props();

  const t = $derived(preferences.t);
  const source = $derived(sourceOf(decision));
  /** What is wrong, also when it is about one file of a folder. */
  const cause = $derived(decision.type === "inFolder" ? decision.why : decision);
  const table = $derived(
    "table" in cause ? project.tables.find((table) => table.id === cause.table) : undefined,
  );
  const seeSource = $derived.by(() => {
    if ((source?.server ?? null) !== null) return t.run.seeServer;
    return (source?.files ?? null) === null ? t.run.seeFile : t.run.seeFolder;
  });

  /** The question that the person said "no, stop here" to. */
  let refused = $state.raw<DecisionView | null>(null);
  /** A new column that can be the missing one. */
  const same = $derived(cause.type === "noColumns" && canAnswer && refused !== decision ? cause.same : null);
  /** New columns that can become rows, like the ones beside them. */
  const added = $derived(cause.type === "newColumns" && canAnswer ? cause : null);
  /** What the values that do not fit can become from now on. */
  const more = $derived(cause.type === "noFit" && canAnswer ? cause.more : null);
  /** What the button says that reads the values in the way of the file from now on. */
  const reads = $derived.by(() => {
    if (!canAnswer) return null;
    if (more !== null) return isNumber(more.kind) ? t.run.readThemToo.numbers : t.run.readThemToo.dates;
    const canTurn = (cause.type === "otherWay" || cause.type === "otherLook") && cause.canTurn;
    return canTurn ? t.run.readOtherWay : null;
  });

  /** The file that a decision is about. */
  function sourceOf(decision: DecisionView): ProjectView["sources"][number] | undefined {
    if ("source" in decision) return project.sources.find((source) => source.id === decision.source);
    if (!("area" in decision)) return undefined;
    return project.sources.find((source) => source.areas.some((area) => area.id === decision.area));
  }

  /** What the button says that accepts a decision about a file. */
  const accept = $derived.by(() => {
    switch (cause.type) {
      case "letters":
      case "otherWay":
        return t.run.readAsBefore;
      case "fewRows":
      case "fewSaved":
        return t.run.saveFewer;
      case "rowsOutside":
        return t.run.withoutRows;
      case "moreTables":
        return t.run.withoutTables;
      case "moreSheets":
        return t.run.withoutSheets(cause.names.length);
      case "rows":
      case "noFit":
      case "fewPartners":
        return t.run.treatAsBefore;
      case "noColumns":
        return cause.canMiss ? t.run.withoutColumns(cause.columns.length) : null;
      case "filesGone":
        return t.run.withoutGone;
      case "longNumbers":
        return t.run.keepAsText;
      case "overwrites":
        return t.run.overwrite;
      case "otherLook":
        return cause.why.type === "dates" ? t.run.readAsBefore : t.run.treatAsBefore;
      default:
        return null;
    }
  });

  /** Values of a file that only fit the other way to read them. */
  function otherWay(file: string, id: string): string {
    const step = table?.steps.find((step) => step.id === id);
    const type = step?.action.type === "setType" ? step.action.to.type : null;
    const isDate = type === "date" || type === "dateTime";
    const column = step?.names[0] ?? "";
    return isDate ? t.run.otherOrder(file, column) : t.run.otherMark(file, column);
  }

  /** Values that are written in another way than before. */
  function otherLook(file: string, { columns, why }: Extract<DecisionView, { type: "otherLook" }>): string {
    const names = t.common.list(columns);
    switch (why.type) {
      case "written":
        return t.run.newForm(file, names, why.before, why.example);
      case "zeros":
        return why.areGone
          ? t.run.zerosGone(file, names, why.example)
          : t.run.zerosNew(file, names, why.example);
      case "noMark":
        return t.run.noMark(file, names, why.example);
      case "dates":
        return t.run.twoOrders(file, names, why.now, why.turned);
      case "years":
        return t.run.farYears(file, names, why.before, why.now);
      case "size":
        return why.isLarger
          ? t.run.larger(file, names, why.example)
          : t.run.smaller(file, names, why.example);
      case "words":
        return t.run.newWords(file, names, why.example);
      case "empty":
        return t.run.emptied(file, names);
      case "lost":
        return t.run.lost[why.feature](file, names);
      case "broken":
        return t.run.broken(file, names, why.example);
      case "rewritten":
        return t.run.rewritten(file, names, why.example);
    }
  }

  /** A sentence, and what was normal until now. */
  function compared(sentence: string, before: PortionView): string {
    if (before.rows === 0) return sentence;
    const isNew = decision.type === "inFolder" && decision.isNew;
    const said = isNew ? t.run.otherFiles : t.run.lastTime;
    return `${sentence} ${said(before.rows, before.of)}`;
  }

  /** One of the values, and what the answer makes of it, if that looks different. */
  function becomes({ example, value, kind }: MoreView): string {
    const shown = show(value, kind, preferences.marks, t.values);
    return shown === example ? "" : ` ${t.run.becomes(example, shown)}`;
  }

  /** Rows that a step cannot use. */
  function noFit(name: string, { step, now, examples }: Extract<DecisionView, { type: "noFit" }>): string {
    const column = table?.steps.find((one) => one.id === step)?.names[0];
    return column === undefined || examples.length === 0
      ? t.run.misfitStep(name, nameOf(step), now.rows, now.of)
      : t.run.misfitValues(name, column, now.rows, now.of, t.common.list(examples));
  }

  const rowKinds = (doubts: AreaDoubt[]): string =>
    t.common.list(doubts.map((doubt) => t.run.rowKinds[doubt]));

  const text = $derived.by(() => {
    const file = decision.type === "inFolder" ? decision.name : (source?.name ?? "");
    const name = table?.name ?? "";
    if (same !== null) {
      const examples = t.common.list(same.examples);
      return t.run.sameColumn(file, same.missing, same.new, examples);
    }
    // A new file has no last time.
    if (decision.type === "inFolder" && decision.isNew) {
      switch (cause.type) {
        case "noTable":
          return t.run.newFile.noTable(file);
        case "letters":
          if (cause.damaged) break;
          return t.run.newFile.letters(file);
        case "rowsOutside":
          return t.run.newFile.rowsOutside(file, cause.now);
        case "moreTables":
          return t.run.newFile.moreTables(file, cause.now);
        case "moreSheets":
          return t.run.newFile.moreSheets(file, t.common.list(cause.names), cause.names.length);
        case "noColumns":
          return t.run.newFile.noColumns(file, t.common.list(cause.columns));
        case "rows":
          return t.run.newFile.rows(file, rowKinds(cause.doubts));
        default:
      }
    }
    switch (cause.type) {
      case "questions":
        return t.run.questions(cause.count);
      case "file":
        return `${t.run.file(file)} ${problemText(t, cause.problem)}`;
      case "server":
        return `${t.run.file(file)} ${problemText(t, cause.problem)}`;
      case "letters":
        return t.run.letters(file, cause.damaged);
      case "unclear":
        return decision.type === "inFolder" ? t.run.unclearInFolder(file) : t.run.unclear(file);
      case "rowsOutside":
        return t.run.rowsOutside(file, cause.now, cause.before);
      case "moreTables":
        return t.run.moreTables(file, cause.now, cause.before);
      case "moreSheets":
        return t.run.moreSheets(file, t.common.list(cause.names), cause.names.length);
      case "otherWay":
        return otherWay(file, cause.step);
      case "otherLook":
        return otherLook(file, cause);
      case "noTable":
        return t.run.noTable(file);
      case "noColumns":
        return t.run.noColumns(file, t.common.list(cause.columns));
      case "newColumns": {
        const { columns, beside, examples } = cause;
        const names = t.common.list(columns);
        return t.run.newColumns(file, names, beside, t.common.list(examples), columns.length);
      }
      case "fewRows":
        return t.run.fewRows(file, cause.now, cause.before);
      case "noFit":
        return compared(noFit(cause.area === null ? name : file, cause), cause.before);
      case "fewSaved": {
        const { area, now, before } = cause;
        return compared(t.run.fewSaved(area === null ? name : file, now.rows, now.of), before);
      }
      case "rows":
        return t.run.rows(file, rowKinds(cause.doubts));
      case "filesGone":
        return t.run.filesGone(file, t.common.list(cause.names), cause.names.length);
      case "misfits":
        return t.run.misfits(name, cause.rows);
      case "rule":
        return t.rules.stopped(name, cause.rows, nameOf(cause.step));
      case "key":
        return t.run.repeatedRows(cause.rows, name);
      case "notUnique":
        return t.lookup.repeated(lookedIn(project, cause.step), cause.rows);
      case "several":
        return t.run.several(name, cause.rows);
      case "conflicts":
        return conflicts(name, cause);
      case "noPartner": {
        const { columns, to } = related(cause.relation);
        return t.run.noPartner(name, cause.rows, t.common.list(columns), to, t.common.list(cause.examples));
      }
      case "fewPartners": {
        const { area, now, before, relation, examples } = cause;
        const { columns, to } = related(relation);
        const where = area === null ? name : file;
        const names = t.common.list(columns);
        const sentence = t.run.fewPartners(where, now.rows, now.of, names, to, t.common.list(examples));
        return compared(sentence, before);
      }
      case "resultTooLarge":
        return t.run.tooLarge(name);
      case "longNumbers": {
        const column = table?.columns.find((column) => column.id === cause.column)?.name ?? "";
        return t.run.longNumbers(name, column, cause.more);
      }
      case "structure": {
        const column = table?.columns.find((column) => column.id === cause.longer)?.name ?? null;
        const known = cause.table === null ? null : name;
        return t.run.otherStructure(database, known, column);
      }
      case "otherValues":
        return t.run.otherValues(name, cause.rows);
      case "blankValues":
        return t.run.blankValues(name, cause.rows);
      case "overwrites":
        return t.run.overwrites(database, name, cause.rows);
      case "rowsThere": {
        const said = cause.wasLoaded ? t.run.loadedBefore : t.run.rowsThere;
        return said(cause.name ?? file, name, cause.rows, cause.there);
      }
      case "needsKey":
        return t.run.needsKey(database, name);
      case "destination":
        return cause.changed
          ? t.run.changedDatabase(database, cause.othersStay)
          : kind === "postgres"
            ? t.run.otherServer(database)
            : kind === "sqlite"
              ? t.run.otherDatabase(database)
              : t.run.otherFile(database);
      case "others":
        return t.run.others(database, cause.things);
      case "nameTaken":
        return t.run.nameTaken(database, cause.name);
      case "inTheWay":
        return t.run.inTheWay(database, cause.things);
      case "rowsInUse":
        return t.run.rowsInUse(cause.name, cause.rows);
      case "zeroByte": {
        const column = table?.columns.find((column) => column.id === cause.column)?.name ?? "";
        return t.run.zeroByte(name, column);
      }
      case "notInExcel": {
        const column = table?.columns.find((column) => column.id === cause.column)?.name ?? "";
        return t.run.notInExcel(name, cause.why, column);
      }
      case "strangeFile":
        return t.run.strangeFile(database, cause.name);
      // Rust never puts a file of a folder into another one.
      case "inFolder":
        return file;
    }
  });

  /** Rows that do not repeat what the new table of a step says about them. */
  function conflicts(name: string, found: Extract<DecisionView, { type: "conflicts" }>): string {
    const action = table?.steps.find((step) => step.id === found.step)?.action;
    const into = action?.type === "split" ? action.into : null;
    const part = project.tables.find((table) => table.id === into)?.name ?? "";
    const names = found.key.map((id) => table?.columns.find((column) => column.id === id)?.name ?? "");
    const key = t.common.list(names);
    const parts = [
      ...(found.rows > 0 ? [t.run.conflicts(name, found.rows, key, part)] : []),
      ...(found.filled > 0 ? [t.run.filled(name, found.filled, key, part)] : []),
    ];
    return parts.join(" ");
  }

  /** Says what happens from now on with the rows that say something else. */
  function decide(table: string, step: string, choice: ConflictChoice): void {
    ondecide({ type: "setConflicts", table, step, choice });
  }

  /** The names of a relation of the table that the decision is about. */
  function related(id: string): RelationNames {
    const relation = table?.relations.find((relation) => relation.id === id);
    if (table === undefined || relation === undefined) return { columns: [], to: "" };
    return namesOf(relation, table, project.tables);
  }

  /** The answers that a relation allows about rows that refer to nothing. */
  function choicesOf(id: string): { choice: PartnerChoice; label: string }[] {
    const choices = table?.relations.find((relation) => relation.id === id)?.choices ?? [];
    const labels = choiceTexts(t, related(id));
    return choices.map((choice) => ({ choice, label: labels[choice] }));
  }

  /** Opens a table where its name and its key can change. */
  function openDetails(table: string): void {
    place.choose(table);
    place.isDetailed = true;
    place.tab = "database";
  }

  /** Shows the rows of a table that refer to nothing. */
  function seeAlone(table: string, relation: string): void {
    place.open(table);
    place.view = { type: "taken", by: { type: "noPartner", relation } };
  }

  /** A step, as the list of steps says it. */
  function nameOf(id: string): string {
    const step = table?.steps.find((step) => step.id === id);
    if (table === undefined || step === undefined) return "";
    return stepText(t, step, { columns: table.columns, marks: preferences.marks });
  }

  /** The step that a person can change when no file alone is in question. */
  const changeable = $derived.by(() => {
    if (decision.type !== "noFit" || source !== undefined) return null;
    const step = table?.steps.find((one) => one.id === decision.step);
    return step !== undefined && isStepKind(step.action.type) ? decision : null;
  });

  function seeFile(): void {
    if (source === undefined) return;
    place.file = { type: "source", id: source.id };
    place.tab = "files";
  }

  /** Shows the rows that a step takes. */
  function seeTaken(table: string, step: string): void {
    place.open(table);
    place.view = { type: "taken", by: { type: "step", step } };
  }

  /** Shows the values that a step cannot read. */
  function seeRows(step: string): void {
    if (table === undefined) return;
    const column = table.steps.find((one) => one.id === step)?.columns[0];
    place.open(table.id);
    // A later step can take the column away. Then only the rows that the step takes can be shown.
    const isThere = table.columns.some((one) => one.id === column);
    if (column !== undefined && isThere) place.view = { type: "cells", column, kind: "doesNotFit" };
    else seeTaken(table.id, step);
  }

  function chooseFile(): void {
    if (source === undefined) return;
    const { id, files } = source;
    void workbench.choose(
      async (system: System) => (files === null ? (await system.chooseFiles())[0] : system.chooseFolder()),
      (path: string) => workbench.act("place_source", { source: id, path }),
    );
  }
</script>

<section class="flex max-w-[68ch] flex-col items-start gap-2 border-l-2 border-problem pl-3">
  <p role="status">{more === null ? text : `${text}${becomes(more)}`}</p>
  {#if table !== undefined && (decision.type === "otherValues" || decision.type === "blankValues")}
    <Differences examples={decision.examples} {table} />
  {/if}
  <div class="flex flex-wrap gap-1">
    {#if same !== null}
      <Button kind="main" onclick={() => onsave("yes")}>{t.run.isSame}</Button>
      {#if same.canMiss}
        <Button onclick={() => onsave("no")}>{t.run.goWithout(same.missing)}</Button>
      {:else}
        <Button onclick={() => (refused = decision)}>{t.run.isOther}</Button>
      {/if}
    {:else if added !== null}
      {const isOne = $derived(added.columns.length === 1)}
      <Button kind="main" onclick={() => onsave("yes")}>{isOne ? t.run.toRows : t.run.allToRows}</Button>
      <Button onclick={() => onsave("no")}>{isOne ? t.run.neverRead : t.run.neverReadThem}</Button>
      <Button onclick={seeFile}>{seeSource}</Button>
    {:else if decision.type === "inFolder"}
      {#if reads !== null}
        <Button onclick={() => onsave("yes")}>{reads}</Button>
      {/if}
      {#if decision.canAccept && accept !== null}
        <Button onclick={() => onsave("accept")}>{accept}</Button>
      {/if}
      {#if decision.canLeaveOut}
        <Button onclick={() => onsave("without")}>{t.run.withoutFile}</Button>
      {/if}
      {#if !decision.canAccept}
        <Button onclick={() => onsave(null)}>{t.common.retry}</Button>
      {/if}
      <Button onclick={seeFile}>{t.run.seeFolder}</Button>
    {:else if decision.type === "file"}
      <Button onclick={() => onsave(null)}>{t.common.retry}</Button>
      <Button onclick={chooseFile}>
        {(source?.files ?? null) === null ? t.files.choosePlace : t.files.chooseFolderPlace}
      </Button>
    {:else if decision.type === "server"}
      <Button onclick={() => onsave(null)}>{t.common.retry}</Button>
      <Button onclick={seeFile}>{seeSource}</Button>
    {:else if decision.type === "noTable" || (decision.type === "noColumns" && accept === null) || decision.type === "unclear"}
      <Button onclick={seeFile}>{seeSource}</Button>
    {:else if decision.type === "otherWay"}
      {const step = $derived(decision.step)}
      {#if reads !== null}
        <Button onclick={() => onsave("yes")}>{reads}</Button>
      {/if}
      <Button onclick={() => onsave("accept")}>{t.run.readAsBefore}</Button>
      <Button onclick={() => seeRows(step)}>{t.run.seeRows}</Button>
    {:else if accept !== null}
      {#if reads !== null}
        <Button onclick={() => onsave("yes")}>{reads}</Button>
      {/if}
      <Button onclick={() => onsave("accept")}>{accept}</Button>
      {#if source !== undefined}
        <Button onclick={seeFile}>{seeSource}</Button>
      {/if}
      {#if changeable !== null}
        {const { table, step } = $derived(changeable)}
        <Button onclick={() => editStep(place, { table, step })}>{t.steps.change}</Button>
      {/if}
    {:else if decision.type === "misfits"}
      {const step = $derived(decision.step)}
      <Button onclick={() => seeRows(step)}>{t.run.seeRows}</Button>
    {:else if decision.type === "rule"}
      {const { table, step } = $derived(decision)}
      <Button onclick={() => seeTaken(table, step)}>{t.run.seeRows}</Button>
      <Button onclick={() => editStep(place, { table, step })}>{t.steps.change}</Button>
    {:else if decision.type === "notUnique"}
      {const step = $derived(decision.step)}
      <Button onclick={() => chooseOne(project, place, step)}>{t.lookup.chooseOne}</Button>
    {:else if decision.type === "resultTooLarge" || decision.type === "several"}
      {const { table, step } = $derived(decision)}
      <Button onclick={() => editStep(place, { table, step })}>{t.steps.change}</Button>
    {:else if decision.type === "conflicts"}
      {const { table, step, rows } = $derived(decision)}
      {#if rows > 0}
        <Button onclick={() => decide(table, step, "mostCommon")}>{t.run.keepCommon}</Button>
        <Button onclick={() => decide(table, step, "last")}>{t.run.keepLast}</Button>
        <Button onclick={() => decide(table, step, "setAside")}>{t.run.setThemAside}</Button>
        <Button onclick={() => seeTaken(table, step)}>{t.run.seeRows}</Button>
      {:else}
        <Button onclick={() => decide(table, step, "setAside")}>{t.run.isRight}</Button>
      {/if}
    {:else if decision.type === "noPartner"}
      {const { table, relation } = $derived(decision)}
      {#each choicesOf(relation) as { choice, label } (choice)}
        <Button onclick={() => ondecide({ type: "setWithoutPartner", relation, choice })}>
          {label}
        </Button>
      {/each}
      <Button onclick={() => seeAlone(table, relation)}>{t.run.seeRows}</Button>
    {:else if decision.type === "key"}
      {const id = $derived(decision.table)}
      <Button onclick={() => onnumber(id)}>{t.run.useNumber}</Button>
    {:else if decision.type === "otherValues"}
      {const id = $derived(decision.table)}
      <Button onclick={() => ondecide({ type: "setOthers", table: id, choice: "update" })}>
        {t.run.useFiles}
      </Button>
      <Button onclick={() => ondecide({ type: "setOthers", table: id, choice: "keep" })}>
        {t.run.keepDatabase}
      </Button>
    {:else if decision.type === "blankValues"}
      {const id = $derived(decision.table)}
      <Button onclick={() => ondecide({ type: "setBlanks", table: id, choice: "keep" })}>
        {t.run.keepDatabase}
      </Button>
      <Button onclick={() => ondecide({ type: "setBlanks", table: id, choice: "empty" })}>
        {t.run.emptyDatabase}
      </Button>
    {:else if decision.type === "rowsThere"}
      {const { rows, there, canRepeat } = $derived(decision)}
      {#if there > 0}
        <Button onclick={() => onsave("without")}>{t.run.addOthers(rows - there)}</Button>
      {/if}
      {#if canRepeat || there === 0}
        <Button onclick={() => onsave(canRepeat ? "accept" : "without")}>{t.run.addAll(rows)}</Button>
      {/if}
      <Button onclick={seeFile}>{seeSource}</Button>
    {:else if decision.type === "needsKey"}
      {const id = $derived(decision.table)}
      <Button onclick={() => openDetails(id)}>{t.run.chooseKey}</Button>
      <Button onclick={onplace}>{t.run.otherPlace}</Button>
    {:else if decision.type === "structure"}
      <Button kind="danger" onclick={() => onsave("accept")}>{t.run.makeAgain}</Button>
      <Button onclick={onplace}>{t.run.otherPlace}</Button>
    {:else if decision.type === "others"}
      <Button kind="danger" onclick={() => onsave("accept")}>{t.run.saveAnyway}</Button>
      <Button onclick={onplace}>{t.run.otherPlace}</Button>
    {:else if decision.type === "notInExcel"}
      {const id = $derived(decision.table)}
      {#if decision.why === "name" || decision.why === "sameName"}
        <Button onclick={() => openDetails(id)}>{t.clean.rename}</Button>
      {/if}
      <Button onclick={() => (place.tab = "database")}>{t.run.otherKind}</Button>
    {:else if decision.type === "rowsInUse"}
      <Button onclick={() => (place.tab = "database")}>{t.run.otherWay}</Button>
    {:else if decision.type === "zeroByte"}
      {const id = $derived(decision.table)}
      <Button onclick={() => place.open(id)}>{t.run.seeTable}</Button>
    {:else if decision.type === "nameTaken" || decision.type === "strangeFile" || decision.type === "inTheWay"}
      <Button onclick={onplace}>{t.run.otherPlace}</Button>
    {:else if decision.type === "destination"}
      <Button kind="danger" onclick={() => onsave("accept")}>
        {decision.othersStay ? t.run.replaceTables : t.run.replace}
      </Button>
      <Button onclick={onplace}>{t.run.otherPlace}</Button>
    {:else}
      <Button onclick={() => place.openQuestion()}>{t.run.answer}</Button>
    {/if}
  </div>
</section>
