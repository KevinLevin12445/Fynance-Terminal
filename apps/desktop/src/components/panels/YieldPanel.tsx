/**
 * AK-TERMINAL — Yield Analytics Panel
 *
 * Source: US Treasury XML feed (free, no API key required)
 * URL: https://home.treasury.gov/.../daily_treasury_yield_curve
 *
 * Displays: yield curve chart, 2s10s slope, curvature (butterfly),
 *           regime detection, historical comparison, anomaly signals.
 * Real-time auto-refresh enabled for live market data updates.
 */

import React, { useCallback, useState } from "react";
import Plot from "react-plotly.js";
import { apiCall } from "../../api/client";
import MetricRow from "../MetricRow";
import { useAutoRefresh } from "../../hooks/useAutoRefresh";

// ── Constants ──────────────────────────────────────────────────────────────────

const FIELD_MAP: Record<string, string> = {
  BC_3MONTH: "3M",  BC_6MONTH: "6M",  BC_1YEAR:  "1Y",
  BC_2YEAR:  "2Y",  BC_5YEAR:  "5Y",  BC_7YEAR:  "7Y",
  BC_10YEAR: "10Y", BC_20YEAR: "20Y", BC_30YEAR: "30Y",
};
const TENOR_YEARS: Record<string, number> = {
  "3M": 0.25, "6M": 0.5, "1Y": 1, "2Y": 2,
  "5Y": 5, "7Y": 7, "10Y": 10, "20Y": 20, "30Y": 30,
};
const ORDERED_TENORS = ["3M","6M","1Y","2Y","5Y","7Y","10Y","20Y","30Y"];

// ── Treasury.gov XML fetcher ───────────────────────────────────────────────────

function treasuryUrl(date: Date): string {
  const y = date.getFullYear();
  const m = String(date.getMonth() + 1).padStart(2, "0");
  return `https://home.treasury.gov/resource-center/data-chart-center/interest-rates/pages/xml?data=daily_treasury_yield_curve&field_tdr_date_value=${y}${m}`;
}

function parseYieldsFromXML(text: string): Record<string, number> {
  const yields: Record<string, number> = {};
  for (const [xmlKey, tenor] of Object.entries(FIELD_MAP)) {
    const re = new RegExp(`<[^<>]*:?${xmlKey}[^<>]*>([\\d.]+)<`, "g");
    let lastVal: number | null = null;
    let m: RegExpExecArray | null;
    while ((m = re.exec(text)) !== null) {
      const v = parseFloat(m[1]);
      if (!isNaN(v) && v > 0) lastVal = v;
    }
    if (lastVal !== null) yields[tenor] = lastVal;
  }
  return yields;
}

const CACHE_KEY = "ak_yield_cache";

async function fetchTreasuryXML(date: Date): Promise<Record<string, number>> {
  const resp = await fetch(treasuryUrl(date), { cache: "no-store" });
  if (!resp.ok) throw new Error(`Treasury HTTP ${resp.status}`);
  const text = await resp.text();
  if (text.length < 200) throw new Error("Treasury: empty response");

  const yields = parseYieldsFromXML(text);
  if (Object.keys(yields).length < 3)
    throw new Error(`Treasury: only ${Object.keys(yields).length} tenors found`);
  return yields;
}

async function fetchYields(): Promise<{ data: Record<string, number>; source: string; isCached?: boolean }> {
  const now = new Date();
  for (let delta = 0; delta <= 2; delta++) {
    const d = new Date(now.getFullYear(), now.getMonth() - delta, 1);
    try {
      const data = await fetchTreasuryXML(d);
      localStorage.setItem(CACHE_KEY, JSON.stringify({ data, ts: Date.now() }));
      return { data, source: "US Treasury (Live)", isCached: false };
    } catch { /* try next */ }
  }

  try {
    const raw = localStorage.getItem(CACHE_KEY);
    if (raw) {
      const { data, ts } = JSON.parse(raw) as { data: Record<string, number>; ts: number };
      const ageHours = Math.round((Date.now() - ts) / 3_600_000);
      return { data, source: `Caché Local (hace ${ageHours}h)`, isCached: true };
    }
  } catch { /* ignore */ }

  throw new Error("No hay conexión con el US Treasury ni datos en caché previa.");
}

// ── Local analytics ────────────────────────────────────────────────────────────

