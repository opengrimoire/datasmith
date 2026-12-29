<!--
  @component
  When a run of the folder starts, in a sentence whose words can change. A change installs the schedule at once.
-->
<script lang="ts">
  import type { WeekdayView, WhenView } from "../../lib/api/generated/commands.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Select from "../../lib/ui/Select.svelte";
  import {
    kindOf,
    KINDS,
    LAST_DAY,
    minutesWith,
    minuteText,
    type ScheduleKind,
    WEEKDAYS,
    whenOf,
    withKind,
  } from "../../lib/project/schedule.ts";
  import type { Without } from "./without.svelte.ts";

  const { without, database }: { without: Without; database: string } = $props();

  const words = $derived(preferences.t.run.without.schedule);
  const view = $derived(without.schedule);
  const start = $derived(view?.start ?? null);
  const kind = $derived(kindOf(start));
  const when = $derived(whenOf(start));
  const disabled = $derived(without.action.busy || view?.state === "unavailable");

  const kinds = $derived(KINDS.map((value) => ({ value, label: words.kinds[value] })));
  const weekdays = $derived(WEEKDAYS.map((value) => ({ value, label: words.days[value] })));
  const monthDays = Array.from({ length: LAST_DAY }, (_, index) => ({
    value: index + 1,
    label: String(index + 1),
  }));
  const hours = Array.from({ length: 24 }, (_, value) => ({ value, label: String(value) }));
  const minutes = $derived(minutesWith(when.minute).map((value) => ({ value, label: minuteText(value) })));

  function setKind(next: ScheduleKind): void {
    if (next === kind) return;
    if (next === "off") void without.removeSchedule();
    else void without.setSchedule(withKind(next, when));
  }

  function setWhen(change: Partial<WhenView>): void {
    void without.setSchedule({ type: "moment", when: { ...when, ...change } });
  }
</script>

{#if view !== null}
  <section class="flex max-w-3xl flex-col gap-1">
    {#if view.state === "on" && start === null}
      <div class="flex flex-wrap items-center gap-x-3">
        <p>{words.unknown}</p>
        <Button kind="quiet" disabled={without.action.busy} onclick={() => void without.removeSchedule()}>
          {words.remove}
        </Button>
      </div>
    {:else}
      <div class="flex flex-wrap items-center gap-x-1.5 gap-y-1 text-[0.9375rem] leading-[1.375rem]">
        <Select
          label={words.label}
          showLabel={false}
          inline
          value={kind}
          options={kinds}
          onchange={setKind}
          {disabled}
        />
        {#if when.days.type === "week" && kind === "week"}
          <span>{words.on}</span>
          <Select
            label={words.day}
            showLabel={false}
            inline
            value={when.days.day}
            options={weekdays}
            onchange={(day: WeekdayView) => setWhen({ days: { type: "week", day } })}
            {disabled}
          />
        {:else if when.days.type === "month" && kind === "month"}
          <span>{words.onDay}</span>
          <Select
            label={words.dayOfMonth}
            showLabel={false}
            inline
            value={when.days.day}
            options={monthDays}
            onchange={(day: number) => setWhen({ days: { type: "month", day } })}
            {disabled}
          />
        {/if}
        {#if kind === "every" || kind === "week" || kind === "month"}
          <span>{words.at}</span>
          <span class="flex items-center">
            <Select
              label={words.hour}
              showLabel={false}
              inline
              value={when.hour}
              options={hours}
              onchange={(hour: number) => setWhen({ hour })}
              {disabled}
            />
            <span aria-hidden="true">:</span>
            <Select
              label={words.minute}
              showLabel={false}
              inline
              value={when.minute}
              options={minutes}
              onchange={(minute: number) => setWhen({ minute })}
              {disabled}
            />
          </span>
        {/if}
        <span>{words.does}</span>
        <strong class="font-semibold break-all">{database}</strong>
      </div>
    {/if}
    {#if view.problem !== null}
      <p class="text-problem" role="alert">{view.problem}</p>
    {:else if view.state === "lost" && start !== null}
      <div class="flex flex-wrap items-center gap-x-3">
        <p class="text-problem">{words.lost}</p>
        <Button kind="quiet" disabled={without.action.busy} onclick={() => void without.setSchedule(start)}>
          {words.again}
        </Button>
      </div>
    {:else if view.state === "unavailable"}
      <p class="text-text-2">{words.unavailable}</p>
    {:else if view.state === "on" && view.next !== null}
      <p class="text-text-2">{words.next(preferences.moment(view.next))}</p>
    {:else if view.state === "on" && kind === "newFile"}
      <p class="text-text-2">{words.watching}</p>
    {/if}
  </section>
{/if}
