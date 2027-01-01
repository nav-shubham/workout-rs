<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../lib/api';
  import UPlotChart from '../lib/UPlotChart.svelte';
  import {
    formatShortDate,
    type BodyweightLog,
    type Exercise,
    type ExerciseProgressResponse,
    type WeeklySessionCount,
  } from '../lib/types';

  interface Props {
    onToast: (msg: string, kind?: 'ok' | 'err') => void;
  }

  let { onToast }: Props = $props();

  let exercises = $state<Exercise[]>([]);
  let selectedExId = $state(0);
  let selectedSection = $state('main');
  let progress = $state<ExerciseProgressResponse | null>(null);
  let weekly = $state<WeeklySessionCount[]>([]);
  let bodyweights = $state<BodyweightLog[]>([]);
  let loading = $state(true);

  // Bodyweight form
  let bwDate = $state(new Date().toISOString().slice(0, 10));
  let bwWeight = $state('');
  let bwNotes = $state('');

  async function loadInitial() {
    loading = true;
    try {
      const [exList, weeklyRes, bwRes] = await Promise.all([
        api.listExercises(),
        api.getWeeklyProgress(),
        api.listBodyweight(),
      ]);
      exercises = exList;
      weekly = weeklyRes;
      bodyweights = bwRes;
      if (exList.length > 0) {
        selectedExId = exList[0].id;
        progress = await api.getExerciseProgress(selectedExId, selectedSection);
      }
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to load progress', 'err');
    } finally {
      loading = false;
    }
  }

  async function loadExerciseChart() {
    if (!selectedExId) return;
    try {
      progress = await api.getExerciseProgress(selectedExId, selectedSection);
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to load chart', 'err');
    }
  }

  onMount(() => {
    void loadInitial();
  });

  async function saveBw(ev: Event) {
    ev.preventDefault();
    const kg = parseFloat(bwWeight);
    if (!Number.isFinite(kg) || kg <= 0) {
      onToast('Enter a valid bodyweight', 'err');
      return;
    }
    try {
      await api.upsertBodyweight({ log_date: bwDate, weight_kg: kg, notes: bwNotes.trim() });
      bodyweights = await api.listBodyweight();
      bwWeight = '';
      bwNotes = '';
      onToast(`Saved ${kg} kg`);
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to save bodyweight', 'err');
    }
  }

  async function removeBw(id: number) {
    if (!confirm('Delete this bodyweight entry?')) return;
    try {
      await api.deleteBodyweight(id);
      bodyweights = await api.listBodyweight();
      onToast('Bodyweight entry deleted');
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to delete entry', 'err');
    }
  }

  let bwAsc = $derived([...bodyweights].reverse());
  let latestPoint = $derived(
    progress && progress.points.length > 0 ? progress.points[progress.points.length - 1] : null,
  );
  let hasAddedWeight = $derived(
    (progress?.points.some((p) => p.max_added_weight > 0) ?? false),
  );
</script>

<div class="mb-5">
  <h1 class="text-2xl font-bold text-slate-100">Progress</h1>
  <p class="text-xs text-slate-400 mt-0.5">
    Per-exercise best set, total volume, added weight, weekly consistency, and bodyweight trend.
  </p>
</div>

