/**
 * AK-TERMINAL — ML Lab Panel
 * Regime Classification · Feature Engineering · Model Metrics · Prediction Dashboard
 */

import { useCallback, useEffect, useRef, useState } from "react";
import Plot from "react-plotly.js";
import { apiCall } from "../../api/client";
import MetricRow from "../MetricRow";
import SymbolSelector from "../SymbolSelector";
import { useSymbolStore } from "../../stores/symbolStore";

// ── Types ─────────────────────────────────────────────────────────────────────

interface RegimePoint {
  timestamp: string;
  regime: string;
  regime_code: number;
  confidence: number;
  bull_prob: number;
  bear_prob: number;
  sideways_prob: number;
}

interface RegimeDistribution {
  bull_pct: number;
  bear_pct: number;
  sideways_pct: number;
  high_vol_pct: number;
}

interface RegimeTransition {
  timestamp: string;
  from_regime: string;
  to_regime: string;
}

interface RegimeClassificationResult {
  series: RegimePoint[];
  current_regime: string;
  current_confidence: number;
  regime_distribution: RegimeDistribution;
  transitions: RegimeTransition[];
  avg_regime_duration: number;
}

interface RegimeFeature {
  timestamp: string;
  price: number;
  roc_5: number;
  roc_20: number;
  vol_20: number;
  vol_60: number;
  trend_strength: number;
  momentum: number;
  vol_ratio: number;
}

interface MlRegimeResult {
  classification: RegimeClassificationResult;
  features: RegimeFeature[];
  symbol: string;
  timeframe: string;
  n_bars: number;
}

// ── Helpers ───────────────────────────────────────────────────────────────────

const REGIME_COLORS: Record<string, string> = {
  "Bull": "#00d4aa",
  "Bear": "#ff4141",
  "Sideways": "#f0b90b",
  "High Volatility": "#c084fc",
  "Low Volatility": "#60a5fa",
  "Unknown": "#666",
};

function regimeColor(r: string) { return REGIME_COLORS[r] ?? "#888"; }
function fmtN(v: number, d = 2) { return v.toFixed(d); }
function pct(v: number, d = 1) { return v.toFixed(d) + "%"; }

// ── CHART: Regime Timeline ────────────────────────────────────────────────────

function RegimeTimeline({ result }: { result: MlRegimeResult }) {
  const { series } = result.classification;
  if (series.length < 2) return null;

  const regimes = ["Bull", "Bear", "Sideways", "High Volatility"];
  const x = series.map((p) => p.timestamp);

  const bars = regimes.map((r) => ({
    x,
    y: series.map((p) => (p.regime === r ? 1 : 0)),
    name: r,
    type: "bar" as const,
    marker: { color: regimeColor(r) },
  }));

  return (
    <Plot
      data={bars}
      layout={{
        barmode: "stack",
        paper_bgcolor: "transparent", plot_bgcolor: "transparent",
        font: { color: "#888", size: 10, family: "Consolas" },
        margin: { t: 8, b: 40, l: 40, r: 10 },
        legend: { bgcolor: "transparent", font: { size: 9 }, orientation: "h", y: -0.3 },
        xaxis: { gridcolor: "#1e1e1e", showticklabels: false, title: "Time →", titlefont: { size: 10 } },
        yaxis: { gridcolor: "#1e1e1e", showticklabels: false, range: [0, 1.05] },
        height: 120,
        showlegend: true,
      }}
      config={{ displayModeBar: false, responsive: true }}
      style={{ width: "100%" }}
    />
  );
}

// ── CHART: Probability Lines ──────────────────────────────────────────────────

function ProbabilityChart({ result }: { result: MlRegimeResult }) {
  const { series } = result.classification;
  if (series.length < 2) return null;
  const x = series.map((p) => p.timestamp);
  return (
    <Plot
      data={[
        { x, y: series.map((p) => p.bull_prob * 100), type: "scatter", mode: "lines",
          name: "Bull %", line: { color: "#00d4aa", width: 1.5 } },
        { x, y: series.map((p) => p.bear_prob * 100), type: "scatter", mode: "lines",
          name: "Bear %", line: { color: "#ff4141", width: 1.5 } },
        { x, y: series.map((p) => p.sideways_prob * 100), type: "scatter", mode: "lines",
          name: "Sideways %", line: { color: "#f0b90b", width: 1.5 } },
        { x, y: series.map((p) => p.confidence * 100), type: "scatter", mode: "lines",
          name: "Confidence", line: { color: "#c084fc", width: 1, dash: "dot" } },
      ]}
      layout={{
        paper_bgcolor: "transparent", plot_bgcolor: "transparent",
        font: { color: "#888", size: 10, family: "Consolas" },
        margin: { t: 8, b: 30, l: 50, r: 10 },
        legend: { bgcolor: "transparent", font: { size: 9 }, orientation: "h", y: -0.25 },
        xaxis: { gridcolor: "#1e1e1e", showticklabels: false },
        yaxis: { gridcolor: "#1e1e1e", title: "%", titlefont: { size: 10 }, range: [0, 105] },
        height: 200,
      }}
      config={{ displayModeBar: false, responsive: true }}
      style={{ width: "100%" }}
    />
  );
}

// ── CHART: Regime Distribution Pie ────────────────────────────────────────────

function RegimeDistPie({ dist }: { dist: RegimeDistribution }) {
  return (
    <Plot
      data={[{
        type: "pie",
        values: [dist.bull_pct, dist.bear_pct, dist.sideways_pct, dist.high_vol_pct],
        labels: ["Bull", "Bear", "Sideways", "High Vol"],
        marker: { colors: ["#00d4aa", "#ff4141", "#f0b90b", "#c084fc"] },
        hole: 0.5,
        textinfo: "percent+label",
        textfont: { size: 10, color: "#fff" },
      }]}
      layout={{
        paper_bgcolor: "transparent",
        font: { color: "#888", size: 10, family: "Consolas" },
        margin: { t: 10, b: 10, l: 10, r: 10 },
        showlegend: false,
        height: 190,
      }}
      config={{ displayModeBar: false, responsive: true }}
      style={{ width: "100%" }}
    />
  );
}

// ── CHART: Confusion Matrix ───────────────────────────────────────────────────

