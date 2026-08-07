import { create } from "zustand";

/**
 * Central cadence clock for "live" data panels (Market Tools tabs, the
 * Volatility Lab 3D surface, etc).
 *
 * WHY A SINGLE SHARED STORE INSTEAD OF ONE setInterval PER PANEL:
 *
 *   AK-TERMINAL's DockLayout can show several heavy-compute panels side
 *   by side. If every panel ran its own timer, N visible panels means N
 *   independent, unsynchronized backend calls firing every tick — under
 *   a 200ms scheduling jitter that can spike to N simultaneous requests
 *   hitting the Tauri IPC bridge + Rust gateway + Python analytics
 *   service at once. That request storm is exactly what causes
 *   "se traba el programa" (UI jank/freeze) on slower machines.
 *
 *   One interval, one `cycle` counter, incremented here. Every panel
 *   subscribes to `cycle` via `useAutoRefresh()` (hooks/useAutoRefresh.ts)
 *   and independently decides whether/what to refetch — but there is
 *   exactly one clock driving all of them, so load stays bounded
 *   regardless of how many panels happen to be mounted.
 */
interface LiveRefreshState {
  /** Increments once per tick. Panels watch this, not a raw timer. */
  cycle: number;
  /** Cadence for heavy analytical refetches (NOT raw price ticks — those
   *  already stream in real time via the `ak-ticks` Tauri event / marketStore).
   *  20s balances "feels live" against not hammering MT5 + the backend with
   *  full recomputation (vol surface, correlations, volume profile, ...). */
  intervalMs: number;
  /** True while the window is hidden/minimized — driver stops ticking so a
   *  backgrounded terminal doesn't keep burning CPU/network for nobody. */
  paused: boolean;
  setIntervalMs: (ms: number) => void;
}

const DEFAULT_INTERVAL_MS = 5_000; // 5 seconds cadence for real-time market movement
const MIN_INTERVAL_MS = 1_000;

export const useLiveRefreshStore = create<LiveRefreshState>((set) => ({
  cycle: 0,
  intervalMs: DEFAULT_INTERVAL_MS,
  paused: typeof document !== "undefined" ? document.hidden : false,
  setIntervalMs: (ms) => set({ intervalMs: Math.max(MIN_INTERVAL_MS, ms) }),
}));

// ── Singleton driver ─────────────────────────────────────────────────────────
// This module can be imported from many components/panels, but the interval
// itself must exist exactly once for the lifetime of the app. Guarded at
// module scope so re-imports (HMR aside) never spawn a second clock.
let driverStarted = false;

function startDriver() {
  if (driverStarted || typeof window === "undefined") return;
  driverStarted = true;

  let timer: ReturnType<typeof setInterval> | null = null;

  const arm = () => {
    if (timer) clearInterval(timer);
    const { intervalMs } = useLiveRefreshStore.getState();
    timer = setInterval(() => {
      const s = useLiveRefreshStore.getState();
      if (!s.paused) {
        useLiveRefreshStore.setState((prev) => ({ cycle: prev.cycle + 1 }));
      }
    }, intervalMs);
  };

  arm();

  // Re-arm if intervalMs changes at runtime (e.g. user adjusts cadence).
  useLiveRefreshStore.subscribe((state, prev) => {
    if (state.intervalMs !== prev.intervalMs) arm();
  });

  // Pause while the window is hidden/minimized; resume on focus.
  document.addEventListener("visibilitychange", () => {
    useLiveRefreshStore.setState({ paused: document.hidden });
  });
}

startDriver();
