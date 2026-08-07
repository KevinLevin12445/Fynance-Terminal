/**
 * AK-TERMINAL — Institutional Reporting Panel
 * Bloomberg / MT5-style full statement report.
 * Tabs: STATEMENT | EQUITY CURVES | TRADE ANALYSIS | EXPORT
 */

import { useCallback, useEffect, useRef, useState } from "react";
import Plot from "react-plotly.js";
import * as XLSX from "xlsx";
import { apiCall } from "../../api/client";
import MetricRow from "../MetricRow";

// ── Types ─────────────────────────────────────────────────────────────────────

interface ReportSummary {
  initial_deposit: number;
  balance: number;
  equity: number;
  total_net_profit: number;
  gross_profit: number;
  gross_loss: number;
  profit_factor: number;
  expected_payoff: number;
  absolute_drawdown: number;
  maximal_drawdown: number;
  maximal_drawdown_pct: number;
  relative_drawdown_pct: number;
  total_trades: number;
  sharpe_ratio: number;
  sortino_ratio: number;
  calmar_ratio: number;
  net_return_pct: number;
}

interface ReportMetrics {
  short_positions_win_pct: number;
  long_positions_win_pct: number;
  profit_trades_pct: number;
  loss_trades_pct: number;
  largest_profit_trade: number;
  largest_loss_trade: number;
  average_profit_trade: number;
  average_loss_trade: number;
  max_consecutive_wins: number;
  max_consecutive_losses: number;
}

interface TradeLine {
  ticket: number;
  open_time: string;
  close_time: string;
  symbol: string;
  order_type: string;
  volume: number;
  open_price: number;
  close_price: number;
  profit: number;
  commission: number;
  swap: number;
}

interface DailyPnlLine {
  date: string;
  trades: number;
  profit: number;
  balance: number;
}

interface MonthlyAnalytics {
  year: number;
  month: number;
  label: string;
  net_profit: number;
  trades: number;
  win_rate: number;
  max_drawdown_pct: number;
  return_pct: number;
}

interface ReportResult {
  report_id: string;
  account_name: string;
  period_start: string;
  period_end: string;
  generated_at: string;
  summary: ReportSummary;
  metrics: ReportMetrics;
  trades: TradeLine[];
  daily_pnl: DailyPnlLine[];
  monthly_analytics: MonthlyAnalytics[];
}

// ── Helpers ───────────────────────────────────────────────────────────────────

function pnlColor(v: number) {
  return v > 0 ? "var(--ak-green)" : v < 0 ? "#ff4141" : "var(--ak-text-dim)";
}
function fmt$(v: number, d = 2) {
  return (v >= 0 ? "+" : "-") + "$" + Math.abs(v).toLocaleString("en-US", {
    minimumFractionDigits: d, maximumFractionDigits: d,
  });
}
function fmtPct(v: number) { return (v >= 0 ? "+" : "") + v.toFixed(2) + "%"; }
function fmtDate(iso: string) {
  try { return new Date(iso).toLocaleString("en-US", { month: "short", day: "2-digit", year: "numeric", hour: "2-digit", minute: "2-digit", hour12: false }); }
  catch { return iso.slice(0, 16); }
}
function ratioColor(v: number, good = 1.5, warn = 0.7) {
  return v >= good ? "var(--ak-green)" : v >= warn ? "#f0b90b" : "#ff4141";
}

// ── Stat Card ─────────────────────────────────────────────────────────────────

function StatCard({ label, value, sub, color }: { label: string; value: string; sub?: string; color?: string }) {
  return (
    <div style={{
      background: "var(--ak-dark)", border: "1px solid var(--ak-border)",
      borderRadius: 4, padding: "8px 12px", minWidth: 120,
    }}>
      <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 2, textTransform: "uppercase" }}>{label}</div>
      <div style={{ fontSize: 16, fontWeight: 700, color: color ?? "var(--ak-text)" }}>{value}</div>
      {sub && <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginTop: 2 }}>{sub}</div>}
    </div>
  );
}

// ── CHART: Equity + Drawdown overlay ─────────────────────────────────────────

function EquityCurveChart({ trades, initial }: { trades: TradeLine[]; initial: number }) {
  if (trades.length === 0) return null;
  const sorted = [...trades].sort((a, b) => a.close_time.localeCompare(b.close_time));
  let equity = initial;
  const x: string[] = ["Start"];
  const y: number[] = [equity];
  for (const t of sorted) {
    equity += t.profit + t.commission + t.swap;
    x.push(t.close_time.slice(0, 10));
    y.push(parseFloat(equity.toFixed(2)));
  }
  let peak = y[0];
  const ddY: number[] = y.map((v) => { if (v > peak) peak = v; return peak > 0 ? ((peak - v) / peak) * 100 : 0; });
  return (
    <Plot
      data={[
        { x, y, type: "scatter", mode: "lines", name: "Equity",
          line: { color: "#00d4aa", width: 2 }, fill: "tozeroy", fillcolor: "rgba(0,212,170,0.06)" },
        { x, y: ddY, type: "bar", name: "DD%",
          marker: { color: "rgba(255,65,65,0.35)" }, yaxis: "y2" },
      ]}
      layout={{
        paper_bgcolor: "transparent", plot_bgcolor: "transparent",
        font: { color: "#888", size: 10, family: "Consolas" },
        margin: { t: 8, b: 30, l: 60, r: 50 },
        legend: { bgcolor: "transparent", font: { size: 9 } },
        xaxis: { gridcolor: "#1e1e1e", showgrid: true },
        yaxis: { gridcolor: "#1e1e1e", title: "Equity $", titlefont: { size: 10 } },
        yaxis2: {
          overlaying: "y", side: "right", autorange: "reversed",
          title: "DD%", titlefont: { size: 10 }, showgrid: false,
          range: [Math.max(...ddY) * 3.5, 0],
        },
        height: 220,
      }}
      config={{ displayModeBar: false, responsive: true }}
      style={{ width: "100%" }}
    />
  );
}

