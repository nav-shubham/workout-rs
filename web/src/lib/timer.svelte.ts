import { formatClock } from './types';

const STORAGE_KEY = 'workout_rest_timer_v1';
const BASE_TITLE = 'Workout Tracker';

interface SavedTimer {
  endTimeMs: number;
  durationSec: number;
  label: string;
  muted: boolean;
}

class RestTimerStore {
  active = $state(false);
  remainingSec = $state(0);
  durationSec = $state(0);
  label = $state('');
  muted = $state(false);
  finishedFlash = $state(false);

  private endTimeMs = 0;
  private intervalId: number | null = null;
  private flashTimeoutId: number | null = null;
  private audioCtx: AudioContext | null = null;

  constructor() {
    this.restore();
    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', () => {
        if (this.active) this.tick();
      });
    }
  }

  private restore() {
    if (typeof localStorage === 'undefined') return;
    try {
      const raw = localStorage.getItem(STORAGE_KEY);
      if (!raw) return;
      const saved = JSON.parse(raw) as SavedTimer;
      this.muted = Boolean(saved.muted);
      if (saved.endTimeMs > Date.now()) {
        this.endTimeMs = saved.endTimeMs;
        this.durationSec = Math.max(1, saved.durationSec || 60);
        this.label = saved.label || '';
        this.active = true;
        this.tick();
        this.ensureInterval();
      } else {
        this.save(null);
      }
    } catch {
      // ignore corrupted localStorage
    }
  }

  private save(activeTimer: boolean | null) {
    if (typeof localStorage === 'undefined') return;
    try {
      if (!activeTimer) {
        const payload: SavedTimer = {
          endTimeMs: 0,
          durationSec: 0,
          label: '',
          muted: this.muted,
        };
        localStorage.setItem(STORAGE_KEY, JSON.stringify(payload));
        return;
      }
      const payload: SavedTimer = {
        endTimeMs: this.endTimeMs,
        durationSec: this.durationSec,
        label: this.label,
        muted: this.muted,
      };
      localStorage.setItem(STORAGE_KEY, JSON.stringify(payload));
    } catch {
      // ignore storage quota errors
    }
  }

  private unlockAudio() {
    try {
      const Ctx = window.AudioContext || (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
      if (!Ctx) return;
      if (!this.audioCtx) this.audioCtx = new Ctx();
      if (this.audioCtx.state === 'suspended') {
        void this.audioCtx.resume();
      }
    } catch {
      // ignore audio init errors
    }
  }

  start(seconds: number, label = '') {
    if (!seconds || seconds <= 0) return;
    this.unlockAudio();
    this.finishedFlash = false;
    if (this.flashTimeoutId !== null) {
      window.clearTimeout(this.flashTimeoutId);
      this.flashTimeoutId = null;
    }
    this.durationSec = Math.round(seconds);
    this.endTimeMs = Date.now() + this.durationSec * 1000;
    this.label = label;
    this.active = true;
    this.save(true);
    this.tick();
    this.ensureInterval();
  }

  adjust(deltaSec: number) {
    if (!this.active) return;
    this.endTimeMs += deltaSec * 1000;
    if (deltaSec > 0 && this.endTimeMs - Date.now() > this.durationSec * 1000) {
      this.durationSec = Math.ceil((this.endTimeMs - Date.now()) / 1000);
    }
    this.save(true);
    this.tick();
  }

  toggleMute() {
    this.muted = !this.muted;
    this.save(this.active);
  }

  stop() {
    this.active = false;
    this.remainingSec = 0;
    this.endTimeMs = 0;
    this.label = '';
    if (this.intervalId !== null) {
      window.clearInterval(this.intervalId);
      this.intervalId = null;
    }
    if (typeof document !== 'undefined') {
      document.title = BASE_TITLE;
    }
    this.save(false);
  }

  private ensureInterval() {
    if (this.intervalId !== null) return;
    // Check frequently enough that background tab wake-ups feel instantaneous.
    this.intervalId = window.setInterval(() => this.tick(), 250);
  }

  private tick() {
    if (!this.active) return;
    const msLeft = this.endTimeMs - Date.now();
    if (msLeft <= 0) {
      this.complete();
      return;
    }
    this.remainingSec = Math.ceil(msLeft / 1000);
    if (typeof document !== 'undefined') {
      document.title = `[${formatClock(this.remainingSec)}] Rest — ${BASE_TITLE}`;
    }
  }

  private complete() {
    this.stop();
    this.finishedFlash = true;
    if (!this.muted) this.playChime();
    if (typeof document !== 'undefined') {
      document.title = `REST DONE — ${BASE_TITLE}`;
    }
    this.flashTimeoutId = window.setTimeout(() => {
      this.finishedFlash = false;
      if (!this.active && typeof document !== 'undefined') {
        document.title = BASE_TITLE;
      }
      this.flashTimeoutId = null;
    }, 4500);
  }

  private playChime() {
    try {
      const Ctx = window.AudioContext || (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
      if (!Ctx) return;
      const ctx = this.audioCtx ?? new Ctx();
      this.audioCtx = ctx;
      if (ctx.state === 'suspended') {
        void ctx.resume();
      }
      const now = ctx.currentTime;
      const notes = [
        { freq: 587.33, start: 0, dur: 0.2 }, // D5
        { freq: 880.0, start: 0.16, dur: 0.22 }, // A5
        { freq: 1174.66, start: 0.34, dur: 0.38 }, // D6
      ];
      for (const n of notes) {
        const osc = ctx.createOscillator();
        const gain = ctx.createGain();
        osc.type = 'sine';
        osc.frequency.setValueAtTime(n.freq, now + n.start);
        gain.gain.setValueAtTime(0.001, now + n.start);
        gain.gain.exponentialRampToValueAtTime(0.24, now + n.start + 0.02);
        gain.gain.exponentialRampToValueAtTime(0.001, now + n.start + n.dur);
        osc.connect(gain);
        gain.connect(ctx.destination);
        osc.start(now + n.start);
        osc.stop(now + n.start + n.dur + 0.02);
      }
    } catch {
      // ignore if autoplay blocked
    }
  }

  get progressPercent(): number {
    if (!this.active || this.durationSec <= 0) return 0;
    const msLeft = Math.max(0, this.endTimeMs - Date.now());
    return Math.min(100, Math.max(0, ((this.durationSec * 1000 - msLeft) / (this.durationSec * 1000)) * 100));
  }
}

export const restTimer = new RestTimerStore();
