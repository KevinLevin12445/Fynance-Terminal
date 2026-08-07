/**
 * AK-TERMINAL — Trading Journal
 *
 * Trade History · Notes · Tags · Strategy Attribution · Monthly P&L Heatmap · Behavioral Metrics
 *
 * Data sources:
 *  - Trade list:  /api/v1/journal/trades  (MT5 deal history + manual entries)
 *  - Performance: /api/v1/journal/performance
 *  - Strategies:  /api/v1/journal/strategies
 */

import { useCallback, useEffect, useState } from "react";
import { apiCall } from "../../api/client";
import { saveJournalNoteLocal, getJournalNotesLocal, enqueueSyncItem, flushOfflineSyncQueue } from "../../services/db";
import MetricRow from "../MetricRow";

// ── Types ────────────────────────────────────────────────────────────────────

interface Deal {
  ticket: number;
  order: number;
  symbol: string;
  side: string;
  volume: number;
  price: number;
  profit: number;
  commission: number;
  time: string;
  // Journal extras
  strategy?: string;
  setup?: string;
  tags?: string[];
  rating?: number;
  notes?: string;
  error_type?: string;
}

interface MonthlyPerf {
  year: number;
  month: number;
  net_profit: number;
  total_trades: number;
  win_rate: number;
}

interface Strategy {
  id: string;
  name: string;
  asset_class: string;
  timeframe: string;
  active: boolean;
}

// ── Helpers ───────────────────────────────────────────────────────────────────

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

function pctColor(v: number) {
  if (v > 0) return "var(--ak-green)";
  if (v < 0) return "#ff4141";
  return "var(--ak-text-dim)";
}

function impactColor(pnl: number, max: number): string {
  if (max === 0) return "rgba(255,255,255,0.05)";
  const ratio = pnl / max;
  if (pnl > 0) return `rgba(0,212,170,${0.08 + Math.abs(ratio) * 0.55})`;
  if (pnl < 0) return `rgba(255,65,65,${0.08 + Math.abs(ratio) * 0.55})`;
  return "rgba(255,255,255,0.04)";
}

function formatTime(iso: string) {
  try {
    return new Date(iso).toLocaleString("en-US", {
      month: "short", day: "2-digit",
      hour: "2-digit", minute: "2-digit", hour12: false,
    });
  } catch {
    return iso.slice(0, 16);
  }
}

// ── Monthly Heatmap ───────────────────────────────────────────────────────────

