/**
 * AK-TERMINAL — Market Tools Panel
 * Tabs: VWAP · RETURN ANOMALY · VOLUME PROFILE · YIELD CURVE
 * Modes: SCALPING | INTRADAY | SWING | POSITION
 *
 * Mode presets auto-configure timeframe and bar count per tool.
 * Return Anomaly replicates the yfinance anomaly detector (pure frontend).
 */

import React, { useCallback, useEffect, useMemo, useState } from "react";
import Plot from "react-plotly.js";
import { apiCall } from "../../api/client";
import { useSymbolStore } from "../../stores/symbolStore";
import { useAutoRefresh } from "../../hooks/useAutoRefresh";
import SymbolSelector from "../SymbolSelector";
import { LoadingBar, PanelError } from "../UxComponents";

// ── Strategy mode presets ──────────────────────────────────────────────────────

type TradingMode = "scalping" | "intraday" | "swing" | "position";
type ToolTab = "vwap" | "anomaly" | "volume";

interface ModePreset {
  label: string;
  color: string;
  desc: string;
  tf: string;
  bars: number;
  vol_window: number;
  anomaly_sigma: number;
  defaultTab: ToolTab;
}

const MODE_PRESETS: Record<TradingMode, ModePreset> = {
  scalping: {
    label: "SCALPING", color: "#ff4141", desc: "M1–M5 · Tight spreads · HFT flow",
    tf: "M5", bars: 100, vol_window: 20, anomaly_sigma: 1.5, defaultTab: "vwap",
  },
  intraday: {
    label: "INTRADAY", color: "#f0b90b", desc: "M15–H1 · Session breakouts · Order flow",
    tf: "H1", bars: 200, vol_window: 20, anomaly_sigma: 2.0, defaultTab: "vwap",
  },
  swing: {
    label: "SWING", color: "#4a9eff", desc: "H4–D1 · Multi-day moves · Macro confluence",
    tf: "D1", bars: 100, vol_window: 14, anomaly_sigma: 2.0, defaultTab: "volume",
  },
  position: {
    label: "POSITION", color: "#c084fc", desc: "W1–MN · Macro regime · Portfolio risk",
    tf: "D1", bars: 500, vol_window: 20, anomaly_sigma: 2.5, defaultTab: "vwap",
  },
};

// ── Types ──────────────────────────────────────────────────────────────────────

interface Bar { timestamp: string; open: number; high: number; low: number; close: number; volume: number }

// ── VWAP — Bandas de Desviación Estándar (Replicating Screenshot) ───────────────