// ── CHART: Daily P&L bar ──────────────────────────────────────────────────────

function DailyPnlChart({ trades }: { trades: TradeLine[] }) {
  if (trades.length === 0) return null;
  const byDate: Record<string, number> = {};
  for (const t of trades) {
    const d = t.close_time.slice(0, 10);
    byDate[d] = (byDate[d] ?? 0) + t.profit;
  }
  const dates = Object.keys(byDate).sort();
  const values = dates.map((d) => byDate[d]);
  return (
    <Plot
      data={[{ x: dates, y: values, type: "bar", name: "Daily P&L",
        marker: { color: values.map((v) => v >= 0 ? "rgba(0,212,170,0.75)" : "rgba(255,65,65,0.75)") } }]}
      layout={{
        paper_bgcolor: "transparent", plot_bgcolor: "transparent",
        font: { color: "#888", size: 10, family: "Consolas" },
        margin: { t: 8, b: 30, l: 60, r: 10 },
        xaxis: { gridcolor: "#1e1e1e" },
        yaxis: { gridcolor: "#1e1e1e", title: "P&L $", titlefont: { size: 10 } },
        height: 170,
      }}
      config={{ displayModeBar: false, responsive: true }}
      style={{ width: "100%" }}
    />
  );
}

// ── CHART: Trade P&L Histogram ────────────────────────────────────────────────

function TradeDistributionChart({ trades }: { trades: TradeLine[] }) {
  if (trades.length < 3) return null;
  const profits = trades.map((t) => t.profit);
  const wins = profits.filter((p) => p > 0);
  const losses = profits.filter((p) => p < 0);
  return (
    <Plot
      data={[
        { x: wins, type: "histogram", name: "Wins", nbinsx: 20,
          marker: { color: "rgba(0,212,170,0.65)", line: { color: "rgba(0,212,170,0.9)", width: 1 } } },
        { x: losses, type: "histogram", name: "Losses", nbinsx: 20,
          marker: { color: "rgba(255,65,65,0.65)", line: { color: "rgba(255,65,65,0.9)", width: 1 } } },
      ]}
      layout={{
        barmode: "overlay",
        paper_bgcolor: "transparent", plot_bgcolor: "transparent",
        font: { color: "#888", size: 10, family: "Consolas" },
        margin: { t: 8, b: 30, l: 55, r: 10 },
        legend: { bgcolor: "transparent", font: { size: 9 } },
        xaxis: { gridcolor: "#1e1e1e", title: "Trade P&L ($)", titlefont: { size: 10 }, zeroline: true, zerolinecolor: "#555" },
        yaxis: { gridcolor: "#1e1e1e", title: "Count", titlefont: { size: 10 } },
        height: 190,
      }}
      config={{ displayModeBar: false, responsive: true }}
      style={{ width: "100%" }}
    />
  );
}

// ── CHART: Win/Loss Pie ───────────────────────────────────────────────────────

function WinLossPie({ metrics }: { metrics: ReportMetrics }) {
  return (
    <Plot
      data={[{
        type: "pie",
        values: [metrics.profit_trades_pct, metrics.loss_trades_pct],
        labels: ["Wins", "Losses"],
        marker: { colors: ["rgba(0,212,170,0.8)", "rgba(255,65,65,0.8)"] },
        textfont: { size: 11, color: "#fff" },
        hole: 0.45,
        textinfo: "percent+label",
      }]}
      layout={{
        paper_bgcolor: "transparent",
        font: { color: "#888", size: 10, family: "Consolas" },
        margin: { t: 10, b: 10, l: 10, r: 10 },
        legend: { bgcolor: "transparent", font: { size: 9 } },
        height: 190,
        showlegend: false,
      }}
      config={{ displayModeBar: false, responsive: true }}
      style={{ width: "100%" }}
    />
  );
}

// ── CHART: Symbol P&L bar ─────────────────────────────────────────────────────

function SymbolPnlChart({ trades }: { trades: TradeLine[] }) {
  if (trades.length === 0) return null;
  const bySymbol: Record<string, number> = {};
  for (const t of trades) {
    bySymbol[t.symbol] = (bySymbol[t.symbol] ?? 0) + t.profit;
  }
  const symbols = Object.keys(bySymbol).sort();
  const values = symbols.map((s) => bySymbol[s]);
  return (
    <Plot
      data={[{ x: symbols, y: values, type: "bar", name: "P&L by Symbol",
        marker: { color: values.map((v) => v >= 0 ? "rgba(0,212,170,0.7)" : "rgba(255,65,65,0.7)") } }]}
      layout={{
        paper_bgcolor: "transparent", plot_bgcolor: "transparent",
        font: { color: "#888", size: 10, family: "Consolas" },
        margin: { t: 8, b: 40, l: 60, r: 10 },
        xaxis: { gridcolor: "#1e1e1e" },
        yaxis: { gridcolor: "#1e1e1e", title: "P&L $", titlefont: { size: 10 } },
        height: 190,
      }}
      config={{ displayModeBar: false, responsive: true }}
      style={{ width: "100%" }}
    />
  );
}

// ── Monthly Returns Heatmap ───────────────────────────────────────────────────

