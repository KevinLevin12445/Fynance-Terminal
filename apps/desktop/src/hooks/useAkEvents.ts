import { useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import { apiCall } from "../api/client";
import { useMarketStore, type TickData } from "../stores/marketStore";
import { useSymbolStore } from "../stores/symbolStore";

function tickFromPayload(payload: Record<string, unknown>): TickData | null {
  const symbol = payload.symbol as string | undefined;
  if (!symbol) return null;
  const bid  = Number(payload.bid  ?? 0);
  const ask  = Number(payload.ask  ?? 0);
  const last = payload.last != null ? Number(payload.last) : (bid + ask) / 2;
  const mid  = (bid + ask) / 2;
  const spread_bps = mid > 0 ? ((ask - bid) / mid) * 10_000 : 0;
  return {
    symbol,
    last_price: last,
    bid,
    ask,
    spread_bps,
    tick_count: 1,
    ticks_per_second: 0,
    last_update: (payload.timestamp as string) ?? new Date().toISOString(),
  };
}

function notificationMessage(topic: string, payload: Record<string, unknown>): string {
  switch (topic) {
    case "order.fill":     return `Order filled: ${payload.symbol ?? "unknown"} ticket ${payload.mt5_ticket ?? ""}`;
    case "risk.alert":     return `Risk alert: ${payload.type ?? "breach"} VaR=${payload.var ?? "?"}`;
    case "strategy.signal": return `Signal: ${payload.symbol ?? ""} ${payload.direction ?? ""}`;
    default:               return `${topic} event`;
  }
}

export function useAkEvents() {
  const setTicks = useMarketStore((s) => s.setTicks);
  const setMt5Connected = useMarketStore((s) => s.setMt5Connected);
  const setPgConnected  = useMarketStore((s) => s.setPgConnected);
  const addNotification = useMarketStore((s) => s.addNotification);
  const loadSymbols     = useSymbolStore((s)  => s.loadSymbols);

  useEffect(() => {
    loadSymbols();

    // ── One-shot bootstrap ────────────────────────────────────────────────
    apiCall<{ ticks: TickData[] }>("/api/v1/market/ticks", {})
      .then((r) => setTicks(r.ticks))
      .catch(() => {});

    apiCall<{ connected: boolean }>("/api/v1/mt5/status", {})
      .then((r) => setMt5Connected(r.connected))
      .catch(() => setMt5Connected(false));

    apiCall<{ status: string; postgres: boolean }>("/health", {})
      .then((r) => setPgConnected(r.postgres))
      .catch(() => {});

    const unlisteners: Array<() => void> = [];

    // ── A: Batched tick channel ───────────────────────────────────────────
    // Backend emits up to 10 batches/s (100 ms window) instead of 256 raw
    // ticks/s.  Each batch contains last-write-wins tick per symbol.
    listen<{ ticks: Array<{ topic: string; payload: Record<string, unknown> }> }>(
      "ak-ticks",
      (event) => {
        const ticksArr: TickData[] = [];
        for (const item of event.payload.ticks) {
          const t = tickFromPayload(item.payload);
          if (t) ticksArr.push(t);
        }
        if (ticksArr.length > 0) {
          // Single store update for the whole batch → one React re-render.
          setTicks(ticksArr);
        }
      }
    ).then((fn) => unlisteners.push(fn));

    // ── B: Priority events (orders, signals, risk, health) ────────────────
    listen<{ topic: string; payload: Record<string, unknown>; timestamp: string; id: string }>(
      "ak-event",
      (event) => {
        const { topic, payload, timestamp, id } = event.payload;

        if (["order.fill", "risk.alert", "strategy.signal"].includes(topic)) {
          addNotification({
            id,
            topic,
            message: notificationMessage(topic, payload),
            timestamp,
          });
        }
      }
    ).then((fn) => unlisteners.push(fn));

    // ── Connectivity poller (Postgres / MT5) ───────────────────────────────
    // Adaptive cadence: polls every 15s when active; pauses when window is hidden.
    const checkHealth = () => {
      if (typeof document !== "undefined" && document.hidden) return;
      apiCall<{ status: string; postgres: boolean }>("/health", {})
        .then((r) => setPgConnected(r.postgres))
        .catch(() => setPgConnected(false));
      apiCall<{ connected: boolean }>("/api/v1/mt5/status", {})
        .then((r) => setMt5Connected(r.connected))
        .catch(() => setMt5Connected(false));
    };

    const healthPoll = setInterval(checkHealth, 15_000);

    return () => {
      clearInterval(healthPoll);
      unlisteners.forEach((fn) => fn());
    };
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
}
