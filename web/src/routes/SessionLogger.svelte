<script lang="ts">
  import { untrack } from 'svelte';
  import { api } from '../lib/api';
  import { restTimer } from '../lib/timer.svelte';
  import {
    SECTIONS,
    formatClock,
    formatLastPerf,
    formatShortDate,
    unitShort,
    type Exercise,
    type SectionKey,
    type SessionExercise,
    type SessionSet,
    type WorkoutSessionDetail,
  } from '../lib/types';

  interface Props {
    sessionId: number;
    onNavigate: (path: string) => void;
    onToast: (msg: string, kind?: 'ok' | 'err') => void;
  }

  let { sessionId, onNavigate, onToast }: Props = $props();

  interface DraftSet {
    value_done: number;
    added_weight: number;
    difficulty_note: string;
    rest_seconds: number;
    saving: boolean;
  }

  let session = $state<WorkoutSessionDetail | null>(null);
  let allExercises = $state<Exercise[]>([]);
  let loading = $state(true);
  let error = $state('');
  let drafts = $state<Record<string, DraftSet>>({});
  let collapsed = $state<Record<SectionKey, boolean>>({
    warmup: false,
    main: false,
    finisher: false,
  });

  // Live elapsed clock (timestamp based)
  let elapsedSec = $state(0);

  // Add Exercise Modal
  let showAddModal = $state(false);
  let addSection = $state<SectionKey>('main');
  let addExerciseId = $state<number>(0);
  let addTargetSets = $state(3);
  let addTargetValue = $state(10);
  let addRestSeconds = $state(90);

  // Finish Modal
  let showFinishModal = $state(false);
  let finishNotes = $state('');
  let finishing = $state(false);

  // Quick difficulty chips
  const DIFF_CHIPS = ['BW', 'Strict', 'Band', '+2.5kg', '+5kg'];

  function draftKey(seId: number, setNumber: number): string {
    return `${seId}:${setNumber}`;
  }

  function makeDefaultDraft(se: SessionExercise, setNumber: number): DraftSet {
    const prevSet = se.sets.find((s) => s.set_number === setNumber - 1);
    return {
      value_done: prevSet?.value_done ?? se.target_value,
      added_weight: prevSet?.added_weight ?? se.target_added_weight,
      difficulty_note: prevSet?.difficulty_note ?? '',
      rest_seconds: se.target_rest_seconds,
      saving: false,
    };
  }

  function seedDraftsForSession(sess: WorkoutSessionDetail) {
    const next: Record<string, DraftSet> = { ...drafts };
    for (const se of sess.exercises) {
      const maxLogged = se.sets.reduce((m, s) => Math.max(m, s.set_number), 0);
      const count = Math.max(se.target_sets, maxLogged);
      for (let setNo = 1; setNo <= count; setNo++) {
        const key = draftKey(se.id, setNo);
        if (!next[key]) {
          next[key] = makeDefaultDraft(se, setNo);
        }
      }
    }
    drafts = next;
  }

  function getOrCreateDraft(se: SessionExercise, setNumber: number): DraftSet {
    const key = draftKey(se.id, setNumber);
    if (!drafts[key]) {
      drafts[key] = makeDefaultDraft(se, setNumber);
    }
    return drafts[key];
  }

  function readDraft(se: SessionExercise, setNumber: number): DraftSet {
    return drafts[draftKey(se.id, setNumber)] ?? makeDefaultDraft(se, setNumber);
  }

  function parseStartMs(iso: string): number {
    const normalized = iso.includes('T') ? iso : iso.replace(' ', 'T');
    const ms = new Date(normalized).getTime();
    return Number.isNaN(ms) ? Date.now() : ms;
  }

  async function load(id: number) {
    loading = true;
    error = '';
    try {
      const [sess, exList] = await Promise.all([api.getSession(id), api.listExercises()]);
      seedDraftsForSession(sess);
      session = sess;
      allExercises = exList;
      finishNotes = sess.notes;
      if (exList.length > 0 && addExerciseId === 0) addExerciseId = exList[0].id;
    } catch (e) {
      error = e instanceof Error ? e.message : 'Failed to load session';
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    const id = sessionId;
    untrack(() => {
      drafts = {};
      void load(id);
    });
  });

  $effect(() => {
    if (!session || session.completed) {
      elapsedSec = 0;
      return;
    }
    const startMs = parseStartMs(session.started_at);
    const update = () => {
      elapsedSec = Math.max(0, Math.floor((Date.now() - startMs) / 1000));
    };
    update();
    const id = window.setInterval(update, 1000);
    return () => window.clearInterval(id);
  });

  function exercisesInSection(sec: SectionKey): SessionExercise[] {
    return session?.exercises.filter((e) => e.section === sec) ?? [];
  }

  function setNumbersForExercise(se: SessionExercise): number[] {
    const maxLogged = se.sets.reduce((m, s) => Math.max(m, s.set_number), 0);
    const count = Math.max(se.target_sets, maxLogged);
    const list: number[] = [];
    for (let i = 1; i <= count; i++) list.push(i);
    return list;
  }

  function loggedSet(se: SessionExercise, setNo: number): SessionSet | undefined {
    return se.sets.find((s) => s.set_number === setNo);
  }

  async function logPlannedSet(se: SessionExercise, setNo: number) {
    if (!session) return;
    const draft = getOrCreateDraft(se, setNo);
    if (draft.saving) return;
    draft.saving = true;
    try {
      const created = await api.createSet(session.id, {
        session_exercise_id: se.id,
        exercise_id: se.exercise_id,
        section: se.section,
        set_number: setNo,
        value_done: Math.max(0, Math.round(draft.value_done)),
        added_weight: draft.added_weight || 0,
        difficulty_note: draft.difficulty_note.trim(),
        rest_seconds: Math.max(0, Math.round(draft.rest_seconds)),
        completed: true,
      });
      se.sets = [...se.sets, created].sort((a, b) => a.set_number - b.set_number);
      // Pre-fill next unlogged set with this set's values for quick progression
      const nextKey = draftKey(se.id, setNo + 1);
      if (!se.sets.some((s) => s.set_number === setNo + 1)) {
        drafts[nextKey] = {
          value_done: created.value_done,
          added_weight: created.added_weight,
          difficulty_note: created.difficulty_note,
          rest_seconds: created.rest_seconds,
          saving: false,
        };
      }
      restTimer.start(created.rest_seconds, se.exercise_name);
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to save set', 'err');
    } finally {
      draft.saving = false;
    }
  }

  async function updateLoggedSet(se: SessionExercise, st: SessionSet, patch: Partial<SessionSet>) {
    if (!session) return;
    try {
      const updated = await api.updateSet(session.id, st.id, {
        value_done: patch.value_done,
        added_weight: patch.added_weight,
        difficulty_note: patch.difficulty_note,
        rest_seconds: patch.rest_seconds,
      });
      se.sets = se.sets.map((x) => (x.id === updated.id ? updated : x));
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to update set', 'err');
    }
  }

  async function removeLoggedSet(se: SessionExercise, st: SessionSet) {
    if (!session) return;
    try {
      await api.deleteSet(session.id, st.id);
      se.sets = se.sets.filter((x) => x.id !== st.id);
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to delete set', 'err');
    }
  }

  function addExtraSetRow(se: SessionExercise) {
    const nextCount = Math.max(se.target_sets, se.sets.length) + 1;
    se.target_sets = nextCount;
    getOrCreateDraft(se, nextCount);
  }

  function handleValueKeydown(
    ev: KeyboardEvent,
    se: SessionExercise,
    setNo: number,
    existing: SessionSet | undefined,
  ) {
    const step = ev.shiftKey ? 5 : 1;
    if (ev.key === 'ArrowUp' || ev.key === 'ArrowDown') {
      ev.preventDefault();
      const delta = ev.key === 'ArrowUp' ? step : -step;
      if (existing) {
        const nextVal = Math.max(0, existing.value_done + delta);
        existing.value_done = nextVal;
        void updateLoggedSet(se, existing, { value_done: nextVal });
      } else {
        const draft = getOrCreateDraft(se, setNo);
        draft.value_done = Math.max(0, draft.value_done + delta);
      }
    } else if (ev.key === 'Enter') {
      ev.preventDefault();
      if (existing) {
        void updateLoggedSet(se, existing, { value_done: existing.value_done });
      } else {
        void logPlannedSet(se, setNo);
      }
    }
  }

  function handleDraftNoteKeydown(ev: KeyboardEvent, se: SessionExercise, setNo: number) {
    if (ev.key === 'Enter') {
      ev.preventDefault();
      void logPlannedSet(se, setNo);
    }
  }

  async function handleAddExercise(ev: Event) {
    ev.preventDefault();
    if (!session || !addExerciseId) return;
    try {
      const updated = await api.addSessionExercise(session.id, {
        exercise_id: addExerciseId,
        section: addSection,
        target_sets: Math.max(1, addTargetSets),
        target_value: Math.max(1, addTargetValue),
        target_rest_seconds: Math.max(0, addRestSeconds),
      });
      seedDraftsForSession(updated);
      session = updated;
      showAddModal = false;
      collapsed[addSection] = false;
      onToast('Exercise added to session');
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to add exercise', 'err');
    }
  }

  async function handleFinish(ev: Event) {
    ev.preventDefault();
    if (!session || finishing) return;
    finishing = true;
    try {
      await api.finishSession(session.id, finishNotes);
      restTimer.stop();
      showFinishModal = false;
      onToast('Workout completed and saved!');
      onNavigate('/history');
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to finish session', 'err');
    } finally {
      finishing = false;
    }
  }

  let totalLoggedSets = $derived(
    (session?.exercises.reduce((acc, e) => acc + e.sets.length, 0) ?? 0) +
      (session?.extra_sets.length ?? 0),
  );
  let totalPlannedSets = $derived(
    session?.exercises.reduce((acc, e) => acc + e.target_sets, 0) ?? 0,
  );
