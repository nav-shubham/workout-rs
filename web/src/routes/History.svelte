<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../lib/api';
  import {
    SECTIONS,
    formatShortDate,
    unitShort,
    type ImportCounts,
    type SessionSet,
    type WorkoutSessionDetail,
    type WorkoutSessionSummary,
  } from '../lib/types';

  interface Props {
    onNavigate: (path: string) => void;
    onToast: (msg: string, kind?: 'ok' | 'err') => void;
  }

  let { onNavigate, onToast }: Props = $props();

  let sessions = $state<WorkoutSessionSummary[]>([]);
  let loading = $state(true);
  let selected = $state<WorkoutSessionDetail | null>(null);
  let editTitle = $state('');
  let editDate = $state('');
  let editNotes = $state('');
  let editCompleted = $state(true);

  // Import state
  let importResult = $state<ImportCounts | null>(null);
  let importing = $state(false);
  let fileInput: HTMLInputElement | undefined = $state();

  async function load() {
    loading = true;
    try {
      sessions = await api.listSessions();
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to load history', 'err');
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void load();
  });

  async function openDetail(id: number) {
    try {
      const det = await api.getSession(id);
      selected = det;
      editTitle = det.title;
      editDate = det.session_date;
      editNotes = det.notes;
      editCompleted = det.completed;
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to load session', 'err');
    }
  }

  async function saveSessionMeta(ev: Event) {
    ev.preventDefault();
    if (!selected) return;
    try {
      const updated = await api.updateSession(selected.id, {
        title: editTitle.trim(),
        session_date: editDate,
        notes: editNotes.trim(),
        completed: editCompleted,
      });
      selected = updated;
      await load();
      onToast('Session updated');
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to update session', 'err');
    }
  }

  async function saveSet(st: SessionSet) {
    if (!selected) return;
    try {
      await api.updateSet(selected.id, st.id, {
        value_done: st.value_done,
        added_weight: st.added_weight,
        difficulty_note: st.difficulty_note,
        rest_seconds: st.rest_seconds,
      });
      onToast(`Updated set #${st.set_number}`);
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to update set', 'err');
    }
  }

  async function deleteSet(st: SessionSet) {
    if (!selected || !confirm(`Delete set #${st.set_number} of ${st.exercise_name}?`)) return;
    try {
      await api.deleteSet(selected.id, st.id);
      selected = await api.getSession(selected.id);
      await load();
      onToast('Set deleted');
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to delete set', 'err');
    }
  }

  async function deleteSession(id: number) {
    if (!confirm('Permanently delete this workout session?')) return;
    try {
      await api.deleteSession(id);
      if (selected?.id === id) selected = null;
      await load();
      onToast('Session deleted');
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to delete session', 'err');
    }
  }

  async function handleImportFile(ev: Event) {
    const input = ev.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    if (!confirm('Importing JSON replaces ALL current database records. Continue?')) {
      input.value = '';
      return;
    }
    importing = true;
    importResult = null;
    try {
      const text = await file.text();
      const parsed = JSON.parse(text);
      importResult = await api.importJson(parsed);
      selected = null;
      await load();
      onToast('JSON import complete');
    } catch (e) {
      onToast(e instanceof Error ? e.message : 'Failed to import JSON', 'err');
    } finally {
      importing = false;
      input.value = '';
    }
  }
</script>

<div class="flex items-center justify-between gap-4 mb-5">
  <div>
    <h1 class="text-2xl font-bold text-slate-100">History & Data</h1>
    <p class="text-xs text-slate-400 mt-0.5">
      View, edit, or delete past sessions and export/import full JSON backups.
    </p>
  </div>

  <div class="flex items-center gap-2">
    <a
      href="/api/export"
      class="px-3.5 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 border border-slate-700 text-xs font-medium"
    >
      Export JSON
    </a>
    <input
      bind:this={fileInput}
      type="file"
      accept=".json,application/json"
      class="hidden"
      onchange={handleImportFile}
    />
    <button
      type="button"
      disabled={importing}
      onclick={() => fileInput?.click()}
      class="px-3.5 py-1.5 rounded-lg bg-amber-500/15 hover:bg-amber-500/25 border border-amber-500/30 text-amber-300 text-xs font-medium"
    >
      {importing ? 'Importing…' : 'Import JSON'}
    </button>
  </div>
