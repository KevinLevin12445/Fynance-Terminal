import { useMemo } from "react";
import { useMarketStore } from "../stores/marketStore";
import { formatPrice, useSymbolStore } from "../stores/symbolStore";

// ── TickerItem ───────────────────────────────────────────────────────────────
// Individual item subscribes only to its own symbol key, so it re-renders
// only when that specific symbol's price changes, not on every tick from any
// other symbol.  Previously the parent subscribed to the full `ticks` record
// (64 symbols) and re-rendered on every incoming tick.
function TickerItem({ symbol }: { symbol: string }) {
  const tick = useMarketStore((s) => s.ticks[symbol]);
  const meta = useSymbolStore((s) => s.symbols.find((m) => m.symbol === symbol));

  const price  = tick ? formatPrice(symbol, tick.last_price, meta?.digits) : "—";
  const spread = tick ? tick.spread_bps.toFixed(1) : "—";
  const color  = tick && tick.ticks_per_second > 0.5
    ? "var(--ak-green)"
    : "var(--ak-text-dim)";

  return (
    <div className="ak-ticker-item">
      {symbol}
      <span>{price}</span>
      <span style={{ color }}>{spread} bps</span>
    </div>
  );
}

// ── TickerTape ───────────────────────────────────────────────────────────────
export default function TickerTape() {
  const watchlist = useSymbolStore((s) => s.watchlist);
  const symbols   = useSymbolStore((s) => s.symbols);

  // Memoized: only recomputes when watchlist or symbols list changes.
  const display = useMemo(
    () => watchlist.length > 0 ? watchlist : symbols.slice(0, 12).map((s) => s.symbol),
    [watchlist, symbols]
  );

  return (
    <div className="ak-ticker">
      {display.map((symbol) => (
        <TickerItem key={symbol} symbol={symbol} />
      ))}
    </div>
  );
}