function computeAnalytics(y: Record<string, number>) {
  const t2  = y["2Y"]  ?? null;
  const t5  = y["5Y"]  ?? null;
  const t10 = y["10Y"] ?? null;
  const t30 = y["30Y"] ?? null;
  const t3m = y["3M"]  ?? null;

  const slope_2s10s = t2 != null && t10 != null ? t10 - t2 : null;
  const slope_2s30s = t2 != null && t30 != null ? t30 - t2 : null;
  const butterfly   = t2 != null && t5 != null && t10 != null
    ? 2 * t5 - t2 - t10 : null;

  let regime = "—", regime_color = "var(--ak-text-dim)", signal = "—";
  if (slope_2s10s != null) {
    const bps = slope_2s10s * 100;
    if (bps < -20)  { regime = "INVERTED";  regime_color = "#ff4141"; signal = "Recession signal — reduce risk"; }
    else if (bps < 20)  { regime = "FLAT";      regime_color = "#f0b90b"; signal = "Caution — monitor credit spreads"; }
    else if (bps < 100) { regime = "NORMAL";    regime_color = "var(--ak-green)"; signal = "Neutral — standard positioning"; }
    else                { regime = "STEEP";     regime_color = "#4a9eff"; signal = "Risk-on — growth expectations high"; }
  }

  const anomalies: string[] = [];
  if (t3m != null && t10 != null && t10 < t3m - 0.5) {
    anomalies.push(`Deep inversion: 3M (${t3m.toFixed(2)}%) > 10Y (${t10.toFixed(2)}%) by ${((t3m-t10)*100).toFixed(0)}bps`);
  }
  if (butterfly != null && Math.abs(butterfly) > 0.4) {
    anomalies.push(`Butterfly distortion: ${butterfly > 0 ? "belly rich" : "belly cheap"} by ${(Math.abs(butterfly)*100).toFixed(0)}bps`);
  }

  return { slope_2s10s, slope_2s30s, butterfly, regime, regime_color, signal, anomalies };
}

// ── Historical comparator ──────────────────────────────────────────────────────

const REFERENCE_CURVES: Record<string, Partial<Record<string, number>>> = {
  "Pre-GFC 2007": { "3M":5.15,"6M":5.10,"1Y":4.92,"2Y":4.68,"5Y":4.63,"7Y":4.72,"10Y":4.78,"20Y":4.95,"30Y":5.00 },
  "COVID 2020":   { "3M":0.08,"6M":0.09,"1Y":0.10,"2Y":0.15,"5Y":0.39,"7Y":0.59,"10Y":0.73,"20Y":1.11,"30Y":1.37 },
  "Rate Hike 2023":{ "3M":5.10,"6M":5.28,"1Y":5.15,"2Y":4.87,"5Y":4.34,"7Y":4.35,"10Y":4.25,"20Y":4.55,"30Y":4.44},
  "Neutral 2019": { "3M":2.28,"6M":2.35,"1Y":2.38,"2Y":2.40,"5Y":2.35,"7Y":2.41,"10Y":2.43,"20Y":2.61,"30Y":2.88 },
};

// ── Component ──────────────────────────────────────────────────────────────────