function MonthlyHeatmap({ monthly }: { monthly: MonthlyPerf[] }) {
  const maxAbs = Math.max(...monthly.map((m) => Math.abs(m.net_profit)), 1);
  return (
    <div>
      <div style={{
        display: "grid",
        gridTemplateColumns: "repeat(12, 1fr)",
        gap: 4,
      }}>
        {MONTHS.map((label, i) => {
          const m = monthly.find((x) => x.month === i + 1);
          const pnl = m?.net_profit ?? 0;
          const trades = m?.total_trades ?? 0;
          return (
            <div
              key={label}
              title={`${label}: $${pnl.toFixed(0)} (${trades} trades)`}
              style={{
                background: impactColor(pnl, maxAbs),
                borderRadius: 4,
                padding: "8px 4px",
                textAlign: "center",
                cursor: "default",
              }}
            >
              <div style={{ fontSize: 10, color: "var(--ak-text-dim)", marginBottom: 3 }}>{label}</div>
              <div style={{ fontSize: 11, fontWeight: 600, color: pctColor(pnl) }}>
                {pnl !== 0 ? (pnl >= 0 ? "+" : "") + "$" + Math.abs(pnl).toFixed(0) : "—"}
              </div>
              {trades > 0 && (
                <div style={{ fontSize: 9, color: "var(--ak-text-dim)" }}>{trades}T</div>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}

// ── Trade Detail Modal ────────────────────────────────────────────────────────

function TradeDetailModal({
  trade,
  strategies,
  onSave,
  onClose,
}: {
  trade: Deal;
  strategies: Strategy[];
  onSave: (t: Deal) => void;
  onClose: () => void;
}) {
  const [notes, setNotes] = useState(trade.notes ?? "");
  const [strategy, setStrategy] = useState(trade.strategy ?? "");
  const [tags, setTags] = useState((trade.tags ?? []).join(", "));
  const [rating, setRating] = useState(trade.rating ?? 3);
  const [errorType, setErrorType] = useState(trade.error_type ?? "no_error");

  function save() {
    onSave({
      ...trade,
      notes,
      strategy,
      tags: tags.split(",").map((t) => t.trim()).filter(Boolean),
      rating,
      error_type: errorType,
    });
    onClose();
  }

  return (
    <div style={{
      position: "fixed", inset: 0, background: "rgba(0,0,0,0.75)",
      zIndex: 1000, display: "flex", alignItems: "center", justifyContent: "center",
    }}>
      <div style={{
        background: "var(--ak-bg-1)", border: "1px solid var(--ak-border)",
        borderRadius: 8, padding: 24, width: 480, maxHeight: "80vh", overflowY: "auto",
      }}>
        <div style={{ fontSize: 13, fontWeight: 700, marginBottom: 16, color: "var(--ak-text)" }}>
          JOURNAL — #{trade.ticket} {trade.symbol}
        </div>

        {/* Trade facts */}
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8, marginBottom: 16 }}>
          <MetricRow label="Side" value={trade.side.toUpperCase()} />
          <MetricRow label="Volume" value={trade.volume.toFixed(2)} />
          <MetricRow label="Price" value={trade.price.toPrecision(6)} />
          <MetricRow label="P&L"
            value={`${trade.profit >= 0 ? "+" : ""}$${trade.profit.toFixed(2)}`}
            negative={trade.profit < 0}
          />
        </div>

        {/* Strategy */}
        <label style={{ display: "block", marginBottom: 8, fontSize: 11, color: "var(--ak-text-dim)" }}>
          STRATEGY ATTRIBUTION
        </label>
        <select
          value={strategy}
          onChange={(e) => setStrategy(e.target.value)}
          style={{
            width: "100%", padding: "6px 8px", background: "var(--ak-bg-2)",
            border: "1px solid var(--ak-border)", color: "var(--ak-text)",
            borderRadius: 4, fontSize: 12, marginBottom: 12,
          }}
        >
          <option value="">— unattributed —</option>
          {strategies.map((s) => <option key={s.id} value={s.name}>{s.name}</option>)}
        </select>

        {/* Tags */}
        <label style={{ display: "block", marginBottom: 4, fontSize: 11, color: "var(--ak-text-dim)" }}>
          TAGS (comma-separated)
        </label>
        <input
          value={tags}
          onChange={(e) => setTags(e.target.value)}
          placeholder="news, breakout, confluent..."
          style={{
            width: "100%", padding: "6px 8px", background: "var(--ak-bg-2)",
            border: "1px solid var(--ak-border)", color: "var(--ak-text)",
            borderRadius: 4, fontSize: 12, marginBottom: 12, boxSizing: "border-box",
          }}
        />

        {/* Rating */}
        <label style={{ display: "block", marginBottom: 4, fontSize: 11, color: "var(--ak-text-dim)" }}>
          QUALITY RATING
        </label>
        <div style={{ display: "flex", gap: 8, marginBottom: 12 }}>
          {[1, 2, 3, 4, 5].map((r) => (
            <button
              key={r}
              onClick={() => setRating(r)}
              style={{
                padding: "4px 12px",
                background: rating === r ? "var(--ak-accent)" : "var(--ak-bg-2)",
                color: rating === r ? "#000" : "var(--ak-text-dim)",
                border: "none", borderRadius: 4, cursor: "pointer", fontSize: 12,
              }}
            >
              {"★".repeat(r)}
            </button>
          ))}
        </div>

        {/* Error type */}
        <label style={{ display: "block", marginBottom: 4, fontSize: 11, color: "var(--ak-text-dim)" }}>
          ERROR / VIOLATION
        </label>
        <select
          value={errorType}
          onChange={(e) => setErrorType(e.target.value)}
          style={{
            width: "100%", padding: "6px 8px", background: "var(--ak-bg-2)",
            border: "1px solid var(--ak-border)", color: "var(--ak-text)",
            borderRadius: 4, fontSize: 12, marginBottom: 12,
          }}
        >
          <option value="no_error">No error — executed as planned</option>
          <option value="early_exit">Early exit</option>
          <option value="late_entry">Late entry</option>
          <option value="wrong_direction">Wrong direction</option>
          <option value="oversize">Position oversized</option>
          <option value="no_setup">No valid setup</option>
          <option value="revenge">Revenge trade</option>
          <option value="fomo">FOMO entry</option>
        </select>

        {/* Notes */}
        <label style={{ display: "block", marginBottom: 4, fontSize: 11, color: "var(--ak-text-dim)" }}>
          NOTES
        </label>
        <textarea
          value={notes}
          onChange={(e) => setNotes(e.target.value)}
          rows={4}
          placeholder="What was the setup? What did you do well or poorly?"
          style={{
            width: "100%", padding: "8px", background: "var(--ak-bg-2)",
            border: "1px solid var(--ak-border)", color: "var(--ak-text)",
            borderRadius: 4, fontSize: 12, resize: "vertical", boxSizing: "border-box",
            marginBottom: 16,
          }}
        />

        <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
          <button
            onClick={onClose}
            style={{
              padding: "6px 16px", background: "var(--ak-bg-2)",
              border: "1px solid var(--ak-border)", color: "var(--ak-text-dim)",
              borderRadius: 4, cursor: "pointer", fontSize: 12,
            }}
          >
            Cancel
          </button>
          <button
            onClick={save}
            style={{
              padding: "6px 16px", background: "var(--ak-accent)",
              border: "none", color: "#000", borderRadius: 4, cursor: "pointer",
              fontSize: 12, fontWeight: 700,
            }}
          >
            Save Entry
          </button>
        </div>
      </div>
    </div>
  );
}

// ── Main Panel ────────────────────────────────────────────────────────────────

type JournalTab = "trades" | "monthly" | "behavioral" | "strategies";

const TABS: { id: JournalTab; label: string }[] = [
  { id: "trades",     label: "TRADE HISTORY"    },
  { id: "monthly",    label: "MONTHLY P&L"      },
  { id: "behavioral", label: "BEHAVIORAL"        },
  { id: "strategies", label: "STRATEGIES"        },
];

export default function JournalPanel() {
  const [activeTab, setActiveTab] = useState<JournalTab>("trades");
  const [trades, setTrades] = useState<Deal[]>([]);
  const [journal, setJournal] = useState<Map<number, Partial<Deal>>>(new Map());
  const [monthly, setMonthly] = useState<MonthlyPerf[]>([]);
  const [strategies, setStrategies] = useState<Strategy[]>([]);
  const [selectedTrade, setSelectedTrade] = useState<Deal | null>(null);
  const [filterStrategy, setFilterStrategy] = useState<string>("all");
  const [filterOutcome, setFilterOutcome] = useState<string>("all");
  const [searchSymbol, setSearchSymbol] = useState<string>("");
  const [selectedYear, setSelectedYear] = useState<number>(new Date().getFullYear());
  const [syncStatus, setSyncStatus] = useState<"synced" | "offline" | "syncing">("synced");

  const loadAll = useCallback(async () => {
    // 1. First load local IndexedDB cache for instant display
    try {
      const localNotes = await getJournalNotesLocal();
      if (localNotes.length > 0) {
        const localMap = new Map<number, Partial<Deal>>();
        localNotes.forEach((n) => {
          const ticket = Number(n.id);
          if (!isNaN(ticket)) {
            localMap.set(ticket, { notes: n.note, tags: n.tags, symbol: n.symbol });
          }
        });
        setJournal(localMap);
      }
    } catch { /* IndexedDB fallback */ }

    // 2. Fetch server state and attempt flushing offline sync queue
    try {
      const [tradesResp, perfResp, stratResp] = await Promise.all([
        apiCall<{ trades: Deal[] }>("/api/v1/journal/trades", { from: "2020-01-01" }),
        apiCall<{ monthly: MonthlyPerf[] }>("/api/v1/journal/performance", { year: selectedYear }),
        apiCall<{ strategies: Strategy[] }>("/api/v1/journal/strategies", {}),
      ]);
      setTrades(tradesResp.trades ?? []);
      setMonthly(perfResp.monthly ?? []);
      setStrategies(stratResp.strategies ?? []);
      setSyncStatus("synced");

      // Auto-flush pending queue
      flushOfflineSyncQueue(apiCall as (p: string, b: Record<string, unknown>) => Promise<unknown>)
        .then(({ flushed }) => {
          if (flushed > 0) console.info(`Synced ${flushed} offline journal entries to server.`);
        })
        .catch(() => {});
    } catch (_e) {
      setSyncStatus("offline");
    }
  }, [selectedYear]);

  useEffect(() => {
    loadAll();
  }, [loadAll]);

  function saveJournalEntry(t: Deal) {
    const entryData = {
      notes:      t.notes      ?? "",
      strategy:   t.strategy   ?? "",
      tags:       t.tags       ?? [],
      rating:     t.rating     ?? 3,
      error_type: t.error_type ?? "no_error",
    };

    setJournal((prev) => {
      const next = new Map(prev);
      next.set(t.ticket, entryData);
      return next;
    });

    // 1. Save locally in IndexedDB first
    saveJournalNoteLocal({
      id: String(t.ticket),
      symbol: t.symbol,
      tags: t.tags ?? [],
      note: t.notes ?? "",
      updated_at: new Date().toISOString(),
      sync_status: "pending_sync",
    }).catch(console.error);

    // 2. Attempt API server persist
    apiCall("/api/v1/journal/entry", {
      ticket:     t.ticket,
      symbol:     t.symbol,
      notes:      t.notes      ?? null,
      strategy:   t.strategy   ?? null,
      tags:       t.tags       ?? [],
      rating:     t.rating     ?? null,
      error_type: t.error_type ?? null,
    })
      .then(() => {
        setSyncStatus("synced");
      })
      .catch(async () => {
        setSyncStatus("offline");
        // Enqueue offline item for auto-retry
        await enqueueSyncItem({
          id: `note_${t.ticket}_${Date.now()}`,
          action: "SAVE_NOTE",
          payload: {
            ticket: t.ticket,
            symbol: t.symbol,
            notes: t.notes ?? null,
            strategy: t.strategy ?? null,
            tags: t.tags ?? [],
            rating: t.rating ?? null,
            error_type: t.error_type ?? null,
          },
          timestamp: new Date().toISOString(),
          retries: 0,
        });
      });
  }

  function enrichedTrade(t: Deal): Deal {
    const extras = journal.get(t.ticket) ?? {};
    return { ...t, ...extras };
  }

  // ── Filtered trades ──────────────────────────────────────────────────────

  const filteredTrades = trades
    .map(enrichedTrade)
    .filter((t) => {
      const stratOk = filterStrategy === "all" || (t.strategy ?? "") === filterStrategy;
      const outOk = filterOutcome === "all"
        || (filterOutcome === "win" && t.profit > 0)
        || (filterOutcome === "loss" && t.profit < 0);
      const symOk = !searchSymbol || t.symbol.toLowerCase().includes(searchSymbol.toLowerCase());
      return stratOk && outOk && symOk;
    });

  // ── Aggregate stats ──────────────────────────────────────────────────────

  const totalPnl = filteredTrades.reduce((s, t) => s + t.profit, 0);
  const totalTrades = filteredTrades.length;
  const wins = filteredTrades.filter((t) => t.profit > 0).length;
  const winRate = totalTrades > 0 ? (wins / totalTrades) * 100 : 0;
  const grossWin = filteredTrades.filter((t) => t.profit > 0).reduce((s, t) => s + t.profit, 0);
  const grossLoss = Math.abs(filteredTrades.filter((t) => t.profit < 0).reduce((s, t) => s + t.profit, 0));
  const profitFactor = grossLoss > 0 ? grossWin / grossLoss : grossWin > 0 ? Infinity : 0;

  function renderTab() {
    switch (activeTab) {
      case "trades":
        return (
          <div className="ak-panel-grid" style={{ gap: 8 }}>
            {/* Summary bar */}
            <div className="ak-panel" style={{ padding: "6px 12px", display: "flex", gap: 20, flexWrap: "wrap" }}>
              <MetricRow label="Trades"       value={String(totalTrades)} />
              <MetricRow label="Net P&L"      value={`${totalPnl >= 0 ? "+" : ""}$${totalPnl.toFixed(2)}`} negative={totalPnl < 0} />
              <MetricRow label="Win Rate"     value={`${winRate.toFixed(1)}%`} />
              <MetricRow label="Prof. Factor" value={profitFactor === Infinity ? "∞" : profitFactor.toFixed(2)} />
              <MetricRow label="Sync Status"  value={syncStatus.toUpperCase()} negative={syncStatus === "offline"} />
            </div>

            {/* Filters */}
            <div className="ak-panel" style={{ padding: "6px 12px", display: "flex", gap: 10, flexWrap: "wrap", alignItems: "center" }}>
              <input
                value={searchSymbol}
                onChange={(e) => setSearchSymbol(e.target.value)}
                placeholder="Search symbol..."
                style={{
                  fontSize: 11, padding: "4px 8px", background: "var(--ak-bg-2)",
                  border: "1px solid var(--ak-border)", color: "var(--ak-text)",
                  borderRadius: 4, width: 120,
                }}
              />
              <select
                value={filterStrategy}
                onChange={(e) => setFilterStrategy(e.target.value)}
                style={{
                  fontSize: 11, padding: "4px 8px", background: "var(--ak-bg-2)",
                  border: "1px solid var(--ak-border)", color: "var(--ak-text)", borderRadius: 4,
                }}
              >
                <option value="all">All Strategies</option>
                {strategies.map((s) => <option key={s.id} value={s.name}>{s.name}</option>)}
              </select>
              <select
                value={filterOutcome}
                onChange={(e) => setFilterOutcome(e.target.value)}
                style={{
                  fontSize: 11, padding: "4px 8px", background: "var(--ak-bg-2)",
                  border: "1px solid var(--ak-border)", color: "var(--ak-text)", borderRadius: 4,
                }}
              >
                <option value="all">All Outcomes</option>
                <option value="win">Wins Only</option>
                <option value="loss">Losses Only</option>
              </select>
            </div>

            {/* Trades table */}
            <div className="ak-panel">
              <div className="ak-panel-header">TRADE HISTORY</div>
              <div className="ak-panel-body" style={{ padding: 0, overflowX: "auto" }}>
                {filteredTrades.length > 0 ? (
                  <table className="ak-scanner-table">
                    <thead>
                      <tr>
                        <th>TIME</th>
                        <th>SYMBOL</th>
                        <th>SIDE</th>
                        <th>VOL</th>
                        <th>PRICE</th>
                        <th>P&L</th>
                        <th>STRATEGY</th>
                        <th>TAGS</th>
                        <th>★</th>
                        <th></th>
                      </tr>
                    </thead>
                    <tbody>
                      {filteredTrades.slice(0, 200).map((t) => (
                        <tr key={t.ticket}>
                          <td style={{ fontSize: 10, color: "var(--ak-text-dim)" }}>
                            {formatTime(t.time)}
                          </td>
                          <td className="ak-symbol">{t.symbol}</td>
                          <td style={{ color: t.side.toLowerCase() === "buy" ? "var(--ak-green)" : "#ff4141" }}>
                            {t.side.toUpperCase()}
                          </td>
                          <td>{t.volume.toFixed(2)}</td>
                          <td>{t.price.toPrecision(6)}</td>
                          <td style={{ color: pctColor(t.profit), fontWeight: 600 }}>
                            {t.profit >= 0 ? "+" : ""}${t.profit.toFixed(2)}
                          </td>
                          <td style={{ color: "var(--ak-text-dim)", fontSize: 10 }}>
                            {t.strategy ?? "—"}
                          </td>
                          <td style={{ fontSize: 9 }}>
                            {(t.tags ?? []).slice(0, 2).map((tag) => (
                              <span key={tag} style={{
                                background: "var(--ak-bg-2)", borderRadius: 3,
                                padding: "1px 5px", marginRight: 3, color: "var(--ak-text-dim)",
                              }}>
                                {tag}
                              </span>
                            ))}
                          </td>
                          <td style={{ color: "#f0b90b" }}>
                            {t.rating ? "★".repeat(t.rating) : "—"}
                          </td>
                          <td>
                            <button
                              onClick={() => setSelectedTrade(t)}
                              style={{
                                fontSize: 10, padding: "2px 8px",
                                background: "var(--ak-bg-2)", border: "1px solid var(--ak-border)",
                                color: "var(--ak-text-dim)", borderRadius: 3, cursor: "pointer",
                              }}
                            >
                              JOURNAL
                            </button>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                ) : (
                  <div style={{ padding: 16, color: "var(--ak-text-dim)", fontSize: 12 }}>
                    No trade history available. Connect MT5 to load deal history.
                  </div>
                )}
              </div>
            </div>
          </div>
        );

      case "monthly":
        return (
          <div className="ak-panel-grid" style={{ gap: 8 }}>
            <div className="ak-panel">
              <div className="ak-panel-header" style={{ display: "flex", alignItems: "center", gap: 12 }}>
                <span>MONTHLY P&L — {selectedYear}</span>
                <div style={{ marginLeft: "auto", display: "flex", gap: 6 }}>
                  {[selectedYear - 2, selectedYear - 1, selectedYear].map((y) => (
                    <button
                      key={y}
                      onClick={() => setSelectedYear(y)}
                      style={{
                        fontSize: 10, padding: "2px 8px",
                        background: selectedYear === y ? "var(--ak-accent)" : "var(--ak-bg-2)",
                        color: selectedYear === y ? "#000" : "var(--ak-text-dim)",
                        border: "none", borderRadius: 3, cursor: "pointer",
                      }}
                    >
                      {y}
                    </button>
                  ))}
                </div>
              </div>
              <div className="ak-panel-body">
                <MonthlyHeatmap monthly={monthly} />
              </div>
            </div>

            {/* Annual summary */}
            <div className="ak-panel">
              <div className="ak-panel-header">ANNUAL SUMMARY — {selectedYear}</div>
              <div className="ak-panel-body">
                <MetricRow
                  label="YTD Net P&L"
                  value={`${totalPnl >= 0 ? "+" : ""}$${totalPnl.toFixed(2)}`}
                  negative={totalPnl < 0}
                />
                <MetricRow label="Total Trades" value={String(totalTrades)} />
                <MetricRow label="Win Rate" value={`${winRate.toFixed(1)}%`} />
                <MetricRow label="Profit Factor" value={profitFactor === Infinity ? "∞" : profitFactor.toFixed(2)} />
                <MetricRow label="Gross Win" value={`$${grossWin.toFixed(2)}`} />
                <MetricRow label="Gross Loss" value={`$${grossLoss.toFixed(2)}`} negative />
              </div>
            </div>
          </div>
        );

      case "behavioral":
        return (
          <div className="ak-panel-grid" style={{ gap: 8 }}>
            <div className="ak-panel">
              <div className="ak-panel-header">BEHAVIORAL METRICS</div>
              <div className="ak-panel-body">
                <div style={{ color: "var(--ak-text-dim)", fontSize: 12 }}>
                  Daily discipline logs — coming soon. Track emotional state, plan adherence, and over-trading.
                </div>
                <div style={{ marginTop: 12 }}>
                  <MetricRow label="Trades Meeting Plan" value="—" />
                  <MetricRow label="FOMO Entries" value="—" />
                  <MetricRow label="Revenge Trades" value="—" />
                  <MetricRow label="Avg Discipline Score" value="—" />
                </div>
              </div>
            </div>

            {/* Error type distribution */}
            {trades.length > 0 && (
              <div className="ak-panel">
                <div className="ak-panel-header">ERROR DISTRIBUTION</div>
                <div className="ak-panel-body">
                  {["no_error", "early_exit", "late_entry", "wrong_direction", "oversize", "fomo", "revenge"].map((err) => {
                    const count = trades.filter((t) => enrichedTrade(t).error_type === err).length;
                    const pct = totalTrades > 0 ? (count / totalTrades) * 100 : 0;
                    return (
                      <div key={err} style={{ marginBottom: 8 }}>
                        <div style={{ display: "flex", justifyContent: "space-between", fontSize: 11, marginBottom: 3 }}>
                          <span style={{ color: err === "no_error" ? "var(--ak-green)" : "var(--ak-text-dim)" }}>
                            {err.replace("_", " ").toUpperCase()}
                          </span>
                          <span style={{ color: "var(--ak-text)" }}>{count} ({pct.toFixed(1)}%)</span>
                        </div>
                        <div style={{ height: 5, background: "var(--ak-bg-2)", borderRadius: 3 }}>
                          <div style={{
                            height: "100%", width: `${pct}%`,
                            background: err === "no_error" ? "var(--ak-green)" : "#f0b90b",
                            borderRadius: 3, transition: "width 0.4s ease",
                          }} />
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>
            )}
          </div>
        );

      case "strategies":
        return (
          <div className="ak-panel-grid" style={{ gap: 8 }}>
            <div className="ak-panel">
              <div className="ak-panel-header">STRATEGY REGISTER</div>
              <div className="ak-panel-body" style={{ padding: 0 }}>
                <table className="ak-scanner-table">
                  <thead>
                    <tr>
                      <th>STRATEGY</th>
                      <th>CLASS</th>
                      <th>TF</th>
                      <th>TRADES</th>
                      <th>WIN RATE</th>
                      <th>NET P&L</th>
                      <th>STATUS</th>
                    </tr>
                  </thead>
                  <tbody>
                    {strategies.map((s) => {
                      const stratTrades = trades.filter((t) => enrichedTrade(t).strategy === s.name);
                      const stratPnl = stratTrades.reduce((sum, t) => sum + t.profit, 0);
                      const stratWins = stratTrades.filter((t) => t.profit > 0).length;
                      const stratWr = stratTrades.length > 0 ? (stratWins / stratTrades.length) * 100 : 0;
                      return (
                        <tr key={s.id}>
                          <td className="ak-symbol">{s.name}</td>
                          <td style={{ color: "var(--ak-text-dim)", fontSize: 10 }}>{s.asset_class}</td>
                          <td style={{ color: "var(--ak-text-dim)", fontSize: 10 }}>{s.timeframe}</td>
                          <td>{stratTrades.length}</td>
                          <td style={{ color: stratWr >= 55 ? "var(--ak-green)" : "var(--ak-text-dim)" }}>
                            {stratTrades.length > 0 ? `${stratWr.toFixed(1)}%` : "—"}
                          </td>
                          <td style={{ color: pctColor(stratPnl) }}>
                            {stratTrades.length > 0 ? `${stratPnl >= 0 ? "+" : ""}$${stratPnl.toFixed(2)}` : "—"}
                          </td>
                          <td style={{ color: s.active ? "var(--ak-green)" : "var(--ak-text-dim)", fontSize: 10 }}>
                            {s.active ? "ACTIVE" : "INACTIVE"}
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            </div>
          </div>
        );
    }
  }

  return (
    <div className="ak-panel-grid">
      {/* Tab bar */}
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

      {/* Content */}
      <div className="ak-scanner-body">{renderTab()}</div>

      {/* Trade detail modal */}
      {selectedTrade && (
        <TradeDetailModal
          trade={selectedTrade}
          strategies={strategies}
          onSave={saveJournalEntry}
          onClose={() => setSelectedTrade(null)}
        />
      )}
    </div>
  );
}