function VwapPanel({ selected, preset: _preset }: { selected: string | null; preset: ModePreset }) {
  const [tf, setTf] = useState("5m");
  const [period, setPeriod] = useState("2d");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [bars, setBars] = useState<Bar[]>([]);

  const barCount = period === "1d" ? 100 : period === "2d" ? 200 : period === "3d" ? 300 : period === "5d" ? 500 : 800;

  const fetchBars = useCallback(async (signal?: AbortSignal) => {
    if (!selected) return;
    setLoading(true); setError(null);
    try {
      const r = await apiCall<{ bars: Bar[] }>("/api/v1/market/bars", { symbol: selected, timeframe: tf, count: barCount });
      if (signal?.aborted) return;
      setBars(r.bars ?? []);
    } catch (e: unknown) {
      if (!signal?.aborted) setError(e instanceof Error ? e.message : "Failed to load market bars");
    } finally {
      if (!signal?.aborted) setLoading(false);
    }
  }, [selected, tf, barCount]);

  // Real-time auto refresh every 5 seconds
  useAutoRefresh((signal) => fetchBars(signal), [fetchBars]);

  // Compute full series of VWAP & Standard Deviation Bands (+1σ to +4σ, -1σ to -4σ)
  const { timestamps, prices, vwapTotalSeries, vwapSessionSeries, p1, m1, p2, m2, p3, m3, p4, m4, lastPt } = useMemo(() => {
    if (bars.length === 0) {
      return { timestamps: [], prices: [], vwapTotalSeries: [], vwapSessionSeries: [], p1: [], m1: [], p2: [], m2: [], p3: [], m3: [], p4: [], m4: [], lastPt: null };
    }

    const ts: string[] = [];
    const px: number[] = [];
    const vTotal: number[] = [];
    const vSess: number[] = [];
    const bandP1: number[] = [], bandM1: number[] = [];
    const bandP2: number[] = [], bandM2: number[] = [];
    const bandP3: number[] = [], bandM3: number[] = [];
    const bandP4: number[] = [], bandM4: number[] = [];

    let cumPV = 0, cumPV2 = 0, cumV = 0;
    const sessMap = new Map<string, { cumPV: number; cumV: number }>();

    for (let i = 0; i < bars.length; i++) {
      const b = bars[i];
      const timeStr = b.timestamp;
      const c = Number(b.close), h = Number(b.high), l = Number(b.low), v = Math.max(Number(b.volume), 1);
      const tp = (h + l + c) / 3;

      cumPV += tp * v;
      cumPV2 += tp * tp * v;
      cumV += v;

      const vwapTot = cumPV / cumV;
      const variance = Math.max(0, cumPV2 / cumV - vwapTot * vwapTot);
      const sd = Math.sqrt(variance);

      // Reset intraday Session VWAP on date boundary
      const dayKey = timeStr.slice(0, 10);
      const sState = sessMap.get(dayKey) ?? { cumPV: 0, cumV: 0 };
      sState.cumPV += tp * v;
      sState.cumV += v;
      sessMap.set(dayKey, sState);

      const vwapS = sState.cumV > 0 ? sState.cumPV / sState.cumV : vwapTot;

      ts.push(timeStr);
      px.push(c);
      vTotal.push(vwapTot);
      vSess.push(vwapS);

      bandP1.push(vwapTot + 1 * sd); bandM1.push(vwapTot - 1 * sd);
      bandP2.push(vwapTot + 2 * sd); bandM2.push(vwapTot - 2 * sd);
      bandP3.push(vwapTot + 3 * sd); bandM3.push(vwapTot - 3 * sd);
      bandP4.push(vwapTot + 4 * sd); bandM4.push(vwapTot - 4 * sd);
    }

    const lastIdx = ts.length - 1;
    const last = {
      time: ts[lastIdx]?.slice(11, 16) ?? "00:00",
      price: px[lastIdx] ?? 0,
      vwapSession: vSess[lastIdx] ?? 0,
      vwapTotal: vTotal[lastIdx] ?? 0,
      p1: bandP1[lastIdx] ?? 0, m1: bandM1[lastIdx] ?? 0,
      p2: bandP2[lastIdx] ?? 0, m2: bandM2[lastIdx] ?? 0,
      p3: bandP3[lastIdx] ?? 0, m3: bandM3[lastIdx] ?? 0,
      p4: bandP4[lastIdx] ?? 0, m4: bandM4[lastIdx] ?? 0,
    };

    return {
      timestamps: ts,
      prices: px,
      vwapTotalSeries: vTotal,
      vwapSessionSeries: vSess,
      p1: bandP1, m1: bandM1,
      p2: bandP2, m2: bandM2,
      p3: bandP3, m3: bandM3,
      p4: bandP4, m4: bandM4,
      lastPt: last,
    };
  }, [bars]);

  const S: React.CSSProperties = {
    background: "#000", border: "1px solid var(--ak-green)",
    color: "var(--ak-green)", padding: "4px 10px", fontSize: 11,
    fontFamily: "var(--ak-font)", borderRadius: 3, outline: "none",
  };

  const endTs = timestamps[timestamps.length - 1] ?? "";

  return (
    <div style={{ display: "flex", flexDirection: "column", flex: 1, background: "#050505", overflow: "hidden", color: "var(--ak-green)" }}>
      {/* Cyberpunk Control Header Bar */}
      <div style={{ display: "flex", alignItems: "center", gap: 14, padding: "8px 14px", background: "#080808", borderBottom: "1px solid #1a1a1a", flexShrink: 0, flexWrap: "wrap" }}>
        <span style={{ fontSize: 11, color: "var(--ak-green)", fontWeight: 700, letterSpacing: 1 }}>
          VWAP — BANDAS DE DESVIACIÓN ESTÁNDAR — {selected ?? "XAUUSD"}
        </span>
      </div>

      <div style={{ display: "flex", alignItems: "center", gap: 16, padding: "6px 14px", background: "#080808", borderBottom: "1px solid #1a1a1a", flexShrink: 0, flexWrap: "wrap" }}>
        <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
          <span style={{ fontSize: 10, color: "var(--ak-green)" }}>Ticker</span>
          <select value={selected ?? ""} style={S}>
            <option value={selected ?? ""}>{selected ?? "GC=F"}</option>
          </select>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
          <span style={{ fontSize: 10, color: "var(--ak-green)" }}>Intervalo</span>
          <select value={tf} onChange={(e) => setTf(e.target.value)} style={S}>
            {["1m", "5m", "15m", "30m", "1h", "4h"].map((t) => <option key={t} value={t}>{t}</option>)}
          </select>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
          <span style={{ fontSize: 10, color: "var(--ak-green)" }}>Período</span>
          <select value={period} onChange={(e) => setPeriod(e.target.value)} style={S}>
            <option value="1d">1d</option>
            <option value="2d">2d</option>
            <option value="3d">3d</option>
            <option value="5d">5d</option>
            <option value="10d">10d</option>
          </select>
        </div>

        <button onClick={() => fetchBars()} style={{ marginLeft: "auto", padding: "4px 12px", background: "none", border: "1px solid var(--ak-green)", color: "var(--ak-green)", borderRadius: 3, cursor: "pointer", fontSize: 11, fontWeight: 700 }}>
          ↻ REFRESH
        </button>
      </div>

      {/* Sub-header Legend & Stats Bar */}
      {lastPt && (
        <div style={{ padding: "6px 14px", background: "#080808", borderBottom: "1px solid #1a1a1a", fontSize: 10, display: "flex", gap: 20, color: "#888" }}>
          <span style={{ color: "var(--ak-green)", fontWeight: 700 }}>VWAP + BANDAS SD · {selected} ({tf})</span>
          <span>Hora: <strong style={{ color: "#fff" }}>{lastPt.time}</strong></span>
          <span>Precio: <strong style={{ color: "#00e5ff" }}>${lastPt.price.toFixed(2)}</strong></span>
          <span>VWAP Sesión: <strong style={{ color: "#ffffff" }}>${lastPt.vwapSession.toFixed(2)}</strong></span>
          <span>VWAP Total: <strong style={{ color: "var(--ak-green)" }}>${lastPt.vwapTotal.toFixed(2)}</strong></span>
        </div>
      )}

      {/* Main Viewport */}
      {loading && <LoadingBar label="Computing VWAP & SD Bands…" />}
      {error && <PanelError message={error} onRetry={fetchBars} />}

      <div style={{ flex: 1, overflow: "hidden" }}>
        {timestamps.length > 0 && (
          <Plot
            data={[
              // SD Bands +4σ / -4σ
              { x: timestamps, y: p4, type: "scatter", mode: "lines", name: "+4 SD", line: { color: "#d500f9", width: 1, dash: "dot" } },
              { x: timestamps, y: m4, type: "scatter", mode: "lines", name: "-4 SD", line: { color: "#d500f9", width: 1, dash: "dot" } },
              // SD Bands +3σ / -3σ
              { x: timestamps, y: p3, type: "scatter", mode: "lines", name: "+3 SD", line: { color: "#ff1744", width: 1 } },
              { x: timestamps, y: m3, type: "scatter", mode: "lines", name: "-3 SD", line: { color: "#ff1744", width: 1 } },
              // SD Bands +2σ / -2σ
              { x: timestamps, y: p2, type: "scatter", mode: "lines", name: "+2 SD", line: { color: "#ff9100", width: 1.2 } },
              { x: timestamps, y: m2, type: "scatter", mode: "lines", name: "-2 SD", line: { color: "#ff9100", width: 1.2 } },
              // SD Bands +1σ / -1σ
              { x: timestamps, y: p1, type: "scatter", mode: "lines", name: "+1 SD", line: { color: "#e040fb", width: 1.2 } },
              { x: timestamps, y: m1, type: "scatter", mode: "lines", name: "-1 SD", line: { color: "#e040fb", width: 1.2 } },

              // VWAP Total (Dashed Green)
              { x: timestamps, y: vwapTotalSeries, type: "scatter", mode: "lines", name: "VWAP Total", line: { color: "#00ff41", width: 1.5, dash: "dash" } },
              // VWAP Sesión (Solid White)
              { x: timestamps, y: vwapSessionSeries, type: "scatter", mode: "lines", name: "VWAP Sesión", line: { color: "#ffffff", width: 1.8 } },
              // Price Line (Cyan)
              { x: timestamps, y: prices, type: "scatter", mode: "lines", name: "Precio", line: { color: "#00e5ff", width: 1.5 }, hovertemplate: "%{x}<br>Precio: $%{y:.2f}<extra></extra>" },
            ]}
            layout={{
              paper_bgcolor: "transparent", plot_bgcolor: "#000000",
              font: { color: "#666", family: "Consolas", size: 9 },
              margin: { t: 15, b: 40, l: 60, r: 60 },
              xaxis: { gridcolor: "#111", tickfont: { size: 9, color: "#666" } },
              yaxis: { gridcolor: "#111", tickfont: { size: 9, color: "#666" }, side: "left" },
              showlegend: false,
              annotations: lastPt ? [
                { x: endTs, y: lastPt.p4, text: "+4 SD", showarrow: false, font: { color: "#d500f9", size: 8 }, xanchor: "left" },
                { x: endTs, y: lastPt.p3, text: "+3 SD", showarrow: false, font: { color: "#ff1744", size: 8 }, xanchor: "left" },
                { x: endTs, y: lastPt.p2, text: "+2 SD", showarrow: false, font: { color: "#ff9100", size: 8 }, xanchor: "left" },
                { x: endTs, y: lastPt.p1, text: "+1 SD", showarrow: false, font: { color: "#e040fb", size: 8 }, xanchor: "left" },
                { x: endTs, y: lastPt.m1, text: "-1 SD", showarrow: false, font: { color: "#e040fb", size: 8 }, xanchor: "left" },
                { x: endTs, y: lastPt.m2, text: "-2 SD", showarrow: false, font: { color: "#ff9100", size: 8 }, xanchor: "left" },
                { x: endTs, y: lastPt.m3, text: "-3 SD", showarrow: false, font: { color: "#ff1744", size: 8 }, xanchor: "left" },
                { x: endTs, y: lastPt.m4, text: "-4 SD", showarrow: false, font: { color: "#d500f9", size: 8 }, xanchor: "left" },
              ] : [],
            }}
            config={{ displayModeBar: false, responsive: true }}
            style={{ width: "100%", height: "100%" }}
            useResizeHandler
          />
        )}
      </div>

      {/* Footer Legend */}
      <div style={{ padding: "4px 14px", background: "#080808", borderTop: "1px solid #1a1a1a", fontSize: 9, color: "#666", display: "flex", gap: 16 }}>
        <span>VWAP Sesión = Σ(TPxV) / Σ(V) por día</span>
        <span>Bandas = VWAP ± n × σ(precio típico)</span>
        <span>Actualización real: 5s</span>
      </div>
    </div>
  );
}

