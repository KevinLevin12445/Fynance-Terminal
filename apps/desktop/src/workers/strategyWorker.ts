/**
 * AK-TERMINAL — Strategy Lab Worker
 * Dedicated Web Worker for quantitative strategy compilation, backtesting,
 * Monte Carlo bootstrap simulations, and Walk-Forward validation.
 *
 * Runs off the main React UI thread to prevent interface freezing during
 * intensive calculations or large historical bar sets.
 */

export interface Bar {
  timestamp: string;
  open: number;
  high: number;
  low: number;
  close: number;
  volume: number;
}

export interface Trade {
  entry_ts: string;
  exit_ts: string;
  side: "long" | "short";
  entry: number;
  exit: number;
  stop: number;
  qty: number;
  pnl: number;
  pnl_pct: number;
  rr: number;
  bars_held: number;
}

export interface EquityPoint {
  ts: string;
  equity: number;
  dd: number;
}

export interface LabMetrics {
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
  kill_switch_trips: number;
}

export interface LabResult {
  metrics: LabMetrics;
  equity_curve: EquityPoint[];
  trades: Trade[];
}

export type StrategyType =
  | "MA_CROSSOVER"
  | "VWAP_REVERSION"
  | "ATR_BREAKOUT"
  | "MOM_FILTER"
  | "OU_REVERSION"
  | "ARC"
  | "CUSTOM";

