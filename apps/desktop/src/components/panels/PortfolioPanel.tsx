/**
 * AK-TERMINAL — Portfolio Panel
 * Fixed: single fetch for bars (was called twice), skeleton loader, empty state.
 */

import { useCallback, useEffect, useState } from "react";
import { apiCall } from "../../api/client";
import { useSymbolStore } from "../../stores/symbolStore";
import ChartPanel from "../ChartPanel";
import MetricRow from "../MetricRow";
import SymbolSelector from "../SymbolSelector";
import { EmptyState, PanelError, SkeletonRows } from "../UxComponents";

interface Metrics {
  sharpe_ratio: number;
  sortino_ratio: number;
  calmar_ratio: number;
  alpha: number;
  beta: number;
  treynor_ratio: number;
  information_ratio: number;
  win_rate: number;
  max_drawdown: number;
}

interface Bar { timestamp: string; close: number }

export default function PortfolioPanel() {
  const selected   = useSymbolStore((s) => s.selectedSymbol);
  const symbols    = useSymbolStore((s) => s.symbols);
  const loadSymbols = useSymbolStore((s) => s.loadSymbols);

  const [metrics,    setMetrics]    = useState<Metrics | null>(null);
  const [equityData, setEquityData] = useState<{ time: number; value: number }[]>([]);
  const [multi,      setMulti]      = useState<Record<string, unknown> | null>(null);
  const [loading,    setLoading]    = useState(false);
  const [error,      setError]      = useState<string | null>(null);

  useEffect(() => { loadSymbols(); }, [loadSymbols]);

  // Single fetch — compute metrics AND equity curve from one bars response
  const loadMetrics = useCallback(async () => {
    if (!selected) return;
    setLoading(true);
    setError(null);
    try {
      const resp = await apiCall<{ bars: Bar[] }>(
        "/api/v1/market/bars",
        { symbol: selected, timeframe: "D1", count: 252 }
      );
      const bars = resp.bars;

      // Equity curve
      let equity = 100000;
      const curve = bars.map((b, i) => {
        const t = new Date(b.timestamp).getTime() / 1000;
        if (i > 0) {
          const prev = Number(bars[i - 1].close);
          const curr = Number(b.close);
          if (prev > 0) equity *= 1 + (curr - prev) / prev;
        }
        return { time: t, value: equity };
      });
      setEquityData(curve);

      // Metrics
      const closes  = bars.map((b) => Number(b.close));
      const returns = closes.slice(1).map((c, i) => (c - closes[i]) / closes[i]);
      const benchmark = returns.map(() => 0.0003);
      const m = await apiCall<Metrics>("/api/v1/portfolio/metrics", {
        returns,
        benchmark_returns: benchmark,
      });
      setMetrics(m);
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Failed to load portfolio metrics");
    } finally {
      setLoading(false);
    }
  }, [selected]);

  useEffect(() => { loadMetrics(); }, [loadMetrics]);

  // Multi-asset — unchanged, only runs when symbols list changes
  useEffect(() => {
    if (symbols.length < 2) return;
    const syms = symbols.slice(0, 5).map((s) => s.symbol);
    Promise.all(
      syms.map((sym) =>
        apiCall<{ bars: Bar[] }>("/api/v1/market/bars", { symbol: sym, timeframe: "D1", count: 120 })
          .then((r) => ({
            sym,
            returns: r.bars.slice(1).map((b, i) => {
              const prev = Number(r.bars[i].close);
              const curr = Number(b.close);
              return prev > 0 ? (curr - prev) / prev : 0;
            }),
          }))
      )
    )
      .then((series) => {
        const returns_by_symbol = series.map((s) => s.returns);
        const benchmark = returns_by_symbol[0] ?? [];
        return apiCall<Record<string, unknown>>("/api/v1/portfolio/multi", {
          symbols: syms,
          weights: syms.map(() => 1 / syms.length),
          returns_by_symbol,
          benchmark_returns: benchmark,
          confidence: 0.95,
        });
      })
      .then(setMulti)
      .catch(() => null);
  }, [symbols]);

  const portfolioVar  = multi?.portfolio_var  as number | undefined;
  const portfolioCvar = multi?.portfolio_cvar as number | undefined;

  return (
    <div className="ak-panel-grid">
      <SymbolSelector />

      <div className="ak-panel">
        <div className="ak-panel-header">PORTFOLIO METRICS — {selected ?? "—"}</div>
        <div className="ak-panel-body">
          {error && <PanelError message={error} onRetry={loadMetrics} />}
          {loading && !error && <SkeletonRows count={9} />}
          {!loading && !error && metrics && (
            <>
              <MetricRow label="Sharpe Ratio"       value={metrics.sharpe_ratio.toFixed(2)} />
              <MetricRow label="Sortino Ratio"      value={metrics.sortino_ratio.toFixed(2)} />
              <MetricRow label="Calmar Ratio"       value={metrics.calmar_ratio.toFixed(2)} />
              <MetricRow label="Alpha"              value={metrics.alpha.toFixed(4)} />
              <MetricRow label="Beta"               value={metrics.beta.toFixed(2)} />
              <MetricRow label="Treynor Ratio"      value={metrics.treynor_ratio.toFixed(2)} />
              <MetricRow label="Information Ratio"  value={metrics.information_ratio.toFixed(2)} />
              <MetricRow label="Win Rate"           value={`${(metrics.win_rate * 100).toFixed(1)}%`} />
              <MetricRow label="Max Drawdown"       value={`${(metrics.max_drawdown * 100).toFixed(2)}%`} negative />
            </>
          )}
          {!loading && !error && !metrics && !selected && (
            <EmptyState
              icon="◈"
              title="No symbol selected"
              description="Select a symbol from the selector above to compute portfolio metrics."
            />
          )}
        </div>
      </div>

      <div className="ak-panel">
        <div className="ak-panel-header">MULTI-ASSET PORTFOLIO</div>
        <div className="ak-panel-body">
          {portfolioVar != null ? (
            <>
              <MetricRow label="Portfolio VaR"  value={`${(portfolioVar * 100).toFixed(2)}%`} negative />
              <MetricRow label="Portfolio CVaR" value={portfolioCvar != null ? `${(portfolioCvar * 100).toFixed(2)}%` : "—"} negative />
            </>
          ) : (
            <EmptyState icon="⊞" title="Loading multi-asset data" description="Fetching bars for portfolio symbols…" />
          )}
        </div>
      </div>

      {selected && <ChartPanel title="EQUITY CURVE" symbol={selected} mode="equity" data={equityData} />}
      {selected && <ChartPanel title="PRICE" symbol={selected} timeframe="D1" />}
    </div>
  );
}
