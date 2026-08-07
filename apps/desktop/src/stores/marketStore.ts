import { create } from "zustand";

export interface TickData {
  symbol: string;
  last_price: number;
  bid: number;
  ask: number;
  spread_bps: number;
  tick_count: number;
  ticks_per_second: number;
  last_update: string;
}

export interface AkEvent {
  topic: string;
  payload: Record<string, unknown>;
  timestamp: string;
  source: string;
}

export interface Notification {
  id: string;
  topic: string;
  message: string;
  timestamp: string;
  read: boolean;
}

interface MarketState {
  ticks: Record<string, TickData>;
  mt5Connected: boolean;
  pgConnected: boolean;
  notifications: Notification[];
  setTick: (tick: TickData) => void;
  setTicks: (ticks: TickData[]) => void;
  setMt5Connected: (v: boolean) => void;
  setPgConnected: (v: boolean) => void;
  addNotification: (n: Omit<Notification, "read">) => void;
  markAllRead: () => void;
}

export const useMarketStore = create<MarketState>((set) => ({
  ticks: {},
  mt5Connected: false,
  pgConnected: false,
  notifications: [],
  setTick: (tick) =>
    set((s) => {
      const next = { ...s.ticks };
      next[tick.symbol] = tick;
      return { ticks: next };
    }),
  // Batch update: merges only the symbols present in the incoming array.
  // Used by the 100 ms tick batcher — one store write per batch window
  // instead of one write per tick → React renders at most 10×/s regardless
  // of how many symbols are active.
  setTicks: (ticks) =>
    set((s) => {
      if (ticks.length === 0) return s;
      // Build an updated map by spreading only changed entries.
      const next = { ...s.ticks };
      for (const t of ticks) next[t.symbol] = t;
      return { ticks: next };
    }),
  setMt5Connected: (v) => set({ mt5Connected: v }),
  setPgConnected: (v) => set({ pgConnected: v }),
  addNotification: (n) =>
    set((s) => ({
      notifications: [{ ...n, read: false }, ...s.notifications].slice(0, 100),
    })),
  markAllRead: () =>
    set((s) => ({
      notifications: s.notifications.map((n) => ({ ...n, read: true })),
    })),
}));
