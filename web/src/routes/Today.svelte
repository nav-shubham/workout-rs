<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../lib/api';
  import UPlotChart from '../lib/UPlotChart.svelte';
  import {
    DAY_NAMES,
    DAY_SHORT,
    SECTIONS,
    formatLastPerf,
    formatShortDate,
    unitShort,
    type TodayResponse,
    type WeekPlanItem,
    type WorkoutTemplate,
  } from '../lib/types';

  interface Props {
    onNavigate: (path: string) => void;
    onToast: (msg: string, kind?: 'ok' | 'err') => void;
  }

  let { onNavigate, onToast }: Props = $props();

  let data = $state<TodayResponse | null>(null);
  let templates = $state<WorkoutTemplate[]>([]);
  let loading = $state(true);
  let starting = $state(false);
  let error = $state('');

  // Quick bodyweight modal
  let showBwModal = $state(false);
  let bwDate = $state('');
  let bwWeight = $state('');
  let bwNotes = $state('');
  let bwSaving = $state(false);

  async function load() {
    loading = true;
    error = '';
    try {
      const [todayRes, tplRes] = await Promise.all([api.getToday(), api.listTemplates()]);
      data = todayRes;
      templates = tplRes;
      bwDate = todayRes.today;
    } catch (e) {
      error = e instanceof Error ? e.message : 'Failed to load today view';
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void load();
  });

  function itemsForSection(sectionKey: string): WeekPlanItem[] {
    if (!data?.planned_day) return [];
    return data.planned_day.items.filter((i) => i.section === sectionKey);
  }

  async function handleStart(opts: { template_id?: number; freestyle?: boolean; title?: string }) {
    if (starting) return;
    starting = true;
    try {
      const sess = await api.startSession({
        session_date: data?.today,
        ...opts,
      });
      onNavigate(`/session/${sess.id}`);
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to start session', 'err');
    } finally {
      starting = false;
    }
  }

  async function saveBodyweight(ev: Event) {
    ev.preventDefault();
    const kg = parseFloat(bwWeight);
    if (!Number.isFinite(kg) || kg <= 0) {
      onToast('Enter a valid bodyweight in kg', 'err');
      return;
    }
    bwSaving = true;
    try {
      await api.upsertBodyweight({ log_date: bwDate, weight_kg: kg, notes: bwNotes.trim() });
      showBwModal = false;
      bwWeight = '';
      bwNotes = '';
      onToast(`Saved bodyweight: ${kg} kg`);
      await load();
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to save bodyweight', 'err');
    } finally {
      bwSaving = false;
    }
  }
</script>