</div>

{#if importResult}
  <div class="panel p-4 mb-5 border-emerald-500/40 bg-emerald-500/10 text-xs text-emerald-200 flex items-center justify-between">
    <div>
      Imported: {importResult.exercises} exercises, {importResult.templates} templates,
      {importResult.week_plans} week plans, {importResult.sessions} sessions,
      {importResult.session_sets} sets, {importResult.bodyweight_logs} bodyweight logs.
    </div>
    <button type="button" onclick={() => (importResult = null)} class="text-emerald-300">×</button>
  </div>
{/if}

<div class="grid grid-cols-12 gap-5 items-start">
  <!-- Session List -->
  <div class="col-span-5 space-y-2.5">
    {#if loading}
      <div class="panel p-6 text-center text-slate-400 text-sm">Loading sessions…</div>
    {:else if sessions.length === 0}
      <div class="panel p-8 text-center text-slate-500 text-sm">
        No workout sessions logged yet. Start one from Today!
      </div>
    {:else}
      {#each sessions as s (s.id)}
        <div
          class="panel p-3.5 cursor-pointer transition-colors {selected?.id === s.id
            ? 'border-emerald-500/60 bg-emerald-500/8'
            : 'hover:border-slate-500'}"
          role="button"
          tabindex="0"
          onclick={() => openDetail(s.id)}
          onkeydown={(e) => e.key === 'Enter' && openDetail(s.id)}
        >
          <div class="flex items-start justify-between gap-2">
            <div>
              <div class="font-semibold text-sm text-slate-100">{s.title}</div>
              <div class="text-xs text-slate-400 mt-0.5 font-mono">
                {formatShortDate(s.session_date)} · {s.set_count} sets
                {#if s.duration_minutes !== null}
                  · {s.duration_minutes}m
                {/if}
              </div>
            </div>
            <span class="text-[10px] uppercase tracking-wider px-2 py-0.5 rounded border {s.completed
              ? 'bg-emerald-500/15 text-emerald-300 border-emerald-500/30'
              : 'bg-amber-500/15 text-amber-300 border-amber-500/30'}">
              {s.completed ? 'Done' : 'Open'}
            </span>
          </div>

          {#if s.exercise_names.length > 0}
            <div class="flex flex-wrap gap-1 mt-2">
              {#each s.exercise_names.slice(0, 5) as name}
                <span class="text-[10px] px-1.5 py-0.5 rounded bg-slate-800/80 text-slate-400">{name}</span>
              {/each}
              {#if s.exercise_names.length > 5}
                <span class="text-[10px] px-1.5 py-0.5 rounded bg-slate-800/80 text-slate-500">+{s.exercise_names.length - 5}</span>
              {/if}
            </div>
          {/if}

          <div class="flex justify-end gap-2 mt-2.5 pt-2 border-t border-[#252e40]/50">
            <button
              type="button"
              onclick={(e) => {
                e.stopPropagation();
                onNavigate(`/session/${s.id}`);
              }}
              class="text-xs text-sky-300 hover:underline"
            >
              {s.completed ? 'Open Logger' : 'Resume'}
            </button>
            <button
              type="button"
              onclick={(e) => {
                e.stopPropagation();
                deleteSession(s.id);
              }}
              class="text-xs text-slate-500 hover:text-rose-400"
            >
              Delete
            </button>
          </div>
        </div>
      {/each}
    {/if}
  </div>

  <!-- Session Detail / Editor -->
  <div class="col-span-7">
    {#if selected}
      <div class="panel p-4 space-y-4">
        <form onsubmit={saveSessionMeta} class="space-y-3 pb-3 border-b border-[#252e40]">
          <div class="flex items-center justify-between gap-2">
            <h2 class="text-base font-semibold text-slate-100">Edit Session</h2>
            <div class="flex items-center gap-2">
              <label class="flex items-center gap-1.5 text-xs text-slate-300">
                <input type="checkbox" bind:checked={editCompleted} />
                Completed
              </label>
              <button
                type="submit"
                class="px-3 py-1 rounded bg-emerald-500 hover:bg-emerald-400 text-slate-950 font-semibold text-xs"
              >
                Save Info
              </button>
            </div>
          </div>

          <div class="grid grid-cols-[1fr_140px] gap-2">
            <input type="text" bind:value={editTitle} class="px-3 py-1.5 rounded bg-[#0d111a] border border-[#2c374c] text-sm" />
            <input type="date" bind:value={editDate} class="px-2 py-1.5 rounded bg-[#0d111a] border border-[#2c374c] text-xs font-mono" />
          </div>
          <textarea rows="2" bind:value={editNotes} placeholder="Session notes…" class="w-full px-3 py-1.5 rounded bg-[#0d111a] border border-[#2c374c] text-xs"></textarea>
        </form>

        {#each SECTIONS as sec (sec.key)}
          {@const exList = selected.exercises.filter((e) => e.section === sec.key && e.sets.length > 0)}
          {#if exList.length > 0}
            <div class="rounded-lg border border-[#252e40] border-l-4 {sec.accent} bg-[#141a25] p-3 space-y-3">
              <span class="text-xs font-semibold uppercase tracking-wider px-2 py-0.5 rounded border {sec.badge}">
                {sec.label}
              </span>
              {#each exList as se (se.id)}
                <div>
                  <div class="flex items-center justify-between text-xs mb-1.5">
                    <span class="font-semibold text-slate-100">{se.exercise_name}</span>
                    <span class="text-slate-500 font-mono">
                      Target snapshot: {se.target_sets}×{se.target_value}{unitShort(se.exercise_type)}
                    </span>
                  </div>
                  <div class="space-y-1">
                    {#each se.sets as st (st.id)}
                      <div class="grid grid-cols-[36px_76px_68px_1fr_54px_32px] gap-1.5 items-center">
                        <span class="font-mono text-[11px] text-slate-500">#{st.set_number}</span>
                        <input type="number" min="0" bind:value={st.value_done} class="px-2 py-1 rounded bg-[#0d111a] border border-[#2c374c] font-mono text-xs text-center text-emerald-300" />
                        <input type="number" step="0.5" bind:value={st.added_weight} class="px-1.5 py-1 rounded bg-[#0d111a] border border-[#2c374c] font-mono text-xs text-center" />
                        <input type="text" bind:value={st.difficulty_note} placeholder="Note" class="px-2 py-1 rounded bg-[#0d111a] border border-[#2c374c] text-xs" />
                        <button type="button" onclick={() => saveSet(st)} class="px-2 py-1 rounded bg-slate-800 hover:bg-emerald-600/30 text-[11px] text-slate-200">Save</button>
                        <button type="button" onclick={() => deleteSet(st)} class="text-slate-500 hover:text-rose-400 text-sm">×</button>
                      </div>
                    {/each}
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        {/each}

        {#if selected.extra_sets.length > 0}
          <div class="rounded-lg border border-[#252e40] bg-[#141a25] p-3">
            <div class="text-xs font-semibold text-slate-400 uppercase mb-2">Other Logged Sets</div>
            {#each selected.extra_sets as st (st.id)}
              <div class="grid grid-cols-[1fr_72px_68px_1fr_54px_32px] gap-1.5 items-center mb-1">
                <span class="text-xs text-slate-200">{st.exercise_name} #{st.set_number}</span>
                <input type="number" min="0" bind:value={st.value_done} class="px-2 py-1 rounded bg-[#0d111a] border border-[#2c374c] font-mono text-xs text-center" />
                <input type="number" step="0.5" bind:value={st.added_weight} class="px-1.5 py-1 rounded bg-[#0d111a] border border-[#2c374c] font-mono text-xs text-center" />
                <input type="text" bind:value={st.difficulty_note} class="px-2 py-1 rounded bg-[#0d111a] border border-[#2c374c] text-xs" />
                <button type="button" onclick={() => saveSet(st)} class="px-2 py-1 rounded bg-slate-800 text-[11px]">Save</button>
                <button type="button" onclick={() => deleteSet(st)} class="text-slate-500 hover:text-rose-400">×</button>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    {:else}
      <div class="panel p-12 text-center text-slate-500 text-sm">
        Select a session on the left to view or edit its details and logged sets.
      </div>
    {/if}
  </div>
</div>
