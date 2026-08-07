import { useEffect, useRef, useState, useCallback } from "react";
import { apiCall } from "../../api/client";
import { useSymbolStore } from "../../stores/symbolStore";
import ChartPanel from "../ChartPanel";
import MetricRow from "../MetricRow";
import SymbolSelector from "../SymbolSelector";

// ── Types ────────────────────────────────────────────────────────────────────

interface GainerLoser {
  symbol: string;
  change_pct: number;
  last_price: number;
  bid: number;
  ask: number;
  session_volume: number;
}

interface RelVol {
  symbol: string;
  relative_volume: number;
  session_volume: number;
  last_price: number;
  change_pct: number;
}

interface Breakout {
  symbol: string;
  last_price: number;
  session_high: number;
  session_low: number;
  breakout_direction: string;
  breakout_strength_pct: number;
  atr_pct: number;
}

interface Momentum {
  symbol: string;
  last_price: number;
  momentum_pct: number;
  ticks_per_second: number;
  realized_vol: number;
  risk_adjusted_momentum: number;
}

interface MeanReversion {
  symbol: string;
  last_price: number;
  z_score: number;
  signal: string;
  mean_price: number;
  std_price: number;
}

interface Liquidity {
  symbol: string;
  spread_bps: number;
  liquidity_score: number;
  ticks_per_second: number;
  bid: number;
  ask: number;
}

interface VolExpansion {
  symbol: string;
  realized_vol: number;
  atr_pct: number;
  vol_expansion_ratio: number;
  last_price: number;
}

interface CorrBreakdown {
  symbol_a: string;
  symbol_b: string;
  rolling_correlation: number;
  baseline_correlation: number;
  divergence: number;
}

interface ScannerSnapshot {
  top_gainers: GainerLoser[];
  top_losers: GainerLoser[];
  relative_volume: RelVol[];
  volume_spike: RelVol[];
  breakout: Breakout[];
  momentum: Momentum[];
  mean_reversion: MeanReversion[];
  liquidity: Liquidity[];
  volatility_expansion: VolExpansion[];
  correlation_breakdown: CorrBreakdown[];
  symbols_scanned: number;
  active_symbols: number;
}

interface DomLevel { price: number; volume: number }
interface Dom { symbol: string; bids: DomLevel[]; asks: DomLevel[] }

type ScannerTab =
  | "gainers" | "losers" | "rel_vol" | "vol_spike"
  | "breakout" | "momentum" | "mean_rev" | "liquidity"
  | "vol_exp" | "corr";

const TABS: { id: ScannerTab; label: string }[] = [
  { id: "gainers",   label: "↑ GAINERS"   },
  { id: "losers",    label: "↓ LOSERS"    },
  { id: "rel_vol",   label: "REL VOL"     },
  { id: "vol_spike", label: "VOL SPIKE"   },
  { id: "breakout",  label: "BREAKOUT"    },
  { id: "momentum",  label: "MOMENTUM"    },
  { id: "mean_rev",  label: "MEAN REV"    },
  { id: "liquidity", label: "LIQUIDITY"   },
  { id: "vol_exp",   label: "VOL EXP"     },
  { id: "corr",      label: "CORR BRK"    },
];

// ── Helpers ───────────────────────────────────────────────────────────────────

function pctColor(v: number) {
  if (v > 0) return "var(--ak-green)";
  if (v < 0) return "#ff4141";
  return "var(--ak-text-dim)";
}

function directionBadge(dir: string) {
  const colors: Record<string, string> = {
    up: "var(--ak-green)",
    down: "#ff4141",
    approaching_high: "#f0b90b",
    approaching_low: "#f0b90b",
  };
  return (
    <span style={{ color: colors[dir] ?? "var(--ak-text-dim)", fontWeight: 600 }}>
      {dir.replace("_", " ").toUpperCase()}
    </span>
  );
}

// ── Sub-tables ────────────────────────────────────────────────────────────────

