<script lang="ts">
  import RestTimerBar from './lib/RestTimerBar.svelte';
  import Today from './routes/Today.svelte';
  import SessionLogger from './routes/SessionLogger.svelte';
  import Planner from './routes/Planner.svelte';
  import Progress from './routes/Progress.svelte';
  import History from './routes/History.svelte';
  import { restTimer } from './lib/timer.svelte';

  let currentPath = $state(typeof window !== 'undefined' ? window.location.pathname : '/');
  let toast = $state<{ msg: string; kind: 'ok' | 'err' } | null>(null);
  let toastTimer: number | null = null;

  function navigate(path: string) {
    if (path === currentPath) return;
    window.history.pushState({}, '', path);
    currentPath = path;
    window.scrollTo({ top: 0 });
  }

  function showToast(msg: string, kind: 'ok' | 'err' = 'ok') {
    toast = { msg, kind };
    if (toastTimer !== null) window.clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => {
      toast = null;
      toastTimer = null;
    }, 3200);
  }

  $effect(() => {
    const onPop = () => {
      currentPath = window.location.pathname;
    };
    window.addEventListener('popstate', onPop);
    return () => window.removeEventListener('popstate', onPop);
  });

  let sessionMatch = $derived.by(() => {
    const m = /^\/session\/(\d+)$/.exec(currentPath);
    return m ? Number(m[1]) : null;
  });

  const NAV_ITEMS = [
    { path: '/', label: 'Today' },
    { path: '/planner', label: 'Planner' },
    { path: '/progress', label: 'Progress' },
    { path: '/history', label: 'History' },
  ];
</script>

<div class="min-h-screen flex flex-col">
  <header class="sticky top-0 z-40 h-14 bg-[#0d1118]/95 backdrop-blur border-b border-[#252e40]">
    <div class="max-w-6xl mx-auto h-full px-5 flex items-center justify-between gap-4">
      <div class="flex items-center gap-6">
        <button
          type="button"
          onclick={() => navigate('/')}
          class="flex items-center gap-2 font-bold tracking-tight text-slate-100 hover:text-emerald-300 transition-colors"
        >
          <span class="w-2.5 h-2.5 rounded-full bg-emerald-400"></span>
          <span>WORKOUT</span>
        </button>

        <nav class="flex items-center gap-1">
          {#each NAV_ITEMS as item (item.path)}
            {@const active =
              item.path === '/'
                ? currentPath === '/'
                : currentPath.startsWith(item.path)}
            <button
              type="button"
              onclick={() => navigate(item.path)}
              class="px-3 py-1.5 rounded-md text-sm font-medium transition-colors {active
                ? 'bg-emerald-500/15 text-emerald-300'
                : 'text-slate-400 hover:text-slate-100 hover:bg-slate-800/70'}"
            >
              {item.label}
            </button>
          {/each}
        </nav>
      </div>

      <div class="flex items-center gap-2">
        <button
          type="button"
          onclick={() => restTimer.start(90, 'Quick Rest')}
          class="px-2.5 py-1 rounded-md text-xs bg-slate-800/80 hover:bg-slate-700 text-slate-300 border border-slate-700 font-mono"
          title="Start a 90s rest timer"
        >
          Timer 90s
        </button>
        <a
          href="/api/export"
          class="px-2.5 py-1 rounded-md text-xs bg-slate-800/80 hover:bg-slate-700 text-slate-300 border border-slate-700"
        >
          Export JSON
        </a>
      </div>
    </div>
  </header>

  <main class="max-w-6xl w-full mx-auto px-5 py-5 flex-1">
    {#if sessionMatch !== null}
      <SessionLogger sessionId={sessionMatch} onNavigate={navigate} onToast={showToast} />
    {:else if currentPath.startsWith('/planner')}
      <Planner onNavigate={navigate} onToast={showToast} />
    {:else if currentPath.startsWith('/progress')}
      <Progress onToast={showToast} />
    {:else if currentPath.startsWith('/history')}
      <History onNavigate={navigate} onToast={showToast} />
    {:else}
      <Today onNavigate={navigate} onToast={showToast} />
    {/if}
  </main>

  <RestTimerBar />

  {#if toast}
    <div class="fixed top-16 right-5 z-50">
      <div
        class="px-4 py-2 rounded-lg text-sm font-medium border shadow-lg {toast.kind === 'err'
          ? 'bg-rose-950/95 border-rose-500/60 text-rose-200'
          : 'bg-emerald-950/95 border-emerald-500/60 text-emerald-200'}"
      >
        {toast.msg}
      </div>
    </div>
  {/if}
</div>