export default function YieldPanel() {
  const [yields, setYields]     = useState<Record<string, number>>({});
  const [loading, setLoading]   = useState(true);
  const [error, setError]       = useState<string | null>(null);
  const [updated, setUpdated]   = useState("—");
  const [showRef, setShowRef]   = useState<string | null>(null);
  const [, setBackend] = useState<{ anomalies?: unknown[]; curve?: unknown } | null>(null);

  const loadYields = useCallback(async (signal?: AbortSignal) => {
    setLoading(true); setError(null);
    try {
      const { data: y, source } = await fetchYields();
      if (signal?.aborted) return;
      setYields(y);
      setUpdated(`${new Date().toLocaleTimeString()} · ${source}`);

      const tenors = ORDERED_TENORS
        .filter((t) => y[t] != null)
        .map((t) => TENOR_YEARS[t]);
      const yVals = ORDERED_TENORS
        .filter((t) => y[t] != null)
        .map((t) => y[t]);

      apiCall("/api/v1/yield/curve", {
        currency: "USD", tenors, yields: yVals,
      }).then((r) => { if (!signal?.aborted) setBackend(r as { anomalies?: unknown[]; curve?: unknown }); })
        .catch(() => null);
    } catch (e: unknown) {
      if (!signal?.aborted) {
        setError(`Treasury feed unavailable: ${e instanceof Error ? e.message : String(e)}.`);
      }
    } finally {
      if (!signal?.aborted) setLoading(false);
    }
  }, []);

  // Real-time dynamic auto-refresh
  useAutoRefresh((signal) => loadYields(signal), [loadYields]);

  const analytics = Object.keys(yields).length > 0 ? computeAnalytics(yields) : null;
  const hasData   = Object.keys(yields).length > 0;
  const refCurve  = showRef ? REFERENCE_CURVES[showRef] : null;

  const curveX = ORDERED_TENORS.filter((t) => yields[t] != null);
  const curveY = curveX.map((t) => yields[t]);
  const refX   = refCurve ? curveX.filter((t) => refCurve[t] != null) : [];
  const refY   = refX.map((t) => refCurve![t]!);

  const slope2s10sBps = analytics?.slope_2s10s != null ? analytics.slope_2s10s * 100 : null;

  const SEL: React.CSSProperties = {
    background: "var(--ak-bg-2)", border: "1px solid var(--ak-border)",
    color: "var(--ak-text)", padding: "3px 8px", fontSize: 10,
    fontFamily: "var(--ak-font)", borderRadius: 3, outline: "none",
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", flex: 1, overflow: "hidden" }}>
      {/* Header */}
      <div style={{ display: "flex", alignItems: "center", gap: 10, padding: "6px 12px", background: "var(--ak-dark)", borderBottom: "1px solid var(--ak-border)", flexShrink: 0, flexWrap: "wrap" }}>
        <span style={{ fontSize: 11, color: "var(--ak-green)", fontWeight: 700 }}>
          YIELD ANALYTICS — USD TREASURY CURVE
        </span>
        {analytics && (
          <span style={{ fontSize: 10, padding: "2px 10px", borderRadius: 10, background: "rgba(0,0,0,0.3)", border: `1px solid ${analytics.regime_color}`, color: analytics.regime_color, fontWeight: 700 }}>
            {analytics.regime}
          </span>
        )}
        <span style={{ fontSize: 9, color: "var(--ak-text-dim)", marginLeft: "auto" }}>
          Source: US Treasury &nbsp;·&nbsp; Updated {updated}
        </span>
        <span style={{ fontSize: 9, color: "var(--ak-text-dim)" }}>COMPARE</span>
        <select value={showRef ?? ""} onChange={(e) => setShowRef(e.target.value || null)} style={SEL}>
          <option value="">— none —</option>
          {Object.keys(REFERENCE_CURVES).map((k) => <option key={k}>{k}</option>)}
        </select>
        <button onClick={() => loadYields()} style={{ padding: "3px 10px", background: "var(--ak-bg-2)", border: "1px solid var(--ak-border)", color: "var(--ak-green)", borderRadius: 3, cursor: "pointer", fontSize: 10 }}>↻ REFRESH</button>
      </div>

      {/* Error */}
      {error && (
        <div style={{ margin: "6px 10px", padding: "8px 12px", background: "rgba(255,65,65,0.08)", border: "1px solid rgba(255,65,65,0.2)", borderRadius: 4, fontSize: 10, color: "#ff8888" }}>
          ⚠ {error}
        </div>
      )}
      {loading && <div style={{ padding: "12px 14px", color: "var(--ak-text-dim)", fontSize: 11 }}>Fetching from US Treasury…</div>}

      {/* Main grid */}
      <div style={{ display: "grid", gridTemplateColumns: "260px 1fr 260px", gap: 1, flex: 1, background: "var(--ak-border)", overflow: "hidden" }}>

        {/* Tenor table */}
        <div style={{ background: "var(--ak-panel)", display: "flex", flexDirection: "column", overflow: "hidden" }}>
          <div className="ak-panel-header">USD TREASURY YIELDS</div>
          <div className="ak-panel-body" style={{ overflowY: "auto", flex: 1 }}>
            {ORDERED_TENORS.map((t) => {
              const v = yields[t];
              const max = Math.max(...Object.values(yields), 0.01);
              const refV = refCurve?.[t];
              const diff = v != null && refV != null ? v - refV : null;
              return (
                <div key={t} style={{ display: "flex", alignItems: "center", gap: 6, marginBottom: 7 }}>
                  <span style={{ fontSize: 10, color: "var(--ak-text-dim)", minWidth: 28 }}>{t}</span>
                  <span style={{ fontSize: 13, fontWeight: 700, color: v != null ? "var(--ak-text)" : "#444", minWidth: 52, fontFamily: "var(--ak-mono)" }}>
                    {v != null ? `${v.toFixed(3)}%` : loading ? "…" : "—"}
                  </span>
                  <div style={{ flex: 1, height: 6, background: "var(--ak-bg-2)", borderRadius: 3, overflow: "hidden" }}>
                    <div style={{ height: "100%", width: v != null ? `${(v / max) * 100}%` : "0%", background: v != null && analytics?.slope_2s10s != null && analytics.slope_2s10s < 0 ? "#ff4141" : "var(--ak-green)", borderRadius: 3, transition: "width 0.4s ease" }} />
                  </div>
                  {diff != null && (
                    <span style={{ fontSize: 9, minWidth: 38, textAlign: "right", color: diff > 0 ? "#ff4141" : "var(--ak-green)" }}>
                      {diff > 0 ? "+" : ""}{(diff * 100).toFixed(0)}bp
                    </span>
                  )}
                </div>
              );
            })}
          </div>
        </div>

        {/* Curve chart */}
        <div style={{ background: "var(--ak-panel)", display: "flex", flexDirection: "column", overflow: "hidden" }}>
          <div className="ak-panel-header">YIELD CURVE SHAPE</div>
          <div style={{ flex: 1, overflow: "hidden" }}>
            {hasData && (
              <Plot
                data={[
                  {
                    x: curveX, y: curveY,
                    type: "scatter", mode: "lines+markers", name: "Current",
                    line: { color: analytics?.regime_color ?? "var(--ak-green)", width: 2.5 },
                    marker: { size: 7, color: analytics?.regime_color ?? "var(--ak-green)" },
                    hovertemplate: "%{x}: %{y:.3f}%<extra></extra>",
                  },
                  ...(refCurve ? [{
                    x: refX, y: refY,
                    type: "scatter" as const, mode: "lines+markers" as const,
                    name: showRef ?? "",
                    line: { color: "rgba(240,185,11,0.6)", width: 1.5, dash: "dot" as const },
                    marker: { size: 5, color: "#f0b90b" },
                  }] : []),
                ]}
                layout={{
                  paper_bgcolor: "transparent", plot_bgcolor: "#0d0d0d",
                  font: { color: "#888", family: "Consolas", size: 10 },
                  margin: { t: 10, b: 50, l: 55, r: 20 },
                  xaxis: { gridcolor: "#1a1a1a", title: "Tenor", titlefont: { size: 10 } },
                  yaxis: { gridcolor: "#1a1a1a", title: "Yield (%)", titlefont: { size: 10 },
                    tickformat: ".2f", zeroline: false },
                  legend: { bgcolor: "transparent", font: { size: 9 }, x: 0.01, y: 0.99 },
                  shapes: slope2s10sBps != null && slope2s10sBps < 0 ? [{
                    type: "rect" as const, xref: "paper" as const, yref: "paper" as const,
                    x0: 0, y0: 0, x1: 1, y1: 1,
                    fillcolor: "rgba(255,65,65,0.03)", line: { width: 0 },
                  }] : [],
                  annotations: slope2s10sBps != null ? [{
                    x: 0.5, y: 1, xref: "paper" as const, yref: "paper" as const,
                    text: `2s10s: ${slope2s10sBps > 0 ? "+" : ""}${slope2s10sBps.toFixed(0)} bps`,
                    showarrow: false, font: { color: analytics?.regime_color ?? "#888", size: 10 },
                    xanchor: "center" as const, yanchor: "top" as const,
                  }] : [],
                }}
                config={{ displayModeBar: false, responsive: true }}
                style={{ width: "100%", height: "100%" }}
                useResizeHandler
              />
            )}
            {!hasData && !loading && (
              <div style={{ padding: 24, color: "var(--ak-text-dim)", fontSize: 11, textAlign: "center" }}>
                {error ? "Could not fetch yield curve." : "Loading…"}
              </div>
            )}
          </div>
        </div>

        {/* Analytics panel */}
        <div style={{ background: "var(--ak-panel)", display: "flex", flexDirection: "column", overflow: "hidden" }}>
          <div className="ak-panel-header">CURVE ANALYTICS</div>
          <div className="ak-panel-body" style={{ overflowY: "auto", flex: 1 }}>
            {analytics ? (
              <>
                <div style={{ fontSize: 18, fontWeight: 800, color: analytics.regime_color, marginBottom: 4 }}>
                  {analytics.regime}
                </div>
                <div style={{ fontSize: 10, color: "var(--ak-text-dim)", marginBottom: 12, lineHeight: 1.5 }}>
                  {analytics.signal}
                </div>
                <MetricRow label="2s10s Slope" value={slope2s10sBps != null ? `${slope2s10sBps > 0 ? "+" : ""}${slope2s10sBps.toFixed(1)} bps` : "—"} negative={slope2s10sBps != null && slope2s10sBps < 0} />
                <MetricRow label="2s30s Spread" value={analytics.slope_2s30s != null ? `${(analytics.slope_2s30s * 100).toFixed(1)} bps` : "—"} negative={analytics.slope_2s30s != null && analytics.slope_2s30s < 0} />
                <MetricRow label="Butterfly (2s5s10s)" value={analytics.butterfly != null ? `${(analytics.butterfly * 100).toFixed(1)} bps` : "—"} />
                {yields["5Y"] && yields["2Y"] && (
                  <MetricRow label="2s5s" value={`${((yields["5Y"] - yields["2Y"]) * 100).toFixed(1)} bps`} negative={(yields["5Y"] - yields["2Y"]) < 0} />
                )}
                {yields["10Y"] && yields["3M"] && (
                  <MetricRow label="3M10Y (Estrella)" value={`${((yields["10Y"] - yields["3M"]) * 100).toFixed(1)} bps`} negative={(yields["10Y"] - yields["3M"]) < 0} />
                )}

                <div className="ak-panel-header" style={{ marginTop: 10, marginLeft: -12, marginRight: -12, paddingLeft: 12, borderTop: "1px solid var(--ak-border)" }}>ANOMALIES</div>
                {analytics.anomalies.length === 0 ? (
                  <div style={{ fontSize: 10, color: "var(--ak-text-dim)", marginTop: 6 }}>No anomalies detected.</div>
                ) : analytics.anomalies.map((a, i) => (
                  <div key={i} style={{ fontSize: 9, padding: "5px 8px", marginTop: 5, background: "rgba(255,65,65,0.07)", border: "1px solid rgba(255,65,65,0.2)", borderRadius: 3, color: "#ff8888" }}>
                    ⚠ {a}
                  </div>
                ))}

                <div className="ak-panel-header" style={{ marginTop: 10, marginLeft: -12, marginRight: -12, paddingLeft: 12, borderTop: "1px solid var(--ak-border)" }}>TRADING IMPLICATIONS</div>
                <div style={{ fontSize: 9, color: "var(--ak-text-dim)", lineHeight: 1.7, marginTop: 6 }}>
                  {analytics.regime === "INVERTED" && "• Favor safe-haven assets (Gold, JPY, CHF)\n• Reduce equity & commodity exposure\n• Watch for Fed pivot signals\n• Gold historically benefits: +15%~+30% post-inversion".split("\n").map((l, i) => <div key={i}>{l}</div>)}
                  {analytics.regime === "STEEP" && "• Risk-on mode: commodities, equities supported\n• Gold may lag vs equities\n• Watch for XAUUSD/USD correlation shift\n• DXY weakness probable".split("\n").map((l, i) => <div key={i}>{l}</div>)}
                  {analytics.regime === "FLAT" && "• Transitional regime — increase hedges\n• Gold as uncertainty hedge\n• Monitor 2s10s for inversion signal\n• Reduce leverage".split("\n").map((l, i) => <div key={i}>{l}</div>)}
                  {analytics.regime === "NORMAL" && "• Standard cross-asset correlations hold\n• Gold driven by USD and real rates\n• Normal risk positioning appropriate\n• Watch inflation data".split("\n").map((l, i) => <div key={i}>{l}</div>)}
                </div>
              </>
            ) : !loading && (
              <div style={{ color: "var(--ak-text-dim)", fontSize: 11 }}>Awaiting yield data…</div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