export interface StrategyParams {
  fast_period?: number;
  slow_period?: number;
  vwap_window?: number;
  vwap_thresh?: number;
  break_period?: number;
  break_mult?: number;
  roc_period?: number;
  roc_thresh?: number;
  vol_period?: number;
  vol_thresh?: number;
  ou_window?: number;
  ou_entry_z?: number;
  ou_exit_z?: number;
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

export interface ExecConfig {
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

export interface MCStats {
  p5: number;
  p25: number;
  p50: number;
  p75: number;
  p95: number;
  prob_profit: number;
  prob_dd_20: number;
  expected_ret: number;
}

export interface WFResult {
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

// ── Math Helpers ─────────────────────────────────────────────────────────────

function sma(prices: number[], w: number): number[] {
  return prices.map((_, i) =>
    i < w - 1 ? NaN : prices.slice(i - w + 1, i + 1).reduce((a, b) => a + b, 0) / w
  );
}

function atr(bars: Bar[], w: number): number[] {
  const tr: number[] = [0];
  for (let i = 1; i < bars.length; i++) {
    const hl = bars[i].high - bars[i].low;
    const hcp = Math.abs(bars[i].high - bars[i - 1].close);
    const lcp = Math.abs(bars[i].low - bars[i - 1].close);
    tr.push(Math.max(hl, hcp, lcp));
  }
  const result: number[] = new Array(bars.length).fill(NaN);
  let sum = tr.slice(0, w).reduce((a, b) => a + b, 0);
  result[w - 1] = sum / w;
  for (let i = w; i < bars.length; i++) {
    result[i] = (result[i - 1] * (w - 1) + tr[i]) / w;
  }
  return result;
}

function rollVwap(bars: Bar[], w: number): number[] {
  return bars.map((_, i) => {
    if (i < w - 1) return NaN;
    const sl = bars.slice(i - w + 1, i + 1);
    let pv = 0, v = 0;
    for (const b of sl) {
      const tp = (b.high + b.low + b.close) / 3;
      pv += tp * b.volume;
      v += b.volume;
    }
    return v > 0 ? pv / v : bars[i].close;
  });
}

function rollStd(series: number[], w: number): number[] {
  return series.map((_, i) => {
    if (i < w - 1 || isNaN(series[i])) return NaN;
    const sl = series.slice(i - w + 1, i + 1).filter((v) => !isNaN(v));
    const m = sl.reduce((a, b) => a + b, 0) / sl.length;
    return Math.sqrt(sl.reduce((a, v) => a + (v - m) ** 2, 0) / sl.length);
  });
}

function rollMean(series: number[], w: number): number[] {
  return series.map((_, i) => {
    if (i < w - 1) return NaN;
    const sl = series.slice(i - w + 1, i + 1).filter((v) => !isNaN(v));
    return sl.reduce((a, b) => a + b, 0) / sl.length;
  });
}

type SigFn = (bars: Bar[], p: StrategyParams) => number[];

const SIGNAL_GENERATORS: Record<StrategyType, SigFn> = {
  MA_CROSSOVER: (bars, { fast_period: f = 10, slow_period: s = 30 }) => {
    const closes = bars.map((b) => b.close);
    const fast = sma(closes, f);
    const slow = sma(closes, s);
    return closes.map((_, i) => {
      if (i < 1 || isNaN(fast[i]) || isNaN(slow[i])) return 0;
      if (fast[i] > slow[i] && fast[i - 1] <= slow[i - 1]) return 1;
      if (fast[i] < slow[i] && fast[i - 1] >= slow[i - 1]) return -1;
      return 0;
    });
  },

  VWAP_REVERSION: (bars, { vwap_window: w = 20, vwap_thresh: thr = 0.005 }) => {
    const vwap = rollVwap(bars, w);
    return bars.map((b, i) => {
      if (isNaN(vwap[i])) return 0;
      const dev = (b.close - vwap[i]) / vwap[i];
      if (dev < -thr) return 1;
      if (dev > thr) return -1;
      return 0;
    });
  },

  ATR_BREAKOUT: (bars, { break_period: p = 20 }) => {
    const sigs = new Array(bars.length).fill(0);
    for (let i = p; i < bars.length; i++) {
      const highs = bars.slice(i - p, i).map((b) => b.high);
      const lows = bars.slice(i - p, i).map((b) => b.low);
      const hh = Math.max(...highs), ll = Math.min(...lows);
      if (bars[i].close > hh) sigs[i] = 1;
      if (bars[i].close < ll) sigs[i] = -1;
    }
    return sigs;
  },

  MOM_FILTER: (bars, { roc_period: rp = 20, roc_thresh: rt = 0.01, vol_period: vp = 20, vol_thresh: vt = 0.20 }) => {
    const closes = bars.map((b) => b.close);
    const atrs = atr(bars, vp);
    return closes.map((c, i) => {
      if (i < Math.max(rp, vp)) return 0;
      const roc = (c - closes[i - rp]) / closes[i - rp];
      const aVol = atrs[i] / c;
      if (aVol > vt) return 0;
      if (roc > rt) return 1;
      if (roc < -rt) return -1;
      return 0;
    });
  },

  OU_REVERSION: (bars, { ou_window: w = 30, ou_entry_z: ez = 2.0, ou_exit_z: xz = 0.5 }) => {
    const closes = bars.map((b) => b.close);
    const mu = rollMean(closes, w);
    const sd = rollStd(closes, w);
    return closes.map((c, i) => {
      if (isNaN(mu[i]) || isNaN(sd[i]) || sd[i] === 0) return 0;
      const z = (c - mu[i]) / sd[i];
      if (z < -ez) return 1;
      if (z > ez) return -1;
      if (Math.abs(z) < xz) return 0;
      return 0;
    });
  },

  ARC: (bars, {
    arc_hurst_win = 40, arc_bb_period = 20, arc_bb_std = 2.0,
    arc_dc_period = 20, arc_rsi_period = 14, arc_atr_period = 14,
    arc_vol_crisis = 0.90,
  }) => {
    const closes = bars.map((b) => b.close);
    const atrs = atr(bars, arc_atr_period);

    function vrHurst(idx: number, k = Math.floor(arc_hurst_win / 4)): number {
      if (idx < arc_hurst_win) return 1.0;
      const window = closes.slice(idx - arc_hurst_win, idx + 1);
      const r1 = window.slice(1).map((c, i) => (c - window[i]) / window[i]);
      const rk = window.filter((_, i) => i % k === 0).slice(1)
        .map((c, i, a) => (c - (i === 0 ? window[0] : a[i - 1])) / (i === 0 ? window[0] : a[i - 1]));
      const v1 = r1.reduce((s, r) => s + r * r, 0) / r1.length;
      const vk = rk.reduce((s, r) => s + r * r, 0) / rk.length;
      return v1 > 1e-10 ? vk / (k * v1) : 1.0;
    }

    const atrHist: number[] = [];
    const atrPct = atrs.map((a) => {
      atrHist.push(a);
      const sorted = [...atrHist].sort((x, y) => x - y);
      return sorted.indexOf(a) / Math.max(sorted.length - 1, 1);
    });

    const bbUp = closes.map((_, i) => {
      if (i < arc_bb_period - 1) return NaN;
      const sl = closes.slice(i - arc_bb_period + 1, i + 1);
      const m = sl.reduce((a, b) => a + b, 0) / arc_bb_period;
      const sd = Math.sqrt(sl.reduce((s, v) => s + (v - m) ** 2, 0) / arc_bb_period);
      return m + arc_bb_std * sd;
    });
    const bbLo = closes.map((_, i) => {
      if (i < arc_bb_period - 1) return NaN;
      const sl = closes.slice(i - arc_bb_period + 1, i + 1);
      const m = sl.reduce((a, b) => a + b, 0) / arc_bb_period;
      const sd = Math.sqrt(sl.reduce((s, v) => s + (v - m) ** 2, 0) / arc_bb_period);
      return m - arc_bb_std * sd;
    });

    const dcHi = bars.map((_, i) => {
      if (i < arc_dc_period) return -Infinity;
      return Math.max(...bars.slice(i - arc_dc_period, i).map((b) => b.high));
    });
    const dcLo = bars.map((_, i) => {
      if (i < arc_dc_period) return Infinity;
      return Math.min(...bars.slice(i - arc_dc_period, i).map((b) => b.low));
    });

    const rsiArr = closes.map((_, i) => {
      if (i < arc_rsi_period) return 50;
      const ch = closes.slice(i - arc_rsi_period, i + 1).slice(1)
        .map((c, j) => c - closes[i - arc_rsi_period + j]);
      const g = ch.filter((c) => c > 0).reduce((s, c) => s + c, 0) / arc_rsi_period;
      const l = ch.filter((c) => c < 0).reduce((s, c) => s + Math.abs(c), 0) / arc_rsi_period;
      return l < 1e-10 ? 100 : 100 - 100 / (1 + g / l);
    });

    return closes.map((c, i) => {
      const minBars = Math.max(arc_hurst_win, arc_bb_period, arc_dc_period, arc_rsi_period, arc_atr_period);
      if (i < minBars) return 0;
      if (atrPct[i] > arc_vol_crisis) return 0;

      const vr = vrHurst(i);
      const rsi_v = rsiArr[i];

      if (vr > 1.05) {
        if (c > dcHi[i] && rsi_v > 52) return 1;
        if (c < dcLo[i] && rsi_v < 48) return -1;
      } else if (vr < 0.95) {
        if (c < bbLo[i] && rsi_v < 35) return 1;
        if (c > bbUp[i] && rsi_v > 65) return -1;
      }
      return 0;
    });
  },

  CUSTOM: () => [],
};

function compileCustomStrategy(code: string): SigFn {
  // eslint-disable-next-line no-new-func
  const factory = new Function(
    `"use strict";\n${code}\nif (typeof signal !== "function") { throw new Error("Debes definir una función signal(bars, params) en el código."); }\nreturn signal;`
  );
  const fn = factory();
  if (typeof fn !== "function") {
    throw new Error("El código no devolvió una función signal válida.");
  }
  return fn as SigFn;
}

function runBacktest(bars: Bar[], sigs: number[], exec: ExecConfig): LabResult {
  const atrs = atr(bars, exec.atr_period);
  const n = bars.length;
  let equity = exec.initial_capital;
  let peak = equity;
  let maxDD = 0;

  const trades: Trade[] = [];
  const eqCurve: EquityPoint[] = [{ ts: bars[0]?.timestamp ?? "0", equity, dd: 0 }];
  let haltedEntries = false;
  let killSwitchTrips = 0;

  let pos: { side: "long" | "short"; entry: number; stop: number; qty: number; bar: number; ts: string } | null = null;

  for (let i = 1; i < n; i++) {
    const b = bars[i];
    const sig = sigs[i];
    const a = isNaN(atrs[i]) ? b.close * 0.005 : atrs[i];
    const spread = (b.close * exec.spread_bps) / 10000;
    const slip = (b.close * exec.slippage_bps) / 10000;

    if (pos) {
      const hitStop =
        (pos.side === "long" && b.low <= pos.stop) ||
        (pos.side === "short" && b.high >= pos.stop);

      const exitPrice = hitStop ? pos.stop : b.open;
      const shouldExit = hitStop || (pos.side === "long" && sig === -1) || (pos.side === "short" && sig === 1) || sig === 0;

      if (shouldExit) {
        const ep = exitPrice + (pos.side === "long" ? -spread - slip : spread + slip);
        const pnl = pos.side === "long" ? (ep - pos.entry) * pos.qty : (pos.entry - ep) * pos.qty;
        const cost = exec.commission * 2;
        const netPnl = pnl - cost;
        equity += netPnl;

        const risk = Math.abs(pos.entry - pos.stop) * pos.qty;
        trades.push({
          entry_ts: pos.ts,
          exit_ts: b.timestamp,
          side: pos.side,
          entry: pos.entry,
          exit: ep,
          stop: pos.stop,
          qty: pos.qty,
          pnl: netPnl,
          pnl_pct: netPnl / exec.initial_capital,
          rr: risk > 0 ? netPnl / risk : 0,
          bars_held: i - pos.bar,
        });
        pos = null;
      }
    }

    if (!pos && !haltedEntries && (sig === 1 || (exec.allow_short && sig === -1))) {
      const side = sig === 1 ? "long" : "short";
      const ep = b.close + (side === "long" ? spread + slip : -spread - slip);
      const stop = side === "long" ? ep - a * exec.atr_stop_mult : ep + a * exec.atr_stop_mult;
      const riskPx = Math.abs(ep - stop);
      if (riskPx > 0) {
        const riskAmt = equity * (exec.risk_pct / 100);
        const qty = Math.max(0.01, Math.floor((riskAmt / riskPx) * 100) / 100);
        pos = { side, entry: ep, stop, qty, bar: i, ts: b.timestamp };
      }
    }

    if (equity > peak) peak = equity;
    const dd = peak > 0 ? (peak - equity) / peak : 0;
    if (dd > maxDD) maxDD = dd;

    if (exec.dd_kill_pct > 0) {
      const ddPct = dd * 100;
      if (!haltedEntries && ddPct >= exec.dd_kill_pct) {
        haltedEntries = true;
        killSwitchTrips++;
      } else if (haltedEntries && ddPct < exec.dd_kill_pct / 2) {
        haltedEntries = false;
      }
    }

    eqCurve.push({ ts: b.timestamp, equity, dd: dd * 100 });
  }

  if (pos) {
    const b = bars[n - 1];
    const ep = b.close;
    const pnl = pos.side === "long" ? (ep - pos.entry) * pos.qty : (pos.entry - ep) * pos.qty;
    equity += pnl - exec.commission;
    trades.push({
      entry_ts: pos.ts,
      exit_ts: b.timestamp,
      side: pos.side,
      entry: pos.entry,
      exit: ep,
      stop: pos.stop,
      qty: pos.qty,
      pnl: pnl - exec.commission,
      pnl_pct: (pnl - exec.commission) / exec.initial_capital,
      rr: 0,
      bars_held: n - 1 - pos.bar,
    });
  }

  const returns = eqCurve
    .slice(1)
    .map((p, i) => (eqCurve[i].equity > 0 ? (p.equity - eqCurve[i].equity) / eqCurve[i].equity : 0));

  const meanR = returns.reduce((a, b) => a + b, 0) / Math.max(returns.length, 1);
  const stdR = Math.sqrt(returns.reduce((a, r) => a + (r - meanR) ** 2, 0) / Math.max(returns.length, 1));
  const dnR = returns.filter((r) => r < 0);
  const dnStd = dnR.length > 0 ? Math.sqrt(dnR.reduce((a, r) => a + r * r, 0) / dnR.length) : stdR;
  const annual = Math.sqrt(252);

  const sharpe = stdR > 0 ? (meanR / stdR) * annual : 0;
  const sortino = dnStd > 0 ? (meanR / dnStd) * annual : 0;
  const ret = (equity - exec.initial_capital) / exec.initial_capital;
  const calmar = maxDD > 0 ? ret / maxDD : 0;

  const winners = trades.filter((t) => t.pnl > 0);
  const losers = trades.filter((t) => t.pnl <= 0);
  const gProfit = winners.reduce((a, t) => a + t.pnl, 0);
  const gLoss = Math.abs(losers.reduce((a, t) => a + t.pnl, 0));
  const pf = gLoss > 0 ? gProfit / gLoss : gProfit > 0 ? 999 : 0;
  const winRate = trades.length > 0 ? winners.length / trades.length : 0;
  const avgRR = trades.length > 0 ? trades.reduce((a, t) => a + t.rr, 0) / trades.length : 0;
  const exp =
    winRate * (gProfit / Math.max(winners.length, 1)) -
    (1 - winRate) * (gLoss / Math.max(losers.length, 1));

  let maxCL = 0, curCL = 0;
  for (const t of trades) {
    if (t.pnl <= 0) {
      curCL++;
      if (curCL > maxCL) maxCL = curCL;
    } else curCL = 0;
  }

  return {
    metrics: {
      total_return: ret,
      net_profit: equity - exec.initial_capital,
      sharpe,
      sortino,
      calmar,
      max_dd: maxDD,
      win_rate: winRate,
      profit_factor: pf,
      total_trades: trades.length,
      avg_rr: avgRR,
      expectancy: exp,
      avg_bars_held: trades.length > 0 ? trades.reduce((a, t) => a + t.bars_held, 0) / trades.length : 0,
      gross_profit: gProfit,
      gross_loss: gLoss,
      largest_win: winners.length > 0 ? Math.max(...winners.map((t) => t.pnl)) : 0,
      largest_loss: losers.length > 0 ? Math.max(...losers.map((t) => Math.abs(t.pnl))) : 0,
      consec_losses: maxCL,
      kill_switch_trips: killSwitchTrips,
    },
    equity_curve: eqCurve,
    trades,
  };
}

function runMonteCarlo(result: LabResult, iterations = 2000): MCStats {
  const eqCurve = result.equity_curve;
  const rets = eqCurve
    .slice(1)
    .map((p, i) => (eqCurve[i].equity > 0 ? (p.equity - eqCurve[i].equity) / eqCurve[i].equity : 0));
  const cap = eqCurve[0]?.equity ?? 10000;
  const finals: number[] = [];
  const dds: number[] = [];

  for (let it = 0; it < iterations; it++) {
    const shuffled = [...rets].sort(() => Math.random() - 0.5);
    let eq = cap, peak = cap, dd = 0;
    for (const r of shuffled) {
      eq *= 1 + r;
      if (eq > peak) peak = eq;
      const d = (peak - eq) / peak;
      if (d > dd) dd = d;
    }
    finals.push((eq - cap) / cap);
    dds.push(dd);
  }
  finals.sort((a, b) => a - b);
  const pct = (p: number) => finals[Math.floor(p * iterations)];
  return {
    p5: pct(0.05),
    p25: pct(0.25),
    p50: pct(0.50),
    p75: pct(0.75),
    p95: pct(0.95),
    prob_profit: finals.filter((r) => r > 0).length / iterations,
    prob_dd_20: dds.filter((d) => d > 0.20).length / iterations,
    expected_ret: finals.reduce((a, b) => a + b, 0) / iterations,
  };
}

function runWalkForward(bars: Bar[], sigs: number[], exec: ExecConfig, nFolds = 5): WFResult[] {
  const total = bars.length;
  const foldSz = Math.floor(total / (nFolds + 1));
  const results: WFResult[] = [];
  for (let f = 0; f < nFolds; f++) {
    const isStart = f * foldSz;
    const isEnd = (f + 1) * foldSz;
    const oosEnd = Math.min(isEnd + foldSz, total);
    const isBars = bars.slice(isStart, isEnd);
    const oosBars = bars.slice(isEnd, oosEnd);
    const isSigs = sigs.slice(isStart, isEnd);
    const oosSigs = sigs.slice(isEnd, oosEnd);
    if (oosBars.length < 10) continue;
    const is = runBacktest(isBars, isSigs, exec);
    const oos = runBacktest(oosBars, oosSigs, exec);
    results.push({
      fold: f + 1,
      is_bars: isBars.length,
      oos_bars: oosBars.length,
      is_sharpe: is.metrics.sharpe,
      oos_sharpe: oos.metrics.sharpe,
      is_return: is.metrics.total_return,
      oos_return: oos.metrics.total_return,
      oos_dd: oos.metrics.max_dd,
      passed: oos.metrics.sharpe > 0 && oos.metrics.max_dd < 0.3,
    });
  }
  return results;
}

// ── Worker Message Handler ────────────────────────────────────────────────────

self.onmessage = (e: MessageEvent) => {
  const {
    bars,
    strat,
    params,
    customCode,
    customParamsText,
    exec,
    showWF,
    wfFolds,
  } = e.data;

  try {
    let sigs: number[];
    if (strat === "CUSTOM") {
      let customParams: Record<string, unknown> = {};
      try {
        customParams = customParamsText.trim() ? JSON.parse(customParamsText) : {};
      } catch {
        throw new Error("Custom Params no es JSON válido — revisa la sintaxis.");
      }
      const fn = compileCustomStrategy(customCode);
      sigs = fn(bars, customParams as StrategyParams);
      if (!Array.isArray(sigs) || sigs.length !== bars.length) {
        throw new Error(`signal() debe devolver un array de ${bars.length} números.`);
      }
    } else {
      sigs = SIGNAL_GENERATORS[strat as StrategyType](bars, params);
    }

    const bt = runBacktest(bars, sigs, exec);
    const mc = runMonteCarlo(bt, 2000);
    const wf = showWF ? runWalkForward(bars, sigs, exec, wfFolds) : null;

    self.postMessage({
      type: "RESULT",
      result: bt,
      mcResult: mc,
      wfResult: wf,
    });
  } catch (err) {
    self.postMessage({
      type: "ERROR",
      error: err instanceof Error ? err.message : String(err),
    });
  }
};
