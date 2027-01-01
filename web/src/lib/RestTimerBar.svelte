<script lang="ts">
  import { restTimer } from './timer.svelte';
  import { formatClock } from './types';
</script>

{#if restTimer.active || restTimer.finishedFlash}
  <div class="fixed bottom-4 left-1/2 -translate-x-1/2 z-50 w-[min(640px,calc(100vw-2rem))]">
    <div
      class="rounded-xl border shadow-2xl overflow-hidden backdrop-blur-md transition-colors {restTimer.finishedFlash
        ? 'bg-emerald-950/95 border-emerald-400/70'
        : 'bg-[#111621]/95 border-[#2f3b52]'}"
    >
      {#if restTimer.active}
        <div class="h-1 bg-slate-800 w-full">
          <div
            class="h-full bg-amber-400 transition-all duration-200"
            style="width: {restTimer.progressPercent}%"
          ></div>
        </div>
      {/if}

      <div class="px-4 py-2.5 flex items-center justify-between gap-4">
        <div class="flex items-center gap-3 min-w-0">
          {#if restTimer.finishedFlash}
            <span class="w-2.5 h-2.5 rounded-full bg-emerald-400 animate-ping"></span>
            <span class="font-semibold text-emerald-300 text-sm tracking-wide uppercase">
              Rest complete — ready for next set
            </span>
          {:else}
            <span class="w-2.5 h-2.5 rounded-full bg-amber-400 animate-pulse"></span>
            <span class="font-mono text-2xl font-bold text-amber-300 tabular-nums">
              {formatClock(restTimer.remainingSec)}
            </span>
            {#if restTimer.label}
              <span class="text-xs text-slate-400 truncate max-w-[180px]">{restTimer.label}</span>
            {/if}
          {/if}
        </div>

        <div class="flex items-center gap-1.5 shrink-0">
          {#if restTimer.active}
            <button
              type="button"
              onclick={() => restTimer.adjust(-15)}
              class="px-2 py-1 text-xs rounded-md bg-slate-800 hover:bg-slate-700 text-slate-200 border border-slate-700"
            >
              -15s
            </button>
            <button
              type="button"
              onclick={() => restTimer.adjust(15)}
              class="px-2 py-1 text-xs rounded-md bg-slate-800 hover:bg-slate-700 text-slate-200 border border-slate-700"
            >
              +15s
            </button>
            <button
              type="button"
              onclick={() => restTimer.adjust(30)}
              class="px-2 py-1 text-xs rounded-md bg-slate-800 hover:bg-slate-700 text-slate-200 border border-slate-700"
            >
              +30s
            </button>
          {/if}
          <button
            type="button"
            onclick={() => restTimer.toggleMute()}
            class="px-2 py-1 text-xs rounded-md bg-slate-800 hover:bg-slate-700 text-slate-300 border border-slate-700"
            title={restTimer.muted ? 'Unmute chime' : 'Mute chime'}
          >
            {restTimer.muted ? 'Muted' : 'Sound'}
          </button>
          <button
            type="button"
            onclick={() => restTimer.stop()}
            class="px-2.5 py-1 text-xs rounded-md bg-rose-500/15 hover:bg-rose-500/25 text-rose-300 border border-rose-500/30"
          >
            {restTimer.finishedFlash ? 'Dismiss' : 'Skip'}
          </button>
        </div>
      </div>
    </div>
  </div>
{/if}
