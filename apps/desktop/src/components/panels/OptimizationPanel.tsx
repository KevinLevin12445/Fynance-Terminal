/**
 * AK-TERMINAL — Optimization Panel
 * Fixed: added parameter controls, run button, loading skeleton, error state.
 */

import { useCallback, useState } from "react";
import { apiCall } from "../../api/client";
import HeatmapChart from "../charts/HeatmapChart";
import MetricRow from "../MetricRow";
import { LoadingBar, PanelError } from "../UxComponents";

interface HeatmapData { x_labels: string[]; y_labels: string[]; z_values: number[][] }
interface OptResult {
  best?: { objective?: number; params?: Record<string, unknown> };
  heatmap?: HeatmapData;
  bayesian?: { best_objective?: number };
  efficient_frontier?: { max_sharpe_portfolio?: { sharpe?: number } };
}

const S: Record<string, React.CSSProperties> = {
  label:  { fontSize: 9, color: "var(--ak-text-dim)", textTransform: "uppercase" as const, marginBottom: 3 },
  input:  { width: "100%", background: "var(--ak-bg-2)", border: "1px solid var(--ak-border)", color: "var(--ak-text)", padding: "5px 8px", fontSize: 11, fontFamily: "var(--ak-font)", borderRadius: 3, outline: "none" },
  select: { width: "100%", background: "var(--ak-bg-2)", border: "1px solid var(--ak-border)", color: "var(--ak-text)", padding: "5px 8px", fontSize: 11, fontFamily: "var(--ak-font)", borderRadius: 3, outline: "none", cursor: "pointer" },
  field:  { display: "flex", flexDirection: "column" as const, gap: 3, marginBottom: 8 },
};