// ── Return Anomaly Panel ───────────────────────────────────────────────────────

interface AnomalyPoint { ts: string; ret: number; isUp: boolean; isDn: boolean }

function AnomalyPanel({ selected, preset }: { selected: string | null; preset: ModePreset }) {
  const [tf,      setTf]      = useState(preset.tf);
  const [cnt,     setCnt]     = useState(preset.bars);
  const [winSz,   setWinSz]   = useState(preset.vol_window);
  const [sigma,   setSigma]   = useState(preset.anomaly_sigma);
  const [loading, setLoading] = useState(false);
  const [error,   setError]   = useState<string | null>(null);
  const [bars,    setBars]    = useState<Bar[]>([]);

  useEffect(() => { setTf(preset.tf); setCnt(preset.bars); setWinSz(preset.vol_window); setSigma(preset.anomaly_sigma); }, [preset]);

  const fetchBars = useCallback(async (signal?: AbortSignal) => {
    if (!selected) return;
    setLoading(true); setError(null);
    try {
      const r = await apiCall<{ bars: Bar[] }>("/api/v1/market/bars", { symbol: selected, timeframe: tf, count: cnt });
      if (signal?.aborted) return;
      setBars(r.bars ?? []);
    } catch (e: unknown) { if (!signal?.aborted) setError(e instanceof Error ? e.message : "Failed"); }
    finally { if (!signal?.aborted) setLoading(false); }
  }, [selected, tf, cnt]);
  // Live cadence: re-scans for new ≥2σ return anomalies every ~20s instead
  // of only at mount/preset change.
  useAutoRefresh((signal) => fetchBars(signal), [fetchBars]);

  const { returns, rollMean, rollStd, anomalies, timestamps } = useMemo(() => {
    if (bars.length < winSz + 2) return { returns: [], rollMean: [], rollStd: [], anomalies: [], timestamps: [] };
    const closes = bars.map((b) => Number(b.close));
    const rets: number[] = [0];
    const ts: string[]   = [bars[0]?.timestamp ?? ""];
    for (let i = 1; i < closes.length; i++) {
      rets.push(closes[i - 1] > 0 ? (closes[i] - closes[i - 1]) / closes[i - 1] : 0);
      ts.push(bars[i].timestamp ?? "");
    }
    const rm: (number | null)[] = [], rs: (number | null)[] = [];
    for (let i = 0; i < rets.length; i++) {
      if (i < winSz - 1) { rm.push(null); rs.push(null); continue; }
      const sl = rets.slice(i - winSz + 1, i + 1);
      const m  = sl.reduce((a, b) => a + b, 0) / sl.length;
      const s  = Math.sqrt(sl.reduce((a, v) => a + (v - m) ** 2, 0) / sl.length);
      rm.push(m); rs.push(s);
    }
    const anoms: AnomalyPoint[] = [];
    for (let i = winSz; i < rets.length; i++) {
      const m = rm[i] ?? 0, s = rs[i] ?? 0;
      if (s > 0) {
        const isUp = rets[i] > m + sigma * s;
        const isDn = rets[i] < m - sigma * s;
        if (isUp || isDn) anoms.push({ ts: ts[i], ret: rets[i], isUp, isDn });
      }
    }
    return { returns: rets, rollMean: rm, rollStd: rs, anomalies: anoms, timestamps: ts };
  }, [bars, winSz, sigma]);

  const S: React.CSSProperties = { background: "var(--ak-bg-2)", border: "1px solid var(--ak-border)", color: "var(--ak-text)", padding: "3px 8px", fontSize: 10, fontFamily: "var(--ak-font)", borderRadius: 3, outline: "none" };

  const upBand  = rollMean.map((m, i) => m !== null && rollStd[i] !== null ? m! + sigma * rollStd[i]! : null);
  const dnBand  = rollMean.map((m, i) => m !== null && rollStd[i] !== null ? m! - sigma * rollStd[i]! : null);
  const upAnoms = anomalies.filter((a) => a.isUp);
  const dnAnoms = anomalies.filter((a) => a.isDn);

  return (
    <div style={{ display: "grid", gridTemplateColumns: "1fr 220px", gap: 1, flex: 1, background: "var(--ak-border)", overflow: "hidden" }}>
      <div style={{ background: "var(--ak-panel)", display: "flex", flexDirection: "column", overflow: "hidden" }}>
        <div className="ak-panel-header" style={{ display: "flex", gap: 10, alignItems: "center", flexShrink: 0 }}>
          <span>RETURN ANOMALY — {selected} {tf}</span>
          <select value={tf} onChange={(e) => setTf(e.target.value)} style={S}>
            {["M1","M5","M15","M30","H1","H4","D1"].map((t) => <option key={t}>{t}</option>)}
          </select>
          <span style={{ fontSize: 9, color: "var(--ak-text-dim)" }}>win</span>
          <input type="number" min={5} max={60} value={winSz} onChange={(e) => setWinSz(Number(e.target.value))} style={{ ...S, width: 52 }} />
          <span style={{ fontSize: 9, color: "var(--ak-text-dim)" }}>σ</span>
          <input type="number" min={1} max={4} step={0.5} value={sigma} onChange={(e) => setSigma(Number(e.target.value))} style={{ ...S, width: 52 }} />
          <button onClick={() => fetchBars()} style={{ padding: "2px 10px", background: preset.color, color: "#000", border: "none", borderRadius: 3, cursor: "pointer", fontSize: 10, fontWeight: 700 }}>↻</button>
        </div>
        {loading && <LoadingBar label="Computing return anomalies…" />}
        {error && <PanelError message={error} onRetry={fetchBars} />}
        <div style={{ flex: 1, overflow: "hidden" }}>
          {returns.length > winSz && (
            <Plot
              data={[
                { x: timestamps, y: returns, type: "scatter", mode: "lines", name: "Returns", line: { color: "#f0b90b", width: 1 } },
                { x: timestamps, y: rollMean, type: "scatter", mode: "lines", name: "Mean", line: { color: "#ff8c00", width: 1, dash: "dot" }, connectgaps: false },
                { x: timestamps, y: upBand, type: "scatter", mode: "lines", name: `+${sigma}σ`, line: { color: "rgba(0,255,65,0.4)", width: 1, dash: "dash" }, connectgaps: false },
                { x: timestamps, y: dnBand, type: "scatter", mode: "lines", name: `-${sigma}σ`, line: { color: "rgba(255,65,65,0.4)", width: 1, dash: "dash" }, connectgaps: false },
                { x: upAnoms.map((a) => a.ts), y: upAnoms.map((a) => a.ret), type: "scatter", mode: "markers", name: "▲ Anomaly", marker: { color: "#ff69b4", size: 7, symbol: "circle" } },
                { x: dnAnoms.map((a) => a.ts), y: dnAnoms.map((a) => a.ret), type: "scatter", mode: "markers", name: "▼ Anomaly", marker: { color: "#00ffff", size: 7, symbol: "circle" } },
              ]}
              layout={{
                paper_bgcolor: "transparent", plot_bgcolor: "#0d0d0d",
                font: { color: "#888", family: "Consolas", size: 9 },
                margin: { t: 10, b: 45, l: 60, r: 10 },
                xaxis: { gridcolor: "#1a1a1a", tickfont: { size: 8 } },
                yaxis: { gridcolor: "#1a1a1a", title: "return", titlefont: { size: 9 }, zeroline: true, zerolinecolor: "#333" },
                legend: { bgcolor: "transparent", font: { size: 8 }, orientation: "h", y: -0.2 },
                shapes: [{ type: "line", x0: 0, x1: 1, xref: "paper", y0: 0, y1: 0, line: { color: "rgba(255,255,255,0.12)", width: 1 } }],
              }}
              config={{ displayModeBar: false, responsive: true }}
              style={{ width: "100%", height: "100%" }}
              useResizeHandler
            />
          )}
          {returns.length <= winSz && !loading && (
            <div style={{ padding: 24, color: "var(--ak-text-dim)", fontSize: 11, textAlign: "center" }}>
              {selected ? `Need >${winSz} bars — try a smaller window or more bars` : "Select a symbol"}
            </div>
          )}
        </div>
      </div>

      {/* Log panel */}
      <div style={{ background: "var(--ak-panel)", display: "flex", flexDirection: "column", overflow: "hidden" }}>
        <div className="ak-panel-header">
          REGISTRO &nbsp;
          <span style={{ color: "#ff69b4", fontSize: 9, fontWeight: 400 }}>▲ {upAnoms.length}</span> &nbsp;
          <span style={{ color: "#00ffff", fontSize: 9, fontWeight: 400 }}>▼ {dnAnoms.length}</span>
        </div>
        <div style={{ flex: 1, overflowY: "auto", padding: "4px 0" }}>
          {[...anomalies].reverse().slice(0, 40).map((a, i) => (
            <div key={i} style={{ display: "flex", justifyContent: "space-between", padding: "3px 8px", borderBottom: "1px solid rgba(42,42,42,0.4)" }}>
              <span style={{ fontSize: 9, color: "var(--ak-text-dim)" }}>{a.ts.slice(5, 16)}</span>
              <span style={{ fontSize: 10, fontWeight: 700, color: a.isUp ? "#ff69b4" : "#00ffff" }}>
                {a.isUp ? "▲" : "▼"} {a.ret > 0 ? "+" : ""}{(a.ret * 100).toFixed(4)}%
              </span>
            </div>
          ))}
          {anomalies.length === 0 && !loading && returns.length > winSz && (
            <div style={{ padding: 16, color: "var(--ak-text-dim)", fontSize: 10, textAlign: "center" }}>
              No anomalies at {sigma}σ threshold
            </div>
          )}
        </div>
        <div style={{ padding: "6px 8px", borderTop: "1px solid var(--ak-border)", fontSize: 9, color: "var(--ak-text-dim)" }}>
          Anomaly = |r| &gt; μ ± {sigma}σ &nbsp; window={winSz}
        </div>
      </div>
    </div>
  );
}