function MonthlyReturnsHeatmap({ monthly }: { monthly: MonthlyAnalytics[] }) {
  if (!monthly || monthly.length === 0) {
    return (
      <div style={{ padding: 20, color: "var(--ak-text-dim)", fontSize: 11 }}>
        No monthly data — regenerate report with trade history.
      </div>
    );
  }

  const years  = Array.from(new Set(monthly.map((m) => m.year))).sort((a, b) => a - b);
  const months = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
  const MONTH_LABELS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun",
                        "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

  // Build a map year→month→return_pct
  const grid: Record<number, Record<number, number | null>> = {};
  for (const y of years) {
    grid[y] = {};
    for (const mo of months) grid[y][mo] = null;
  }
  for (const m of monthly) {
    if (grid[m.year]) grid[m.year][m.month] = m.return_pct;
  }

  // Build z matrix (rows = years, cols = months)
  const z: (number | null)[][] = years.map((y) => months.map((mo) => grid[y][mo]));

  const allVals = z.flat().filter((v): v is number => v !== null);
  const absMax  = allVals.length > 0 ? Math.max(Math.abs(Math.min(...allVals)), Math.max(...allVals)) : 5;

  // Tooltip text
  const text: string[][] = years.map((y) =>
    months.map((mo) => {
      const v = grid[y][mo];
      if (v === null) return "";
      return `${MONTH_LABELS[mo - 1]} ${y}<br>Return: ${v >= 0 ? "+" : ""}${v.toFixed(2)}%`;
    })
  );

  return (
    <Plot
      data={[{
        type: "heatmap",
        z,
        x: MONTH_LABELS,
        y: years.map(String),
        text,
        hovertemplate: "%{text}<extra></extra>",
        colorscale: [
          [0,     "#8b0000"],
          [0.35,  "#cc3333"],
          [0.475, "#442222"],
          [0.5,   "#111"],
          [0.525, "#224422"],
          [0.65,  "#1e6b35"],
          [1,     "var(--ak-green)"],
        ],
        zmid: 0,
        zmin: -absMax,
        zmax: absMax,
        showscale: true,
        colorbar: {
          title: "Return %",
          titlefont: { size: 10, color: "#888" },
          tickfont: { size: 9, color: "#888" },
          thickness: 12,
          len: 0.8,
        },
      } as object]}
      layout={{
        paper_bgcolor: "transparent",
        plot_bgcolor: "transparent",
        font: { color: "#aaa", size: 10, family: "Consolas" },
        margin: { t: 16, b: 30, l: 50, r: 80 },
        xaxis: { side: "bottom", tickfont: { size: 10 } },
        yaxis: { tickfont: { size: 10 } },
        height: Math.max(140, years.length * 42 + 60),
        showlegend: false,
      }}
      config={{ displayModeBar: false, responsive: true }}
      style={{ width: "100%" }}
    />
  );
}

// ── Exports ───────────────────────────────────────────────────────────────────

function exportCsv(report: ReportResult) {
  const s = report.summary;
  const m = report.metrics;
  const rows: (string | number)[][] = [
    ["AK-TERMINAL — Trade Statement Report"],
    [`Account: ${report.account_name}`],
    [`Period: ${report.period_start} — ${report.period_end}`],
    [`Generated: ${report.generated_at}`],
    [],
    ["PERFORMANCE SUMMARY"],
    ["Metric", "Value"],
    ["Initial Deposit", s.initial_deposit],
    ["Net Profit", s.total_net_profit],
    ["Net Return %", s.net_return_pct.toFixed(2) + "%"],
    ["Gross Profit", s.gross_profit],
    ["Gross Loss", s.gross_loss],
    ["Profit Factor", s.profit_factor.toFixed(3)],
    ["Expected Payoff", s.expected_payoff.toFixed(2)],
    ["Sharpe Ratio", s.sharpe_ratio.toFixed(3)],
    ["Sortino Ratio", s.sortino_ratio.toFixed(3)],
    ["Calmar Ratio", s.calmar_ratio.toFixed(3)],
    ["Max Drawdown $", s.maximal_drawdown.toFixed(2)],
    ["Max Drawdown %", s.relative_drawdown_pct.toFixed(2) + "%"],
    ["Total Trades", s.total_trades],
    ["Win Rate %", m.profit_trades_pct.toFixed(2) + "%"],
    ["Max Consec. Wins", m.max_consecutive_wins],
    ["Max Consec. Losses", m.max_consecutive_losses],
    [],
    ["TRADE HISTORY"],
    ["Ticket", "Open Time", "Close Time", "Symbol", "Type", "Volume", "Open Price", "Close Price", "Profit", "Commission", "Swap"],
    ...report.trades.map((t) => [
      t.ticket, t.open_time, t.close_time, t.symbol, t.order_type,
      t.volume, t.open_price, t.close_price, t.profit, t.commission, t.swap,
    ]),
  ];
  const csv = rows.map((r) => r.join(",")).join("\n");
  const blob = new Blob([csv], { type: "text/csv;charset=utf-8;" });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = `ak-report-${report.account_name.replace(/\s+/g, "_")}-${Date.now()}.csv`;
  a.click();
  URL.revokeObjectURL(a.href);
}