function GainerLoserTable({ rows, sign }: { rows: GainerLoser[]; sign: 1 | -1 }) {
  if (!rows.length) return <Empty />;
  return (
    <table className="ak-scanner-table">
      <thead>
        <tr>
          <th>SYMBOL</th>
          <th>PRICE</th>
          <th>CHG%</th>
          <th>BID</th>
          <th>ASK</th>
          <th>SESSION VOL</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((r) => (
          <tr key={r.symbol}>
            <td className="ak-symbol">{r.symbol}</td>
            <td>{r.last_price.toPrecision(6)}</td>
            <td style={{ color: pctColor(sign * r.change_pct) }}>
              {(sign * r.change_pct).toFixed(3)}%
            </td>
            <td>{r.bid.toPrecision(6)}</td>
            <td>{r.ask.toPrecision(6)}</td>
            <td>{r.session_volume.toFixed(0)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function RelVolTable({ rows }: { rows: RelVol[] }) {
  if (!rows.length) return <Empty />;
  return (
    <table className="ak-scanner-table">
      <thead>
        <tr><th>SYMBOL</th><th>REL VOL</th><th>SESSION VOL</th><th>PRICE</th><th>CHG%</th></tr>
      </thead>
      <tbody>
        {rows.map((r) => (
          <tr key={r.symbol}>
            <td className="ak-symbol">{r.symbol}</td>
            <td style={{ color: r.relative_volume >= 2 ? "var(--ak-green)" : "inherit" }}>
              {r.relative_volume.toFixed(2)}×
            </td>
            <td>{r.session_volume.toFixed(0)}</td>
            <td>{r.last_price.toPrecision(6)}</td>
            <td style={{ color: pctColor(r.change_pct) }}>{r.change_pct.toFixed(3)}%</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function BreakoutTable({ rows }: { rows: Breakout[] }) {
  if (!rows.length) return <Empty />;
  return (
    <table className="ak-scanner-table">
      <thead>
        <tr><th>SYMBOL</th><th>PRICE</th><th>DIRECTION</th><th>STRENGTH</th><th>ATR%</th><th>HIGH</th><th>LOW</th></tr>
      </thead>
      <tbody>
        {rows.map((r) => (
          <tr key={r.symbol}>
            <td className="ak-symbol">{r.symbol}</td>
            <td>{r.last_price.toPrecision(6)}</td>
            <td>{directionBadge(r.breakout_direction)}</td>
            <td>{r.breakout_strength_pct.toFixed(4)}%</td>
            <td>{r.atr_pct.toFixed(3)}%</td>
            <td style={{ color: "var(--ak-green)" }}>{r.session_high.toPrecision(6)}</td>
            <td style={{ color: "#ff4141" }}>{r.session_low.toPrecision(6)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function MomentumTable({ rows }: { rows: Momentum[] }) {
  if (!rows.length) return <Empty />;
  return (
    <table className="ak-scanner-table">
      <thead>
        <tr><th>SYMBOL</th><th>PRICE</th><th>MOM%</th><th>RISK-ADJ</th><th>RVOL</th><th>TPS</th></tr>
      </thead>
      <tbody>
        {rows.map((r) => (
          <tr key={r.symbol}>
            <td className="ak-symbol">{r.symbol}</td>
            <td>{r.last_price.toPrecision(6)}</td>
            <td style={{ color: pctColor(r.momentum_pct) }}>{r.momentum_pct.toFixed(4)}%</td>
            <td style={{ color: pctColor(r.risk_adjusted_momentum) }}>
              {r.risk_adjusted_momentum.toFixed(3)}
            </td>
            <td>{(r.realized_vol * 100).toFixed(2)}%</td>
            <td>{r.ticks_per_second.toFixed(1)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function MeanRevTable({ rows }: { rows: MeanReversion[] }) {
  if (!rows.length) return <Empty />;
  return (
    <table className="ak-scanner-table">
      <thead>
        <tr><th>SYMBOL</th><th>PRICE</th><th>Z-SCORE</th><th>SIGNAL</th><th>MEAN</th><th>STD</th></tr>
      </thead>
      <tbody>
        {rows.map((r) => (
          <tr key={r.symbol}>
            <td className="ak-symbol">{r.symbol}</td>
            <td>{r.last_price.toPrecision(6)}</td>
            <td style={{ color: r.z_score > 0 ? "#ff4141" : "var(--ak-green)" }}>
              {r.z_score.toFixed(3)}
            </td>
            <td style={{ color: r.signal === "oversold" ? "var(--ak-green)" : "#ff4141", fontWeight: 600 }}>
              {r.signal.toUpperCase()}
            </td>
            <td>{r.mean_price.toPrecision(6)}</td>
            <td>{r.std_price.toPrecision(4)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function LiquidityTable({ rows }: { rows: Liquidity[] }) {
  if (!rows.length) return <Empty />;
  return (
    <table className="ak-scanner-table">
      <thead>
        <tr><th>SYMBOL</th><th>SCORE</th><th>SPREAD BPS</th><th>TPS</th><th>BID</th><th>ASK</th></tr>
      </thead>
      <tbody>
        {rows.map((r) => (
          <tr key={r.symbol}>
            <td className="ak-symbol">{r.symbol}</td>
            <td style={{ color: r.liquidity_score > 50 ? "var(--ak-green)" : "inherit" }}>
              {r.liquidity_score.toFixed(1)}
            </td>
            <td>{r.spread_bps.toFixed(2)}</td>
            <td>{r.ticks_per_second.toFixed(1)}</td>
            <td>{r.bid.toPrecision(6)}</td>
            <td>{r.ask.toPrecision(6)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function VolExpTable({ rows }: { rows: VolExpansion[] }) {
  if (!rows.length) return <Empty />;
  return (
    <table className="ak-scanner-table">
      <thead>
        <tr><th>SYMBOL</th><th>PRICE</th><th>EXP RATIO</th><th>ATR%</th><th>RVOL%</th></tr>
      </thead>
      <tbody>
        {rows.map((r) => (
          <tr key={r.symbol}>
            <td className="ak-symbol">{r.symbol}</td>
            <td>{r.last_price.toPrecision(6)}</td>
            <td style={{ color: r.vol_expansion_ratio > 2 ? "#f0b90b" : "inherit" }}>
              {r.vol_expansion_ratio.toFixed(2)}×
            </td>
            <td>{r.atr_pct.toFixed(3)}%</td>
            <td>{(r.realized_vol * 100).toFixed(2)}%</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function CorrTable({ rows }: { rows: CorrBreakdown[] }) {
  if (!rows.length) return <Empty />;
  return (
    <table className="ak-scanner-table">
      <thead>
        <tr><th>PAIR</th><th>ROLLING ρ</th><th>BASELINE ρ</th><th>DIVERGENCE</th></tr>
      </thead>
      <tbody>
        {rows.map((r, i) => (
          <tr key={i}>
            <td className="ak-symbol">{r.symbol_a} / {r.symbol_b}</td>
            <td>{r.rolling_correlation.toFixed(3)}</td>
            <td>{r.baseline_correlation.toFixed(3)}</td>
            <td style={{ color: Math.abs(r.divergence) > 0.5 ? "#f0b90b" : "inherit", fontWeight: 600 }}>
              {r.divergence.toFixed(3)}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function Empty() {
  return (
    <div style={{ color: "var(--ak-text-dim)", padding: "16px 8px", fontSize: "12px" }}>
      Accumulating tick data — scanner will populate once sufficient history is collected.
    </div>
  );
}

// ── Main Panel ────────────────────────────────────────────────────────────────

export default function MarketPanel() {
  const selected = useSymbolStore((s) => s.selectedSymbol);
  const loadSymbols = useSymbolStore((s) => s.loadSymbols);

  const [scanner, setScanner] = useState<ScannerSnapshot | null>(null);
  const [dom, setDom] = useState<Dom | null>(null);
  const [activeTab, setActiveTab] = useState<ScannerTab>("gainers");
  const [lastUpdate, setLastUpdate] = useState<string>("");
  const intervalRef = useRef<number | null>(null);

  useEffect(() => {
    loadSymbols();
  }, [loadSymbols]);

  const fetchData = useCallback(() => {
    apiCall<ScannerSnapshot>("/api/v1/market/scanner/full", { top_n: 20 })
      .then((snap) => {
        setScanner(snap);
        setLastUpdate(new Date().toLocaleTimeString());
      })
      .catch(console.error);

    if (selected) {
      apiCall<Dom>("/api/v1/market/dom", { symbol: selected })
        .then(setDom)
        .catch(console.error);
    }
  }, [selected]);

  useEffect(() => {
    fetchData();
    intervalRef.current = window.setInterval(fetchData, 2500);
    return () => {
      if (intervalRef.current !== null) clearInterval(intervalRef.current);
    };
  }, [fetchData]);

  function renderTab() {
    if (!scanner) return <Empty />;
    switch (activeTab) {
      case "gainers":   return <GainerLoserTable rows={scanner.top_gainers}        sign={1}  />;
      case "losers":    return <GainerLoserTable rows={scanner.top_losers}          sign={-1} />;
      case "rel_vol":   return <RelVolTable      rows={scanner.relative_volume}               />;
      case "vol_spike": return <RelVolTable      rows={scanner.volume_spike}                  />;
      case "breakout":  return <BreakoutTable    rows={scanner.breakout}                      />;
      case "momentum":  return <MomentumTable    rows={scanner.momentum}                      />;
      case "mean_rev":  return <MeanRevTable     rows={scanner.mean_reversion}                />;
      case "liquidity": return <LiquidityTable   rows={scanner.liquidity}                     />;
      case "vol_exp":   return <VolExpTable      rows={scanner.volatility_expansion}           />;
      case "corr":      return <CorrTable        rows={scanner.correlation_breakdown}          />;
    }
  }

  return (
    <div className="ak-panel-grid">
      <SymbolSelector />

      {/* Top stats bar */}
      <div className="ak-panel" style={{ padding: "6px 12px", display: "flex", gap: 24, alignItems: "center" }}>
        <span style={{ color: "var(--ak-text-dim)", fontSize: 11 }}>MARKET SCANNER</span>
        <MetricRow
          label="Symbols"
          value={scanner ? String(scanner.symbols_scanned) : "—"}
        />
        <MetricRow
          label="Updated"
          value={lastUpdate || "—"}
        />
        {scanner && (
          <>
            <MetricRow label="Gainers" value={String(scanner.top_gainers.length)} />
            <MetricRow label="Losers"  value={String(scanner.top_losers.length)}  />
            <MetricRow label="Breakouts" value={String(scanner.breakout.length)}  />
          </>
        )}
      </div>

      {/* Scanner tabs + table */}
      <div className="ak-panel" style={{ flex: 1 }}>
        <div className="ak-scanner-tabs">
          {TABS.map((t) => (
            <button
              key={t.id}
              className={`ak-scanner-tab${activeTab === t.id ? " active" : ""}`}
              onClick={() => setActiveTab(t.id)}
            >
              {t.label}
            </button>
          ))}
        </div>
        <div className="ak-scanner-body">{renderTab()}</div>
      </div>

      {/* Chart + DOM side by side */}
      <div style={{ display: "flex", gap: 8, minHeight: 280 }}>
        <div className="ak-panel" style={{ flex: 3 }}>
          <div className="ak-panel-header">{selected ? `${selected} — MT5 CHART` : "SELECT SYMBOL"}</div>
          <div className="ak-panel-body" style={{ padding: 0 }}>
            {selected ? (
              <ChartPanel title="" symbol={selected} timeframe="H1" />
            ) : (
              <span style={{ color: "var(--ak-text-dim)", padding: 12, display: "block" }}>
                Select a symbol from the selector above
              </span>
            )}
          </div>
        </div>

        <div className="ak-panel" style={{ flex: 1, minWidth: 160 }}>
          <div className="ak-panel-header">DOM — {selected ?? "—"}</div>
          <div className="ak-panel-body" style={{ padding: 0 }}>
            {dom ? (
              <div className="ak-dom">
                <div className="ak-dom-side">
                  <div className="ak-dom-header">ASKS</div>
                  {dom.asks.slice(0, 8).map((l, i) => (
                    <div key={`a${i}`} className="ak-dom-level ask">
                      <span>{l.price.toPrecision(6)}</span>
                      <span>{l.volume.toFixed(2)}</span>
                    </div>
                  ))}
                </div>
                <div className="ak-dom-side">
                  <div className="ak-dom-header">BIDS</div>
                  {dom.bids.slice(0, 8).map((l, i) => (
                    <div key={`b${i}`} className="ak-dom-level bid">
                      <span>{l.price.toPrecision(6)}</span>
                      <span>{l.volume.toFixed(2)}</span>
                    </div>
                  ))}
                </div>
              </div>
            ) : (
              <span style={{ color: "var(--ak-text-dim)", padding: 8, display: "block", fontSize: 11 }}>
                {selected ? "Fetching DOM from MT5..." : "Select symbol"}
              </span>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