{#if loading}
  <div class="py-16 text-center text-slate-400 text-sm">Loading today's plan…</div>
{:else if error}
  <div class="panel p-6 text-center">
    <p class="text-rose-300 mb-3">{error}</p>
    <button
      type="button"
      onclick={load}
      class="px-4 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 text-sm"
    >
      Retry
    </button>
  </div>
{:else if data}
  <!-- Stats Strip -->
  <div class="grid grid-cols-4 gap-3 mb-5">
    <div class="panel px-4 py-3">
      <div class="text-xs uppercase tracking-wider text-slate-400">Streak</div>
      <div class="text-2xl font-bold text-amber-300 mt-0.5 tabular-nums">
        {data.streak} <span class="text-xs font-normal text-slate-400">days</span>
      </div>
    </div>
    <div class="panel px-4 py-3">
      <div class="text-xs uppercase tracking-wider text-slate-400">Workouts</div>
      <div class="text-2xl font-bold text-slate-100 mt-0.5 tabular-nums">
        {data.total_completed_workouts}
      </div>
    </div>
    <div class="panel px-4 py-3 flex items-center justify-between gap-2">
      <div>
        <div class="text-xs uppercase tracking-wider text-slate-400">Bodyweight</div>
        <div class="text-2xl font-bold text-sky-300 mt-0.5 tabular-nums">
          {#if data.latest_bodyweight}
            {data.latest_bodyweight.weight_kg}
            <span class="text-xs font-normal text-slate-400">kg</span>
          {:else}
            —
          {/if}
        </div>
        {#if data.bodyweight_diff !== null}
          <div class="text-xs text-slate-400">
            {data.bodyweight_diff > 0 ? '+' : ''}{data.bodyweight_diff} kg vs prev
          </div>
        {/if}
      </div>
      <button
        type="button"
        onclick={() => {
          bwDate = data!.today;
          bwWeight = data!.latest_bodyweight ? String(data!.latest_bodyweight.weight_kg) : '';
          showBwModal = true;
        }}
        class="px-2.5 py-1 text-xs rounded-md bg-sky-500/15 hover:bg-sky-500/25 text-sky-300 border border-sky-500/30"
      >
        + Log
      </button>
    </div>
    <div class="panel px-4 py-3">
      <div class="text-xs uppercase tracking-wider text-slate-400">
        {DAY_NAMES[data.day_of_week]}
      </div>
      <div class="text-base font-semibold text-emerald-300 mt-1 truncate">
        {data.planned_day?.items.length
          ? data.planned_day.label || 'Planned Workout'
          : 'Rest Day'}
      </div>
      <div class="text-xs text-slate-500">{formatShortDate(data.today)}</div>
    </div>
  </div>

  <!-- Mon-Sun Strip -->
  <div class="panel p-2.5 mb-5">
    <div class="grid grid-cols-7 gap-2">
      {#each data.week_days as day (day.day_of_week)}
        <button
          type="button"
          onclick={() => onNavigate('/planner')}
          class="text-left px-3 py-2 rounded-lg border transition-colors {day.is_today
            ? 'bg-emerald-500/12 border-emerald-500/50 text-emerald-100'
            : 'bg-[#161c28] border-[#252e40] hover:border-slate-500 text-slate-300'}"
        >
          <div class="flex items-center justify-between text-xs">
            <span class="font-semibold {day.is_today ? 'text-emerald-300' : 'text-slate-400'}">
              {DAY_SHORT[day.day_of_week]}
            </span>
            {#if day.completed}
              <span class="w-2 h-2 rounded-full bg-emerald-400" title="Completed"></span>
            {:else if day.has_items}
              <span class="w-2 h-2 rounded-full bg-slate-600" title="Planned"></span>
            {/if}
          </div>
          <div class="text-xs truncate mt-1 {day.has_items ? 'text-slate-200' : 'text-slate-500'}">
            {day.has_items ? day.label || 'Workout' : 'Rest'}
          </div>
        </button>
      {/each}
    </div>
  </div>

  <!-- Unfinished Session Banner -->
  {#if data.active_session}
    <div
      class="mb-5 rounded-xl border border-amber-500/40 bg-amber-500/10 px-4 py-3 flex items-center justify-between gap-4"
    >
      <div class="flex items-center gap-3 min-w-0">
        <span class="w-2.5 h-2.5 rounded-full bg-amber-400 animate-pulse shrink-0"></span>
        <div class="min-w-0">
          <div class="font-semibold text-amber-200 text-sm">
            Unfinished session: {data.active_session.title}
          </div>
          <div class="text-xs text-amber-200/70">
            Started {data.active_session.started_at.slice(11, 16)} · Auto-saved after every set
          </div>
        </div>
      </div>
      <button
        type="button"
        onclick={() => onNavigate(`/session/${data!.active_session!.id}`)}
        class="px-4 py-1.5 rounded-lg bg-amber-400 hover:bg-amber-300 text-slate-950 font-semibold text-sm shrink-0"
      >
        Resume Session →
      </button>
    </div>
  {:else if data.unfinished_sessions.length > 0}
    {@const latestOpen = data.unfinished_sessions[0]}
    <div
      class="mb-5 rounded-xl border border-slate-700 bg-slate-800/50 px-4 py-2.5 flex items-center justify-between gap-4"
    >
      <div class="text-sm text-slate-300">
        Unfinished session from <span class="font-medium text-slate-100">{formatShortDate(latestOpen.session_date)}</span>:
        <span class="text-slate-100">{latestOpen.title}</span> ({latestOpen.set_count} sets logged)
      </div>
      <button
        type="button"
        onclick={() => onNavigate(`/session/${latestOpen.id}`)}
        class="px-3 py-1 rounded-md bg-slate-700 hover:bg-slate-600 text-xs font-medium text-slate-100"
      >
        Resume
      </button>
    </div>
  {/if}

  <!-- Main Content Grid -->
  <div class="grid grid-cols-12 gap-5 items-start">
    <div class="col-span-8">
      {#if data.planned_day && data.planned_day.items.length > 0}
        <div class="panel overflow-hidden">
          <div class="px-5 py-4 border-b border-[#252e40] flex items-center justify-between gap-4">
            <div>
              <div class="flex items-center gap-2">
                <span class="text-[11px] uppercase tracking-wider px-2 py-0.5 rounded-full bg-emerald-500/15 text-emerald-300 border border-emerald-500/30 font-semibold">
                  Today's Workout
                </span>
                <h1 class="text-xl font-bold text-slate-100">
                  {data.planned_day.label || 'Planned Session'}
                </h1>
              </div>
              <p class="text-xs text-slate-400 mt-1">
                {data.planned_day.items.length} exercises across Warmup, Main & Finisher · Targets pre-filled
              </p>
            </div>

            <div class="flex items-center gap-2 shrink-0">
              {#if data.active_session}
                <button
                  type="button"
                  onclick={() => onNavigate(`/session/${data!.active_session!.id}`)}
                  class="px-4 py-2 rounded-lg bg-amber-400 hover:bg-amber-300 text-slate-950 font-semibold text-sm"
                >
                  Resume Workout
                </button>
              {:else}
                <button
                  type="button"
                  disabled={starting}
                  onclick={() => handleStart({})}
                  class="px-4 py-2 rounded-lg bg-emerald-500 hover:bg-emerald-400 disabled:opacity-60 text-slate-950 font-semibold text-sm"
                >
                  {starting ? 'Starting…' : data.completed_today ? 'Log Another Session' : 'Start Workout →'}
                </button>
              {/if}
            </div>
          </div>

          <div class="p-4 space-y-4">
            {#each SECTIONS as sec (sec.key)}
              {@const items = itemsForSection(sec.key)}
              {#if items.length > 0}
                <div class="rounded-lg border border-[#252e40] border-l-4 {sec.accent} bg-[#141a25] overflow-hidden">
                  <div class="px-3.5 py-2 border-b border-[#252e40]/70 flex items-center justify-between">
                    <span class="text-xs font-semibold uppercase tracking-wider px-2 py-0.5 rounded border {sec.badge}">
                      {sec.label}
                    </span>
                    <span class="text-xs text-slate-500">{items.length} items</span>
                  </div>
                  <table class="w-full text-sm">
                    <thead>
                      <tr class="text-[11px] uppercase tracking-wider text-slate-500 border-b border-[#252e40]/50">
                        <th class="text-left py-1.5 pl-3.5 font-medium">Exercise</th>
                        <th class="text-left py-1.5 px-2 font-medium w-36">Target</th>
                        <th class="text-left py-1.5 px-2 font-medium w-20">Rest</th>
                        <th class="text-left py-1.5 pr-3.5 font-medium">Last Performance</th>
                      </tr>
                    </thead>
                    <tbody>
                      {#each items as item (item.id)}
                        <tr class="border-b border-[#252e40]/40 last:border-b-0">
                          <td class="py-2 pl-3.5">
                            <div class="font-medium text-slate-100">{item.exercise_name}</div>
                            {#if item.exercise_notes}
                              <div class="text-xs text-slate-500 truncate max-w-[260px]">{item.exercise_notes}</div>
                            {/if}
                          </td>
                          <td class="py-2 px-2 font-mono text-xs text-emerald-300">
                            {item.target_sets} × {item.target_value} {unitShort(item.exercise_type)}
                            {#if item.added_weight > 0}
                              <span class="text-sky-300 ml-1">+{item.added_weight}kg</span>
                            {/if}
                          </td>
                          <td class="py-2 px-2 font-mono text-xs text-slate-400">
                            {item.rest_seconds}s
                          </td>
                          <td class="py-2 pr-3.5 text-xs text-slate-300">
                            {#if item.last_actual}
                              <span class="text-slate-100">{formatLastPerf(item.last_actual, item.exercise_type)}</span>
                              <span class="text-slate-500 ml-1.5">({formatShortDate(item.last_actual.session_date)})</span>
                            {:else}
                              <span class="text-slate-500 italic">First time</span>
                            {/if}
                          </td>
                        </tr>
                      {/each}
                    </tbody>
                  </table>
                </div>
              {/if}
            {/each}
          </div>
        </div>
      {:else}
        <div class="panel p-10 text-center">
          <div class="text-lg font-semibold text-slate-100 mb-1">Rest & Recovery Day</div>
          <p class="text-sm text-slate-400 mb-6">
            Nothing scheduled for {DAY_NAMES[data.day_of_week]}. You can start a freestyle session, pick a template, or edit the week in Planner.
          </p>
          <div class="flex items-center justify-center gap-3 flex-wrap">
            <button
              type="button"
              disabled={starting}
              onclick={() => handleStart({ freestyle: true })}
              class="px-4 py-2 rounded-lg bg-slate-800 hover:bg-slate-700 border border-slate-600 text-sm font-medium"
            >
              Start Freestyle
            </button>
            <button
              type="button"
              onclick={() => onNavigate('/planner')}
              class="px-4 py-2 rounded-lg bg-emerald-500 hover:bg-emerald-400 text-slate-950 font-semibold text-sm"
            >
              Open Week Planner
            </button>
          </div>
        </div>
      {/if}
    </div>

    <!-- Right Sidebar -->
    <div class="col-span-4 space-y-4">
      <!-- Quick Start Templates -->
      <div class="panel p-4">
        <div class="flex items-center justify-between mb-3">
          <h2 class="text-sm font-semibold text-slate-200">Quick Start</h2>
          <button
            type="button"
            disabled={starting}
            onclick={() => handleStart({ freestyle: true })}
            class="text-xs text-slate-400 hover:text-emerald-300"
          >
            + Freestyle
          </button>
        </div>
        {#if templates.length > 0}
          <div class="space-y-2">
            {#each templates as t (t.id)}
              <button
                type="button"
                disabled={starting}
                onclick={() => handleStart({ template_id: t.id })}
                class="w-full text-left px-3 py-2 rounded-lg bg-[#161c28] hover:bg-[#1e2636] border border-[#252e40] flex items-center justify-between gap-2 transition-colors"
              >
                <div class="min-w-0">
                  <div class="text-sm font-medium text-slate-100 truncate">{t.name}</div>
                  <div class="text-xs text-slate-500">{t.items.length} movements</div>
                </div>
                <span class="text-xs text-emerald-400 font-medium shrink-0">Start →</span>
              </button>
            {/each}
          </div>
        {:else}
          <p class="text-xs text-slate-500">No templates yet. Create one in Planner.</p>
        {/if}
      </div>

      <!-- Bodyweight Sparkline -->
      <div class="panel p-4">
        <div class="flex items-center justify-between mb-2">
          <h2 class="text-sm font-semibold text-slate-200">Bodyweight Trend</h2>
          <button
            type="button"
            onclick={() => onNavigate('/progress')}
            class="text-xs text-slate-400 hover:text-sky-300"
          >
            Full chart →
          </button>
        </div>
        {#if data.recent_bodyweights.length >= 2}
          <UPlotChart
            labels={data.recent_bodyweights.map((b) => b.log_date)}
            series={[
              {
                label: 'kg',
                values: data.recent_bodyweights.map((b) => b.weight_kg),
                stroke: '#38bdf8',
                fill: 'rgba(56, 189, 248, 0.14)',
              },
            ]}
            height={120}
            compact={true}
          />
        {:else if data.recent_bodyweights.length === 1}
          <div class="text-xs text-slate-400 py-3">
            Latest: <strong class="text-sky-300">{data.recent_bodyweights[0].weight_kg} kg</strong>
            ({formatShortDate(data.recent_bodyweights[0].log_date)}). Log another entry to see trend.
          </div>
        {:else}
          <div class="text-xs text-slate-500 py-3">No bodyweight entries logged yet.</div>
        {/if}
      </div>
    </div>
  </div>
{/if}

{#if showBwModal}
  <div class="fixed inset-0 z-50 bg-black/70 flex items-center justify-center p-4">
    <form
      onsubmit={saveBodyweight}
      class="panel w-full max-w-sm p-5 space-y-4 shadow-2xl"
    >
      <div class="flex items-center justify-between">
        <h3 class="text-base font-semibold text-slate-100">Log Bodyweight</h3>
        <button
          type="button"
          onclick={() => (showBwModal = false)}
          class="text-slate-400 hover:text-slate-200 text-lg leading-none"
        >
          ×
        </button>
      </div>
      <div>
        <label class="block text-xs text-slate-400 mb-1" for="bw-date">Date</label>
        <input
          id="bw-date"
          type="date"
          bind:value={bwDate}
          required
          class="w-full px-3 py-2 rounded-lg bg-[#0d111a] border border-[#2c374c] text-sm"
        />
      </div>
      <div>
        <label class="block text-xs text-slate-400 mb-1" for="bw-weight">Weight (kg)</label>
        <input
          id="bw-weight"
          type="number"
          step="0.1"
          min="1"
          bind:value={bwWeight}
          required
          class="w-full px-3 py-2 rounded-lg bg-[#0d111a] border border-[#2c374c] text-lg font-mono text-sky-300"
        />
      </div>
      <div>
        <label class="block text-xs text-slate-400 mb-1" for="bw-notes">Note (optional)</label>
        <input
          id="bw-notes"
          type="text"
          bind:value={bwNotes}
          placeholder="Fasted, morning…"
          class="w-full px-3 py-2 rounded-lg bg-[#0d111a] border border-[#2c374c] text-sm"
        />
      </div>
      <div class="flex justify-end gap-2 pt-1">
        <button
          type="button"
          onclick={() => (showBwModal = false)}
          class="px-3 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 text-sm"
        >
          Cancel
        </button>
        <button
          type="submit"
          disabled={bwSaving}
          class="px-4 py-1.5 rounded-lg bg-emerald-500 hover:bg-emerald-400 text-slate-950 font-semibold text-sm"
        >
          {bwSaving ? 'Saving…' : 'Save'}
        </button>
      </div>
    </form>
  </div>
{/if}
