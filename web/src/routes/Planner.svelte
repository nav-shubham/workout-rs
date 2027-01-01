<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../lib/api';
  import {
    DAY_NAMES,
    DAY_SHORT,
    SECTIONS,
    formatLastPerf,
    formatShortDate,
    unitShort,
    type ActualPerformance,
    type Exercise,
    type ExerciseType,
    type PlanItemInput,
    type SectionKey,
    type WeekPlan,
    type WorkoutTemplate,
  } from '../lib/types';

  interface Props {
    onNavigate: (path: string) => void;
    onToast: (msg: string, kind?: 'ok' | 'err') => void;
  }

  let { onNavigate, onToast }: Props = $props();

  type Tab = 'week' | 'templates' | 'exercises';
  let activeTab = $state<Tab>('week');

  // Shared catalogs
  let exercises = $state<Exercise[]>([]);
  let templates = $state<WorkoutTemplate[]>([]);
  let muscleGroups = $state<string[]>([]);

  // --- Week Plan State ---
  function mondayIsoOf(d: Date): string {
    const copy = new Date(d.getFullYear(), d.getMonth(), d.getDate());
    const dow = (copy.getDay() + 6) % 7; // Mon=0..Sun=6
    copy.setDate(copy.getDate() - dow);
    const y = copy.getFullYear();
    const m = String(copy.getMonth() + 1).padStart(2, '0');
    const day = String(copy.getDate()).padStart(2, '0');
    return `${y}-${m}-${day}`;
  }

  function shiftDateIso(iso: string, days: number): string {
    const [y, m, d] = iso.split('-').map(Number);
    const dt = new Date(y, m - 1, d);
    dt.setDate(dt.getDate() + days);
    return `${dt.getFullYear()}-${String(dt.getMonth() + 1).padStart(2, '0')}-${String(dt.getDate()).padStart(2, '0')}`;
  }

  interface EditablePlanItem {
    uid: string;
    exercise_id: number;
    section: SectionKey;
    target_sets: number;
    target_value: number;
    added_weight: number;
    rest_seconds: number;
    last_actual?: ActualPerformance;
  }

  interface EditableDay {
    day_of_week: number;
    date: string;
    label: string;
    source_template_id: number | null;
    items: EditablePlanItem[];
  }

  let weekStart = $state(mondayIsoOf(new Date()));
  let weekNotes = $state('');
  let days = $state<EditableDay[]>([]);
  let selectedDayIdx = $state((new Date().getDay() + 6) % 7);
  let weekLoading = $state(true);
  let weekSaving = $state(false);
  let weekDirty = $state(false);
  let templateToApply = $state<number>(0);

  let uidCounter = 1;
  function nextUid() {
    return `row-${uidCounter++}`;
  }

  function hydrateWeekPlan(wp: WeekPlan) {
    weekStart = wp.week_start;
    weekNotes = wp.notes;
    days = wp.days.map((d) => ({
      day_of_week: d.day_of_week,
      date: d.date,
      label: d.label,
      source_template_id: d.source_template_id,
      items: d.items.map((it) => ({
        uid: nextUid(),
        exercise_id: it.exercise_id,
        section: it.section,
        target_sets: it.target_sets,
        target_value: it.target_value,
        added_weight: it.added_weight,
        rest_seconds: it.rest_seconds,
        last_actual: it.last_actual,
      })),
    }));
    weekDirty = false;
  }

  async function loadAll() {
    weekLoading = true;
    try {
      const [exList, tplList, mgs, wp] = await Promise.all([
        api.listExercises(),
        api.listTemplates(),
        api.listMuscleGroups(),
        api.getWeekPlan(weekStart, true),
      ]);
      exercises = exList;
      templates = tplList;
      muscleGroups = mgs;
      if (tplList.length > 0 && templateToApply === 0) templateToApply = tplList[0].id;
      hydrateWeekPlan(wp);
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to load planner', 'err');
    } finally {
      weekLoading = false;
    }
  }

  async function loadWeek(ws: string) {
    weekLoading = true;
    try {
      const wp = await api.getWeekPlan(ws, true);
      hydrateWeekPlan(wp);
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to load week plan', 'err');
    } finally {
      weekLoading = false;
    }
  }

  onMount(() => {
    void loadAll();
  });

  function exById(id: number): Exercise | undefined {
    return exercises.find((e) => e.id === id);
  }

  function toPlanInputs(items: EditablePlanItem[]): PlanItemInput[] {
    const counts: Record<SectionKey, number> = { warmup: 0, main: 0, finisher: 0 };
    return items.map((it) => ({
      exercise_id: it.exercise_id,
      section: it.section,
      target_sets: Math.max(1, Math.round(it.target_sets)),
      target_value: Math.max(1, Math.round(it.target_value)),
      added_weight: Number(it.added_weight) || 0,
      rest_seconds: Math.max(0, Math.round(it.rest_seconds)),
      order_index: counts[it.section]++,
    }));
  }

  async function saveWeek() {
    weekSaving = true;
    try {
      const updated = await api.saveWeekPlan(weekStart, {
        notes: weekNotes,
        days: days.map((d) => ({
          day_of_week: d.day_of_week,
          label: d.label.trim(),
          source_template_id: d.source_template_id,
          items: toPlanInputs(d.items),
        })),
      });
      hydrateWeekPlan(updated);
      onToast(`Saved week of ${formatShortDate(weekStart)}`);
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to save week plan', 'err');
    } finally {
      weekSaving = false;
    }
  }

  async function handleCopyPrevious() {
    const hasItems = days.some((d) => d.items.length > 0);
    if (hasItems && !confirm('Overwrite this week with the previous week plan?')) {
      return;
    }
    try {
      const copied = await api.copyPreviousWeek(weekStart, { overwrite: true });
      hydrateWeekPlan(copied);
      onToast('Copied previous week plan');
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to copy previous week', 'err');
    }
  }

  async function handleApplyTemplate() {
    if (!templateToApply) return;
    const day = days[selectedDayIdx];
    if (!day) return;
    if (day.items.length > 0 && !confirm(`Replace ${DAY_NAMES[day.day_of_week]}'s items with this template?`)) {
      return;
    }
    try {
      const updated = await api.applyTemplateToDay(weekStart, day.day_of_week, templateToApply);
      hydrateWeekPlan(updated);
      onToast(`Applied template to ${DAY_NAMES[day.day_of_week]}`);
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to apply template', 'err');
    }
  }

  function addItemToDay(section: SectionKey) {
    const day = days[selectedDayIdx];
    if (!day || exercises.length === 0) return;
    day.items = [
      ...day.items,
      {
        uid: nextUid(),
        exercise_id: exercises[0].id,
        section,
        target_sets: section === 'warmup' ? 2 : 3,
        target_value: exercises[0].exercise_type === 'time' ? 30 : 10,
        added_weight: 0,
        rest_seconds: section === 'main' ? 90 : 60,
      },
    ];
    weekDirty = true;
  }

  function removeItemFromDay(uid: string) {
    const day = days[selectedDayIdx];
    if (!day) return;
    day.items = day.items.filter((i) => i.uid !== uid);
    weekDirty = true;
  }

  function moveItemInSection(list: EditablePlanItem[], uid: string, delta: -1 | 1): EditablePlanItem[] {
    const idx = list.findIndex((i) => i.uid === uid);
    if (idx === -1) return list;
    const item = list[idx];
    const sameSecIndices = list
      .map((x, i) => (x.section === item.section ? i : -1))
      .filter((i) => i >= 0);
    const pos = sameSecIndices.indexOf(idx);
    const swapPos = pos + delta;
    if (swapPos < 0 || swapPos >= sameSecIndices.length) return list;
    const targetIdx = sameSecIndices[swapPos];
    const next = [...list];
    [next[idx], next[targetIdx]] = [next[targetIdx], next[idx]];
    return next;
  }

  function moveDayItem(uid: string, delta: -1 | 1) {
    const day = days[selectedDayIdx];
    if (!day) return;
    day.items = moveItemInSection(day.items, uid, delta);
    weekDirty = true;
  }

  // --- Templates State ---
  let editingTplId = $state<number | null>(null);
  let tplName = $state('');
  let tplNotes = $state('');
  let tplItems = $state<EditablePlanItem[]>([]);
  let showTplEditor = $state(false);

  function openNewTemplate() {
    editingTplId = null;
    tplName = '';
    tplNotes = '';
    tplItems = [];
    showTplEditor = true;
  }

  function openEditTemplate(t: WorkoutTemplate) {
    editingTplId = t.id;
    tplName = t.name;
    tplNotes = t.notes;
    tplItems = t.items.map((it) => ({
      uid: nextUid(),
      exercise_id: it.exercise_id,
      section: it.section,
      target_sets: it.target_sets,
      target_value: it.target_value,
      added_weight: it.added_weight,
      rest_seconds: it.rest_seconds,
    }));
    showTplEditor = true;
  }

  function addTplItem(section: SectionKey) {
    if (exercises.length === 0) return;
    tplItems = [
      ...tplItems,
      {
        uid: nextUid(),
        exercise_id: exercises[0].id,
        section,
        target_sets: section === 'warmup' ? 2 : 3,
        target_value: exercises[0].exercise_type === 'time' ? 30 : 10,
        added_weight: 0,
        rest_seconds: section === 'main' ? 90 : 60,
      },
    ];
  }

  async function saveTemplate() {
    if (!tplName.trim()) {
      onToast('Template name is required', 'err');
      return;
    }
    try {
      const payload = {
        name: tplName.trim(),
        notes: tplNotes.trim(),
        items: toPlanInputs(tplItems),
      };
      if (editingTplId !== null) {
        await api.updateTemplate(editingTplId, payload);
        onToast('Template updated');
      } else {
        await api.createTemplate(payload);
        onToast('Template created');
      }
      templates = await api.listTemplates();
      if (templates.length > 0 && templateToApply === 0) templateToApply = templates[0].id;
      showTplEditor = false;
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to save template', 'err');
    }
  }

  async function removeTemplate(t: WorkoutTemplate) {
    if (!confirm(`Delete template "${t.name}"?`)) return;
    try {
      await api.deleteTemplate(t.id);
      templates = await api.listTemplates();
      onToast('Template deleted');
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to delete template', 'err');
    }
  }

  async function startFromTemplate(t: WorkoutTemplate) {
    try {
      const sess = await api.startSession({ template_id: t.id });
      onNavigate(`/session/${sess.id}`);
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to start session', 'err');
    }
  }

  // --- Exercises State ---
  let exSearch = $state('');
  let exFilterType = $state('');
  let exFilterGroup = $state('');
  let showExModal = $state(false);
  let editingExId = $state<number | null>(null);
  let exName = $state('');
  let exType = $state<ExerciseType>('reps');
  let exGroup = $state('');
  let exNotes = $state('');

  let filteredExercises = $derived(
    exercises.filter((e) => {
      if (exSearch.trim() && !e.name.toLowerCase().includes(exSearch.trim().toLowerCase())) {
        return false;
      }
      if (exFilterType && e.exercise_type !== exFilterType) return false;
      if (exFilterGroup && e.muscle_group !== exFilterGroup) return false;
      return true;
    }),
  );

  function openNewExercise() {
    editingExId = null;
    exName = '';
    exType = 'reps';
    exGroup = '';
    exNotes = '';
    showExModal = true;
  }

  function openEditExercise(ex: Exercise) {
    editingExId = ex.id;
    exName = ex.name;
    exType = ex.exercise_type;
    exGroup = ex.muscle_group ?? '';
    exNotes = ex.notes;
    showExModal = true;
  }

  async function saveExercise(ev: Event) {
    ev.preventDefault();
    if (!exName.trim()) {
      onToast('Exercise name is required', 'err');
      return;
    }
    try {
      const payload = {
        name: exName.trim(),
        exercise_type: exType,
        muscle_group: exGroup.trim() || null,
        notes: exNotes.trim(),
      };
      if (editingExId !== null) {
        await api.updateExercise(editingExId, payload);
        onToast('Exercise updated');
      } else {
        await api.createExercise(payload);
        onToast('Exercise created');
      }
      const [exList, mgs] = await Promise.all([api.listExercises(), api.listMuscleGroups()]);
      exercises = exList;
      muscleGroups = mgs;
      showExModal = false;
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to save exercise', 'err');
    }
  }

  async function removeExercise(ex: Exercise) {
    if (!confirm(`Delete exercise "${ex.name}"?`)) return;
    try {
      await api.deleteExercise(ex.id);
      exercises = await api.listExercises();
      onToast('Exercise deleted');
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to delete exercise', 'err');
    }
  }

  let selectedDay = $derived(days[selectedDayIdx]);