// ── Volume Profile Sessions Panel (Replicating Image 2) ─────────────────────────

function VolumePanel({ selected, preset: _preset }: { selected: string | null; preset: ModePreset }) {
  const [tf, setTf] = useState("15m");
  const [period, setPeriod] = useState("5d");
  const [bins, setBins] = useState(22);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [bars, setBars] = useState<Bar[]>([]);

  const barCount = period === "1d" ? 100 : period === "2d" ? 200 : period === "3d" ? 300 : period === "5d" ? 500 : 800;

  const fetchBars = useCallback(async (signal?: AbortSignal) => {
    if (!selected) return;
    setLoading(true); setError(null);
    try {
      const r = await apiCall<{ bars: Bar[] }>("/api/v1/market/bars", { symbol: selected, timeframe: tf, count: barCount });
      if (signal?.aborted) return;
      setBars(r.bars ?? []);
    } catch (e: unknown) {
      if (!signal?.aborted) setError(e instanceof Error ? e.message : "Failed to load market bars");
    } finally {
      if (!signal?.aborted) setLoading(false);
    }
  }, [selected, tf, barCount]);

  // Real-time auto refresh without mandatory button
  useAutoRefresh((signal) => fetchBars(signal), [fetchBars]);

  // Calculate session profiles and line shapes matching Image 2
  const { priceX, priceY, shapes, annotations } = useMemo(() => {
    if (bars.length === 0) return { priceX: [], priceY: [], shapes: [], annotations: [] };

    const pxX = bars.map((b) => b.timestamp);
    const pxY = bars.map((b) => Number(b.close));

    const sessionsMap = new Map<string, Bar[]>();
    for (const b of bars) {
      const day = b.timestamp.slice(0, 10);
      const list = sessionsMap.get(day) ?? [];
      list.push(b);
      sessionsMap.set(day, list);
    }

    const shapesList: any[] = [];
    const annotationsList: any[] = [];

    for (const [, sessBars] of sessionsMap.entries()) {
      if (sessBars.length === 0) continue;
      const minPx = Math.min(...sessBars.map((b) => Number(b.low)));
      const maxPx = Math.max(...sessBars.map((b) => Number(b.high)));
      if (maxPx <= minPx) continue;

      const step = (maxPx - minPx) / bins;
      const binNodes = Array.from({ length: bins }, (_, i) => ({
        price: minPx + step * i + step / 2,
        buyVol: 0,
        sellVol: 0,
        totalVol: 0,
      }));

      let totalSessVol = 0;
      for (const b of sessBars) {
        const c = Number(b.close), h = Number(b.high), l = Number(b.low), v = Number(b.volume);
        const range = h - l || 1;
        const buyRatio = Math.min(Math.max((c - l) / range, 0.05), 0.95);
        const bVol = v * buyRatio;
        const sVol = v * (1 - buyRatio);
        totalSessVol += v;

        const binIdx = Math.min(Math.floor((c - minPx) / step), bins - 1);
        if (binIdx >= 0 && binIdx < bins) {
          binNodes[binIdx].buyVol += bVol;
          binNodes[binIdx].sellVol += sVol;
          binNodes[binIdx].totalVol += v;
        }
      }

      if (totalSessVol === 0) continue;

      let maxVol = 0, pocIdx = 0;
      binNodes.forEach((node, idx) => {
        if (node.totalVol > maxVol) { maxVol = node.totalVol; pocIdx = idx; }
      });

      const targetVol = totalSessVol * 0.70;
      let currVol = binNodes[pocIdx]?.totalVol ?? 0;
      const vaSet = new Set<number>([pocIdx]);
      let uIdx = pocIdx + 1, dIdx = pocIdx - 1;

      while (currVol < targetVol && (uIdx < bins || dIdx >= 0)) {
        const uVol = uIdx < bins ? binNodes[uIdx].totalVol : -1;
        const dVol = dIdx >= 0 ? binNodes[dIdx].totalVol : -1;
        if (uVol >= dVol && uVol >= 0) { currVol += uVol; vaSet.add(uIdx); uIdx++; }
        else if (dVol >= 0) { currVol += dVol; vaSet.add(dIdx); dIdx--; }
        else break;
      }

      const vaPrices = Array.from(vaSet).map((i) => binNodes[i].price);
      const vahPx = Math.max(...vaPrices);
      const valPx = Math.min(...vaPrices);
      const pocPx = binNodes[pocIdx]?.price ?? minPx;

      const startDate = sessBars[0].timestamp;
      const endDate = sessBars[sessBars.length - 1].timestamp;

      // Session duration in milliseconds
      const startMs = new Date(startDate).getTime();
      const endMs = new Date(endDate).getTime();
      let durationMs = endMs - startMs;
      if (durationMs <= 0 || isNaN(durationMs)) durationMs = 3600_000 * 6;

      const maxBarWidthMs = durationMs * 0.45; // 45% session span

      // Render horizontal Buy (Green) and Sell (Red) volume bars per price bin
      for (let k = 0; k < bins; k++) {
        const node = binNodes[k];
        if (node.totalVol === 0) continue;

        const buyRatio = maxVol > 0 ? node.buyVol / maxVol : 0;
        const sellRatio = maxVol > 0 ? node.sellVol / maxVol : 0;

        const buyWidthMs = buyRatio * maxBarWidthMs;
        const sellWidthMs = sellRatio * maxBarWidthMs;

        const x0 = startDate;
        const x1Buy = new Date(startMs + buyWidthMs).toISOString();
        const x1Sell = new Date(startMs + buyWidthMs + sellWidthMs).toISOString();

        const halfStep = step * 0.45;
        const y0 = node.price - halfStep;
        const y1 = node.price + halfStep;

        // Buy volume bar (Green)
        if (buyWidthMs > 0) {
          shapesList.push({
            type: "rect",
            xref: "x", yref: "y",
            x0, x1: x1Buy,
            y0, y1,
            fillcolor: "rgba(0, 255, 65, 0.70)",
            line: { width: 0 },
          });
        }

        // Sell volume bar (Red)
        if (sellWidthMs > 0) {
          shapesList.push({
            type: "rect",
            xref: "x", yref: "y",
            x0: x1Buy, x1: x1Sell,
            y0, y1,
            fillcolor: "rgba(255, 65, 65, 0.70)",
            line: { width: 0 },
          });
        }
      }

      // POC horizontal line shape across session
      shapesList.push({
        type: "line",
        x0: startDate, x1: endDate,
        y0: pocPx, y1: pocPx,
        line: { color: "#ff8c00", width: 1.5 },
      });
      // VAH / VAL lines
      shapesList.push({
        type: "line",
        x0: startDate, x1: endDate,
        y0: vahPx, y1: vahPx,
        line: { color: "rgba(255,255,255,0.5)", width: 1 },
      });
      shapesList.push({
        type: "line",
        x0: startDate, x1: endDate,
        y0: valPx, y1: valPx,
        line: { color: "rgba(255,255,255,0.5)", width: 1 },
      });

      annotationsList.push({
        x: endDate, y: pocPx,
        text: `POC $${pocPx.toFixed(0)}`,
        showarrow: false,
        font: { color: "#ff8c00", size: 9, family: "Consolas" },
        xanchor: "left",
      });
    }

    return {
      priceX: pxX,
      priceY: pxY,
      shapes: shapesList,
      annotations: annotationsList,
    };
  }, [bars, bins]);

  const lastPrice = bars.length > 0 ? Number(bars[bars.length - 1].close) : 0;

  const S: React.CSSProperties = {
    background: "#000", border: "1px solid var(--ak-green)",
    color: "var(--ak-green)", padding: "4px 10px", fontSize: 11,
    fontFamily: "var(--ak-font)", borderRadius: 3, outline: "none",
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", flex: 1, background: "#050505", overflow: "hidden", color: "var(--ak-green)" }}>
      {/* Cyberpunk Header Bar (Exact match to Image 2) */}
      <div style={{ display: "flex", alignItems: "center", gap: 14, padding: "8px 14px", background: "#080808", borderBottom: "1px solid #1a1a1a", flexShrink: 0, flexWrap: "wrap" }}>
        <span style={{ fontSize: 11, color: "var(--ak-green)", fontWeight: 700, letterSpacing: 1 }}>
          VOLUME PROFILE SESSIONS — ANÁLISIS DE PERFIL DE VOLUMEN POR SESIÓN
        </span>
      </div>

      <div style={{ display: "flex", alignItems: "center", gap: 16, padding: "6px 14px", background: "#080808", borderBottom: "1px solid #1a1a1a", flexShrink: 0, flexWrap: "wrap" }}>
        <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
          <span style={{ fontSize: 10, color: "var(--ak-green)" }}>Ticker</span>
          <select value={selected ?? ""} style={S}>
            <option value={selected ?? ""}>{selected ?? "GC=F"}</option>
          </select>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
          <span style={{ fontSize: 10, color: "var(--ak-green)" }}>Intervalo</span>
          <select value={tf} onChange={(e) => setTf(e.target.value)} style={S}>
            {["1m", "5m", "15m", "30m", "1h", "4h"].map((t) => <option key={t} value={t}>{t}</option>)}
          </select>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
          <span style={{ fontSize: 10, color: "var(--ak-green)" }}>Período</span>
          <select value={period} onChange={(e) => setPeriod(e.target.value)} style={S}>
            <option value="1d">1d</option>
            <option value="2d">2d</option>
            <option value="3d">3d</option>
            <option value="5d">5d</option>
            <option value="10d">10d</option>
          </select>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <span style={{ fontSize: 10, color: "var(--ak-green)" }}>Bins de precio</span>
          <input type="range" min={10} max={50} value={bins} onChange={(e) => setBins(Number(e.target.value))} style={{ accentColor: "var(--ak-green)", width: 120 }} />
          <span style={{ fontSize: 11, fontFamily: "var(--ak-mono)", color: "var(--ak-green)", fontWeight: 700 }}>{bins}</span>
        </div>

        <button onClick={() => fetchBars()} style={{ marginLeft: "auto", padding: "4px 12px", background: "none", border: "1px solid var(--ak-green)", color: "var(--ak-green)", borderRadius: 3, cursor: "pointer", fontSize: 11, fontWeight: 700 }}>
          ↻ REFRESH
        </button>
      </div>

      {/* Main Chart Viewport */}
      {loading && <LoadingBar label="Building session volume profiles…" />}
      {error && <PanelError message={error} onRetry={fetchBars} />}

      <div style={{ flex: 1, overflow: "hidden" }}>
        {priceX.length > 0 && (
          <Plot
            data={[
              {
                x: priceX,
                y: priceY,
                type: "scatter",
                mode: "lines",
                name: `${selected} Price`,
                line: { color: "#f0b90b", width: 1.5 },
                hovertemplate: "%{x}<br>Precio: $%{y:.2f}<extra></extra>",
              },
            ]}
            layout={{
              paper_bgcolor: "transparent", plot_bgcolor: "#000000",
              font: { color: "#666", family: "Consolas", size: 9 },
              margin: { t: 15, b: 40, l: 60, r: 60 },
              xaxis: { gridcolor: "#111", tickfont: { size: 9, color: "#666" } },
              yaxis: { gridcolor: "#111", tickfont: { size: 9, color: "#666" }, side: "left" },
              shapes,
              annotations,
              showlegend: false,
            }}
            config={{ displayModeBar: false, responsive: true }}
            style={{ width: "100%", height: "100%" }}
            useResizeHandler
          />
        )}
      </div>

      {/* Legend Footer */}
      <div style={{ padding: "4px 14px", background: "#080808", borderTop: "1px solid #1a1a1a", fontSize: 9, color: "#666", display: "flex", gap: 16 }}>
        <span>VOLUME PROFILE SESSIONS · {selected} ({tf})</span>
        <span>Precio: ${lastPrice.toFixed(2)}</span>
        <span>POC: naranja</span>
        <span>VAH/VAL: blanco</span>
        <span>barras: buy(verde) / sell(rojo)</span>
      </div>
    </div>
  );
}