function exportXlsx(report: ReportResult) {
  const wb = XLSX.utils.book_new();
  const s  = report.summary;
  const m  = report.metrics;

  // ── Sheet 1: Summary ────────────────────────────────────────────────────────
  const summaryRows: (string | number)[][] = [
    ["AK-TERMINAL — Institutional Report"],
    [`Account:  ${report.account_name}`],
    [`Period:   ${report.period_start}  →  ${report.period_end}`],
    [`Generated: ${report.generated_at}`],
    [],
    ["PERFORMANCE SUMMARY"],
    ["Metric", "Value"],
    ["Initial Deposit",    s.initial_deposit],
    ["Balance",            s.balance],
    ["Net Profit ($)",     +s.total_net_profit.toFixed(2)],
    ["Net Return (%)",     +s.net_return_pct.toFixed(4)],
    ["Gross Profit",       +s.gross_profit.toFixed(2)],
    ["Gross Loss",         +s.gross_loss.toFixed(2)],
    ["Profit Factor",      +s.profit_factor.toFixed(4)],
    ["Expected Payoff",    +s.expected_payoff.toFixed(2)],
    ["Absolute Drawdown",  +s.absolute_drawdown.toFixed(2)],
    ["Maximal Drawdown ($)",+s.maximal_drawdown.toFixed(2)],
    ["Maximal Drawdown (%)",+s.maximal_drawdown_pct.toFixed(4)],
    ["Sharpe Ratio",       +s.sharpe_ratio.toFixed(4)],
    ["Sortino Ratio",      +s.sortino_ratio.toFixed(4)],
    ["Calmar Ratio",       +s.calmar_ratio.toFixed(4)],
    ["Recovery Factor",    s.maximal_drawdown > 0 ? +(s.total_net_profit / s.maximal_drawdown).toFixed(4) : 0],
    ["Total Trades",       s.total_trades],
    [],
    ["TRADE METRICS"],
    ["Metric", "Value"],
    ["Win Rate (%)",        +m.profit_trades_pct.toFixed(2)],
    ["Long Win (%)",        +m.long_positions_win_pct.toFixed(2)],
    ["Short Win (%)",       +m.short_positions_win_pct.toFixed(2)],
    ["Avg Profit Trade ($)",+m.average_profit_trade.toFixed(2)],
    ["Avg Loss Trade ($)",  +m.average_loss_trade.toFixed(2)],
    ["Largest Profit",      +m.largest_profit_trade.toFixed(2)],
    ["Largest Loss",        +m.largest_loss_trade.toFixed(2)],
    ["Max Consec. Wins",    m.max_consecutive_wins],
    ["Max Consec. Losses",  m.max_consecutive_losses],
  ];
  XLSX.utils.book_append_sheet(wb, XLSX.utils.aoa_to_sheet(summaryRows), "Summary");

  // ── Sheet 2: Trade History ──────────────────────────────────────────────────
  const tradeHeader = ["Ticket","Open Time","Close Time","Symbol","Type","Volume","Open Price","Close Price","Profit","Commission","Swap","Net"];
  const tradeData   = report.trades.map((t) => [
    t.ticket, t.open_time, t.close_time, t.symbol, t.order_type,
    t.volume, t.open_price, t.close_price, t.profit, t.commission, t.swap,
    +(t.profit + t.commission + t.swap).toFixed(2),
  ]);
  XLSX.utils.book_append_sheet(wb, XLSX.utils.aoa_to_sheet([tradeHeader, ...tradeData]), "Trades");

  // ── Sheet 3: Monthly Analytics ─────────────────────────────────────────────
  if (report.monthly_analytics && report.monthly_analytics.length > 0) {
    const monthHeader = ["Period","Trades","Win Rate (%)","Net Profit ($)","Return (%)","Max DD (%)"];
    const monthData   = report.monthly_analytics.map((r) => [
      r.label, r.trades, +r.win_rate.toFixed(2), +r.net_profit.toFixed(2),
      +r.return_pct.toFixed(4), +r.max_drawdown_pct.toFixed(4),
    ]);
    XLSX.utils.book_append_sheet(wb, XLSX.utils.aoa_to_sheet([monthHeader, ...monthData]), "Monthly");
  }

  // ── Sheet 4: Daily P&L ─────────────────────────────────────────────────────
  if (report.daily_pnl && report.daily_pnl.length > 0) {
    const dayHeader = ["Date","Trades","Daily P&L ($)","Balance ($)"];
    const dayData   = report.daily_pnl.map((d) => [
      d.date, d.trades, +d.profit.toFixed(2), +d.balance.toFixed(2),
    ]);
    XLSX.utils.book_append_sheet(wb, XLSX.utils.aoa_to_sheet([dayHeader, ...dayData]), "Daily P&L");
  }

  const filename = `ak-report-${report.account_name.replace(/\s+/g, "_")}-${Date.now()}.xlsx`;
  XLSX.writeFile(wb, filename);
}

// ── Demo trades ───────────────────────────────────────────────────────────────

const DEMO_TRADES = [
  { open_time: "2025-01-05T09:00:00Z", close_time: "2025-01-05T14:00:00Z", symbol: "EURUSD", order_type: "buy",  volume: 1.0, open_price: 1.0850, close_price: 1.0890, profit: 400,  commission: -7,  swap: 0 },
  { open_time: "2025-01-08T10:30:00Z", close_time: "2025-01-08T15:00:00Z", symbol: "XAUUSD", order_type: "sell", volume: 0.5, open_price: 2365,   close_price: 2340,   profit: 1250, commission: -7,  swap: 0 },
  { open_time: "2025-01-12T08:00:00Z", close_time: "2025-01-12T11:00:00Z", symbol: "GBPUSD", order_type: "buy",  volume: 0.8, open_price: 1.2610, close_price: 1.2580, profit: -240, commission: -6,  swap: 0 },
  { open_time: "2025-01-15T14:00:00Z", close_time: "2025-01-15T17:00:00Z", symbol: "USDJPY", order_type: "sell", volume: 1.0, open_price: 155.80, close_price: 156.20, profit: -400, commission: -7,  swap: 0 },
  { open_time: "2025-01-20T09:30:00Z", close_time: "2025-01-20T13:00:00Z", symbol: "EURUSD", order_type: "buy",  volume: 1.5, open_price: 1.0840, close_price: 1.0875, profit: 525,  commission: -11, swap: 0 },
  { open_time: "2025-01-22T11:00:00Z", close_time: "2025-01-22T15:30:00Z", symbol: "XAUUSD", order_type: "buy",  volume: 0.3, open_price: 2720,   close_price: 2750,   profit: 900,  commission: -7,  swap: 0 },
  { open_time: "2025-01-25T08:00:00Z", close_time: "2025-01-25T10:00:00Z", symbol: "GBPUSD", order_type: "sell", volume: 1.0, open_price: 1.2640, close_price: 1.2600, profit: 400,  commission: -7,  swap: 0 },
  { open_time: "2025-02-03T09:00:00Z", close_time: "2025-02-03T13:00:00Z", symbol: "EURUSD", order_type: "buy",  volume: 2.0, open_price: 1.0820, close_price: 1.0800, profit: -400, commission: -14, swap: 0 },
  { open_time: "2025-02-10T14:00:00Z", close_time: "2025-02-10T16:00:00Z", symbol: "XAUUSD", order_type: "sell", volume: 0.5, open_price: 2910,   close_price: 2870,   profit: 2000, commission: -7,  swap: 0 },
  { open_time: "2025-02-18T09:00:00Z", close_time: "2025-02-18T12:00:00Z", symbol: "USDJPY", order_type: "buy",  volume: 1.0, open_price: 153.20, close_price: 153.80, profit: 390,  commission: -7,  swap: -2 },
  { open_time: "2025-03-05T09:00:00Z", close_time: "2025-03-05T14:00:00Z", symbol: "GBPUSD", order_type: "buy",  volume: 1.2, open_price: 1.2700, close_price: 1.2755, profit: 660,  commission: -8,  swap: 0 },
  { open_time: "2025-03-10T11:00:00Z", close_time: "2025-03-10T15:00:00Z", symbol: "EURUSD", order_type: "sell", volume: 1.0, open_price: 1.0920, close_price: 1.0870, profit: 500,  commission: -7,  swap: 0 },
  { open_time: "2025-03-18T08:30:00Z", close_time: "2025-03-18T12:00:00Z", symbol: "XAUUSD", order_type: "buy",  volume: 0.4, open_price: 2980,   close_price: 2950,   profit: -1200,commission: -7,  swap: 0 },
  { open_time: "2025-03-22T10:00:00Z", close_time: "2025-03-22T16:00:00Z", symbol: "USDJPY", order_type: "sell", volume: 1.5, open_price: 151.50, close_price: 150.80, profit: 1050, commission: -10, swap: -3 },
];