</script>

<!-- Header + Sub-tabs -->
<div class="flex items-center justify-between gap-4 mb-5">
  <div>
    <h1 class="text-2xl font-bold text-slate-100">Planner</h1>
    <p class="text-xs text-slate-400 mt-0.5">
      Edit weekly plans, copy previous weeks with actuals, and manage templates & exercises.
    </p>
  </div>

  <div class="flex items-center gap-1 p-1 rounded-lg bg-[#121721] border border-[#252e40]">
    {#each [
      { id: 'week', label: 'Week Plan' },
      { id: 'templates', label: 'Templates' },
      { id: 'exercises', label: 'Exercises' },
    ] as t (t.id)}
      <button
        type="button"
        onclick={() => (activeTab = t.id as Tab)}
        class="px-3.5 py-1.5 rounded-md text-xs font-medium transition-colors {activeTab === t.id
          ? 'bg-emerald-500/20 text-emerald-300'
          : 'text-slate-400 hover:text-slate-100'}"
      >
        {t.label}
      </button>
    {/each}
  </div>
</div>

<!-- ======================= WEEK PLAN TAB ======================= -->
{#if activeTab === 'week'}
  <div class="panel px-4 py-3 mb-4 flex items-center justify-between gap-4 flex-wrap">
    <div class="flex items-center gap-2">
      <button
        type="button"
        onclick={() => loadWeek(shiftDateIso(weekStart, -7))}
        class="px-2.5 py-1.5 rounded-md bg-slate-800 hover:bg-slate-700 text-xs font-medium border border-slate-700"
      >
        ← Prev
      </button>
      <div class="px-3 py-1 font-mono text-sm text-slate-100">
        Week of <strong class="text-emerald-300">{formatShortDate(weekStart)}</strong>
        <span class="text-slate-500 text-xs ml-1">({weekStart})</span>
      </div>
      <button
        type="button"
        onclick={() => loadWeek(shiftDateIso(weekStart, 7))}
        class="px-2.5 py-1.5 rounded-md bg-slate-800 hover:bg-slate-700 text-xs font-medium border border-slate-700"
      >
        Next →
      </button>
      <button
        type="button"
        onclick={() => loadWeek(mondayIsoOf(new Date()))}
        class="px-2.5 py-1.5 rounded-md bg-slate-800/70 hover:bg-slate-700 text-xs text-slate-300 border border-slate-700"
      >
        This Week
      </button>
    </div>

    <div class="flex items-center gap-2">
      <button
        type="button"
        onclick={handleCopyPrevious}
        class="px-3 py-1.5 rounded-lg bg-sky-500/15 hover:bg-sky-500/25 text-sky-300 border border-sky-500/30 text-xs font-medium"
      >
        Copy Previous Week
      </button>
      <button
        type="button"
        disabled={weekSaving}
        onclick={saveWeek}
        class="px-4 py-1.5 rounded-lg text-xs font-semibold transition-colors {weekDirty
          ? 'bg-emerald-500 hover:bg-emerald-400 text-slate-950'
          : 'bg-slate-800 hover:bg-slate-700 text-slate-200 border border-slate-700'}"
      >
        {weekSaving ? 'Saving…' : weekDirty ? 'Save Week *' : 'Saved'}
      </button>
    </div>
  </div>

  {#if weekLoading}
    <div class="py-12 text-center text-slate-400 text-sm">Loading week plan…</div>
  {:else if selectedDay}
    <!-- Day Selector Strip -->
    <div class="grid grid-cols-7 gap-2 mb-4">
      {#each days as d, i (d.day_of_week)}
        <button
          type="button"
          onclick={() => (selectedDayIdx = i)}
          class="text-left px-3 py-2 rounded-lg border transition-colors {selectedDayIdx === i
            ? 'bg-emerald-500/15 border-emerald-500/60'
            : 'bg-[#121721] border-[#252e40] hover:border-slate-500'}"
        >
          <div class="flex items-center justify-between text-xs">
            <span class="font-semibold {selectedDayIdx === i ? 'text-emerald-300' : 'text-slate-300'}">
              {DAY_SHORT[d.day_of_week]}
            </span>
            <span class="text-[11px] text-slate-500">{formatShortDate(d.date)}</span>
          </div>
          <div class="text-xs truncate mt-1 {d.items.length ? 'text-slate-200' : 'text-slate-500'}">
            {d.items.length ? d.label || `${d.items.length} items` : 'Rest'}
          </div>
        </button>
      {/each}
    </div>

    <!-- Selected Day Editor -->
    <div class="panel p-4 space-y-4">
      <div class="flex items-center justify-between gap-4 flex-wrap pb-3 border-b border-[#252e40]">
        <div class="flex items-center gap-3 flex-1 min-w-[260px]">
          <span class="text-sm font-bold text-emerald-300 w-24 shrink-0">
            {DAY_NAMES[selectedDay.day_of_week]}
          </span>
          <input
            type="text"
            bind:value={selectedDay.label}
            oninput={() => (weekDirty = true)}
            placeholder="Day label (e.g. Full Body A — leave blank for Rest)"
            class="flex-1 px-3 py-1.5 rounded-lg bg-[#0d111a] border border-[#2c374c] text-sm"
          />
        </div>

        {#if templates.length > 0}
          <div class="flex items-center gap-2">
            <select
              bind:value={templateToApply}
              class="px-2.5 py-1.5 rounded-lg bg-[#0d111a] border border-[#2c374c] text-xs"
            >
              {#each templates as t (t.id)}
                <option value={t.id}>{t.name}</option>
              {/each}
            </select>
            <button
              type="button"
              onclick={handleApplyTemplate}
              class="px-3 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 border border-slate-700 text-xs font-medium"
            >
              Apply Template
            </button>
          </div>
        {/if}
      </div>

      {#each SECTIONS as sec (sec.key)}
        {@const secItems = selectedDay.items.filter((i) => i.section === sec.key)}
        <div class="rounded-lg border border-[#252e40] border-l-4 {sec.accent} bg-[#141a25] p-3">
          <div class="flex items-center justify-between mb-2.5">
            <span class="text-xs font-semibold uppercase tracking-wider px-2 py-0.5 rounded border {sec.badge}">
              {sec.label}
            </span>
            <button
              type="button"
              onclick={() => addItemToDay(sec.key)}
              class="text-xs text-emerald-400 hover:text-emerald-300 font-medium"
            >
              + Add Exercise
            </button>
          </div>

          {#if secItems.length === 0}
            <p class="text-xs text-slate-500 italic py-1">No exercises in {sec.label}.</p>
          {:else}
            <div class="space-y-1.5">
              <div class="grid grid-cols-[1fr_68px_82px_68px_72px_185px_72px] gap-2 px-1 text-[10px] uppercase tracking-wider text-slate-500">
                <div>Exercise</div>
                <div>Sets</div>
                <div>Target</div>
                <div>+kg</div>
                <div>Rest (s)</div>
                <div>Actuals / Last</div>
                <div class="text-right">Order</div>
              </div>
              {#each secItems as item (item.uid)}
                {@const ex = exById(item.exercise_id)}
                <div class="grid grid-cols-[1fr_68px_82px_68px_72px_185px_72px] gap-2 items-center bg-[#0e131d] border border-[#252e40] rounded-lg px-2 py-1.5">
                  <select
                    bind:value={item.exercise_id}
                    onchange={() => (weekDirty = true)}
                    class="w-full px-2 py-1 rounded bg-[#141a25] border border-[#2c374c] text-xs text-slate-100"
                  >
                    {#each exercises as opt (opt.id)}
                      <option value={opt.id}>{opt.name} ({opt.exercise_type === 'time' ? 's' : 'reps'})</option>
                    {/each}
                  </select>
                  <input
                    type="number"
                    min="1"
                    bind:value={item.target_sets}
                    oninput={() => (weekDirty = true)}
                    class="w-full px-2 py-1 rounded bg-[#141a25] border border-[#2c374c] font-mono text-xs text-center"
                  />
                  <div class="flex items-center gap-1">
                    <input
                      type="number"
                      min="1"
                      bind:value={item.target_value}
                      oninput={() => (weekDirty = true)}
                      class="w-full px-1.5 py-1 rounded bg-[#141a25] border border-[#2c374c] font-mono text-xs text-center"
                    />
                    <span class="text-[10px] text-slate-500 shrink-0">{ex ? unitShort(ex.exercise_type) : ''}</span>
                  </div>
                  <input
                    type="number"
                    step="0.5"
                    bind:value={item.added_weight}
                    oninput={() => (weekDirty = true)}
                    class="w-full px-1.5 py-1 rounded bg-[#141a25] border border-[#2c374c] font-mono text-xs text-center"
                  />
                  <input
                    type="number"
                    min="0"
                    step="15"
                    bind:value={item.rest_seconds}
                    oninput={() => (weekDirty = true)}
                    class="w-full px-1.5 py-1 rounded bg-[#141a25] border border-[#2c374c] font-mono text-xs text-center"
                  />
                  <div class="text-[11px] truncate text-sky-300" title={item.last_actual ? formatLastPerf(item.last_actual, ex?.exercise_type ?? 'reps') : ''}>
                    {#if item.last_actual}
                      {formatLastPerf(item.last_actual, ex?.exercise_type ?? 'reps')}
                      <span class="text-slate-500">({formatShortDate(item.last_actual.session_date)})</span>
                    {:else}
                      <span class="text-slate-600">—</span>
                    {/if}
                  </div>
                  <div class="flex items-center justify-end gap-0.5">
                    <button
                      type="button"
                      onclick={() => moveDayItem(item.uid, -1)}
                      class="px-1.5 py-0.5 text-xs rounded bg-slate-800 hover:bg-slate-700 text-slate-300"
                      title="Move up"
                    >↑</button>
                    <button
                      type="button"
                      onclick={() => moveDayItem(item.uid, 1)}
                      class="px-1.5 py-0.5 text-xs rounded bg-slate-800 hover:bg-slate-700 text-slate-300"
                      title="Move down"
                    >↓</button>
                    <button
                      type="button"
                      onclick={() => removeItemFromDay(item.uid)}
                      class="px-1.5 py-0.5 text-xs rounded text-slate-500 hover:text-rose-400"
                      title="Remove"
                    >×</button>
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {/each}

      <div>
        <label class="block text-xs text-slate-400 mb-1" for="wk-notes">Week notes</label>
        <input
          id="wk-notes"
          type="text"
          bind:value={weekNotes}
          oninput={() => (weekDirty = true)}
          placeholder="Optional focus for this week…"
          class="w-full px-3 py-1.5 rounded-lg bg-[#0d111a] border border-[#2c374c] text-sm"
        />
      </div>
    </div>
  {/if}

<!-- ======================= TEMPLATES TAB ======================= -->
{:else if activeTab === 'templates'}
  <div class="flex items-center justify-between mb-4">
    <p class="text-xs text-slate-400">Reusable routines you can stamp onto any day or start directly.</p>
    <button
      type="button"
      onclick={openNewTemplate}
      class="px-3.5 py-1.5 rounded-lg bg-emerald-500 hover:bg-emerald-400 text-slate-950 font-semibold text-xs"
    >
      + New Template
    </button>
  </div>

  {#if showTplEditor}
    <div class="panel p-4 mb-5 space-y-4">
      <div class="flex items-center justify-between">
        <h2 class="text-base font-semibold text-slate-100">
          {editingTplId !== null ? 'Edit Template' : 'New Template'}
        </h2>
        <button type="button" onclick={() => (showTplEditor = false)} class="text-slate-400 hover:text-slate-200 text-lg leading-none">×</button>
      </div>
      <div class="grid grid-cols-2 gap-3">
        <div>
          <label class="block text-xs text-slate-400 mb-1" for="tpl-name">Name</label>
          <input id="tpl-name" type="text" bind:value={tplName} class="w-full px-3 py-1.5 rounded-lg bg-[#0d111a] border border-[#2c374c] text-sm" />
        </div>
        <div>
          <label class="block text-xs text-slate-400 mb-1" for="tpl-notes">Notes</label>
          <input id="tpl-notes" type="text" bind:value={tplNotes} class="w-full px-3 py-1.5 rounded-lg bg-[#0d111a] border border-[#2c374c] text-sm" />
        </div>
      </div>

      {#each SECTIONS as sec (sec.key)}
        {@const items = tplItems.filter((i) => i.section === sec.key)}
        <div class="rounded-lg border border-[#252e40] border-l-4 {sec.accent} bg-[#141a25] p-3">
          <div class="flex items-center justify-between mb-2">
            <span class="text-xs font-semibold uppercase tracking-wider px-2 py-0.5 rounded border {sec.badge}">
              {sec.label}
            </span>
            <button type="button" onclick={() => addTplItem(sec.key)} class="text-xs text-emerald-400 hover:text-emerald-300">+ Add</button>
          </div>
          <div class="space-y-1.5">
            {#each items as item (item.uid)}
              <div class="grid grid-cols-[1fr_72px_84px_72px_72px_76px] gap-2 items-center">
                <select bind:value={item.exercise_id} class="px-2 py-1 rounded bg-[#0e131d] border border-[#2c374c] text-xs">
                  {#each exercises as opt (opt.id)}
                    <option value={opt.id}>{opt.name}</option>
                  {/each}
                </select>
                <input type="number" min="1" bind:value={item.target_sets} placeholder="Sets" class="px-2 py-1 rounded bg-[#0e131d] border border-[#2c374c] font-mono text-xs text-center" />
                <input type="number" min="1" bind:value={item.target_value} placeholder="Target" class="px-2 py-1 rounded bg-[#0e131d] border border-[#2c374c] font-mono text-xs text-center" />
                <input type="number" step="0.5" bind:value={item.added_weight} placeholder="+kg" class="px-2 py-1 rounded bg-[#0e131d] border border-[#2c374c] font-mono text-xs text-center" />
                <input type="number" min="0" step="15" bind:value={item.rest_seconds} placeholder="Rest" class="px-2 py-1 rounded bg-[#0e131d] border border-[#2c374c] font-mono text-xs text-center" />
                <div class="flex justify-end gap-0.5">
                  <button type="button" onclick={() => (tplItems = moveItemInSection(tplItems, item.uid, -1))} class="px-1.5 py-0.5 text-xs rounded bg-slate-800">↑</button>
                  <button type="button" onclick={() => (tplItems = moveItemInSection(tplItems, item.uid, 1))} class="px-1.5 py-0.5 text-xs rounded bg-slate-800">↓</button>
                  <button type="button" onclick={() => (tplItems = tplItems.filter((x) => x.uid !== item.uid))} class="px-1.5 py-0.5 text-xs text-slate-500 hover:text-rose-400">×</button>
                </div>
              </div>
            {/each}
          </div>
        </div>
      {/each}

      <div class="flex justify-end gap-2">
        <button type="button" onclick={() => (showTplEditor = false)} class="px-3 py-1.5 rounded-lg bg-slate-800 text-xs">Cancel</button>
        <button type="button" onclick={saveTemplate} class="px-4 py-1.5 rounded-lg bg-emerald-500 hover:bg-emerald-400 text-slate-950 font-semibold text-xs">Save Template</button>
      </div>
    </div>
  {/if}

  <div class="grid grid-cols-2 gap-4">
    {#each templates as t (t.id)}
      <div class="panel p-4 flex flex-col gap-3">
        <div class="flex items-start justify-between gap-2">
          <div>
            <h3 class="font-semibold text-slate-100">{t.name}</h3>
            {#if t.notes}
              <p class="text-xs text-slate-400 mt-0.5">{t.notes}</p>
            {/if}
          </div>
          <div class="flex items-center gap-1.5 shrink-0">
            <button type="button" onclick={() => startFromTemplate(t)} class="px-2.5 py-1 rounded bg-emerald-500 hover:bg-emerald-400 text-slate-950 text-xs font-semibold">Start</button>
            <button type="button" onclick={() => openEditTemplate(t)} class="px-2 py-1 rounded bg-slate-800 hover:bg-slate-700 text-xs">Edit</button>
            <button type="button" onclick={() => removeTemplate(t)} class="px-2 py-1 rounded bg-rose-500/15 hover:bg-rose-500/25 text-rose-300 text-xs">Del</button>
          </div>
        </div>

        <div class="space-y-2 text-xs">
          {#each SECTIONS as sec (sec.key)}
            {@const secItems = t.items.filter((i) => i.section === sec.key)}
            {#if secItems.length > 0}
              <div>
                <span class="uppercase tracking-wider text-[10px] font-semibold text-slate-400">{sec.label}</span>
                <div class="mt-1 space-y-0.5">
                  {#each secItems as it (it.id)}
                    <div class="flex justify-between text-slate-300">
                      <span>{it.exercise_name}</span>
                      <span class="font-mono text-slate-400">{it.target_sets}×{it.target_value}{unitShort(it.exercise_type)} · {it.rest_seconds}s</span>
                    </div>
                  {/each}
                </div>
              </div>
            {/if}
          {/each}
        </div>
      </div>
    {/each}
  </div>

<!-- ======================= EXERCISES TAB ======================= -->
{:else}
  <div class="panel p-3 mb-4 flex items-center justify-between gap-3 flex-wrap">
    <div class="flex items-center gap-2 flex-1">
      <input
        type="text"
        bind:value={exSearch}
        placeholder="Search exercises…"
        class="w-64 px-3 py-1.5 rounded-lg bg-[#0d111a] border border-[#2c374c] text-xs"
      />
      <select bind:value={exFilterType} class="px-2.5 py-1.5 rounded-lg bg-[#0d111a] border border-[#2c374c] text-xs">
        <option value="">All types</option>
        <option value="reps">Reps</option>
        <option value="time">Timed hold</option>
      </select>
      <select bind:value={exFilterGroup} class="px-2.5 py-1.5 rounded-lg bg-[#0d111a] border border-[#2c374c] text-xs">
        <option value="">All muscle groups</option>
        {#each muscleGroups as mg (mg)}
          <option value={mg}>{mg}</option>
        {/each}
      </select>
    </div>
    <button
      type="button"
      onclick={openNewExercise}
      class="px-3.5 py-1.5 rounded-lg bg-emerald-500 hover:bg-emerald-400 text-slate-950 font-semibold text-xs"
    >
      + Add Exercise
    </button>
  </div>

  <div class="panel overflow-hidden">
    <table class="w-full text-sm">
      <thead>
        <tr class="text-[11px] uppercase tracking-wider text-slate-500 border-b border-[#252e40]">
          <th class="text-left py-2 pl-4 font-medium">Name</th>
          <th class="text-left py-2 px-2 font-medium w-28">Type</th>
          <th class="text-left py-2 px-2 font-medium w-32">Group</th>
          <th class="text-left py-2 px-2 font-medium">Notes</th>
          <th class="text-right py-2 pr-4 font-medium w-28">Actions</th>
        </tr>
      </thead>
      <tbody>
        {#each filteredExercises as ex (ex.id)}
          <tr class="border-b border-[#252e40]/40 last:border-b-0 hover:bg-[#161c28]">
            <td class="py-2 pl-4 font-medium text-slate-100">{ex.name}</td>
            <td class="py-2 px-2">
              <span class="text-[11px] px-2 py-0.5 rounded border {ex.exercise_type === 'time'
                ? 'bg-amber-500/15 text-amber-300 border-amber-500/30'
                : 'bg-emerald-500/15 text-emerald-300 border-emerald-500/30'}">
                {ex.exercise_type === 'time' ? 'Hold (s)' : 'Reps'}
              </span>
            </td>
            <td class="py-2 px-2 text-xs text-slate-400">{ex.muscle_group || '—'}</td>
            <td class="py-2 px-2 text-xs text-slate-400 truncate max-w-[340px]">{ex.notes || '—'}</td>
            <td class="py-2 pr-4 text-right space-x-1.5">
              <button type="button" onclick={() => openEditExercise(ex)} class="text-xs text-slate-300 hover:text-emerald-300">Edit</button>
              <button type="button" onclick={() => removeExercise(ex)} class="text-xs text-slate-500 hover:text-rose-400">Delete</button>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/if}

{#if showExModal}
  <div class="fixed inset-0 z-50 bg-black/70 flex items-center justify-center p-4">
    <form onsubmit={saveExercise} class="panel w-full max-w-md p-5 space-y-4 shadow-2xl">
      <div class="flex items-center justify-between">
        <h3 class="text-base font-semibold text-slate-100">
          {editingExId !== null ? 'Edit Exercise' : 'Add Exercise'}
        </h3>
        <button type="button" onclick={() => (showExModal = false)} class="text-slate-400 hover:text-slate-200 text-lg leading-none">×</button>
      </div>
      <div>
        <label class="block text-xs text-slate-400 mb-1" for="ex-name">Name</label>
        <input id="ex-name" type="text" bind:value={exName} required class="w-full px-3 py-2 rounded-lg bg-[#0d111a] border border-[#2c374c] text-sm" />
      </div>
      <div class="grid grid-cols-2 gap-3">
        <div>
          <label class="block text-xs text-slate-400 mb-1" for="ex-type">Type</label>
          <select id="ex-type" bind:value={exType} class="w-full px-3 py-2 rounded-lg bg-[#0d111a] border border-[#2c374c] text-sm">
            <option value="reps">Reps</option>
            <option value="time">Timed hold</option>
          </select>
        </div>
        <div>
          <label class="block text-xs text-slate-400 mb-1" for="ex-group">Muscle group</label>
          <input id="ex-group" type="text" bind:value={exGroup} placeholder="Back, Core, Legs…" class="w-full px-3 py-2 rounded-lg bg-[#0d111a] border border-[#2c374c] text-sm" />
        </div>
      </div>
      <div>
        <label class="block text-xs text-slate-400 mb-1" for="ex-notes">Notes</label>
        <textarea id="ex-notes" rows="2" bind:value={exNotes} class="w-full px-3 py-2 rounded-lg bg-[#0d111a] border border-[#2c374c] text-sm"></textarea>
      </div>
      <div class="flex justify-end gap-2">
        <button type="button" onclick={() => (showExModal = false)} class="px-3 py-1.5 rounded-lg bg-slate-800 text-sm">Cancel</button>
        <button type="submit" class="px-4 py-1.5 rounded-lg bg-emerald-500 hover:bg-emerald-400 text-slate-950 font-semibold text-sm">Save</button>
      </div>
    </form>
  </div>
{/if}