</script>

{#if loading}
  <div class="py-16 text-center text-slate-400 text-sm">Loading session…</div>
{:else if error}
  <div class="panel p-6 text-center">
    <p class="text-rose-300 mb-3">{error}</p>
    <button
      type="button"
      onclick={() => onNavigate('/')}
      class="px-4 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 text-sm"
    >
      ← Back to Today
    </button>
  </div>
{:else if session}
  <!-- Sticky Session Bar -->
  <div class="panel px-5 py-3 mb-5 sticky top-16 z-30 backdrop-blur-md bg-[#121721]/95 flex items-center justify-between gap-4">
    <div class="min-w-0">
      <div class="flex items-center gap-2.5">
        <span
          class="text-[11px] uppercase tracking-wider px-2 py-0.5 rounded-full font-semibold border {session.completed
            ? 'bg-emerald-500/15 text-emerald-300 border-emerald-500/30'
            : 'bg-amber-500/15 text-amber-300 border-amber-500/30'}"
        >
          {session.completed ? 'Completed' : 'Live'}
        </span>
        <h1 class="text-lg font-bold text-slate-100 truncate">{session.title}</h1>
      </div>
      <div class="text-xs text-slate-400 mt-0.5 flex items-center gap-3 font-mono">
        <span>{formatShortDate(session.session_date)}</span>
        {#if !session.completed}
          <span class="text-amber-300">{formatClock(elapsedSec)} elapsed</span>
        {/if}
        <span>{totalLoggedSets}/{totalPlannedSets} sets done</span>
        <span class="text-slate-500 hidden sm:inline">Keys: ↑↓ reps/s (Shift ±5) · Enter logs set</span>
      </div>
    </div>

    <div class="flex items-center gap-2 shrink-0">
      <button
        type="button"
        onclick={() => {
          addSection = 'main';
          showAddModal = true;
        }}
        class="px-3 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 border border-slate-700 text-xs font-medium"
      >
        + Exercise
      </button>
      {#if !session.completed}
        <button
          type="button"
          onclick={() => (showFinishModal = true)}
          class="px-4 py-1.5 rounded-lg bg-emerald-500 hover:bg-emerald-400 text-slate-950 font-semibold text-sm"
        >
          Finish Workout
        </button>
      {:else}
        <button
          type="button"
          onclick={() => onNavigate('/history')}
          class="px-3 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 text-xs font-medium"
        >
          ← History
        </button>
      {/if}
    </div>
  </div>

  <!-- Sections -->
  <div class="space-y-4 pb-24">
    {#each SECTIONS as sec (sec.key)}
      {@const exList = exercisesInSection(sec.key)}
      <div class="panel border-l-4 {sec.accent} overflow-hidden">
        <button
          type="button"
          onclick={() => (collapsed[sec.key] = !collapsed[sec.key])}
          class="w-full px-4 py-2.5 border-b border-[#252e40] flex items-center justify-between hover:bg-[#161c28] transition-colors"
        >
          <div class="flex items-center gap-2.5">
            <span class="text-xs font-semibold uppercase tracking-wider px-2 py-0.5 rounded border {sec.badge}">
              {sec.label}
            </span>
            <span class="text-xs text-slate-400">
              {exList.length} {exList.length === 1 ? 'exercise' : 'exercises'}
            </span>
          </div>
          <span class="text-xs text-slate-500">{collapsed[sec.key] ? 'Show ▸' : 'Hide ▾'}</span>
        </button>

        {#if !collapsed[sec.key]}
          <div class="p-4 space-y-4">
            {#if exList.length === 0}
              <div class="text-center py-4 text-xs text-slate-500">
                No exercises in {sec.label}.
                <button
                  type="button"
                  onclick={() => {
                    addSection = sec.key;
                    showAddModal = true;
                  }}
                  class="text-emerald-400 hover:underline ml-1"
                >
                  Add one
                </button>
              </div>
            {/if}

            {#each exList as se (se.id)}
              {@const unit = unitShort(se.exercise_type)}
              {@const setNums = setNumbersForExercise(se)}
              <div class="rounded-lg border border-[#252e40] bg-[#141a25] p-3.5">
                <!-- Exercise Header -->
                <div class="flex items-start justify-between gap-4 mb-3">
                  <div>
                    <div class="flex items-center gap-2">
                      <h2 class="text-base font-semibold text-slate-100">{se.exercise_name}</h2>
                      <span class="text-[11px] px-1.5 py-0.5 rounded bg-slate-800 text-slate-400 border border-slate-700 font-mono">
                        {se.target_sets}×{se.target_value} {unit}
                        {#if se.target_added_weight > 0}
                          +{se.target_added_weight}kg
                        {/if}
                      </span>
                      <span class="text-[11px] text-slate-500 font-mono">
                        rest {se.target_rest_seconds}s
                      </span>
                    </div>
                  </div>

                  <!-- Last performance -->
                  <div class="text-right text-xs">
                    {#if se.last_performance}
                      <span class="text-slate-500">Last:</span>
                      <span class="text-sky-300 font-medium ml-1">
                        {formatLastPerf(se.last_performance, se.exercise_type)}
                      </span>
                      <span class="text-slate-500 ml-1">
                        ({formatShortDate(se.last_performance.session_date)})
                      </span>
                    {:else}
                      <span class="text-slate-500 italic">First time logging</span>
                    {/if}
                  </div>
                </div>

                <!-- Set Rows -->
                <div class="space-y-1.5">
                  <div class="grid grid-cols-[44px_150px_92px_1fr_76px_96px_32px] gap-2 px-1 text-[10px] uppercase tracking-wider text-slate-500">
                    <div>Set</div>
                    <div>{se.exercise_type === 'time' ? 'Hold (sec)' : 'Reps'}</div>
                    <div>+kg</div>
                    <div>Note</div>
                    <div>Rest</div>
                    <div class="text-right">Status</div>
                    <div></div>
                  </div>

                  {#each setNums as setNo (setNo)}
                    {@const existing = loggedSet(se, setNo)}
                    {@const draft = readDraft(se, setNo)}
                    <div
                      class="grid grid-cols-[44px_150px_92px_1fr_76px_96px_32px] gap-2 items-center px-2 py-1.5 rounded-lg border transition-colors {existing
                        ? 'bg-emerald-500/8 border-emerald-500/35'
                        : 'bg-[#0e131d] border-[#252e40]'}"
                    >
                      <div class="font-mono text-xs font-semibold {existing ? 'text-emerald-300' : 'text-slate-400'}">
                        #{setNo}
                      </div>

                      <!-- Value Stepper -->
                      <div class="flex items-center gap-1">
                        <button
                          type="button"
                          onclick={() => {
                            if (existing) {
                              const next = Math.max(0, existing.value_done - 1);
                              existing.value_done = next;
                              void updateLoggedSet(se, existing, { value_done: next });
                            } else {
                              draft.value_done = Math.max(0, draft.value_done - 1);
                            }
                          }}
                          class="w-7 h-7 rounded bg-slate-800 hover:bg-slate-700 text-slate-200 text-sm font-bold"
                          tabindex="-1"
                        >
                          −
                        </button>
                        {#if existing}
                          <input
                            type="number"
                            min="0"
                            value={existing.value_done}
                            oninput={(e) => {
                              existing.value_done = Number((e.currentTarget as HTMLInputElement).value || 0);
                            }}
                            onblur={() => updateLoggedSet(se, existing, { value_done: existing.value_done })}
                            onkeydown={(e) => handleValueKeydown(e, se, setNo, existing)}
                            class="w-16 h-7 text-center rounded bg-[#141a25] border border-emerald-500/40 font-mono text-sm font-semibold text-emerald-200 focus:outline-none focus:border-emerald-400"
                          />
                        {:else}
                          <input
                            type="number"
                            min="0"
                            bind:value={draft.value_done}
                            onkeydown={(e) => handleValueKeydown(e, se, setNo, undefined)}
                            class="w-16 h-7 text-center rounded bg-[#141a25] border border-[#2f3b52] font-mono text-sm font-semibold text-slate-100 focus:outline-none focus:border-emerald-400"
                          />
                        {/if}
                        <button
                          type="button"
                          onclick={() => {
                            if (existing) {
                              const next = existing.value_done + 1;
                              existing.value_done = next;
                              void updateLoggedSet(se, existing, { value_done: next });
                            } else {
                              draft.value_done = draft.value_done + 1;
                            }
                          }}
                          class="w-7 h-7 rounded bg-slate-800 hover:bg-slate-700 text-slate-200 text-sm font-bold"
                          tabindex="-1"
                        >
                          +
                        </button>
                      </div>

                      <!-- Added weight -->
                      <div>
                        {#if existing}
                          <input
                            type="number"
                            step="0.5"
                            value={existing.added_weight}
                            oninput={(e) => {
                              existing.added_weight = Number((e.currentTarget as HTMLInputElement).value || 0);
                            }}
                            onblur={() => updateLoggedSet(se, existing, { added_weight: existing.added_weight })}
                            class="w-full h-7 px-2 rounded bg-[#141a25] border border-[#2c374c] font-mono text-xs text-slate-200 focus:outline-none focus:border-emerald-400"
                          />
                        {:else}
                          <input
                            type="number"
                            step="0.5"
                            bind:value={draft.added_weight}
                            class="w-full h-7 px-2 rounded bg-[#141a25] border border-[#2c374c] font-mono text-xs text-slate-200 focus:outline-none focus:border-emerald-400"
                          />
                        {/if}
                      </div>

                      <!-- Difficulty note -->
                      <div class="flex items-center gap-1 min-w-0">
                        {#if existing}
                          <input
                            type="text"
                            value={existing.difficulty_note}
                            placeholder="Strict, band…"
                            oninput={(e) => {
                              existing.difficulty_note = (e.currentTarget as HTMLInputElement).value;
                            }}
                            onblur={() => updateLoggedSet(se, existing, { difficulty_note: existing.difficulty_note })}
                            class="w-full h-7 px-2 rounded bg-[#141a25] border border-[#2c374c] text-xs text-slate-200 focus:outline-none focus:border-emerald-400"
                          />
                        {:else}
                          <input
                            type="text"
                            bind:value={draft.difficulty_note}
                            onkeydown={(e) => handleDraftNoteKeydown(e, se, setNo)}
                            placeholder="Strict, band…"
                            class="w-full h-7 px-2 rounded bg-[#141a25] border border-[#2c374c] text-xs text-slate-200 focus:outline-none focus:border-emerald-400"
                          />
                        {/if}
                      </div>

                      <!-- Rest selector -->
                      <div>
                        {#if existing}
                          <select
                            value={existing.rest_seconds}
                            onchange={(e) =>
                              updateLoggedSet(se, existing, {
                                rest_seconds: Number((e.currentTarget as HTMLSelectElement).value),
                              })}
                            class="w-full h-7 px-1 rounded bg-[#141a25] border border-[#2c374c] font-mono text-xs text-slate-300"
                          >
                            <option value={30}>30s</option>
                            <option value={45}>45s</option>
                            <option value={60}>60s</option>
                            <option value={90}>90s</option>
                            <option value={120}>120s</option>
                            <option value={180}>180s</option>
                          </select>
                        {:else}
                          <select
                            bind:value={draft.rest_seconds}
                            class="w-full h-7 px-1 rounded bg-[#141a25] border border-[#2c374c] font-mono text-xs text-slate-300"
                          >
                            <option value={30}>30s</option>
                            <option value={45}>45s</option>
                            <option value={60}>60s</option>
                            <option value={90}>90s</option>
                            <option value={120}>120s</option>
                            <option value={180}>180s</option>
                          </select>
                        {/if}
                      </div>

                      <!-- Done button -->
                      <div class="text-right">
                        {#if existing}
                          <button
                            type="button"
                            onclick={() => restTimer.start(existing.rest_seconds, se.exercise_name)}
                            class="w-full h-7 px-2 rounded bg-emerald-500/20 hover:bg-emerald-500/30 border border-emerald-500/40 text-emerald-300 text-xs font-semibold"
                            title="Saved! Click to restart rest timer"
                          >
                            ✓ Done
                          </button>
                        {:else}
                          <button
                            type="button"
                            disabled={draft.saving}
                            onclick={() => logPlannedSet(se, setNo)}
                            class="w-full h-7 px-2 rounded bg-emerald-500 hover:bg-emerald-400 disabled:opacity-60 text-slate-950 text-xs font-semibold"
                          >
                            {draft.saving ? '…' : 'Log Set'}
                          </button>
                        {/if}
                      </div>

                      <!-- Delete set -->
                      <div class="text-center">
                        {#if existing}
                          <button
                            type="button"
                            onclick={() => removeLoggedSet(se, existing)}
                            class="text-slate-500 hover:text-rose-400 text-sm px-1"
                            title="Delete set"
                          >
                            ×
                          </button>
                        {/if}
                      </div>
                    </div>
                  {/each}
                </div>

                <!-- Quick chips & Add Set -->
                <div class="flex items-center justify-between mt-2.5 pt-2 border-t border-[#252e40]/50">
                  <div class="flex items-center gap-1.5 flex-wrap">
                    <span class="text-[11px] text-slate-500 mr-1">Quick note:</span>
                    {#each DIFF_CHIPS as chip}
                      <button
                        type="button"
                        onclick={() => {
                          const nextNo = setNums.find((n) => !loggedSet(se, n)) ?? setNums[setNums.length - 1];
                          const d = getOrCreateDraft(se, nextNo);
                          d.difficulty_note = chip;
                        }}
                        class="text-[11px] px-2 py-0.5 rounded-full bg-slate-800/80 hover:bg-slate-700 text-slate-300 border border-slate-700"
                      >
                        {chip}
                      </button>
                    {/each}
                  </div>
                  <button
                    type="button"
                    onclick={() => addExtraSetRow(se)}
                    class="text-xs text-emerald-400 hover:text-emerald-300 font-medium"
                  >
                    + Add Set
                  </button>
                </div>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    {/each}
  </div>
{/if}

<!-- Add Exercise Modal -->
{#if showAddModal}
  <div class="fixed inset-0 z-50 bg-black/70 flex items-center justify-center p-4">
    <form onsubmit={handleAddExercise} class="panel w-full max-w-md p-5 space-y-4 shadow-2xl">
      <div class="flex items-center justify-between">
        <h3 class="text-base font-semibold text-slate-100">Add Exercise to Session</h3>
        <button type="button" onclick={() => (showAddModal = false)} class="text-slate-400 hover:text-slate-200 text-lg leading-none">×</button>
      </div>
      <div>
        <label class="block text-xs text-slate-400 mb-1" for="add-sec">Section</label>
        <select id="add-sec" bind:value={addSection} class="w-full px-3 py-2 rounded-lg bg-[#0d111a] border border-[#2c374c] text-sm">
          <option value="warmup">Warmup</option>
          <option value="main">Main</option>
          <option value="finisher">Finisher</option>
        </select>
      </div>
      <div>
        <label class="block text-xs text-slate-400 mb-1" for="add-ex">Exercise</label>
        <select id="add-ex" bind:value={addExerciseId} class="w-full px-3 py-2 rounded-lg bg-[#0d111a] border border-[#2c374c] text-sm">
          {#each allExercises as ex (ex.id)}
            <option value={ex.id}>{ex.name} ({ex.exercise_type === 'time' ? 'hold' : 'reps'})</option>
          {/each}
        </select>
      </div>
      <div class="grid grid-cols-3 gap-2">
        <div>
          <label class="block text-xs text-slate-400 mb-1" for="add-sets">Sets</label>
          <input id="add-sets" type="number" min="1" bind:value={addTargetSets} class="w-full px-2 py-1.5 rounded-lg bg-[#0d111a] border border-[#2c374c] text-sm font-mono" />
        </div>
        <div>
          <label class="block text-xs text-slate-400 mb-1" for="add-val">Target</label>
          <input id="add-val" type="number" min="1" bind:value={addTargetValue} class="w-full px-2 py-1.5 rounded-lg bg-[#0d111a] border border-[#2c374c] text-sm font-mono" />
        </div>
        <div>
          <label class="block text-xs text-slate-400 mb-1" for="add-rest">Rest (s)</label>
          <input id="add-rest" type="number" min="0" step="15" bind:value={addRestSeconds} class="w-full px-2 py-1.5 rounded-lg bg-[#0d111a] border border-[#2c374c] text-sm font-mono" />
        </div>
      </div>
      <div class="flex justify-end gap-2 pt-1">
        <button type="button" onclick={() => (showAddModal = false)} class="px-3 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 text-sm">Cancel</button>
        <button type="submit" class="px-4 py-1.5 rounded-lg bg-emerald-500 hover:bg-emerald-400 text-slate-950 font-semibold text-sm">Add</button>
      </div>
    </form>
  </div>
{/if}

<!-- Finish Session Modal -->
{#if showFinishModal}
  <div class="fixed inset-0 z-50 bg-black/70 flex items-center justify-center p-4">
    <form onsubmit={handleFinish} class="panel w-full max-w-md p-5 space-y-4 shadow-2xl">
      <div class="flex items-center justify-between">
        <h3 class="text-base font-semibold text-slate-100">Finish Workout</h3>
        <button type="button" onclick={() => (showFinishModal = false)} class="text-slate-400 hover:text-slate-200 text-lg leading-none">×</button>
      </div>
      <p class="text-sm text-slate-300">
        Logged <strong class="text-emerald-300">{totalLoggedSets}</strong> sets. Mark this session completed?
      </p>
      <div>
        <label class="block text-xs text-slate-400 mb-1" for="finish-notes">Session notes (optional)</label>
        <textarea
          id="finish-notes"
          rows="3"
          bind:value={finishNotes}
          placeholder="How did it feel? Any PRs or aches?"
          class="w-full px-3 py-2 rounded-lg bg-[#0d111a] border border-[#2c374c] text-sm"
        ></textarea>
      </div>
      <div class="flex justify-end gap-2 pt-1">
        <button type="button" onclick={() => (showFinishModal = false)} class="px-3 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 text-sm">Keep Logging</button>
        <button type="submit" disabled={finishing} class="px-4 py-1.5 rounded-lg bg-emerald-500 hover:bg-emerald-400 text-slate-950 font-semibold text-sm">
          {finishing ? 'Saving…' : 'Complete Workout'}
        </button>
      </div>
    </form>
  </div>
{/if}