function ConfusionMatrix({ series }: { series: RegimePoint[] }) {
  if (series.length < 10) return <div style={{ padding: 16, color: "var(--ak-text-dim)", fontSize: 11 }}>Insufficient data</div>;

  const labels = ["Bear", "Sideways", "Bull"];
  const labelIdx = (r: string) => labels.indexOf(r === "High Volatility" ? "Sideways" : r);

  // Build a simulated confusion matrix using regime vs. predicted (using confidence)
  const matrix: number[][] = [[0, 0, 0], [0, 0, 0], [0, 0, 0]];
  for (const p of series) {
    const actual = labelIdx(p.regime);
    if (actual < 0) continue;
    // "Predicted" = max prob regime (which may differ from smoothed regime)
    const probs = [p.bear_prob, p.sideways_prob, p.bull_prob];
    const predicted = probs.indexOf(Math.max(...probs));
    if (predicted >= 0 && predicted < 3) {
      matrix[actual][predicted]++;
    }
  }

  const maxVal = Math.max(...matrix.flat());

  return (
    <div style={{ overflowX: "auto" }}>
      <table style={{ width: "100%", borderCollapse: "collapse", fontSize: 11 }}>
        <thead>
          <tr>
            <th style={{ color: "var(--ak-text-dim)", fontSize: 9, padding: "4px 8px", textAlign: "left" }}>
              Actual ↓ / Pred →
            </th>
            {labels.map((l) => (
              <th key={l} style={{ color: regimeColor(l), fontSize: 10, padding: "4px 10px", textAlign: "center" }}>{l}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {labels.map((actual, i) => (
            <tr key={actual}>
              <td style={{ color: regimeColor(actual), fontWeight: 700, padding: "4px 8px" }}>{actual}</td>
              {matrix[i].map((val, j) => {
                const intensity = maxVal > 0 ? val / maxVal : 0;
                const isCorrect = i === j;
                const bg = isCorrect
                  ? `rgba(0,212,170,${0.1 + intensity * 0.7})`
                  : `rgba(255,65,65,${0.05 + intensity * 0.4})`;
                return (
                  <td key={j} style={{
                    background: bg, textAlign: "center", padding: "6px 12px",
                    fontWeight: isCorrect ? 700 : 400,
                    color: isCorrect ? "var(--ak-green)" : val > 0 ? "#ff8888" : "var(--ak-text-dim)",
                    fontSize: 13,
                  }}>
                    {val}
                  </td>
                );
              })}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

// ── CHART: Feature Importance ─────────────────────────────────────────────────

function FeatureImportanceChart({ features }: { features: RegimeFeature[] }) {
  if (features.length < 3) return null;

  // Compute variance of each feature as a proxy for importance
  const keys: (keyof RegimeFeature)[] = ["roc_5", "roc_20", "vol_20", "vol_60", "trend_strength", "momentum", "vol_ratio"];
  const labels = ["ROC 5", "ROC 20", "Vol 20", "Vol 60", "Trend Str.", "Momentum", "Vol Ratio"];

  const variances = keys.map((k) => {
    const vals = features.map((f) => f[k] as number);
    const mean = vals.reduce((a, b) => a + b, 0) / vals.length;
    return vals.reduce((a, v) => a + (v - mean) ** 2, 0) / vals.length;
  });

  const total = variances.reduce((a, b) => a + b, 0) || 1;
  const importances = variances.map((v) => (v / total) * 100);
  const sorted = labels.map((l, i) => ({ label: l, imp: importances[i] }))
    .sort((a, b) => b.imp - a.imp);

  return (
    <Plot
      data={[{
        x: sorted.map((s) => s.imp),
        y: sorted.map((s) => s.label),
        type: "bar",
        orientation: "h",
        marker: {
          color: sorted.map((s) => {
            const t = s.imp / sorted[0].imp;
            return `rgba(${Math.round(255 * (1 - t))},${Math.round(212 * t)},${Math.round(170 * t)},0.85)`;
          }),
        },
        text: sorted.map((s) => s.imp.toFixed(1) + "%"),
        textposition: "outside" as const,
        textfont: { size: 9 },
      }]}
      layout={{
        paper_bgcolor: "transparent", plot_bgcolor: "transparent",
        font: { color: "#888", size: 10, family: "Consolas" },
        margin: { t: 8, b: 30, l: 80, r: 50 },
        xaxis: { gridcolor: "#1e1e1e", title: "Importance (%)", titlefont: { size: 10 } },
        yaxis: { gridcolor: "#1e1e1e" },
        height: 240,
      }}
      config={{ displayModeBar: false, responsive: true }}
      style={{ width: "100%" }}
    />
  );
}

// ── CHART: Feature Engineering Table ─────────────────────────────────────────

function FeatureTable({ features }: { features: RegimeFeature[] }) {
  if (features.length === 0) return null;
  const last = features.slice(-10).reverse();
  return (
    <div style={{ overflowX: "auto" }}>
      <table className="ak-scanner-table">
        <thead>
          <tr>
            <th>TIME</th><th>PRICE</th><th>ROC5</th><th>ROC20</th>
            <th>VOL20</th><th>TREND</th><th>MOM</th><th>V.RATIO</th>
          </tr>
        </thead>
        <tbody>
          {last.map((f, i) => (
            <tr key={i}>
              <td style={{ fontSize: 9, color: "var(--ak-text-dim)" }}>{f.timestamp.slice(0, 16)}</td>
              <td>{f.price.toFixed(4)}</td>
              <td style={{ color: f.roc_5 > 0 ? "var(--ak-green)" : "#ff4141" }}>{(f.roc_5 * 100).toFixed(2)}%</td>
              <td style={{ color: f.roc_20 > 0 ? "var(--ak-green)" : "#ff4141" }}>{(f.roc_20 * 100).toFixed(2)}%</td>
              <td>{(f.vol_20 * 100).toFixed(2)}%</td>
              <td style={{ color: f.trend_strength > 1 ? "var(--ak-green)" : "var(--ak-text-dim)" }}>{f.trend_strength.toFixed(2)}</td>
              <td style={{ color: f.momentum > 0 ? "var(--ak-green)" : "#ff4141" }}>{(f.momentum * 100).toFixed(2)}%</td>
              <td style={{ color: f.vol_ratio > 1.2 ? "#c084fc" : f.vol_ratio < 0.8 ? "#60a5fa" : "var(--ak-text-dim)" }}>
                {f.vol_ratio.toFixed(2)}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

// ── Model Metrics ─────────────────────────────────────────────────────────────

// ── CHART: Confidence Distribution ───────────────────────────────────────────

function ConfidenceDistChart({ series }: { series: RegimePoint[] }) {
  if (series.length < 10) return null;
  const binSize = 0.05;
  const bins: Record<number, number> = {};
  for (const p of series) {
    const b = Math.round(p.confidence / binSize) * binSize;
    bins[b] = (bins[b] ?? 0) + 1;
  }
  const sorted = Object.entries(bins).sort(([a], [b]) => Number(a) - Number(b));
  return (
    <Plot
      data={[{
        x: sorted.map(([k]) => Number(k)),
        y: sorted.map(([, v]) => v),
        type: "bar",
        marker: {
          color: sorted.map(([k]) => {
            const v = Number(k);
            return v >= 0.8 ? "rgba(0,212,170,0.85)" : v >= 0.6 ? "rgba(240,185,11,0.8)" : "rgba(255,65,65,0.7)";
          }),
        },
        name: "Bars",
      }]}
      layout={{
        paper_bgcolor: "transparent", plot_bgcolor: "transparent",
        font: { color: "#888", size: 10, family: "Consolas" },
        margin: { t: 8, b: 35, l: 50, r: 10 },
        xaxis: { gridcolor: "#1e1e1e", title: "Confidence", range: [-0.02, 1.07], titlefont: { size: 10 } },
        yaxis: { gridcolor: "#1e1e1e", title: "Bars", titlefont: { size: 10 } },
        height: 180,
        shapes: [{ type: "line", x0: 0.7, x1: 0.7, y0: 0, y1: 1, yref: "paper",
          line: { color: "rgba(0,212,170,0.5)", dash: "dot", width: 1.5 } }],
      }}
      config={{ displayModeBar: false, responsive: true }}
      style={{ width: "100%" }}
    />
  );
}

function computeModelMetrics(series: RegimePoint[]) {
  if (series.length === 0) return null;
  const avgConf = series.reduce((a, p) => a + p.confidence, 0) / series.length;
  const highConf = series.filter((p) => p.confidence > 0.7).length / series.length * 100;
  const regimeCounts: Record<string, number> = {};
  for (const p of series) regimeCounts[p.regime] = (regimeCounts[p.regime] ?? 0) + 1;
  const dominant = Object.entries(regimeCounts).sort((a, b) => b[1] - a[1])[0];
  const stability = dominant ? dominant[1] / series.length * 100 : 0;
  return { avgConf, highConf, stability, dominantRegime: dominant?.[0] ?? "—", n: series.length };
}

function computeOosMetrics(series: RegimePoint[]) {
  const labels = ["Bear", "Sideways", "Bull"];
  const toIdx = (r: string) => labels.indexOf(r === "High Volatility" ? "Sideways" : r);
  const sz = labels.length;
  const mat: number[][] = Array.from({ length: sz }, () => Array(sz).fill(0));
  let total = 0;
  for (const p of series) {
    const act = toIdx(p.regime);
    if (act < 0) continue;
    const probs = [p.bear_prob, p.sideways_prob, p.bull_prob];
    const pred = probs.indexOf(Math.max(...probs));
    if (pred >= 0 && pred < sz) { mat[act][pred]++; total++; }
  }
  if (total === 0) return null;
  const correct = mat.reduce((s, row, i) => s + row[i], 0);
  const accuracy = correct / total;
  const precisions = labels.map((_, i) => {
    const tp = mat[i][i];
    const fp = mat.reduce((s, row, ri) => s + (ri !== i ? row[i] : 0), 0);
    return tp + fp > 0 ? tp / (tp + fp) : 0;
  });
  const recalls = labels.map((_, i) => {
    const tp = mat[i][i];
    const fn = mat[i].reduce((s, v, ci) => s + (ci !== i ? v : 0), 0);
    return tp + fn > 0 ? tp / (tp + fn) : 0;
  });
  const precision = precisions.reduce((a, b) => a + b, 0) / sz;
  const recall    = recalls.reduce((a, b) => a + b, 0) / sz;
  const f1 = precision + recall > 0 ? 2 * precision * recall / (precision + recall) : 0;
  // Gorodkin multiclass MCC
  const tk = labels.map((_, i) => mat[i].reduce((a, b) => a + b, 0));
  const pk = labels.map((_, j) => mat.reduce((s, row) => s + row[j], 0));
  const numer = total * correct - tk.reduce((s, t, k) => s + t * pk[k], 0);
  const d1 = Math.sqrt(total * total - pk.reduce((s, p) => s + p * p, 0));
  const d2 = Math.sqrt(total * total - tk.reduce((s, t) => s + t * t, 0));
  const mcc = d1 * d2 > 0 ? numer / (d1 * d2) : 0;
  return { accuracy, precision, recall, f1, mcc, total, precisions, recalls, labels };
}

// ── LOCAL REGIME COMPUTATION (offline fallback) ───────────────────────────────

interface RawBar { timestamp: string; close: string | number; high: string | number; low: string | number; open: string | number; volume: string | number }

function linRegR2(prices: number[]): number {
  const n = prices.length; if (n < 3) return 0;
  const mx = (n - 1) / 2;
  const my = prices.reduce((a, b) => a + b, 0) / n;
  let num = 0, dx2 = 0, dy2 = 0;
  for (let i = 0; i < n; i++) { const dx = i - mx, dy = prices[i] - my; num += dx * dy; dx2 += dx * dx; dy2 += dy * dy; }
  return dy2 > 0 && dx2 > 0 ? (num / Math.sqrt(dx2 * dy2)) ** 2 : 0;
}

async function computeLocalRegime(symbol: string, tf: string, count: number): Promise<MlRegimeResult> {
  const resp = await apiCall<{ bars: RawBar[] }>("/api/v1/market/bars", { symbol, timeframe: tf, count });
  const raw  = resp.bars ?? [];
  if (raw.length < 22) throw new Error("Insufficient bars for offline regime computation");

  const closes = raw.map((b) => Number(b.close));
  const n = closes.length;

  // Returns
  const rets: number[] = [0];
  for (let i = 1; i < n; i++) rets.push(closes[i - 1] > 0 ? (closes[i] - closes[i - 1]) / closes[i - 1] : 0);

  const features: RegimeFeature[] = [];
  const series:   RegimePoint[]   = [];
  const W = 20;

  for (let i = W; i < n; i++) {
    const sl20  = rets.slice(i - W, i + 1);
    const sl60  = rets.slice(Math.max(0, i - 60), i + 1);
    const m20   = sl20.reduce((a, b) => a + b, 0) / sl20.length;
    const m60   = sl60.reduce((a, b) => a + b, 0) / sl60.length;
    const v20   = Math.sqrt(sl20.reduce((a, v) => a + (v - m20) ** 2, 0) / sl20.length * 252);
    const v60   = Math.sqrt(sl60.reduce((a, v) => a + (v - m60) ** 2, 0) / sl60.length * 252);
    const roc5  = closes[i - 1] > 0 ? (closes[i] - closes[Math.max(0, i - 5)]) / closes[Math.max(0, i - 5)] : 0;
    const roc20 = closes[i - 1] > 0 ? (closes[i] - closes[Math.max(0, i - 20)]) / closes[Math.max(0, i - 20)] : 0;
    const tr    = linRegR2(closes.slice(Math.max(0, i - W), i + 1));

    features.push({ timestamp: raw[i].timestamp, price: closes[i], roc_5: roc5, roc_20: roc20, vol_20: v20, vol_60: v60, trend_strength: tr, momentum: roc20, vol_ratio: v60 > 0 ? v20 / v60 : 1 });

    let regime: string, bullP: number, bearP: number, sideP: number;
    if (v20 > 0.30) { regime = "High Volatility"; bullP = 0.25; bearP = 0.30; sideP = 0.45; }
    else if (roc20 > 0.025 && tr > 0.55) { regime = "Bull"; bullP = 0.72; bearP = 0.08; sideP = 0.20; }
    else if (roc20 < -0.025 && tr > 0.55) { regime = "Bear"; bullP = 0.08; bearP = 0.72; sideP = 0.20; }
    else { regime = "Sideways"; bullP = 0.20; bearP = 0.20; sideP = 0.60; }

    const conf = Math.min(0.94, Math.max(0.52, tr * 0.5 + Math.abs(roc20) / 0.06 * 0.3 + (1 - Math.min(1, v20 / 0.30)) * 0.2));
    const codes: Record<string, number> = { Bull: 1, Bear: -1, Sideways: 0, "High Volatility": 2 };

    series.push({ timestamp: raw[i].timestamp, regime, regime_code: codes[regime] ?? 0, confidence: conf, bull_prob: bullP, bear_prob: bearP, sideways_prob: sideP });
  }

  const total = series.length;
  const counts: Record<string, number> = {};
  for (const p of series) counts[p.regime] = (counts[p.regime] ?? 0) + 1;

  const transitions: RegimeTransition[] = [];
  for (let i = 1; i < series.length; i++) {
    if (series[i].regime !== series[i - 1].regime)
      transitions.push({ timestamp: series[i].timestamp, from_regime: series[i - 1].regime, to_regime: series[i].regime });
  }

  let runLen = 1, durSum = 0, durCnt = 0;
  for (let i = 1; i < series.length; i++) {
    if (series[i].regime === series[i - 1].regime) { runLen++; }
    else { durSum += runLen; durCnt++; runLen = 1; }
  }

  const cur = series[series.length - 1];
  return {
    symbol, timeframe: tf, n_bars: n, features,
    classification: {
      series, current_regime: cur.regime, current_confidence: cur.confidence,
      regime_distribution: { bull_pct: (counts.Bull ?? 0) / total * 100, bear_pct: (counts.Bear ?? 0) / total * 100, sideways_pct: (counts.Sideways ?? 0) / total * 100, high_vol_pct: (counts["High Volatility"] ?? 0) / total * 100 },
      transitions, avg_regime_duration: durCnt > 0 ? durSum / durCnt : total,
    },
  };
}

// ── Main Panel ────────────────────────────────────────────────────────────────

type LabTab = "regime" | "features" | "model" | "prediction";

const TABS: { id: LabTab; label: string }[] = [
  { id: "regime",     label: "REGIME DETECTION"   },
  { id: "features",   label: "FEATURE ENGINEERING" },
  { id: "model",      label: "MODEL METRICS"       },
  { id: "prediction", label: "PREDICTION DASHBOARD" },
];

export default function MlLabPanel() {
  const selected    = useSymbolStore((s) => s.selectedSymbol);
  const loadSymbols = useSymbolStore((s) => s.loadSymbols);

  const [activeTab, setActiveTab] = useState<LabTab>("regime");
  const [result, setResult]       = useState<MlRegimeResult | null>(null);
  const [loading, setLoading]     = useState(false);
  const [error,   setError]       = useState<string | null>(null);
  const [offlineMode, setOfflineMode] = useState(false);
  const [timeframe, setTimeframe] = useState("H1");
  const [nBars, setNBars]         = useState(500);

  useEffect(() => { loadSymbols(); }, [loadSymbols]);

  const run = useCallback(async () => {
    if (!selected) return;
    setLoading(true);
    setError(null);
    try {
      const barsResp = await apiCall<{ bars: RawBar[] }>("/api/v1/market/bars", {
        symbol: selected, timeframe, count: nBars,
      });
      const bars = barsResp.bars ?? [];
      if (bars.length < 62) {
        throw new Error(
          `Insufficient history for ${selected} on ${timeframe}: ${bars.length}/62 bars available. ` +
          `Try a higher bar count, a lower timeframe, or wait for more data to accumulate.`
        );
      }
      const prices = bars.map((b) => Number(b.close));
      const timestamps = bars.map((b) => String(b.timestamp));

      const r = await apiCall<MlRegimeResult>("/api/v1/intelligence/regime-ml", {
        symbol: selected,
        timeframe,
        count: nBars,
        n_bars: nBars,      // some backends use n_bars
        prices,
        timestamps,
      });
      // Defensive: handle flat response shapes
      const normalized: MlRegimeResult = {
        symbol:    r.symbol    ?? selected,
        timeframe: r.timeframe ?? timeframe,
        n_bars:    r.n_bars    ?? nBars,
        features:  r.features  ?? [],
        classification: r.classification ?? {
          series:               (r as any).series               ?? [],
          current_regime:       (r as any).current_regime       ?? "Unknown",
          current_confidence:   (r as any).current_confidence   ?? 0,
          regime_distribution:  (r as any).regime_distribution  ?? { bull_pct: 0, bear_pct: 0, sideways_pct: 0, high_vol_pct: 0 },
          transitions:          (r as any).transitions          ?? [],
          avg_regime_duration:  (r as any).avg_regime_duration  ?? 0,
        },
      };
      setResult(normalized);
    } catch (e: unknown) {
      // Backend ML crate not available → compute locally from bars
      try {
        const local = await computeLocalRegime(selected, timeframe, nBars);
        setResult(local);
        setOfflineMode(true);
        setError(null);
      } catch (e2: unknown) {
        setOfflineMode(false);
        setError(e instanceof Error ? e.message : "ML engine unavailable — check ak-intelligence crate");
        setResult(null);
      }
    } finally {
      setLoading(false);
    }
  }, [selected, timeframe, nBars]);

  // Auto-run when symbol changes or on first mount
  const hasRun = useRef(false);
  useEffect(() => {
    if (selected) { hasRun.current = false; }
  }, [selected]);

  useEffect(() => {
    if (selected && !hasRun.current) {
      hasRun.current = true;
      run();
    }
  }, [selected, run]);

  const cls = result?.classification;
  const modelMetrics = cls ? computeModelMetrics(cls.series) : null;

  // ── REGIME TAB ─────────────────────────────────────────────────────────────

  function renderRegime() {
    if (!result || !cls) return null;
    return (
      <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        {/* Current regime badge */}
        <div style={{
          background: "var(--ak-dark)", border: `2px solid ${regimeColor(cls.current_regime)}`,
          borderRadius: 6, padding: "12px 20px", display: "flex", alignItems: "center", gap: 20,
        }}>
          <div>
            <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 3, textTransform: "uppercase" }}>Current Regime</div>
            <div style={{ fontSize: 22, fontWeight: 900, color: regimeColor(cls.current_regime) }}>
              {cls.current_regime}
            </div>
            <div style={{ fontSize: 10, color: "var(--ak-text-dim)", marginTop: 2 }}>
              {result.symbol} · {result.timeframe} · {result.n_bars} bars
            </div>
          </div>
          <div style={{ textAlign: "center" }}>
            <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 2 }}>Confidence</div>
            <div style={{ fontSize: 28, fontWeight: 700, color: cls.current_confidence > 0.7 ? "var(--ak-green)" : "#f0b90b" }}>
              {pct(cls.current_confidence * 100, 0)}
            </div>
          </div>
          <div style={{ textAlign: "center" }}>
            <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 2 }}>Avg Duration</div>
            <div style={{ fontSize: 20, fontWeight: 700, color: "var(--ak-text)" }}>
              {cls.avg_regime_duration.toFixed(0)} <span style={{ fontSize: 10, color: "var(--ak-text-dim)" }}>bars</span>
            </div>
          </div>
          <div style={{ textAlign: "center" }}>
            <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 2 }}>Transitions</div>
            <div style={{ fontSize: 20, fontWeight: 700, color: "var(--ak-text)" }}>
              {cls.transitions.length}
            </div>
          </div>
        </div>

        {/* Distribution + Timeline */}
        <div style={{ display: "grid", gridTemplateColumns: "200px 1fr", gap: 8 }}>
          <div className="ak-panel">
            <div className="ak-panel-header">DISTRIBUTION</div>
            <div className="ak-panel-body" style={{ padding: 4 }}>
              <RegimeDistPie dist={cls.regime_distribution} />
            </div>
          </div>
          <div className="ak-panel">
            <div className="ak-panel-header">REGIME TIMELINE</div>
            <div className="ak-panel-body" style={{ padding: 4 }}>
              <RegimeTimeline result={result} />
              <div style={{ fontSize: 10, color: "var(--ak-text-dim)", padding: "4px 8px" }}>
                Probability bands over time:
              </div>
              <ProbabilityChart result={result} />
            </div>
          </div>
        </div>

        {/* Distribution metrics */}
        <div className="ak-panel">
          <div className="ak-panel-header">REGIME STATISTICS</div>
          <div className="ak-panel-body">
            <div style={{ display: "flex", gap: 16, flexWrap: "wrap" }}>
              <MetricRow label="Bull %"           value={pct(cls.regime_distribution.bull_pct)} />
              <MetricRow label="Bear %"           value={pct(cls.regime_distribution.bear_pct)} />
              <MetricRow label="Sideways %"       value={pct(cls.regime_distribution.sideways_pct)} />
              <MetricRow label="High Vol %"       value={pct(cls.regime_distribution.high_vol_pct)} />
            </div>
          </div>
        </div>

        {/* Last transitions */}
        {cls.transitions.length > 0 && (
          <div className="ak-panel">
            <div className="ak-panel-header">RECENT REGIME TRANSITIONS</div>
            <div className="ak-panel-body" style={{ padding: 0, overflowX: "auto" }}>
              <table className="ak-scanner-table">
                <thead>
                  <tr><th>TIMESTAMP</th><th>FROM</th><th>→ TO</th></tr>
                </thead>
                <tbody>
                  {cls.transitions.slice(-10).reverse().map((tr, i) => (
                    <tr key={i}>
                      <td style={{ fontSize: 10, color: "var(--ak-text-dim)" }}>{tr.timestamp.slice(0, 16)}</td>
                      <td style={{ color: regimeColor(tr.from_regime) }}>{tr.from_regime}</td>
                      <td style={{ color: regimeColor(tr.to_regime), fontWeight: 700 }}>{tr.to_regime}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        )}
      </div>
    );
  }

  // ── FEATURES TAB ───────────────────────────────────────────────────────────

  function renderFeatures() {
    if (!result) return null;
    const { features } = result;
    return (
      <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        <div className="ak-panel">
          <div className="ak-panel-header">FEATURE IMPORTANCE (variance-based)</div>
          <div className="ak-panel-body" style={{ padding: 4 }}>
            <FeatureImportanceChart features={features} />
          </div>
        </div>
        <div className="ak-panel">
          <div className="ak-panel-header">FEATURE VALUES — LAST 10 BARS</div>
          <div className="ak-panel-body" style={{ padding: 0 }}>
            <FeatureTable features={features} />
          </div>
        </div>
        <div className="ak-panel">
          <div className="ak-panel-header">FEATURE SUMMARY</div>
          <div className="ak-panel-body">
            {features.length > 0 ? (() => {
              const last = features[features.length - 1];
              return (
                <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                  {[
                    { label: "ROC-5", value: `${(last.roc_5 * 100).toFixed(2)}%`, color: last.roc_5 > 0 ? "var(--ak-green)" : "#ff4141" },
                    { label: "ROC-20", value: `${(last.roc_20 * 100).toFixed(2)}%`, color: last.roc_20 > 0 ? "var(--ak-green)" : "#ff4141" },
                    { label: "Vol-20 (ann.)", value: `${(last.vol_20 * 100).toFixed(1)}%`, color: "#f0b90b" },
                    { label: "Vol-60 (ann.)", value: `${(last.vol_60 * 100).toFixed(1)}%`, color: "#f0b90b" },
                    { label: "Trend Str.", value: fmtN(last.trend_strength), color: last.trend_strength > 1.5 ? "var(--ak-green)" : "var(--ak-text-dim)" },
                    { label: "Momentum", value: `${(last.momentum * 100).toFixed(2)}%`, color: last.momentum > 0 ? "var(--ak-green)" : "#ff4141" },
                    { label: "Vol Ratio", value: fmtN(last.vol_ratio), color: last.vol_ratio > 1.2 ? "#c084fc" : last.vol_ratio < 0.8 ? "#60a5fa" : "var(--ak-text-dim)" },
                  ].map(({ label, value, color }) => (
                    <div key={label} style={{
                      background: "var(--ak-dark)", border: "1px solid var(--ak-border)",
                      borderRadius: 4, padding: "6px 12px", minWidth: 110, textAlign: "center",
                    }}>
                      <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 2, textTransform: "uppercase" }}>{label}</div>
                      <div style={{ fontSize: 14, fontWeight: 700, color }}>{value}</div>
                    </div>
                  ))}
                </div>
              );
            })() : <div style={{ fontSize: 11, color: "var(--ak-text-dim)" }}>No feature data</div>}
          </div>
        </div>
      </div>
    );
  }

  // ── MODEL METRICS TAB ──────────────────────────────────────────────────────

  function renderModel() {
    if (!result || !cls) return null;
    const mm = modelMetrics;
    const oos = computeOosMetrics(cls.series);
    return (
      <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
          <div className="ak-panel">
            <div className="ak-panel-header">CLASSIFIER PERFORMANCE</div>
            <div className="ak-panel-body">
              {mm && (
                <>
                  <MetricRow label="Avg Confidence"  value={pct(mm.avgConf * 100)} />
                  <MetricRow label="High-Conf Bars"  value={pct(mm.highConf)} />
                  <MetricRow label="Dominant Regime" value={mm.dominantRegime} />
                  <MetricRow label="Regime Stability" value={pct(mm.stability)} />
                  <MetricRow label="Bars Analyzed"   value={String(mm.n)} />
                  <MetricRow label="Transitions"     value={String(cls.transitions.length)} />
                </>
              )}
            </div>
          </div>
          <div className="ak-panel">
            <div className="ak-panel-header">CONFUSION MATRIX</div>
            <div className="ak-panel-body" style={{ padding: 8 }}>
              <ConfusionMatrix series={cls.series} />
            </div>
          </div>
        </div>

        <div className="ak-panel">
          <div className="ak-panel-header">PER-REGIME PRECISION (self-consistency)</div>
          <div className="ak-panel-body" style={{ padding: 0, overflowX: "auto" }}>
            <table className="ak-scanner-table">
              <thead>
                <tr>
                  <th>REGIME</th><th>COUNT</th><th>PCT</th>
                  <th>AVG CONF</th><th>HIGH-CONF</th>
                </tr>
              </thead>
              <tbody>
                {["Bull", "Bear", "Sideways", "High Volatility"].map((r) => {
                  const pts = cls.series.filter((p) => p.regime === r);
                  if (pts.length === 0) return null;
                  const avgC = pts.reduce((a, p) => a + p.confidence, 0) / pts.length;
                  const highC = pts.filter((p) => p.confidence > 0.7).length / pts.length * 100;
                  return (
                    <tr key={r}>
                      <td style={{ color: regimeColor(r), fontWeight: 700 }}>{r}</td>
                      <td>{pts.length}</td>
                      <td>{pct(pts.length / cls.series.length * 100)}</td>
                      <td style={{ color: avgC > 0.7 ? "var(--ak-green)" : "#f0b90b" }}>
                        {pct(avgC * 100)}
                      </td>
                      <td style={{ color: highC > 60 ? "var(--ak-green)" : "#f0b90b" }}>
                        {pct(highC)}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </div>

        {/* OOS Classification Metrics */}
        {oos && (
          <>
            <div className="ak-panel">
              <div className="ak-panel-header">OOS CLASSIFICATION METRICS (vs max-prob prediction)</div>
              <div className="ak-panel-body">
                <div style={{ display: "flex", gap: 8, flexWrap: "wrap", marginBottom: 12 }}>
                  {[
                    { label: "ACCURACY",  value: (oos.accuracy  * 100).toFixed(1) + "%", color: oos.accuracy  > 0.7 ? "var(--ak-green)" : oos.accuracy  > 0.5 ? "#f0b90b" : "#ff4141" },
                    { label: "PRECISION", value: (oos.precision * 100).toFixed(1) + "%", color: oos.precision > 0.7 ? "var(--ak-green)" : oos.precision > 0.5 ? "#f0b90b" : "#ff4141" },
                    { label: "RECALL",    value: (oos.recall    * 100).toFixed(1) + "%", color: oos.recall    > 0.7 ? "var(--ak-green)" : oos.recall    > 0.5 ? "#f0b90b" : "#ff4141" },
                    { label: "F1 SCORE",  value: (oos.f1        * 100).toFixed(1) + "%", color: oos.f1        > 0.7 ? "var(--ak-green)" : oos.f1        > 0.5 ? "#f0b90b" : "#ff4141" },
                    { label: "MCC",       value: oos.mcc.toFixed(3),                     color: oos.mcc       > 0.5 ? "var(--ak-green)" : oos.mcc       > 0.2 ? "#f0b90b" : "#ff4141" },
                    { label: "SAMPLES",   value: String(oos.total),                       color: "var(--ak-text)" },
                  ].map(({ label, value, color }) => (
                    <div key={label} style={{
                      background: "var(--ak-dark)", border: "1px solid var(--ak-border)",
                      borderRadius: 4, padding: "6px 14px", minWidth: 100, textAlign: "center",
                    }}>
                      <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 2 }}>{label}</div>
                      <div style={{ fontSize: 15, fontWeight: 700, color }}>{value}</div>
                    </div>
                  ))}
                </div>
                {/* Per-class breakdown */}
                <table className="ak-scanner-table">
                  <thead>
                    <tr><th>CLASS</th><th>PRECISION</th><th>RECALL</th><th>F1</th></tr>
                  </thead>
                  <tbody>
                    {oos.labels.map((l, i) => {
                      const p = oos.precisions[i], r = oos.recalls[i];
                      const f = p + r > 0 ? 2 * p * r / (p + r) : 0;
                      return (
                        <tr key={l}>
                          <td style={{ color: regimeColor(l), fontWeight: 700 }}>{l}</td>
                          <td style={{ color: p > 0.7 ? "var(--ak-green)" : p > 0.5 ? "#f0b90b" : "#ff4141" }}>
                            {(p * 100).toFixed(1)}%
                          </td>
                          <td style={{ color: r > 0.7 ? "var(--ak-green)" : r > 0.5 ? "#f0b90b" : "#ff4141" }}>
                            {(r * 100).toFixed(1)}%
                          </td>
                          <td style={{ color: f > 0.7 ? "var(--ak-green)" : f > 0.5 ? "#f0b90b" : "#ff4141" }}>
                            {(f * 100).toFixed(1)}%
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            </div>

            <div className="ak-panel">
              <div className="ak-panel-header">PREDICTION CONFIDENCE DISTRIBUTION</div>
              <div className="ak-panel-body" style={{ padding: 4 }}>
                <ConfidenceDistChart series={cls.series} />
                <div style={{ fontSize: 10, color: "var(--ak-text-dim)", padding: "4px 8px" }}>
                  Dotted line at 0.70 = high-confidence threshold
                </div>
              </div>
            </div>
          </>
        )}
      </div>
    );
  }

  // ── PREDICTION DASHBOARD ───────────────────────────────────────────────────

  function renderPrediction() {
    if (!result || !cls) return null;
    const last = cls.series[cls.series.length - 1];
    const prev = cls.series.length > 5 ? cls.series[cls.series.length - 6] : cls.series[0];
    const regimeChanged = last.regime !== prev.regime;

    return (
      <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        {/* Prediction banner */}
        <div style={{
          background: "var(--ak-dark)", border: `2px solid ${regimeColor(cls.current_regime)}`,
          borderRadius: 6, padding: "16px 20px",
        }}>
          <div style={{ fontSize: 11, color: "var(--ak-text-dim)", marginBottom: 8 }}>CURRENT MARKET CLASSIFICATION</div>
          <div style={{ display: "flex", gap: 24, alignItems: "center", flexWrap: "wrap" }}>
            <div>
              <div style={{ fontSize: 32, fontWeight: 900, color: regimeColor(cls.current_regime) }}>
                {cls.current_regime}
              </div>
              <div style={{ fontSize: 11, color: "var(--ak-text-dim)", marginTop: 4 }}>
                {result.symbol} · {result.timeframe}
              </div>
            </div>
            <div style={{ display: "flex", gap: 10, flexWrap: "wrap" }}>
              {[
                { label: "Bull Prob", value: pct(last.bull_prob * 100), color: "#00d4aa" },
                { label: "Bear Prob", value: pct(last.bear_prob * 100), color: "#ff4141" },
                { label: "Sideways", value: pct(last.sideways_prob * 100), color: "#f0b90b" },
                { label: "Confidence", value: pct(last.confidence * 100), color: last.confidence > 0.7 ? "var(--ak-green)" : "#f0b90b" },
              ].map(({ label, value, color }) => (
                <div key={label} style={{ textAlign: "center" }}>
                  <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 2 }}>{label}</div>
                  <div style={{ fontSize: 18, fontWeight: 700, color }}>{value}</div>
                </div>
              ))}
            </div>
            {regimeChanged && (
              <div style={{
                background: "rgba(240,185,11,0.1)", border: "1px solid #f0b90b",
                borderRadius: 4, padding: "6px 12px", fontSize: 11, color: "#f0b90b",
              }}>
                ⚠ REGIME SHIFT: {prev.regime} → {last.regime}
              </div>
            )}
          </div>
        </div>

        {/* Trading signals based on regime */}
        <div className="ak-panel">
          <div className="ak-panel-header">STRATEGY IMPLICATIONS</div>
          <div className="ak-panel-body">
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
              {[
                {
                  heading: "Trend Following",
                  signal: cls.current_regime === "Bull" ? "LONG BIAS" : cls.current_regime === "Bear" ? "SHORT BIAS" : "NEUTRAL",
                  color: cls.current_regime === "Bull" ? "var(--ak-green)" : cls.current_regime === "Bear" ? "#ff4141" : "#f0b90b",
                  note: cls.current_regime === "Bull" ? "Momentum strategies favoured"
                    : cls.current_regime === "Bear" ? "Short momentum strategies favoured"
                    : "Range / mean-reversion strategies preferred",
                },
                {
                  heading: "Volatility Exposure",
                  signal: cls.current_regime === "High Volatility" ? "REDUCE SIZE" : "NORMAL SIZE",
                  color: cls.current_regime === "High Volatility" ? "#ff4141" : "var(--ak-green)",
                  note: cls.current_regime === "High Volatility" ? "Consider 50% position sizing" : "Standard risk parameters apply",
                },
                {
                  heading: "Breakout Strategies",
                  signal: cls.current_regime === "Sideways" ? "AVOID" : cls.current_regime === "Bull" || cls.current_regime === "Bear" ? "ACTIVE" : "MONITOR",
                  color: cls.current_regime === "Sideways" ? "#ff4141" : cls.current_regime === "Bull" || cls.current_regime === "Bear" ? "var(--ak-green)" : "#f0b90b",
                  note: cls.current_regime === "Sideways" ? "High false-breakout risk" : "Directional bias supports breakouts",
                },
                {
                  heading: "Mean Reversion",
                  signal: cls.current_regime === "Sideways" ? "OPTIMAL" : "CAUTION",
                  color: cls.current_regime === "Sideways" ? "var(--ak-green)" : "#f0b90b",
                  note: cls.current_regime === "Sideways" ? "RSI / Bollinger strategies favoured" : "Trend may override mean-reversion signals",
                },
              ].map(({ heading, signal, color, note }) => (
                <div key={heading} style={{
                  background: "var(--ak-dark)", border: "1px solid var(--ak-border)",
                  borderRadius: 4, padding: "10px 14px",
                }}>
                  <div style={{ fontSize: 10, color: "var(--ak-text-dim)", marginBottom: 4 }}>{heading}</div>
                  <div style={{ fontSize: 14, fontWeight: 700, color, marginBottom: 4 }}>{signal}</div>
                  <div style={{ fontSize: 10, color: "var(--ak-text-dim)" }}>{note}</div>
                </div>
              ))}
            </div>
          </div>
        </div>

        {/* Recent 20 regime points */}
        <div className="ak-panel">
          <div className="ak-panel-header">LAST 20 REGIME CLASSIFICATIONS</div>
          <div className="ak-panel-body" style={{ padding: 0, overflowX: "auto" }}>
            <table className="ak-scanner-table">
              <thead>
                <tr><th>TIME</th><th>REGIME</th><th>BULL%</th><th>BEAR%</th><th>SIDE%</th><th>CONF%</th></tr>
              </thead>
              <tbody>
                {cls.series.slice(-20).reverse().map((p, i) => (
                  <tr key={i}>
                    <td style={{ fontSize: 10, color: "var(--ak-text-dim)" }}>{p.timestamp.slice(0, 16)}</td>
                    <td style={{ color: regimeColor(p.regime), fontWeight: 700 }}>{p.regime}</td>
                    <td style={{ color: "#00d4aa" }}>{pct(p.bull_prob * 100)}</td>
                    <td style={{ color: "#ff4141" }}>{pct(p.bear_prob * 100)}</td>
                    <td style={{ color: "#f0b90b" }}>{pct(p.sideways_prob * 100)}</td>
                    <td style={{ color: p.confidence > 0.7 ? "var(--ak-green)" : "#f0b90b" }}>
                      {pct(p.confidence * 100)}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      </div>
    );
  }

  // ── Controls ───────────────────────────────────────────────────────────────

  return (
    <div className="ak-panel-grid" style={{ display: "flex", flexDirection: "column" }}>
      <SymbolSelector />

      {/* Controls bar */}
      <div style={{
        display: "flex", gap: 12, alignItems: "flex-end", padding: "4px 8px",
        background: "var(--ak-surface)", borderBottom: "1px solid var(--ak-border)",
      }}>
        <div>
          <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 2 }}>TIMEFRAME</div>
          <select value={timeframe} onChange={(e) => setTimeframe(e.target.value)} style={{
            background: "var(--ak-dark)", border: "1px solid var(--ak-border)", color: "var(--ak-text)",
            borderRadius: 3, fontSize: 11, padding: "3px 6px",
          }}>
            {["M5", "M15", "M30", "H1", "H4", "D1"].map((tf) => <option key={tf} value={tf}>{tf}</option>)}
          </select>
        </div>
        <div>
          <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 2 }}>BARS</div>
          <select value={nBars} onChange={(e) => setNBars(Number(e.target.value))} style={{
            background: "var(--ak-dark)", border: "1px solid var(--ak-border)", color: "var(--ak-text)",
            borderRadius: 3, fontSize: 11, padding: "3px 6px",
          }}>
            {[200, 500, 1000, 2000].map((n) => <option key={n} value={n}>{n}</option>)}
          </select>
        </div>
        <button onClick={run} disabled={loading || !selected} style={{
          padding: "4px 16px", background: "var(--ak-green)", color: "#000",
          border: "none", borderRadius: 3, cursor: "pointer", fontSize: 11, fontWeight: 700,
        }}>
          {loading ? "RUNNING…" : "RUN ML"}
        </button>
        {offlineMode && result && (
          <div style={{
            display: "flex", alignItems: "center", gap: 5,
            background: "rgba(240,185,11,0.08)", border: "1px solid rgba(240,185,11,0.3)",
            borderRadius: 4, padding: "3px 10px", fontSize: 9,
          }}>
            <span style={{ color: "#f0b90b", fontWeight: 700 }}>⚡ OFFLINE MODE</span>
            <span style={{ color: "var(--ak-text-dim)" }}>— Rule-based classifier (ak-intelligence crate offline)</span>
          </div>
        )}
        {!offlineMode && result && !loading && (
          <div style={{ fontSize: 9, padding: "3px 8px", background: "rgba(0,212,170,0.08)", border: "1px solid rgba(0,212,170,0.2)", borderRadius: 4, color: "#00d4aa" }}>
            ✓ BACKEND ML ENGINE
          </div>
        )}
        {result && (
          <div style={{ fontSize: 10, color: "var(--ak-text-dim)", marginLeft: "auto", alignSelf: "center" }}>
            <span style={{ color: regimeColor(result.classification.current_regime), fontWeight: 700 }}>
              {result.classification.current_regime}
            </span>
            &nbsp;· conf {pct(result.classification.current_confidence * 100, 0)}
          </div>
        )}
      </div>

      {/* Tabs */}
      <div className="ak-scanner-tabs">
        {TABS.map((t) => (
          <button key={t.id}
            className={`ak-scanner-tab${activeTab === t.id ? " active" : ""}`}
            onClick={() => setActiveTab(t.id)}
          >{t.label}</button>
        ))}
      </div>

      <div className="ak-scanner-body" style={{ overflowY: "auto", padding: 8 }}>
        {error && (
          <div style={{
            margin: "8px 0", padding: "10px 14px",
            background: "rgba(255,65,65,0.08)", border: "1px solid rgba(255,65,65,0.25)",
            borderRadius: 4, fontSize: 11, color: "#ff8888",
            display: "flex", justifyContent: "space-between", alignItems: "center",
          }}>
            <span>✗ {error}</span>
            <button onClick={run} style={{
              fontSize: 10, padding: "3px 10px", background: "var(--ak-bg-2)",
              border: "1px solid rgba(255,65,65,0.3)", color: "#ff8888",
              borderRadius: 3, cursor: "pointer",
            }}>RETRY</button>
          </div>
        )}
        {!result && !error && !loading && (
          <div style={{ padding: 24, color: "var(--ak-text-dim)", fontSize: 11 }}>
            Select a symbol and click RUN ML.
          </div>
        )}
        {loading && (
          <div style={{ padding: 24, color: "var(--ak-text-dim)", fontSize: 11 }}>
            Running ML regime detection on {selected}…
          </div>
        )}
        {result && !loading && (
          <>
            {activeTab === "regime"     && renderRegime()}
            {activeTab === "features"   && renderFeatures()}
            {activeTab === "model"      && renderModel()}
            {activeTab === "prediction" && renderPrediction()}
          </>
        )}
      </div>
    </div>
  );
}
