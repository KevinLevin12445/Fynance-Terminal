import { useEffect, useRef } from "react";
import { useLiveRefreshStore } from "../stores/liveRefreshStore";

/**
 * Subscribes a panel to the shared live-refresh clock (stores/liveRefreshStore)
 * and re-runs `fetcher` on every tick, in addition to whenever `deps` change
 * (symbol switch, timeframe change, etc — same as a normal effect).
 *
 * Safety properties this adds beyond a bare `useEffect(fetcher, deps)`:
 *
 *   - Overlap guard: if a fetch is still in flight when the next cycle
 *     fires (slow backend, cold cache), the new tick is skipped rather
 *     than piling up concurrent requests. Prevents the exact runaway-request
 *     pattern that freezes the UI under load.
 *   - Abort on unmount/dep-change: an in-flight request from a stale
 *     symbol/timeframe can never overwrite state for the *current* one —
 *     `fetcher` receives an `AbortSignal` it should pass through to
 *     `apiCall`/`fetch` (or simply check `signal.aborted` before calling
 *     its setState) so stale responses are dropped.
 *   - No-op when `enabled` is false (e.g. an inactive tab in a tabbed
 *     panel) — unmounted/inactive panels never consume a cycle's budget.
 */
export function useAutoRefresh(
  fetcher: (signal: AbortSignal) => Promise<void> | void,
  deps: React.DependencyList,
  enabled = true
) {
  const cycle = useLiveRefreshStore((s) => s.cycle);
  const inFlight = useRef(false);
  const fetcherRef = useRef(fetcher);
  fetcherRef.current = fetcher;

  // Deps intentionally spread — this hook mirrors useEffect's contract.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (!enabled) return;
    const controller = new AbortController();

    const run = async () => {
      if (inFlight.current) return;
      inFlight.current = true;
      try {
        await fetcherRef.current(controller.signal);
      } finally {
        inFlight.current = false;
      }
    };

    run();

    return () => controller.abort();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [...deps, enabled, cycle]);
}