// ── Yield Curve Panel — usa el fetcher de Treasury.gov (sin FRED_API_KEY) ─────
// Delega directamente al YieldPanel completo ya implementado en YieldPanel.tsx

// ── Main AiPanel Component ─────────────────────────────────────────────────────

export default function AiPanel() {
  const selected    = useSymbolStore((s) => s.selectedSymbol);
  const loadSymbols = useSymbolStore((s) => s.loadSymbols);

  const [mode, setMode] = useState<TradingMode>("intraday");
  const [tab,  setTab]  = useState<ToolTab>("vwap");

  useEffect(() => { loadSymbols(); }, [loadSymbols]);

  // When mode changes, switch to its preferred default tab
  const handleMode = useCallback((m: TradingMode) => {
    setMode(m);
    setTab(MODE_PRESETS[m].defaultTab);
  }, []);

  const preset = MODE_PRESETS[mode];

  const TABS: { id: ToolTab; label: string }[] = [
    { id: "vwap",    label: "VWAP BANDS"    },
    { id: "anomaly", label: "RETURN ANOMALY" },
    { id: "volume",  label: "VOLUME PROFILE" },
  ];

  return (
    <div style={{ display: "flex", flexDirection: "column", flex: 1, overflow: "hidden" }}>

      {/* Strategy mode bar */}
      <div style={{
        background: "var(--ak-panel)",
        borderBottom: "1px solid var(--ak-border)",
        padding: "6px 10px",
        display: "flex", alignItems: "center", gap: 8, flexShrink: 0, flexWrap: "wrap",
      }}>
        <span style={{ fontSize: 9, color: "var(--ak-text-dim)", fontWeight: 700, letterSpacing: 1 }}>
          STRATEGY
        </span>
        {(Object.entries(MODE_PRESETS) as [TradingMode, ModePreset][]).map(([id, p]) => (
          <button
            key={id}
            onClick={() => handleMode(id)}
            style={{
              padding: "4px 14px",
              background: mode === id ? p.color : "var(--ak-bg-2)",
              border: `1px solid ${mode === id ? p.color : "var(--ak-border)"}`,
              color: mode === id ? "#000" : "var(--ak-text-dim)",
              borderRadius: 3, cursor: "pointer",
              fontSize: 10, fontWeight: 700,
              fontFamily: "var(--ak-font)", letterSpacing: 0.5,
              transition: "all 0.15s",
            }}
          >
            {p.label}
          </button>
        ))}
        <span style={{ fontSize: 9, color: "var(--ak-text-dim)", marginLeft: 6 }}>
          {preset.desc}
        </span>
        <div style={{ marginLeft: "auto" }}>
          <SymbolSelector />
        </div>
      </div>

      {/* Tool tabs */}
      <div style={{
        background: "var(--ak-panel)",
        borderBottom: "1px solid var(--ak-border)",
        display: "flex", flexShrink: 0,
      }}>
        {TABS.map((t) => (
          <button
            key={t.id}
            onClick={() => setTab(t.id)}
            style={{
              padding: "6px 18px",
              background: "none", border: "none", cursor: "pointer",
              fontFamily: "var(--ak-font)", fontSize: 10, fontWeight: 700,
              color: tab === t.id ? preset.color : "var(--ak-text-dim)",
              borderBottom: tab === t.id ? `2px solid ${preset.color}` : "2px solid transparent",
            }}
          >
            {t.label}
          </button>
        ))}
      </div>

      {/* Panel content */}
      <div style={{ flex: 1, overflow: "hidden", display: "flex", flexDirection: "column" }}>
        {tab === "vwap"    && <VwapPanel    selected={selected} preset={preset} />}
        {tab === "anomaly" && <AnomalyPanel selected={selected} preset={preset} />}
        {tab === "volume"  && <VolumePanel  selected={selected} preset={preset} />}
      </div>
    </div>
  );
}