// ── Panel ─────────────────────────────────────────────────────────────────────

type ReportTab = "overview" | "charts" | "analysis" | "trades" | "export";

const TABS: { id: ReportTab; label: string }[] = [
  { id: "overview",  label: "STATEMENT"       },
  { id: "charts",    label: "EQUITY CURVES"   },
  { id: "analysis",  label: "TRADE ANALYSIS"  },
  { id: "trades",    label: "TRADE HISTORY"   },
  { id: "export",    label: "EXPORT"          },
];

export default function ReportingPanel() {
  const [report, setReport]           = useState<ReportResult | null>(null);
  const [loading, setLoading]         = useState(false);
  const [error, setError]             = useState<string | null>(null);
  const [activeTab, setActiveTab]     = useState<ReportTab>("overview");
  const [periodStart, setPeriodStart] = useState("2025-01-01");
  const [periodEnd,   setPeriodEnd]   = useState("2025-12-31");
  const [accountName, setAccountName] = useState("Primary Trading Account");
  const [initialDeposit, setInitialDeposit] = useState(100000);
  const printRef = useRef<HTMLDivElement>(null);

  const generate = useCallback(async () => {
    setLoading(true); setError(null);
    try {
      const result = await apiCall<ReportResult>("/api/v1/reporting/generate", {
        account_name: accountName,
        period_start: periodStart,
        period_end: periodEnd,
        initial_deposit: initialDeposit,
        trades: DEMO_TRADES,
      });
      setReport(result);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [accountName, periodStart, periodEnd, initialDeposit]);

  useEffect(() => { generate(); }, [generate]);

  const s = report?.summary;
  const m = report?.metrics;

  // ── OVERVIEW ───────────────────────────────────────────────────────────────

  function renderOverview() {
    if (!s || !m) return null;
    return (
      <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>

        {/* Account header */}
        <div style={{
          background: "var(--ak-dark)", border: "1px solid var(--ak-border)",
          borderLeft: "3px solid var(--ak-green)", borderRadius: 4, padding: "10px 16px",
        }}>
          <div style={{ fontSize: 13, fontWeight: 700, color: "var(--ak-green)", marginBottom: 2 }}>{report!.account_name}</div>
          <div style={{ fontSize: 10, color: "var(--ak-text-dim)" }}>
            Period: {report!.period_start} — {report!.period_end} &nbsp;|&nbsp; Generated: {fmtDate(report!.generated_at)}
          </div>
        </div>

        {/* Top KPI row */}
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          <StatCard label="Net Profit"    value={fmt$(s.total_net_profit)}          color={pnlColor(s.total_net_profit)} />
          <StatCard label="Net Return"    value={fmtPct(s.net_return_pct)}          color={pnlColor(s.net_return_pct)} />
          <StatCard label="Profit Factor" value={s.profit_factor > 0 ? s.profit_factor.toFixed(2) : "—"} color={s.profit_factor >= 1.5 ? "var(--ak-green)" : "#ff4141"} />
          <StatCard label="Win Rate"      value={m.profit_trades_pct.toFixed(1) + "%"} color={m.profit_trades_pct >= 55 ? "var(--ak-green)" : "#ff4141"} />
          <StatCard label="Max Drawdown"  value={s.relative_drawdown_pct.toFixed(2) + "%"} color={s.relative_drawdown_pct < 15 ? "var(--ak-green)" : s.relative_drawdown_pct < 25 ? "#f0b90b" : "#ff4141"} />
          <StatCard label="Total Trades"  value={String(s.total_trades)} />
        </div>

        {/* Risk ratio row */}
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          <div style={{
            background: "var(--ak-dark)", border: "1px solid var(--ak-border)",
            borderRadius: 4, padding: "8px 20px", textAlign: "center", minWidth: 120,
          }}>
            <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 4, textTransform: "uppercase" }}>Sharpe Ratio</div>
            <div style={{ fontSize: 28, fontWeight: 900, color: ratioColor(s.sharpe_ratio), lineHeight: 1 }}>
              {s.sharpe_ratio.toFixed(2)}
            </div>
            <div style={{ fontSize: 9, color: ratioColor(s.sharpe_ratio), marginTop: 4 }}>
              {s.sharpe_ratio >= 1.5 ? "✓ INSTITUTIONAL" : s.sharpe_ratio >= 0.7 ? "△ ACCEPTABLE" : "✗ BELOW THR."}
            </div>
          </div>
          <div style={{
            background: "var(--ak-dark)", border: "1px solid var(--ak-border)",
            borderRadius: 4, padding: "8px 20px", textAlign: "center", minWidth: 120,
          }}>
            <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 4, textTransform: "uppercase" }}>Sortino Ratio</div>
            <div style={{ fontSize: 28, fontWeight: 900, color: ratioColor(s.sortino_ratio, 2, 1), lineHeight: 1 }}>
              {s.sortino_ratio > 900 ? "∞" : s.sortino_ratio.toFixed(2)}
            </div>
            <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginTop: 4 }}>downside-adj</div>
          </div>
          <div style={{
            background: "var(--ak-dark)", border: "1px solid var(--ak-border)",
            borderRadius: 4, padding: "8px 20px", textAlign: "center", minWidth: 120,
          }}>
            <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 4, textTransform: "uppercase" }}>Calmar Ratio</div>
            <div style={{ fontSize: 28, fontWeight: 900, color: ratioColor(s.calmar_ratio, 1, 0.5), lineHeight: 1 }}>
              {s.calmar_ratio.toFixed(2)}
            </div>
            <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginTop: 4 }}>ret / max-dd</div>
          </div>
          <div style={{
            background: "var(--ak-dark)", border: "1px solid var(--ak-border)",
            borderRadius: 4, padding: "8px 20px", textAlign: "center", minWidth: 120,
          }}>
            <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 4, textTransform: "uppercase" }}>Expected Payoff</div>
            <div style={{ fontSize: 28, fontWeight: 900, color: pnlColor(s.expected_payoff), lineHeight: 1 }}>
              {fmt$(s.expected_payoff, 0)}
            </div>
            <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginTop: 4 }}>per trade avg</div>
          </div>
        </div>

        {/* 4-grid metrics */}
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
          <div className="ak-panel">
            <div className="ak-panel-header">BALANCE & P&L</div>
            <div className="ak-panel-body">
              <MetricRow label="Initial Deposit"   value={`$${s.initial_deposit.toLocaleString()}`} />
              <MetricRow label="Balance"            value={`$${s.balance.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`} />
              <MetricRow label="Net Profit"         value={fmt$(s.total_net_profit)} negative={s.total_net_profit < 0} />
              <MetricRow label="Gross Profit"       value={`$${s.gross_profit.toFixed(2)}`} />
              <MetricRow label="Gross Loss"         value={`$${s.gross_loss.toFixed(2)}`} negative />
              <MetricRow label="Profit Factor"      value={s.profit_factor.toFixed(3)} />
              <MetricRow label="Expected Payoff"    value={fmt$(s.expected_payoff)} negative={s.expected_payoff < 0} />
            </div>
          </div>

          <div className="ak-panel">
            <div className="ak-panel-header">DRAWDOWN & RISK</div>
            <div className="ak-panel-body">
              <MetricRow label="Absolute DD"        value={`$${s.absolute_drawdown.toFixed(2)}`} />
              <MetricRow label="Maximal DD $"       value={`$${s.maximal_drawdown.toFixed(2)}`} negative />
              <MetricRow label="Maximal DD %"       value={fmtPct(s.maximal_drawdown_pct ?? s.relative_drawdown_pct)} negative />
              <MetricRow label="Sharpe Ratio"       value={s.sharpe_ratio.toFixed(3)} />
              <MetricRow label="Sortino Ratio"      value={s.sortino_ratio > 900 ? "∞" : s.sortino_ratio.toFixed(3)} />
              <MetricRow label="Calmar Ratio"       value={s.calmar_ratio.toFixed(3)} />
              <MetricRow label="Recovery Factor"    value={s.maximal_drawdown > 0 ? (s.total_net_profit / s.maximal_drawdown).toFixed(2) : "—"} />
            </div>
          </div>

          <div className="ak-panel">
            <div className="ak-panel-header">TRADE QUALITY</div>
            <div className="ak-panel-body">
              <MetricRow label="Profit Trades"      value={`${m.profit_trades_pct.toFixed(1)}%`} />
              <MetricRow label="Loss Trades"        value={`${m.loss_trades_pct.toFixed(1)}%`} negative />
              <MetricRow label="Long Win %"         value={`${m.long_positions_win_pct.toFixed(1)}%`} />
              <MetricRow label="Short Win %"        value={`${m.short_positions_win_pct.toFixed(1)}%`} />
              <MetricRow label="Largest Profit"     value={`$${m.largest_profit_trade.toFixed(2)}`} />
              <MetricRow label="Largest Loss"       value={`$${Math.abs(m.largest_loss_trade).toFixed(2)}`} negative />
              <MetricRow label="Avg Profit Trade"   value={`$${m.average_profit_trade.toFixed(2)}`} />
              <MetricRow label="Avg Loss Trade"     value={`$${Math.abs(m.average_loss_trade).toFixed(2)}`} negative />
            </div>
          </div>

          <div className="ak-panel">
            <div className="ak-panel-header">STREAK & R:R</div>
            <div className="ak-panel-body">
              <MetricRow label="Max Consec. Wins"   value={String(m.max_consecutive_wins)} />
              <MetricRow label="Max Consec. Losses" value={String(m.max_consecutive_losses)} />
              <MetricRow label="R:R Ratio"          value={m.average_loss_trade !== 0 ? Math.abs(m.average_profit_trade / m.average_loss_trade).toFixed(2) : "—"} />
              <MetricRow label="Total Trades"       value={String(s.total_trades)} />
              <MetricRow label="Net Return %"       value={fmtPct(s.net_return_pct)} negative={s.net_return_pct < 0} />
            </div>
          </div>
        </div>
      </div>
    );
  }

  // ── CHARTS TAB ─────────────────────────────────────────────────────────────

  function renderCharts() {
    if (!report) return null;
    return (
      <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        <div className="ak-panel">
          <div className="ak-panel-header">EQUITY CURVE & DRAWDOWN</div>
          <div className="ak-panel-body" style={{ padding: 4 }}>
            <EquityCurveChart trades={report.trades} initial={report.summary.initial_deposit} />
          </div>
        </div>
        <div className="ak-panel">
          <div className="ak-panel-header">DAILY P&L DISTRIBUTION</div>
          <div className="ak-panel-body" style={{ padding: 4 }}>
            <DailyPnlChart trades={report.trades} />
          </div>
        </div>
        <div className="ak-panel">
          <div className="ak-panel-header">MONTHLY RETURNS HEATMAP</div>
          <div className="ak-panel-body" style={{ padding: 4 }}>
            <MonthlyReturnsHeatmap monthly={report.monthly_analytics ?? []} />
          </div>
        </div>
      </div>
    );
  }

  // ── ANALYSIS TAB ───────────────────────────────────────────────────────────

  function renderAnalysis() {
    if (!report || !m) return null;
    return (
      <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
          <div className="ak-panel">
            <div className="ak-panel-header">TRADE P&L DISTRIBUTION</div>
            <div className="ak-panel-body" style={{ padding: 4 }}>
              <TradeDistributionChart trades={report.trades} />
            </div>
          </div>
          <div className="ak-panel">
            <div className="ak-panel-header">WIN / LOSS BREAKDOWN</div>
            <div className="ak-panel-body" style={{ padding: 4 }}>
              <WinLossPie metrics={m} />
            </div>
          </div>
        </div>
        <div className="ak-panel">
          <div className="ak-panel-header">P&L BY SYMBOL</div>
          <div className="ak-panel-body" style={{ padding: 4 }}>
            <SymbolPnlChart trades={report.trades} />
          </div>
        </div>
        {/* Expectancy table */}
        <div className="ak-panel">
          <div className="ak-panel-header">EXPECTANCY ANALYSIS</div>
          <div className="ak-panel-body" style={{ padding: 0, overflowX: "auto" }}>
            <table className="ak-scanner-table">
              <thead>
                <tr>
                  <th>SYMBOL</th><th>TRADES</th><th>WINS</th><th>LOSSES</th>
                  <th>WIN%</th><th>AVG WIN</th><th>AVG LOSS</th><th>EXPECTANCY</th>
                </tr>
              </thead>
              <tbody>
                {(() => {
                  const bySymbol: Record<string, number[]> = {};
                  for (const t of report.trades) {
                    if (!bySymbol[t.symbol]) bySymbol[t.symbol] = [];
                    bySymbol[t.symbol].push(t.profit);
                  }
                  return Object.entries(bySymbol).map(([sym, profits]) => {
                    const wins = profits.filter((p) => p > 0);
                    const losses = profits.filter((p) => p < 0);
                    const winRate = wins.length / profits.length;
                    const avgWin = wins.length > 0 ? wins.reduce((a, b) => a + b, 0) / wins.length : 0;
                    const avgLoss = losses.length > 0 ? Math.abs(losses.reduce((a, b) => a + b, 0) / losses.length) : 0;
                    const expectancy = winRate * avgWin - (1 - winRate) * avgLoss;
                    return (
                      <tr key={sym}>
                        <td className="ak-symbol">{sym}</td>
                        <td>{profits.length}</td>
                        <td style={{ color: "var(--ak-green)" }}>{wins.length}</td>
                        <td style={{ color: "#ff4141" }}>{losses.length}</td>
                        <td style={{ color: winRate >= 0.55 ? "var(--ak-green)" : "#f0b90b" }}>
                          {(winRate * 100).toFixed(1)}%
                        </td>
                        <td style={{ color: "var(--ak-green)" }}>${avgWin.toFixed(2)}</td>
                        <td style={{ color: "#ff4141" }}>${avgLoss.toFixed(2)}</td>
                        <td style={{ color: pnlColor(expectancy), fontWeight: 600 }}>
                          {expectancy >= 0 ? "+" : ""}${expectancy.toFixed(2)}
                        </td>
                      </tr>
                    );
                  });
                })()}
              </tbody>
            </table>
          </div>
        </div>
      </div>
    );
  }

  // ── TRADES TAB ─────────────────────────────────────────────────────────────

  function renderTrades() {
    if (!report) return null;
    return (
      <div className="ak-panel">
        <div className="ak-panel-header">TRADE HISTORY — {report.trades.length} trades</div>
        <div className="ak-panel-body" style={{ padding: 0, overflowX: "auto" }}>
          <table className="ak-scanner-table">
            <thead>
              <tr>
                <th>#</th><th>OPEN</th><th>CLOSE</th><th>SYMBOL</th>
                <th>TYPE</th><th>VOL</th><th>OPEN $</th><th>CLOSE $</th>
                <th>PROFIT</th><th>COMM</th><th>SWAP</th>
              </tr>
            </thead>
            <tbody>
              {report.trades.map((t, i) => (
                <tr key={t.ticket ?? i}>
                  <td style={{ color: "var(--ak-text-dim)" }}>{t.ticket ?? i + 1}</td>
                  <td style={{ fontSize: 10, color: "var(--ak-text-dim)" }}>{t.open_time?.slice(0, 16)}</td>
                  <td style={{ fontSize: 10, color: "var(--ak-text-dim)" }}>{t.close_time?.slice(0, 16)}</td>
                  <td className="ak-symbol">{t.symbol}</td>
                  <td style={{ color: t.order_type === "buy" ? "var(--ak-green)" : "#ff4141" }}>
                    {t.order_type?.toUpperCase()}
                  </td>
                  <td>{t.volume?.toFixed(2)}</td>
                  <td>{t.open_price?.toPrecision(6)}</td>
                  <td>{t.close_price?.toPrecision(6)}</td>
                  <td style={{ color: pnlColor(t.profit), fontWeight: 600 }}>
                    {t.profit >= 0 ? "+" : ""}${t.profit?.toFixed(2)}
                  </td>
                  <td style={{ color: "#ff4141", fontSize: 10 }}>${t.commission?.toFixed(2)}</td>
                  <td style={{ color: "var(--ak-text-dim)", fontSize: 10 }}>${t.swap?.toFixed(2)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>
    );
  }

  // ── EXPORT TAB ─────────────────────────────────────────────────────────────

  function renderExport() {
    return (
      <div style={{ display: "flex", flexDirection: "column", gap: 12, padding: 4 }}>
        <div className="ak-panel">
          <div className="ak-panel-header">REPORT PARAMETERS</div>
          <div className="ak-panel-body">
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
              {[
                { label: "ACCOUNT NAME", type: "text", value: accountName, setter: setAccountName },
                { label: "INITIAL DEPOSIT ($)", type: "number", value: initialDeposit, setter: (v: string) => setInitialDeposit(Number(v)) },
                { label: "PERIOD START", type: "date", value: periodStart, setter: setPeriodStart },
                { label: "PERIOD END",   type: "date", value: periodEnd,   setter: setPeriodEnd   },
              ].map(({ label, type, value, setter }) => (
                <div key={label}>
                  <label style={{ fontSize: 10, color: "var(--ak-text-dim)", display: "block", marginBottom: 4 }}>{label}</label>
                  <input
                    type={type}
                    value={String(value)}
                    onChange={(e) => setter(e.target.value)}
                    style={{
                      width: "100%", padding: "5px 8px", background: "var(--ak-dark)",
                      border: "1px solid var(--ak-border)", color: "var(--ak-text)",
                      borderRadius: 3, fontSize: 11, boxSizing: "border-box",
                    }}
                  />
                </div>
              ))}
            </div>
            <div style={{ marginTop: 10 }}>
              <button onClick={generate} disabled={loading} style={{
                padding: "6px 20px", background: "var(--ak-green)", color: "#000",
                border: "none", borderRadius: 4, cursor: "pointer", fontSize: 11, fontWeight: 700,
              }}>
                {loading ? "GENERATING…" : "REGENERATE REPORT"}
              </button>
            </div>
          </div>
        </div>

        <div className="ak-panel">
          <div className="ak-panel-header">EXPORT OPTIONS</div>
          <div className="ak-panel-body">
            <div style={{ display: "flex", gap: 10, flexWrap: "wrap" }}>
              {[
                { icon: "📊", title: "Excel (.xlsx)", desc: "4-sheet workbook: Summary · Trades · Monthly · Daily P&L.", btnLabel: "DOWNLOAD XLSX", btnColor: "#1e6b35",
                  onClick: () => report && exportXlsx(report) },
                { icon: "📝", title: "CSV Export", desc: "Flat CSV with all metrics and trade history.", btnLabel: "DOWNLOAD CSV", btnColor: "#1a3a5c",
                  onClick: () => report && exportCsv(report) },
                { icon: "📄", title: "PDF Report", desc: "Print-quality report with all metrics.", btnLabel: "PRINT / SAVE PDF", btnColor: "#8b0000",
                  onClick: () => { setActiveTab("overview"); setTimeout(() => window.print(), 200); } },
                { icon: "📋", title: "JSON Data", desc: "Raw report data for external analytics.", btnLabel: "DOWNLOAD JSON", btnColor: "#1a3a5c",
                  onClick: () => {
                    if (!report) return;
                    const blob = new Blob([JSON.stringify(report, null, 2)], { type: "application/json" });
                    const a = document.createElement("a");
                    a.href = URL.createObjectURL(blob);
                    a.download = `ak-report-${Date.now()}.json`;
                    a.click();
                  }},
              ].map(({ icon, title, desc, btnLabel, btnColor, onClick }) => (
                <div key={title} style={{
                  border: "1px solid var(--ak-border)", borderRadius: 6, padding: "16px 20px",
                  minWidth: 180, textAlign: "center", background: "var(--ak-dark)",
                }}>
                  <div style={{ fontSize: 24, marginBottom: 8 }}>{icon}</div>
                  <div style={{ fontSize: 12, fontWeight: 700, color: "var(--ak-text)", marginBottom: 4 }}>{title}</div>
                  <div style={{ fontSize: 10, color: "var(--ak-text-dim)", marginBottom: 12 }}>{desc}</div>
                  <button onClick={onClick} style={{
                    padding: "5px 14px", background: btnColor, color: "#fff",
                    border: "none", borderRadius: 3, cursor: "pointer", fontSize: 11,
                  }}>
                    {btnLabel}
                  </button>
                </div>
              ))}
            </div>
          </div>
        </div>
      </div>
    );
  }

  // ── Render ─────────────────────────────────────────────────────────────────

  return (
    <div className="ak-panel-grid" ref={printRef}>
      <div className="ak-scanner-tabs" style={{ gridColumn: "1 / -1" }}>
        {TABS.map((t) => (
          <button key={t.id}
            className={`ak-scanner-tab${activeTab === t.id ? " active" : ""}`}
            onClick={() => setActiveTab(t.id)}
          >{t.label}</button>
        ))}
        {report && (
          <span style={{ marginLeft: "auto", fontSize: 10, color: "var(--ak-text-dim)", alignSelf: "center", paddingRight: 8 }}>
            Report #{report.report_id?.slice?.(0, 8)}
          </span>
        )}
      </div>

      <div className="ak-scanner-body" style={{ gridColumn: "1 / -1", overflowY: "auto", padding: 8 }}>
        {!report ? (
          <div style={{ padding: 24, color: "var(--ak-text-dim)" }}>
            {loading ? "Generating report…" : error ? `Error: ${error}` : "No data"}
          </div>
        ) : (
          <>
            {activeTab === "overview"  && renderOverview()}
            {activeTab === "charts"    && renderCharts()}
            {activeTab === "analysis"  && renderAnalysis()}
            {activeTab === "trades"    && renderTrades()}
            {activeTab === "export"    && renderExport()}
          </>
        )}
      </div>
    </div>
  );
}
