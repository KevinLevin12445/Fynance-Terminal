/**
 * AK-TERMINAL — Strategy Lab
 * Motor de backtesting local, institucional, sin dependencia de backend.
 *
 * Estrategias soportadas:
 *  1. MA_CROSSOVER   — SMA fast/slow golden cross
 *  2. VWAP_REVERSION — Desviación de VWAP rolling → reversión a la media
 *  3. ATR_BREAKOUT   — Ruptura del rango N-período con stop ATR
 *  4. MOM_FILTER     — Momentum ROC con filtro de régimen de volatilidad
 *  5. OU_REVERSION   — Z-score estocástico sobre media rodante (spread OU)
 *
 * Execution model: spread + comisión por lote + slippage bps
 * Position sizing: riesgo fijo % de equity / stop ATR
 * Métricas: Sharpe, Sortino, Calmar, Profit Factor, Win Rate, R:R, Expectancy
 */

import React, { useCallback, useEffect, useRef, useState } from "react";
import Plot from "react-plotly.js";
import { apiCall } from "../../api/client";

// ── Types ──────────────────────────────────────────────────────────────────────

interface Bar {
  timestamp: string;
  open: number;
  high: number;
  low: number;
  close: number;
  volume: number;
}

interface Trade {
  entry_ts: string;
  exit_ts: string;
  side: "long" | "short";
  entry: number;
  exit: number;
  stop: number;
  qty: number;
  pnl: number;
  pnl_pct: number;
  rr: number;  // actual R:R achieved
  bars_held: number;
}

interface EquityPoint { ts: string; equity: number; dd: number }

interface LabMetrics {
  total_return: number;
  net_profit: number;
  sharpe: number;
  sortino: number;
  calmar: number;
  max_dd: number;
  win_rate: number;
  profit_factor: number;
  total_trades: number;
  avg_rr: number;
  expectancy: number;
  avg_bars_held: number;
  gross_profit: number;
  gross_loss: number;
  largest_win: number;
  largest_loss: number;
  consec_losses: number;
  kill_switch_trips: number;  // times the dd_kill_pct circuit breaker engaged (0 if disabled/never tripped)
}

interface LabResult {
  metrics: LabMetrics;
  equity_curve: EquityPoint[];
  trades: Trade[];
}

type StrategyType = "MA_CROSSOVER" | "VWAP_REVERSION" | "ATR_BREAKOUT" | "MOM_FILTER" | "OU_REVERSION" | "ARC" | "CUSTOM";

interface StrategyParams {
  // MA Crossover
  fast_period?: number;
  slow_period?: number;
  // VWAP Reversion
  vwap_window?: number;
  vwap_thresh?: number;   // sigma threshold
  // ATR Breakout
  break_period?: number;
  break_mult?: number;
  // Momentum Filter
  roc_period?: number;
  roc_thresh?: number;
  vol_period?: number;
  vol_thresh?: number;
  // OU Reversion
  ou_window?: number;
  ou_entry_z?: number;
  ou_exit_z?: number;
  // ARC (AKTS-3) — Adaptive Regime Composite
  arc_hurst_win?: number;
  arc_bb_period?: number;
  arc_bb_std?: number;
  arc_dc_period?: number;
  arc_rsi_period?: number;
  arc_atr_period?: number;
  arc_sl_trend?: number;
  arc_sl_rev?: number;
  arc_tp_rev?: number;
  arc_vol_crisis?: number;
}

interface WFResult {
  fold: number;
  is_bars: number;
  oos_bars: number;
  is_sharpe: number;
  oos_sharpe: number;
  is_return: number;
  oos_return: number;
  oos_dd: number;
  passed: boolean;
}

interface ExecConfig {
  initial_capital: number;
  risk_pct: number;
  spread_bps: number;
  commission: number;
  slippage_bps: number;
  atr_stop_mult: number;
  atr_period: number;
  max_position: number;
  allow_short: boolean;
  dd_kill_pct: number;
}

const DEFAULT_CUSTOM_CODE = `// bars: { timestamp, open, high, low, close, volume }[]
// params: the JSON object from "Custom Params" below
// Return an array the SAME LENGTH as bars:
//   1  = go long   -1 = go short   0 = flat / no signal
function signal(bars, params) {
  const period = params.period || 20;
  const closes = bars.map(b => b.close);
  return closes.map((c, i) => {
    if (i < period) return 0;
    const slice = closes.slice(i - period, i);
    const sma = slice.reduce((a, b) => a + b, 0) / period;
    if (c > sma) return 1;
    if (c < sma) return -1;
    return 0;
  });
}`;

// ── Strategy metadata ─────────────────────────────────────────────────────────

