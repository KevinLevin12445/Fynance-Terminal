import { create } from "zustand";
import { apiCall } from "../api/client";

export interface SymbolMetadata {
  symbol: string;
  description: string;
  asset_class: string;
  digits: number;
  spread: number;
}

interface SymbolState {
  symbols: SymbolMetadata[];
  selectedSymbol: string | null;
  watchlist: string[];
  loading: boolean;
  loadSymbols: () => Promise<void>;
  syncBroker: () => Promise<void>;
  setSelectedSymbol: (symbol: string) => void;
  setWatchlist: (symbols: string[]) => void;
}

export function formatPrice(symbol: string, price: number, digits?: number): string {
  const d = digits ?? inferDigits(symbol);
  return price.toFixed(d);
}

function inferDigits(symbol: string): number {
  const s = symbol.toUpperCase();
  if (s.includes("JPY")) return 3;
  if (s.includes("XAU") || s.includes("GOLD")) return 2;
  if (s.includes("XAG") || s.includes("SILVER")) return 3;
  if (/US\d|DE\d|UK\d|JP\d/.test(s)) return 1;
  if (/^(BTC|ETH|LTC|BCH|BNB)/.test(s)) return 2;
  if (/^(SOL|DOT|AVAX|LINK|ATOM)/.test(s)) return 3;
  if (/^(ADA|XRP|TRX|MATIC|TON)/.test(s)) return 4;
  if (/^DOGE/.test(s)) return 5;
  return 5;
}

export const useSymbolStore = create<SymbolState>((set, get) => ({
  symbols: [],
  selectedSymbol: null,
  watchlist: [],
  loading: false,
  loadSymbols: async () => {
    set({ loading: true });
    try {
      const resp = await apiCall<{ symbols: SymbolMetadata[] }>("/api/v1/market/symbols", {});
      const symbols = resp.symbols ?? [];
      const watchlist = symbols.slice(0, 24).map((s) => s.symbol);
      const selected = get().selectedSymbol ?? watchlist[0] ?? null;
      set({ symbols, watchlist, selectedSymbol: selected, loading: false });
    } catch {
      set({ loading: false });
    }
  },
  syncBroker: async () => {
    await apiCall("/api/v1/market/symbols/sync", {});
    await get().loadSymbols();
  },
  setSelectedSymbol: (symbol) => set({ selectedSymbol: symbol }),
  setWatchlist: (symbols) => set({ watchlist: symbols }),
}));