export default function OptimizationPanel() {
  // Config
  const [method,    setMethod]    = useState("grid_search");
  const [fastMin,   setFastMin]   = useState("5");
  const [fastMax,   setFastMax]   = useState("20");
  const [fastStep,  setFastStep]  = useState("5");
  const [slowMin,   setSlowMin]   = useState("20");
  const [slowMax,   setSlowMax]   = useState("60");
  const [slowStep,  setSlowStep]  = useState("10");
  const [retA,      setRetA]      = useState("0.12");
  const [retB,      setRetB]      = useState("0.08");
  const [volA,      setVolA]      = useState("0.18");
  const [volB,      setVolB]      = useState("0.14");
  const [corr,      setCorr]      = useState("0.35");

  // State
  const [result,  setResult]  = useState<OptResult | null>(null);
  const [loading, setLoading] = useState(false);
  const [error,   setError]   = useState<string | null>(null);
  const [ran,     setRan]     = useState(false);

  const runOptimization = useCallback(async () => {
    setLoading(true);
    setError(null);
    setResult(null);
    try {
      const res = await apiCall<OptResult>("/api/v1/optimization/run", {
        method,
        parameter_space: [
          { name: "fast_period", min: Number(fastMin), max: Number(fastMax), step: Number(fastStep) },
          { name: "slow_period", min: Number(slowMin), max: Number(slowMax), step: Number(slowStep) },
        ],
        return_a:    Number(retA),
        return_b:    Number(retB),
        vol_a:       Number(volA),
        vol_b:       Number(volB),
        correlation: Number(corr),
      });
      setResult(res);
      setRan(true);
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Optimization failed");
    } finally {
      setLoading(false);
    }
  }, [method, fastMin, fastMax, fastStep, slowMin, slowMax, slowStep, retA, retB, volA, volB, corr]);

  const heatmap = result?.heatmap;

  return (
    <div style={{ display: "flex", flexDirection: "column", flex: 1, overflow: "hidden" }}>
      <div style={{ display: "grid", gridTemplateColumns: "260px 1fr 1fr", gap: 1, flex: 1, background: "var(--ak-border)", overflow: "hidden" }}>

        {/* ── Controls ─────────────────────────────────────────── */}
        <div style={{ background: "var(--ak-panel)", overflowY: "auto" }}>
          <div className="ak-panel-header">OPTIMIZATION SETUP</div>
          <div style={{ padding: "12px" }}>

            <div style={S.field}>
              <div style={S.label}>METHOD</div>
              <select value={method} onChange={(e) => setMethod(e.target.value)} style={S.select}>
                <option value="grid_search">Grid Search</option>
                <option value="bayesian">Bayesian</option>
                <option value="genetic">Genetic Algorithm</option>
              </select>
            </div>

            <div style={{ fontSize: 10, color: "var(--ak-green)", marginBottom: 6, borderBottom: "1px solid var(--ak-border)", paddingBottom: 4 }}>
              FAST PERIOD RANGE
            </div>
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 4, marginBottom: 10 }}>
              {([["Min", fastMin, setFastMin], ["Max", fastMax, setFastMax], ["Step", fastStep, setFastStep]] as [string, string, (v: string) => void][]).map(([lbl, val, setter]) => (
                <div key={lbl} style={S.field}>
                  <div style={S.label}>{lbl}</div>
                  <input type="number" value={val} onChange={(e) => setter(e.target.value)} style={S.input} min="1" />
                </div>
              ))}
            </div>

            <div style={{ fontSize: 10, color: "var(--ak-green)", marginBottom: 6, borderBottom: "1px solid var(--ak-border)", paddingBottom: 4 }}>
              SLOW PERIOD RANGE
            </div>
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 4, marginBottom: 10 }}>
              {([["Min", slowMin, setSlowMin], ["Max", slowMax, setSlowMax], ["Step", slowStep, setSlowStep]] as [string, string, (v: string) => void][]).map(([lbl, val, setter]) => (
                <div key={lbl} style={S.field}>
                  <div style={S.label}>{lbl}</div>
                  <input type="number" value={val} onChange={(e) => setter(e.target.value)} style={S.input} min="1" />
                </div>
              ))}
            </div>

            <div style={{ fontSize: 10, color: "var(--ak-green)", marginBottom: 6, borderBottom: "1px solid var(--ak-border)", paddingBottom: 4 }}>
              PORTFOLIO INPUTS
            </div>
            {([
              ["Return A", retA, setRetA],
              ["Return B", retB, setRetB],
              ["Vol A",    volA, setVolA],
              ["Vol B",    volB, setVolB],
              ["Correlation", corr, setCorr],
            ] as [string, string, (v: string) => void][]).map(([lbl, val, setter]) => (
              <div key={lbl} style={S.field}>
                <div style={S.label}>{lbl}</div>
                <input type="number" step="0.01" value={val} onChange={(e) => setter(e.target.value)} style={S.input} />
              </div>
            ))}

            <button
              onClick={runOptimization}
              disabled={loading}
              style={{
                width: "100%", padding: "10px", marginTop: 8,
                background: loading ? "var(--ak-bg-2)" : "var(--ak-accent)",
                color: loading ? "var(--ak-text-dim)" : "#000",
                border: "none", borderRadius: 3, fontWeight: 700,
                fontSize: 12, cursor: loading ? "default" : "pointer",
                transition: "background 0.15s",
              }}
            >
              {loading ? "RUNNING…" : "RUN OPTIMIZATION"}
            </button>

            {!ran && !loading && (
              <div style={{ fontSize: 10, color: "var(--ak-text-dim)", marginTop: 10, lineHeight: 1.6, textAlign: "center" }}>
                Configure parameters above and press RUN to compute the objective surface.
              </div>
            )}
          </div>
        </div>

        {/* ── Results ──────────────────────────────────────────── */}
        <div style={{ background: "var(--ak-panel)", display: "flex", flexDirection: "column" }}>
          <div className="ak-panel-header">BEST PARAMETERS</div>
          <div className="ak-panel-body">
            {loading && <LoadingBar label="Running optimization engine…" />}
            {error && <PanelError message={error} onRetry={runOptimization} />}
            {result?.best && (
              <>
                <MetricRow label="Best Objective (Sharpe)" value={result.best.objective?.toFixed(4) ?? "—"} />
                {result.best.params && Object.entries(result.best.params).map(([k, v]) => (
                  <MetricRow key={k} label={k} value={String(v)} />
                ))}
              </>
            )}
          </div>
          <div className="ak-panel-header" style={{ borderTop: "1px solid var(--ak-border)" }}>BAYESIAN / FRONTIER</div>
          <div className="ak-panel-body">
            {result ? (
              <>
                <MetricRow label="Bayesian Best" value={result.bayesian?.best_objective?.toFixed(4) ?? "—"} />
                <MetricRow label="Max Sharpe PF" value={result.efficient_frontier?.max_sharpe_portfolio?.sharpe?.toFixed(4) ?? "—"} />
              </>
            ) : (
              <div style={{ fontSize: 10, color: "var(--ak-text-dim)" }}>{ran ? "No result." : "Run optimization first."}</div>
            )}
          </div>
        </div>

        {/* ── Heatmap ───────────────────────────────────────────── */}
        <div style={{ background: "var(--ak-panel)", display: "flex", flexDirection: "column" }}>
          <div className="ak-panel-header">PARAMETER HEATMAP — OBJECTIVE SURFACE</div>
          <div className="ak-panel-body ak-chart-container">
            {loading && <LoadingBar label="Building objective surface…" />}
            {heatmap ? (
              <HeatmapChart
                xLabels={heatmap.x_labels}
                yLabels={heatmap.y_labels}
                zValues={heatmap.z_values}
                title="Sharpe vs Parameters"
              />
            ) : (
              !loading && (
                <div style={{ color: "var(--ak-text-dim)", fontSize: 11, padding: "20px 0", textAlign: "center" }}>
                  {ran ? "No heatmap data returned." : "Run optimization to see objective surface."}
                </div>
              )
            )}
          </div>
        </div>

      </div>
    </div>
  );
}