const STRATEGY_META: Record<StrategyType, {
  label: string; desc: string; color: string;
  defaultParams: StrategyParams;
  paramSchema: { key: keyof StrategyParams; label: string; min: number; max: number; step: number }[];
}> = {
  MA_CROSSOVER: {
    label: "MA Crossover", color: "#00d4aa", desc: "SMA Golden/Death Cross — trend following",
    defaultParams: { fast_period: 10, slow_period: 30 },
    paramSchema: [
      { key: "fast_period", label: "Fast Period", min: 3, max: 50, step: 1 },
      { key: "slow_period", label: "Slow Period", min: 10, max: 200, step: 5 },
    ],
  },
  VWAP_REVERSION: {
    label: "VWAP Reversion", color: "#4a9eff", desc: "Fade price deviations from rolling VWAP (mean-reversion)",
    defaultParams: { vwap_window: 20, vwap_thresh: 0.005 },
    paramSchema: [
      { key: "vwap_window", label: "VWAP Window", min: 5, max: 100, step: 5 },
      { key: "vwap_thresh", label: "Threshold %", min: 0.001, max: 0.03, step: 0.001 },
    ],
  },
  ATR_BREAKOUT: {
    label: "ATR Breakout", color: "#f0b90b", desc: "N-bar Donchian breakout with ATR trailing stop",
    defaultParams: { break_period: 20, break_mult: 1.5 },
    paramSchema: [
      { key: "break_period", label: "Break Period", min: 5, max: 100, step: 5 },
      { key: "break_mult", label: "ATR Mult", min: 0.5, max: 5, step: 0.25 },
    ],
  },
  MOM_FILTER: {
    label: "Momentum + Vol Filter", color: "#ff8c00", desc: "ROC momentum filtered by low-volatility regime",
    defaultParams: { roc_period: 20, roc_thresh: 0.01, vol_period: 14, vol_thresh: 0.20 },
    paramSchema: [
      { key: "roc_period", label: "ROC Period", min: 5, max: 60, step: 5 },
      { key: "roc_thresh", label: "ROC Thresh", min: 0.002, max: 0.05, step: 0.002 },
      { key: "vol_period", label: "Vol Period", min: 5, max: 30, step: 5 },
      { key: "vol_thresh", label: "Max Vol/Price", min: 0.005, max: 0.05, step: 0.005 },
    ],
  },
  OU_REVERSION: {
    label: "OU Mean Reversion", color: "#c084fc", desc: "Ornstein-Uhlenbeck Z-score based statistical reversion",
    defaultParams: { ou_window: 30, ou_entry_z: 2.0, ou_exit_z: 0.5 },
    paramSchema: [
      { key: "ou_window", label: "OU Window", min: 10, max: 100, step: 5 },
      { key: "ou_entry_z", label: "Entry Z", min: 1.0, max: 4.0, step: 0.25 },
      { key: "ou_exit_z", label: "Exit Z", min: 0.0, max: 1.5, step: 0.1 },
    ],
  },
  ARC: {
    label: "AKTS-3 ARC ★", color: "#00ffcc",
    desc: "Adaptive Regime Composite — auto-detect trend/reversion + crisis filter (Hurst + BB + Donchian + RSI)",
    defaultParams: {
      arc_hurst_win: 40, arc_bb_period: 20, arc_bb_std: 2.0,
      arc_dc_period: 20, arc_rsi_period: 14, arc_atr_period: 14,
      arc_sl_trend: 2.5, arc_sl_rev: 1.5, arc_tp_rev: 2.0, arc_vol_crisis: 0.90,
    },
    paramSchema: [
      { key: "arc_hurst_win", label: "Hurst Window", min: 20, max: 100, step: 10 },
      { key: "arc_bb_period", label: "BB Period", min: 10, max: 50, step: 5 },
      { key: "arc_bb_std", label: "BB Std Dev", min: 1.5, max: 3.0, step: 0.25 },
      { key: "arc_dc_period", label: "Donchian Per", min: 10, max: 50, step: 5 },
      { key: "arc_rsi_period", label: "RSI Period", min: 7, max: 21, step: 1 },
      { key: "arc_atr_period", label: "ATR Period", min: 7, max: 21, step: 1 },
      { key: "arc_vol_crisis", label: "Vol Crisis %", min: 0.7, max: 0.99, step: 0.05 },
    ],
  },
  CUSTOM: {
    label: "Custom / Import ✎", color: "#ff66cc",
    desc: "Tu propio código JS (signal) o una estrategia importada desde archivo",
    defaultParams: {},
    paramSchema: [],
  },
};

const TIMEFRAMES = ["M5", "M15", "M30", "H1", "H4", "D1"];

function metricColor(v: number, type: "sharpe" | "ret" | "dd" | "wr" | "pf") {
  if (type === "sharpe") return v >= 1.5 ? "#00d4aa" : v >= 0.5 ? "#f0b90b" : "#ff4141";
  if (type === "ret") return v >= 0 ? "#00d4aa" : "#ff4141";
  if (type === "dd") return v <= 0.1 ? "#00d4aa" : v <= 0.2 ? "#f0b90b" : "#ff4141";
  if (type === "wr") return v >= 0.6 ? "#00d4aa" : v >= 0.45 ? "#f0b90b" : "#ff4141";
  if (type === "pf") return v >= 1.5 ? "#00d4aa" : v >= 1.0 ? "#f0b90b" : "#ff4141";
  return "var(--ak-text)";
}

// ── Monte Carlo (bootstrap sobre returns reales) ───────────────────────────

interface MCStats {
  p5: number; p25: number; p50: number; p75: number; p95: number;
  prob_profit: number; prob_dd_20: number; expected_ret: number;
}



// ── Main Component ─────────────────────────────────────────────────────────────