{#if loading}
  <div class="py-12 text-center text-slate-400 text-sm">Loading analytics…</div>
{:else}
  <!-- Exercise Selector -->
  <div class="panel p-4 mb-5 flex items-end gap-3 flex-wrap">
    <div class="flex-1 min-w-[240px]">
      <label class="block text-xs text-slate-400 mb-1" for="prog-ex">Exercise</label>
      <select
        id="prog-ex"
        bind:value={selectedExId}
        onchange={loadExerciseChart}
        class="w-full px-3 py-2 rounded-lg bg-[#0d111a] border border-[#2c374c] text-sm"
      >
        {#each exercises as ex (ex.id)}
          <option value={ex.id}>
            {ex.name} ({ex.exercise_type === 'time' ? 'hold' : 'reps'}{ex.muscle_group ? ` · ${ex.muscle_group}` : ''})
          </option>
        {/each}
      </select>
    </div>

    <div class="w-48">
      <label class="block text-xs text-slate-400 mb-1" for="prog-sec">Section Filter</label>
      <select
        id="prog-sec"
        bind:value={selectedSection}
        onchange={loadExerciseChart}
        class="w-full px-3 py-2 rounded-lg bg-[#0d111a] border border-[#2c374c] text-sm"
      >
        <option value="all">All Sections</option>
        <option value="main">Main Only</option>
        <option value="warmup">Warmup Only</option>
        <option value="finisher">Finisher Only</option>
      </select>
    </div>
  </div>

  <!-- KPI Cards -->
  {#if progress}
    <div class="grid grid-cols-4 gap-3 mb-5">
      <div class="panel px-4 py-3">
        <div class="text-xs uppercase tracking-wider text-slate-400">All-Time Best Set</div>
        <div class="text-2xl font-bold text-emerald-300 mt-0.5 font-mono">
          {progress.all_time_pr ?? '—'}
          <span class="text-xs font-normal text-slate-400">{progress.unit}</span>
        </div>
      </div>
      <div class="panel px-4 py-3">
        <div class="text-xs uppercase tracking-wider text-slate-400">Latest Best Set</div>
        <div class="text-2xl font-bold text-amber-300 mt-0.5 font-mono">
          {latestPoint ? latestPoint.best_value : '—'}
          <span class="text-xs font-normal text-slate-400">{latestPoint ? formatShortDate(latestPoint.session_date) : ''}</span>
        </div>
      </div>
      <div class="panel px-4 py-3">
        <div class="text-xs uppercase tracking-wider text-slate-400">Max Added Weight</div>
        <div class="text-2xl font-bold text-sky-300 mt-0.5 font-mono">
          {progress.max_added_weight_pr && progress.max_added_weight_pr > 0
            ? `+${progress.max_added_weight_pr}`
            : '0'}
          <span class="text-xs font-normal text-slate-400">kg</span>
        </div>
      </div>
      <div class="panel px-4 py-3">
        <div class="text-xs uppercase tracking-wider text-slate-400">Sessions</div>
        <div class="text-2xl font-bold text-slate-100 mt-0.5 font-mono">{progress.points.length}</div>
      </div>
    </div>

    <!-- Exercise Charts -->
    <div class="grid grid-cols-2 gap-4 mb-5">
      <div class="panel p-4">
        <h2 class="text-sm font-semibold text-slate-200 mb-3">
          Best Set ({progress.unit})
        </h2>
        {#if progress.points.length > 0}
          <UPlotChart
            labels={progress.points.map((p) => p.session_date)}
            series={[
              {
                label: `Best (${progress.unit})`,
                values: progress.points.map((p) => p.best_value),
                stroke: '#10b981',
                fill: 'rgba(16, 185, 129, 0.14)',
              },
              {
                label: 'Avg',
                values: progress.points.map((p) => p.avg_value),
                stroke: '#60a5fa',
                dash: [5, 5],
                width: 1.5,
              },
            ]}
            height={230}
            yLabel={progress.unit}
          />
        {:else}
          <p class="text-xs text-slate-500 py-10 text-center">No completed sessions for this filter yet.</p>
        {/if}
      </div>

      <div class="panel p-4">
        <h2 class="text-sm font-semibold text-slate-200 mb-3">
          {progress.exercise.exercise_type === 'time' ? 'Total Hold Time (s)' : 'Total Reps'}
        </h2>
        {#if progress.points.length > 0}
          <UPlotChart
            labels={progress.points.map((p) => p.session_date)}
            series={[
              {
                label: `Total (${progress.unit})`,
                values: progress.points.map((p) => p.total_value),
                stroke: '#f59e0b',
                fill: 'rgba(245, 158, 11, 0.14)',
              },
            ]}
            height={230}
            yLabel={progress.unit}
          />
        {:else}
          <p class="text-xs text-slate-500 py-10 text-center">No completed sessions for this filter yet.</p>
        {/if}
      </div>
    </div>

    {#if hasAddedWeight}
      <div class="panel p-4 mb-5">
        <h2 class="text-sm font-semibold text-slate-200 mb-3">Added Weight (kg)</h2>
        <UPlotChart
          labels={progress.points.map((p) => p.session_date)}
          series={[
            {
              label: 'Max +kg',
              values: progress.points.map((p) => p.max_added_weight),
              stroke: '#38bdf8',
              fill: 'rgba(56, 189, 248, 0.14)',
            },
          ]}
          height={190}
          yLabel="kg"
        />
      </div>
    {/if}

    {#if progress.points.length > 0}
      <div class="panel overflow-hidden mb-5">
        <table class="w-full text-xs">
          <thead>
            <tr class="text-[10px] uppercase tracking-wider text-slate-500 border-b border-[#252e40]">
              <th class="text-left py-2 pl-4 font-medium">Date</th>
              <th class="text-left py-2 px-2 font-medium">Best</th>
              <th class="text-left py-2 px-2 font-medium">Total</th>
              <th class="text-left py-2 px-2 font-medium">+kg</th>
              <th class="text-left py-2 pr-4 font-medium">Sets</th>
            </tr>
          </thead>
          <tbody>
            {#each [...progress.points].reverse() as pt (pt.session_id)}
              <tr class="border-b border-[#252e40]/40 last:border-b-0">
                <td class="py-2 pl-4 font-mono text-slate-300">{pt.session_date}</td>
                <td class="py-2 px-2 font-mono text-emerald-300">{pt.best_value}</td>
                <td class="py-2 px-2 font-mono text-amber-300">{pt.total_value}</td>
                <td class="py-2 px-2 font-mono text-sky-300">{pt.max_added_weight > 0 ? `+${pt.max_added_weight}` : '—'}</td>
                <td class="py-2 pr-4 text-slate-400">{pt.sets_summary}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  {/if}

  <!-- Weekly Sessions + Bodyweight -->
  <div class="grid grid-cols-12 gap-4 items-start">
    <div class="col-span-6 panel p-4">
      <h2 class="text-sm font-semibold text-slate-200 mb-3">Sessions per Week</h2>
      {#if weekly.length > 0}
        <UPlotChart
          labels={weekly.map((w) => w.week_start)}
          series={[
            {
              label: 'Sessions',
              values: weekly.map((w) => w.completed_sessions),
              stroke: '#10b981',
              fill: 'rgba(16, 185, 129, 0.55)',
              bars: true,
            },
          ]}
          height={220}
          yLabel="sessions"
        />
      {:else}
        <p class="text-xs text-slate-500 py-10 text-center">Complete workouts to track weekly consistency.</p>
      {/if}
    </div>

    <div class="col-span-6 panel p-4 space-y-3">
      <h2 class="text-sm font-semibold text-slate-200">Bodyweight Trend</h2>
      {#if bwAsc.length > 0}
        <UPlotChart
          labels={bwAsc.map((b) => b.log_date)}
          series={[
            {
              label: 'kg',
              values: bwAsc.map((b) => b.weight_kg),
              stroke: '#38bdf8',
              fill: 'rgba(56, 189, 248, 0.14)',
            },
          ]}
          height={180}
          yLabel="kg"
        />
      {:else}
        <p class="text-xs text-slate-500 py-6 text-center">No bodyweight entries yet.</p>
      {/if}

      <form onsubmit={saveBw} class="grid grid-cols-[120px_90px_1fr_72px] gap-2 pt-2 border-t border-[#252e40]">
        <input type="date" bind:value={bwDate} required class="px-2 py-1.5 rounded bg-[#0d111a] border border-[#2c374c] text-xs" />
        <input type="number" step="0.1" min="1" bind:value={bwWeight} placeholder="kg" required class="px-2 py-1.5 rounded bg-[#0d111a] border border-[#2c374c] text-xs font-mono" />
        <input type="text" bind:value={bwNotes} placeholder="Note" class="px-2 py-1.5 rounded bg-[#0d111a] border border-[#2c374c] text-xs" />
        <button type="submit" class="px-2 py-1.5 rounded bg-emerald-500 hover:bg-emerald-400 text-slate-950 font-semibold text-xs">Save</button>
      </form>

      {#if bodyweights.length > 0}
        <div class="max-h-40 overflow-y-auto border-t border-[#252e40]/60 pt-2 space-y-1">
          {#each bodyweights as b (b.id)}
            <div class="flex items-center justify-between text-xs px-1 py-0.5">
              <div class="flex items-center gap-3">
                <span class="font-mono text-slate-400">{b.log_date}</span>
                <span class="font-mono font-semibold text-sky-300">{b.weight_kg} kg</span>
                {#if b.notes}<span class="text-slate-500">{b.notes}</span>{/if}
              </div>
              <button type="button" onclick={() => removeBw(b.id)} class="text-slate-500 hover:text-rose-400">×</button>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  </div>
{/if}