export default function StrategyLabPanel() {
  const [strat, setStrat] = useState<StrategyType>("ATR_BREAKOUT");
  const [params, setParams] = useState<StrategyParams>(STRATEGY_META.ATR_BREAKOUT.defaultParams);
  const [symbol, setSymbol] = useState("XAUUSD");
  const [tf, setTf] = useState("H1");
  const [barCount, setBarCount] = useState(1000);
  const [capital, setCapital] = useState(10000);
  const [riskPct, setRiskPct] = useState(1.0);
  const [spread, setSpread] = useState(1.5);
  const [comm, setComm] = useState(7.0);
  const [slip, setSlip] = useState(0.5);
  const [atrMult, setAtrMult] = useState(1.5);
  const [atrPer, setAtrPer] = useState(14);
  const [allowSh, setAllowSh] = useState(true);
  const [ddKill, setDdKill] = useState(0);  // 0 = disabled. Set >0 (e.g. 3) to hard-cap drawdown.
  const [wfFolds, setWfFolds] = useState(5);
  const [showWF, setShowWF] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<LabResult | null>(null);
  const [mcResult, setMcResult] = useState<MCStats | null>(null);
  const [wfResult, setWfResult] = useState<WFResult[] | null>(null);
  const [tab, setTab] = useState<"curve" | "trades" | "wf" | "mc">("curve");
  const [customCode, setCustomCode] = useState(DEFAULT_CUSTOM_CODE);
  const [customParamsText, setCustomParamsText] = useState("{\n  \"period\": 20\n}");
  const fileInputRef = useRef<HTMLInputElement>(null);
  const workerRef = useRef<Worker | null>(null);

  useEffect(() => {
    return () => {
      if (workerRef.current) {
        workerRef.current.terminate();
        workerRef.current = null;
      }
    };
  }, []);

  const meta = STRATEGY_META[strat];

  function handleStratChange(s: StrategyType) {
    setStrat(s);
    setParams(STRATEGY_META[s].defaultParams);
    setResult(null); setWfResult(null);
  }

  function handleFileImport(e: React.ChangeEvent<HTMLInputElement>) {
    const file = e.target.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      const text = String(reader.result ?? "");
      try {
        if (file.name.toLowerCase().endsWith(".json")) {
          const obj = JSON.parse(text);
          if (typeof obj.code === "string") setCustomCode(obj.code);
          if (obj.params !== undefined) setCustomParamsText(JSON.stringify(obj.params, null, 2));
          if (typeof obj.code !== "string" && obj.params === undefined) {
            // whole file is just a params object
            setCustomParamsText(JSON.stringify(obj, null, 2));
          }
          // Optional exec block — restores risk/sizing/kill-switch config exactly
          // as the strategy author intended, so importing never silently
          // inherits whatever was left on screen from a previous run.
          const ex = obj.exec;
          if (ex && typeof ex === "object") {
            if (typeof ex.symbol === "string") setSymbol(ex.symbol);
            if (typeof ex.timeframe === "string") setTf(ex.timeframe);
            if (typeof ex.bar_count === "number") setBarCount(ex.bar_count);
            if (typeof ex.initial_capital === "number") setCapital(ex.initial_capital);
            if (typeof ex.risk_pct === "number") setRiskPct(ex.risk_pct);
            if (typeof ex.spread_bps === "number") setSpread(ex.spread_bps);
            if (typeof ex.commission === "number") setComm(ex.commission);
            if (typeof ex.slippage_bps === "number") setSlip(ex.slippage_bps);
            if (typeof ex.atr_stop_mult === "number") setAtrMult(ex.atr_stop_mult);
            if (typeof ex.atr_period === "number") setAtrPer(ex.atr_period);
            if (typeof ex.allow_short === "boolean") setAllowSh(ex.allow_short);
            if (typeof ex.dd_kill_pct === "number") setDdKill(ex.dd_kill_pct);
          }
        } else {
          // .js / .ts / plain text → treat as the signal() source
          setCustomCode(text);
        }
        setStrat("CUSTOM");
        setError(null);
      } catch {
        setError("No se pudo importar el archivo — JSON inválido o formato no reconocido.");
      }
    };
    reader.readAsText(file);
    e.target.value = "";
  }

  function handleExportStrategy() {
    let parsedParams: unknown = {};
    try { parsedParams = customParamsText.trim() ? JSON.parse(customParamsText) : {}; } catch { /* export raw anyway */ }
    const payload = {
      name: "custom-strategy",
      exported_at: new Date().toISOString(),
      code: customCode,
      params: parsedParams,
      exec: {
        symbol, timeframe: tf, bar_count: barCount,
        initial_capital: capital, risk_pct: riskPct,
        spread_bps: spread, commission: comm, slippage_bps: slip,
        atr_stop_mult: atrMult, atr_period: atrPer,
        allow_short: allowSh, dd_kill_pct: ddKill,
      },
    };
    const blob = new Blob([JSON.stringify(payload, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url; a.download = "ak-strategy-custom.json";
    a.click();
    URL.revokeObjectURL(url);
  }

  const run = useCallback(async () => {
    setLoading(true); setError(null); setResult(null); setWfResult(null);
    try {
      const resp = await apiCall<{ bars: Bar[] }>("/api/v1/market/bars", {
        symbol, timeframe: tf, count: barCount,
      });
      const bars = (resp.bars ?? []).map((b) => ({
        timestamp: String(b.timestamp),
        open: Number(b.open), high: Number(b.high),
        low: Number(b.low), close: Number(b.close),
        volume: Number(b.volume) || 1,
      }));
      if (bars.length < 50) throw new Error(`Only ${bars.length} bars — need ≥50. Check MT5 connection.`);

      const exec: ExecConfig = {
        initial_capital: capital, risk_pct: riskPct, spread_bps: spread,
        commission: comm, slippage_bps: slip, atr_stop_mult: atrMult,
        atr_period: atrPer, max_position: 1, allow_short: allowSh,
        dd_kill_pct: ddKill,
      };

      if (workerRef.current) {
        workerRef.current.terminate();
        workerRef.current = null;
      }

      const worker = new Worker(
        new URL("../../workers/strategyWorker.ts", import.meta.url),
        { type: "module" }
      );
      workerRef.current = worker;

      worker.onmessage = (e: MessageEvent) => {
        const { type, result: bt, mcResult: mc, wfResult: wf, error: err } = e.data;
        worker.terminate();
        if (workerRef.current === worker) workerRef.current = null;
        setLoading(false);
        if (type === "ERROR") {
          setError(err);
          return;
        }
        setResult(bt);
        setMcResult(mc);
        if (showWF && wf) {
          setWfResult(wf);
          setTab("wf");
        } else {
          setTab("curve");
        }
      };

      worker.onerror = (e) => {
        worker.terminate();
        if (workerRef.current === worker) workerRef.current = null;
        setLoading(false);
        setError(e.message || "Error al ejecutar worker de estrategia.");
      };

      worker.postMessage({
        bars, strat, params, customCode, customParamsText,
        exec, showWF, wfFolds,
      });
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : String(e));
      setLoading(false);
    }
  }, [strat, params, symbol, tf, barCount, capital, riskPct, spread, comm, slip, atrMult, atrPer, allowSh, ddKill, showWF, wfFolds, customCode, customParamsText]);

  const iColor = meta.color;
  const F: React.CSSProperties = { width: "100%", background: "var(--ak-bg-2)", border: "1px solid var(--ak-border)", color: "var(--ak-text)", padding: "4px 7px", fontSize: 11, fontFamily: "var(--ak-font)", borderRadius: 3, outline: "none" };

  return (
    <div style={{ display: "flex", flexDirection: "column", flex: 1, overflow: "hidden" }}>
      {/* Strategy type bar */}
      <div style={{ background: "var(--ak-panel)", borderBottom: "1px solid var(--ak-border)", padding: "6px 10px", display: "flex", gap: 6, flexWrap: "wrap", flexShrink: 0, alignItems: "center" }}>
        <span style={{ fontSize: 9, color: "var(--ak-text-dim)", fontWeight: 700 }}>STRATEGY</span>
        {(Object.keys(STRATEGY_META) as StrategyType[]).map((s) => (
          <button key={s} onClick={() => handleStratChange(s)} style={{ padding: "4px 12px", fontSize: 9, fontWeight: 700, fontFamily: "var(--ak-font)", background: strat === s ? STRATEGY_META[s].color : "var(--ak-bg-2)", border: `1px solid ${STRATEGY_META[s].color}`, color: strat === s ? "#000" : STRATEGY_META[s].color, borderRadius: 3, cursor: "pointer" }}>
            {STRATEGY_META[s].label}
          </button>
        ))}
        <span style={{ fontSize: 9, color: "var(--ak-text-dim)", marginLeft: 6 }}>{meta.desc}</span>
        <input ref={fileInputRef} type="file" accept=".js,.json,.txt" style={{ display: "none" }} onChange={handleFileImport} />
        <button onClick={() => fileInputRef.current?.click()} style={{ marginLeft: "auto", padding: "4px 10px", fontSize: 9, fontWeight: 700, fontFamily: "var(--ak-font)", background: "var(--ak-bg-2)", border: "1px solid var(--ak-border)", color: "var(--ak-text)", borderRadius: 3, cursor: "pointer" }}>
          ⇪ IMPORT STRATEGY
        </button>
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "260px 1fr 280px", gap: 1, flex: 1, background: "var(--ak-border)", overflow: "hidden" }}>
        {/* Config panel */}
        <div style={{ background: "var(--ak-panel)", display: "flex", flexDirection: "column", overflow: "hidden" }}>
          <div className="ak-panel-header" style={{ color: iColor }}>⚙ CONFIG — {meta.label}</div>
          <div style={{ flex: 1, overflowY: "auto", padding: "10px 12px", display: "flex", flexDirection: "column", gap: 10 }}>
            {/* Symbol / TF / Bars */}
            <div style={{ display: "flex", flexDirection: "column", gap: 5 }}>
              <div style={{ fontSize: 9, color: "var(--ak-text-dim)", fontWeight: 700 }}>DATA</div>
              <input value={symbol} onChange={(e) => setSymbol(e.target.value.toUpperCase())} placeholder="XAUUSD" style={F} />
              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 5 }}>
                <select value={tf} onChange={(e) => setTf(e.target.value)} style={F}>
                  {TIMEFRAMES.map((t) => <option key={t}>{t}</option>)}
                </select>
                <select value={barCount} onChange={(e) => setBarCount(Number(e.target.value))} style={F}>
                  {[200, 500, 1000, 2000, 5000].map((v) => <option key={v} value={v}>{v} bars</option>)}
                </select>
              </div>
            </div>

            {/* Strategy params */}
            <div style={{ display: "flex", flexDirection: "column", gap: 5 }}>
              <div style={{ fontSize: 9, color: iColor, fontWeight: 700 }}>STRATEGY PARAMS</div>
              {strat === "CUSTOM" ? (
                <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                  <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                    <span style={{ fontSize: 9, color: "var(--ak-text-dim)" }}>signal(bars, params) — JavaScript</span>
                    <button onClick={handleExportStrategy} style={{ padding: "2px 8px", fontSize: 8, fontWeight: 700, fontFamily: "var(--ak-font)", background: "var(--ak-bg-2)", border: `1px solid ${iColor}`, color: iColor, borderRadius: 3, cursor: "pointer" }}>
                      ⇩ EXPORT
                    </button>
                  </div>
                  <textarea
                    value={customCode}
                    onChange={(e) => setCustomCode(e.target.value)}
                    spellCheck={false}
                    style={{ ...F, height: 220, fontFamily: "var(--ak-mono, monospace)", fontSize: 10.5, lineHeight: 1.5, resize: "vertical", whiteSpace: "pre" }}
                  />
                  <span style={{ fontSize: 9, color: "var(--ak-text-dim)" }}>Custom Params — JSON</span>
                  <textarea
                    value={customParamsText}
                    onChange={(e) => setCustomParamsText(e.target.value)}
                    spellCheck={false}
                    style={{ ...F, height: 60, fontFamily: "var(--ak-mono, monospace)", fontSize: 10.5, resize: "vertical", whiteSpace: "pre" }}
                  />
                  <span style={{ fontSize: 8.5, color: "var(--ak-text-dim)", lineHeight: 1.4 }}>
                    Devuelve un array del mismo largo que <code>bars</code>: 1 = long, -1 = short, 0 = flat.
                    El motor de ejecución (stops ATR, sizing, costos) corre igual que con las estrategias nativas.
                  </span>
                </div>
              ) : (
                meta.paramSchema.map((ps) => (
                  <div key={ps.key} style={{ display: "flex", flexDirection: "column", gap: 2 }}>
                    <div style={{ display: "flex", justifyContent: "space-between", fontSize: 9, color: "var(--ak-text-dim)" }}>
                      <span>{ps.label}</span>
                      <span style={{ color: iColor, fontWeight: 700 }}>{params[ps.key] ?? ps.min}</span>
                    </div>
                    <input type="range" min={ps.min} max={ps.max} step={ps.step} value={Number(params[ps.key] ?? ps.min)}
                      onChange={(e) => setParams((p) => ({ ...p, [ps.key]: Number(e.target.value) }))}
                      style={{ accentColor: iColor, width: "100%" }} />
                  </div>
                ))
              )}
            </div>

            {/* Execution */}
            <div style={{ display: "flex", flexDirection: "column", gap: 5 }}>
              <div style={{ fontSize: 9, color: "var(--ak-text-dim)", fontWeight: 700 }}>EXECUTION</div>
              {[
                { label: "Capital ($)", val: capital, set: setCapital, min: 1000, max: 1000000, step: 1000 },
                { label: "Risk % / Trade", val: riskPct, set: setRiskPct, min: 0.1, max: 5, step: 0.1 },
                { label: "Spread (bps)", val: spread, set: setSpread, min: 0.5, max: 10, step: 0.5 },
                { label: "Commission ($)", val: comm, set: setComm, min: 0, max: 50, step: 1 },
                { label: "Slippage (bps)", val: slip, set: setSlip, min: 0, max: 5, step: 0.25 },
                { label: "ATR Stop ×", val: atrMult, set: setAtrMult, min: 0.5, max: 5, step: 0.25 },
                { label: "ATR Period", val: atrPer, set: setAtrPer, min: 5, max: 30, step: 1 },
              ].map(({ label, val, set, min, max, step }) => (
                <div key={label} style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 6 }}>
                  <span style={{ fontSize: 9, color: "var(--ak-text-dim)", flex: 1 }}>{label}</span>
                  <input type="number" value={val} min={min} max={max} step={step}
                    onChange={(e) => set(Number(e.target.value) as number & typeof set)}
                    style={{ ...F, width: 80 }} />
                </div>
              ))}
              <label style={{ display: "flex", gap: 5, fontSize: 9, color: "var(--ak-text-dim)", alignItems: "center", cursor: "pointer" }}>
                <input type="checkbox" checked={allowSh} onChange={(e) => setAllowSh(e.target.checked)} style={{ accentColor: iColor }} />
                Allow Short
              </label>
              <div style={{ borderTop: "1px solid var(--ak-border)", marginTop: 2, paddingTop: 6, display: "flex", flexDirection: "column", gap: 4 }}>
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 6 }}>
                  <span style={{ fontSize: 9, color: ddKill > 0 ? "#ff4141" : "var(--ak-text-dim)", flex: 1, fontWeight: ddKill > 0 ? 700 : 400 }}>
                    ⛔ DD Kill-Switch (%, 0=off)
                  </span>
                  <input type="number" value={ddKill} min={0} max={20} step={0.5}
                    onChange={(e) => setDdKill(Number(e.target.value))}
                    style={{ ...F, width: 80, borderColor: ddKill > 0 ? "#ff4141" : "var(--ak-border)" }} />
                </div>
                {ddKill > 0 && (
                  <span style={{ fontSize: 8.5, color: "var(--ak-text-dim)", lineHeight: 1.4 }}>
                    Bloquea entradas nuevas si el drawdown desde el último pico ≥ {ddKill}%. Las posiciones abiertas siguen su stop normal. Se reactiva al recuperar por debajo de {(ddKill / 2).toFixed(1)}%.
                  </span>
                )}
              </div>
            </div>

            {/* Walk-forward */}
            <div style={{ display: "flex", flexDirection: "column", gap: 5 }}>
              <label style={{ display: "flex", gap: 5, fontSize: 9, color: "var(--ak-text-dim)", alignItems: "center", cursor: "pointer" }}>
                <input type="checkbox" checked={showWF} onChange={(e) => setShowWF(e.target.checked)} style={{ accentColor: iColor }} />
                Walk-Forward Validation
              </label>
              {showWF && (
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 6 }}>
                  <span style={{ fontSize: 9, color: "var(--ak-text-dim)" }}>Folds</span>
                  <input type="number" value={wfFolds} min={3} max={10} onChange={(e) => setWfFolds(Number(e.target.value))} style={{ ...F, width: 60 }} />
                </div>
              )}
            </div>

            <button onClick={run} disabled={loading} style={{ padding: "12px", background: loading ? "#333" : iColor, color: "#000", border: "none", borderRadius: 4, cursor: loading ? "not-allowed" : "pointer", fontWeight: 800, fontSize: 12, fontFamily: "var(--ak-font)", letterSpacing: 1 }}>
              {loading ? "⟳ RUNNING…" : "▶ RUN BACKTEST"}
            </button>
            {error && <div style={{ fontSize: 10, color: "#ff6b6b", background: "rgba(255,65,65,0.08)", border: "1px solid rgba(255,65,65,0.2)", borderRadius: 4, padding: "8px 10px" }}>⚠ {error}</div>}
          </div>
        </div>

        {/* Center: chart */}
        <div style={{ background: "var(--ak-panel)", display: "flex", flexDirection: "column", overflow: "hidden" }}>
          <div style={{ display: "flex", borderBottom: "1px solid var(--ak-border)", flexShrink: 0 }}>
            {[{ id: "curve", label: "EQUITY CURVE" }, { id: "trades", label: "TRADE LIST" }, { id: "wf", label: "WALK-FORWARD" }, { id: "mc", label: "MONTE CARLO" }].map((t) => (
              <button key={t.id} onClick={() => setTab(t.id as "curve" | "trades" | "wf" | "mc")} style={{ padding: "6px 16px", background: "none", border: "none", cursor: "pointer", fontSize: 10, fontWeight: 700, fontFamily: "var(--ak-font)", color: tab === t.id ? iColor : "var(--ak-text-dim)", borderBottom: tab === t.id ? `2px solid ${iColor}` : "2px solid transparent" }}>
                {t.label}
              </button>
            ))}
          </div>
          <div style={{ flex: 1, overflow: "hidden" }}>
            {tab === "curve" && result && (
              <Plot
                data={[
                  { x: result.equity_curve.map((p) => p.ts), y: result.equity_curve.map((p) => p.equity), type: "scatter", mode: "lines", name: "Equity", line: { color: iColor, width: 2 }, yaxis: "y" },
                  { x: result.equity_curve.map((p) => p.ts), y: result.equity_curve.map((p) => -p.dd), type: "scatter", mode: "lines", name: "Drawdown %", line: { color: "#ff4141", width: 1 }, fill: "tozeroy", fillcolor: "rgba(255,65,65,0.12)", yaxis: "y2" },
                ]}
                layout={{
                  paper_bgcolor: "transparent", plot_bgcolor: "#0d0d0d",
                  font: { color: "#888", family: "Consolas", size: 9 },
                  margin: { t: 8, b: 45, l: 65, r: 55 },
                  xaxis: { gridcolor: "#1a1a1a", tickfont: { size: 8 } },
                  yaxis: { gridcolor: "#1a1a1a", title: "Equity ($)", titlefont: { size: 9 }, side: "left" },
                  yaxis2: { title: "DD (%)", titlefont: { size: 9, color: "#ff4141" }, side: "right", overlaying: "y", gridcolor: "transparent", tickfont: { color: "#ff4141", size: 8 } },
                  legend: { bgcolor: "transparent", font: { size: 8 }, x: 0.01, y: 0.99 },
                  title: { text: `${symbol} ${tf} · ${meta.label} · ${result.trades.length} trades`, font: { size: 10, color: iColor }, x: 0.01 },
                }}
                config={{ displayModeBar: false, responsive: true }}
                style={{ width: "100%", height: "100%" }}
                useResizeHandler
              />
            )}
            {tab === "trades" && result && result.trades.length > 0 && (
              <div style={{ flex: 1, overflowY: "auto", fontSize: 9 }}>
                <table style={{ width: "100%", borderCollapse: "collapse", fontFamily: "var(--ak-mono)" }}>
                  <thead style={{ position: "sticky", top: 0, background: "var(--ak-dark)" }}>
                    <tr>{["#", "Side", "Entry", "Exit", "Stop", "Qty", "P&L", "R:R", "Bars"].map((h) => (
                      <th key={h} style={{ padding: "5px 6px", textAlign: "left", fontSize: 8, color: "var(--ak-text-dim)", borderBottom: "1px solid var(--ak-border)", fontWeight: 700 }}>{h}</th>
                    ))}</tr>
                  </thead>
                  <tbody>
                    {result.trades.map((t, i) => (
                      <tr key={i} style={{ borderBottom: "1px solid rgba(42,42,42,0.4)", background: t.pnl > 0 ? "rgba(0,212,122,0.04)" : "rgba(255,65,65,0.04)" }}>
                        <td style={{ padding: "3px 6px", color: "var(--ak-text-dim)" }}>{i + 1}</td>
                        <td style={{ padding: "3px 6px", color: t.side === "long" ? "#00d4aa" : "#ff8888", fontWeight: 700 }}>{t.side}</td>
                        <td style={{ padding: "3px 6px" }}>{t.entry.toFixed(2)}</td>
                        <td style={{ padding: "3px 6px" }}>{t.exit.toFixed(2)}</td>
                        <td style={{ padding: "3px 6px", color: "var(--ak-text-dim)" }}>{t.stop.toFixed(2)}</td>
                        <td style={{ padding: "3px 6px" }}>{t.qty.toFixed(2)}</td>
                        <td style={{ padding: "3px 6px", color: t.pnl >= 0 ? "#00d4aa" : "#ff4141", fontWeight: 700 }}>{t.pnl >= 0 ? "+" : ""}{t.pnl.toFixed(2)}</td>
                        <td style={{ padding: "3px 6px", color: t.rr >= 1 ? "#00d4aa" : t.rr >= 0 ? "#f0b90b" : "#ff4141" }}>{t.rr.toFixed(2)}</td>
                        <td style={{ padding: "3px 6px", color: "var(--ak-text-dim)" }}>{t.bars_held}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
            {tab === "wf" && wfResult && (
              <div style={{ padding: 10, overflowY: "auto", flex: 1 }}>
                <Plot
                  data={[
                    { x: wfResult.map((f) => `Fold ${f.fold}`), y: wfResult.map((f) => f.is_sharpe), type: "bar", name: "IS Sharpe", marker: { color: "rgba(0,212,170,0.5)" } },
                    { x: wfResult.map((f) => `Fold ${f.fold}`), y: wfResult.map((f) => f.oos_sharpe), type: "bar", name: "OOS Sharpe", marker: { color: wfResult.map((f) => f.passed ? "rgba(0,255,65,0.9)" : "rgba(255,65,65,0.9)") } },
                  ]}
                  layout={{
                    paper_bgcolor: "transparent", plot_bgcolor: "#0d0d0d",
                    font: { color: "#888", family: "Consolas", size: 9 },
                    margin: { t: 30, b: 40, l: 50, r: 10 }, barmode: "group",
                    title: { text: "Walk-Forward: IS vs OOS Sharpe", font: { size: 10, color: iColor }, x: 0.01 },
                    xaxis: { gridcolor: "#1a1a1a" }, yaxis: { gridcolor: "#1a1a1a", zeroline: true, zerolinecolor: "#444" },
                    legend: { bgcolor: "transparent", font: { size: 8 } }, height: 260,
                  }}
                  config={{ displayModeBar: false, responsive: true }} style={{ width: "100%" }} useResizeHandler
                />
                {wfResult.map((f) => (
                  <div key={f.fold} style={{ display: "flex", gap: 10, padding: "5px 8px", borderBottom: "1px solid rgba(42,42,42,0.4)", fontSize: 9, alignItems: "center" }}>
                    <span style={{ color: "var(--ak-text-dim)", minWidth: 40 }}>Fold {f.fold}</span>
                    <span>IS: <strong style={{ color: "#4a9eff" }}>{f.is_sharpe.toFixed(2)}</strong></span>
                    <span>OOS: <strong style={{ color: f.oos_sharpe > 0 ? "#00d4aa" : "#ff4141" }}>{f.oos_sharpe.toFixed(2)}</strong></span>
                    <span style={{ color: "var(--ak-text-dim)" }}>OOS Ret: {(f.oos_return * 100).toFixed(1)}%</span>
                    <span style={{ color: "var(--ak-text-dim)" }}>OOS DD: {(f.oos_dd * 100).toFixed(1)}%</span>
                    <span style={{ marginLeft: "auto", fontWeight: 700, color: f.passed ? "#00d4aa" : "#ff4141" }}>{f.passed ? "✓ PASS" : "✗ FAIL"}</span>
                  </div>
                ))}
                <div style={{ marginTop: 8, padding: "8px 10px", background: "rgba(0,0,0,0.2)", borderRadius: 4, fontSize: 10 }}>
                  OOS Avg Sharpe: <strong style={{ color: iColor }}>{(wfResult.reduce((a, f) => a + f.oos_sharpe, 0) / wfResult.length).toFixed(3)}</strong>
                  &nbsp;·&nbsp; Pass Rate: <strong style={{ color: wfResult.filter((f) => f.passed).length / wfResult.length > 0.6 ? "#00d4aa" : "#ff4141" }}>
                    {(wfResult.filter((f) => f.passed).length / wfResult.length * 100).toFixed(0)}%
                  </strong>
                </div>
              </div>
            )}
            {tab === "mc" && mcResult && (
              <div style={{ padding: "12px 14px", overflowY: "auto", flex: 1, display: "flex", flexDirection: "column", gap: 10 }}>
                <div style={{ fontSize: 11, color: iColor, fontWeight: 700 }}>
                  Monte Carlo Bootstrap — 2,000 iteraciones (shuffled returns)
                </div>
                {/* Percentile bar */}
                <div style={{ background: "var(--ak-dark)", borderRadius: 6, padding: "12px 14px" }}>
                  <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 8 }}>DISTRIBUCIÓN DE RETORNOS FINALES</div>
                  {[
                    { label: "P95 (best)", val: mcResult.p95, color: "#00d4aa" },
                    { label: "P75", val: mcResult.p75, color: "#4a9eff" },
                    { label: "P50 (median)", val: mcResult.p50, color: iColor },
                    { label: "P25", val: mcResult.p25, color: "#f0b90b" },
                    { label: "P5 (worst)", val: mcResult.p5, color: "#ff4141" },
                  ].map(({ label, val, color }) => (
                    <div key={label} style={{ display: "flex", alignItems: "center", gap: 10, marginBottom: 7 }}>
                      <span style={{ fontSize: 9, color: "var(--ak-text-dim)", minWidth: 88 }}>{label}</span>
                      <span style={{ fontSize: 12, fontWeight: 700, color, fontFamily: "var(--ak-mono)", minWidth: 72 }}>
                        {val >= 0 ? "+" : ""}{(val * 100).toFixed(2)}%
                      </span>
                      <div style={{ flex: 1, height: 8, background: "var(--ak-bg-2)", borderRadius: 4, overflow: "hidden" }}>
                        <div style={{ height: "100%", width: `${Math.min(Math.abs(val) * 200, 100)}%`, background: color, borderRadius: 4 }} />
                      </div>
                    </div>
                  ))}
                </div>

                {/* Key probabilities */}
                <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 8 }}>
                  {[
                    { label: "P(Profitable)", val: `${(mcResult.prob_profit * 100).toFixed(1)}%`, color: mcResult.prob_profit > 0.7 ? "#00d4aa" : mcResult.prob_profit > 0.5 ? "#f0b90b" : "#ff4141" },
                    { label: "P(DD > 20%)", val: `${(mcResult.prob_dd_20 * 100).toFixed(1)}%`, color: mcResult.prob_dd_20 < 0.1 ? "#00d4aa" : mcResult.prob_dd_20 < 0.3 ? "#f0b90b" : "#ff4141" },
                    { label: "Expected Ret", val: `${mcResult.expected_ret >= 0 ? "+" : ""}${(mcResult.expected_ret * 100).toFixed(2)}%`, color: mcResult.expected_ret > 0 ? "#00d4aa" : "#ff4141" },
                  ].map(({ label, val, color }) => (
                    <div key={label} style={{ background: "var(--ak-dark)", borderRadius: 5, padding: "10px 12px" }}>
                      <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 4 }}>{label}</div>
                      <div style={{ fontSize: 18, fontWeight: 800, color, fontFamily: "var(--ak-mono)" }}>{val}</div>
                    </div>
                  ))}
                </div>

                <div style={{ fontSize: 9, color: "var(--ak-text-dim)", lineHeight: 1.7, padding: "8px 10px", background: "rgba(0,0,0,0.2)", borderRadius: 4 }}>
                  <strong style={{ color: "var(--ak-text)" }}>Interpretación:</strong> P(Profitable) &gt; 70% + P(DD&gt;20%) &lt; 15% indica robustez estadística.
                  Un spread amplio entre P5 y P95 indica alta sensibilidad al path-dependency — reducir apalancamiento.
                </div>
              </div>
            )}
            {tab === "mc" && !mcResult && result && (
              <div style={{ padding: 24, color: "var(--ak-text-dim)", fontSize: 11 }}>Ejecutando Monte Carlo…</div>
            )}

            {!result && !loading && (
              <div style={{ display: "flex", flexDirection: "column", alignItems: "center", justifyContent: "center", flex: 1, gap: 12, color: "var(--ak-text-dim)", height: "100%" }}>
                <div style={{ fontSize: 32, opacity: 0.3 }}>◈</div>
                <div style={{ fontSize: 11 }}>Configure strategy and click RUN BACKTEST</div>
                <div style={{ fontSize: 10, maxWidth: 300, textAlign: "center", lineHeight: 1.6 }}>Fetches real bars from MT5 · Computes signals locally · Full institutional metrics</div>
              </div>
            )}
          </div>
        </div>

        {/* Right: metrics */}
        <div style={{ background: "var(--ak-panel)", display: "flex", flexDirection: "column", overflow: "hidden" }}>
          <div className="ak-panel-header" style={{ color: iColor }}>PERFORMANCE METRICS</div>
          <div style={{ flex: 1, overflowY: "auto", padding: "8px 12px" }}>
            {result ? (
              <>
                {/* KPI summary */}
                {[
                  { label: "Net Return", val: `${(result.metrics.total_return * 100).toFixed(2)}%`, c: metricColor(result.metrics.total_return, "ret"), big: true },
                  { label: "Net Profit", val: `$${result.metrics.net_profit.toFixed(0)}`, c: metricColor(result.metrics.net_profit, "ret"), big: true },
                ].map(({ label, val, c, big }) => (
                  <div key={label} style={{ borderBottom: "1px solid rgba(42,42,42,0.4)", padding: "6px 0" }}>
                    <div style={{ fontSize: 9, color: "var(--ak-text-dim)" }}>{label}</div>
                    <div style={{ fontSize: big ? 20 : 14, fontWeight: 800, color: c, fontFamily: "var(--ak-mono)" }}>{val}</div>
                  </div>
                ))}
                <div style={{ height: 8 }} />
                {[
                  { label: "Sharpe Ratio", val: result.metrics.sharpe.toFixed(3), c: metricColor(result.metrics.sharpe, "sharpe") },
                  { label: "Sortino Ratio", val: result.metrics.sortino.toFixed(3), c: metricColor(result.metrics.sortino, "sharpe") },
                  { label: "Calmar Ratio", val: result.metrics.calmar.toFixed(3), c: metricColor(result.metrics.calmar, "sharpe") },
                  { label: "Max Drawdown", val: `${(result.metrics.max_dd * 100).toFixed(2)}%`, c: metricColor(result.metrics.max_dd, "dd") },
                  { label: "Win Rate", val: `${(result.metrics.win_rate * 100).toFixed(1)}%`, c: metricColor(result.metrics.win_rate, "wr") },
                  { label: "Profit Factor", val: result.metrics.profit_factor === 999 ? "∞" : result.metrics.profit_factor.toFixed(3), c: metricColor(result.metrics.profit_factor, "pf") },
                  { label: "Avg R:R", val: result.metrics.avg_rr.toFixed(3), c: result.metrics.avg_rr >= 1 ? "#00d4aa" : "#f0b90b" },
                  { label: "Expectancy ($)", val: `$${result.metrics.expectancy.toFixed(2)}`, c: result.metrics.expectancy > 0 ? "#00d4aa" : "#ff4141" },
                  { label: "Total Trades", val: String(result.metrics.total_trades), c: "var(--ak-text)" },
                  { label: "Gross Profit", val: `$${result.metrics.gross_profit.toFixed(0)}`, c: "#00d4aa" },
                  { label: "Gross Loss", val: `$${result.metrics.gross_loss.toFixed(0)}`, c: "#ff4141" },
                  { label: "Largest Win", val: `$${result.metrics.largest_win.toFixed(0)}`, c: "#00d4aa" },
                  { label: "Largest Loss", val: `$${result.metrics.largest_loss.toFixed(0)}`, c: "#ff4141" },
                  { label: "Max Consec. Losses", val: String(result.metrics.consec_losses), c: result.metrics.consec_losses > 5 ? "#ff4141" : "#f0b90b" },
                  { label: "⛔ Kill-Switch Trips", val: ddKill > 0 ? String(result.metrics.kill_switch_trips) : "off", c: result.metrics.kill_switch_trips > 0 ? "#ff4141" : "var(--ak-text-dim)" },
                  { label: "Avg Bars Held", val: result.metrics.avg_bars_held.toFixed(1), c: "var(--ak-text-dim)" },
                ].map(({ label, val, c }) => (
                  <div key={label} style={{ display: "flex", justifyContent: "space-between", padding: "4px 0", borderBottom: "1px solid rgba(42,42,42,0.3)" }}>
                    <span style={{ fontSize: 9, color: "var(--ak-text-dim)" }}>{label}</span>
                    <span style={{ fontSize: 11, fontWeight: 700, color: c, fontFamily: "var(--ak-mono)" }}>{val}</span>
                  </div>
                ))}

                {/* Institutional pass/fail */}
                <div style={{ marginTop: 10, padding: "10px", background: "rgba(0,0,0,0.2)", borderRadius: 4 }}>
                  <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 6, fontWeight: 700 }}>INSTITUTIONAL GATE</div>
                  {[
                    { label: "Sharpe ≥ 1.0", pass: result.metrics.sharpe >= 1.0 },
                    { label: "Max DD ≤ 20%", pass: result.metrics.max_dd <= 0.20 },
                    { label: "Win Rate ≥ 40%", pass: result.metrics.win_rate >= 0.40 },
                    { label: "Profit Factor ≥ 1.2", pass: result.metrics.profit_factor >= 1.2 },
                    { label: "Trades ≥ 30", pass: result.metrics.total_trades >= 30 },
                    { label: "Expectancy > 0", pass: result.metrics.expectancy > 0 },
                  ].map(({ label, pass }) => (
                    <div key={label} style={{ display: "flex", justifyContent: "space-between", marginBottom: 3, fontSize: 9 }}>
                      <span style={{ color: "var(--ak-text-dim)" }}>{label}</span>
                      <span style={{ fontWeight: 700, color: pass ? "#00d4aa" : "#ff4141" }}>{pass ? "✓ PASS" : "✗ FAIL"}</span>
                    </div>
                  ))}
                  <div style={{ marginTop: 8, fontSize: 10, fontWeight: 800, color: [result.metrics.sharpe >= 1.0, result.metrics.max_dd <= 0.20, result.metrics.win_rate >= 0.40, result.metrics.profit_factor >= 1.2, result.metrics.total_trades >= 30, result.metrics.expectancy > 0].filter(Boolean).length >= 5 ? "#00d4aa" : "#ff4141" }}>
                    {[result.metrics.sharpe >= 1.0, result.metrics.max_dd <= 0.20, result.metrics.win_rate >= 0.40, result.metrics.profit_factor >= 1.2, result.metrics.total_trades >= 30, result.metrics.expectancy > 0].filter(Boolean).length}/6 GATES PASSED
                  </div>
                </div>
              </>
            ) : (
              <div style={{ color: "var(--ak-text-dim)", fontSize: 11, textAlign: "center", marginTop: 40 }}>
                Run a backtest to see metrics
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
