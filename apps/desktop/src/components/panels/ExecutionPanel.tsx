/**
 * AK-TERMINAL — Execution Panel
 *
 * Institutional order entry form with:
 *  - Buy / Sell direction
 *  - Market / Limit / Stop order types
 *  - Volume input with validation
 *  - Risk-based sizing (% equity)
 *  - SL / TP configurables
 *  - Slippage analytics
 *  - Confirmation step before fire
 *  - Open positions table with close button
 */

import { useCallback, useEffect, useRef, useState } from "react";
import { apiCall } from "../../api/client";
import { useSymbolStore } from "../../stores/symbolStore";
import MetricRow from "../MetricRow";
import SymbolSelector from "../SymbolSelector";

// ── Types ──────────────────────────────────────────────────────────────────────

interface Mt5Account {
  balance: number;
  equity: number;
  margin: number;
  free_margin: number;
  leverage: number;
  currency: string;
}

interface Mt5Position {
  ticket: number;
  symbol: string;
  side: string;
  volume: number;
  price_open: number;
  price_current: number;
  profit: number;
  swap: number;
}

interface OrderResult {
  slippage_estimate?: {
    expected_slippage_bps: string | number;
    market_impact_bps: string | number;
    spread_cost_bps: string | number;
    total_cost_bps: string | number;
  };
  mt5_execution?: { ticket: number; retcode: number; message: string };
  broker_status?: string;
  error?: string;
}

type OrderSide = "buy" | "sell";
type OrderType = "market" | "limit" | "stop";

// ── Helpers ────────────────────────────────────────────────────────────────────

function pnlColor(v: number) {
  return v > 0 ? "var(--ak-green)" : v < 0 ? "#ff4141" : "var(--ak-text-dim)";
}

const S: Record<string, React.CSSProperties> = {
  label: { fontSize: 9, color: "var(--ak-text-dim)", textTransform: "uppercase" as const, marginBottom: 3 },
  input: {
    width: "100%", background: "var(--ak-bg-2)", border: "1px solid var(--ak-border)",
    color: "var(--ak-text)", padding: "5px 8px", fontSize: 12,
    fontFamily: "var(--ak-font)", borderRadius: 3, outline: "none",
  },
  select: {
    width: "100%", background: "var(--ak-bg-2)", border: "1px solid var(--ak-border)",
    color: "var(--ak-text)", padding: "5px 8px", fontSize: 12,
    fontFamily: "var(--ak-font)", borderRadius: 3, outline: "none", cursor: "pointer",
  },
  field: { display: "flex", flexDirection: "column" as const, gap: 3 },
  row: { display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 },
};

// ── Main ───────────────────────────────────────────────────────────────────────

export default function ExecutionPanel() {
  const selected = useSymbolStore((s) => s.selectedSymbol);
  const loadSymbols = useSymbolStore((s) => s.loadSymbols);

  // Account + positions
  const [account, setAccount] = useState<Mt5Account | null>(null);
  const [positions, setPositions] = useState<Mt5Position[]>([]);
  const pollRef = useRef<number | null>(null);

  // Order form state
  const [side, setSide] = useState<OrderSide>("buy");
  const [orderType, setOrderType] = useState<OrderType>("market");
  const [volume, setVolume] = useState("0.10");
  const [limitPrice, setLimitPrice] = useState("");
  const [sl, setSl] = useState("");
  const [tp, setTp] = useState("");
  const [riskPct, setRiskPct] = useState("1.0");
  const [useRiskSizing, setUseRiskSizing] = useState(false);
  const [comment, setComment] = useState("");

  // Submit state
  const [confirm, setConfirm] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [result, setResult] = useState<OrderResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  const loadData = useCallback(() => {
    apiCall<Mt5Account>("/api/v1/market/account", {}).then(setAccount).catch(() => null);
    apiCall<{ positions: Mt5Position[] }>("/api/v1/market/positions", {})
      .then((r) => setPositions(r.positions ?? []))
      .catch(() => null);
  }, []);

  useEffect(() => {
    loadSymbols();
    loadData();
    pollRef.current = window.setInterval(loadData, 5000);
    return () => { if (pollRef.current !== null) clearInterval(pollRef.current); };
  }, [loadSymbols, loadData]);

  // Auto-compute volume when risk sizing is on
  useEffect(() => {
    if (!useRiskSizing || !account) return;
    const pct = parseFloat(riskPct);
    if (isNaN(pct) || pct <= 0) return;
    const riskAmount = account.equity * (pct / 100);
    // For XAUUSD: 1 lot ≈ 100 oz. Approximate SL distance 15 USD for sizing.
    const slDist = sl ? Math.abs(parseFloat(sl)) : 15;
    const lotValue = 100; // contract size XAUUSD per lot in price terms
    if (slDist > 0) {
      const lots = riskAmount / (slDist * lotValue);
      setVolume(Math.max(0.01, Math.round(lots * 100) / 100).toFixed(2));
    }
  }, [useRiskSizing, riskPct, sl, account]);

  const submitOrder = async () => {
    if (!selected) return;
    setSubmitting(true);
    setError(null);
    setResult(null);
    setConfirm(false);
    try {
      const qty = parseFloat(volume);
      if (isNaN(qty) || qty <= 0) throw new Error("Invalid volume");
      const payload: Record<string, unknown> = {
        account_id: "00000000-0000-0000-0000-000000000001",
        instrument_id: "00000000-0000-0000-0000-000000000002",
        symbol: selected,
        side,
        order_type: orderType,
        quantity: qty,
        spread_bps: 1.0,
        account_equity: account?.equity ?? 100000,
        risk_pct: parseFloat(riskPct),
        comment: comment || undefined,
      };
      if (orderType !== "market" && limitPrice) payload.limit_price = parseFloat(limitPrice);
      if (sl) payload.stop_loss = parseFloat(sl);
      if (tp) payload.take_profit = parseFloat(tp);

      const res = await apiCall<OrderResult>("/api/v1/execution/order", payload);
      setResult(res);
      loadData(); // refresh positions
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Execution failed");
    } finally {
      setSubmitting(false);
    }
  };

  const closePosition = async (ticket: number) => {
    try {
      await apiCall("/api/v1/execution/close", { ticket });
      loadData();
    } catch (_e) { /* ignore */ }
  };

  const slip = result?.slippage_estimate;
  const totalPnl = positions.reduce((s, p) => s + p.profit + p.swap, 0);

  return (
    <div style={{ display: "flex", flexDirection: "column", flex: 1, overflow: "hidden", gap: 1, background: "var(--ak-border)" }}>

      <div style={{ display: "grid", gridTemplateColumns: "300px 1fr 1fr", gap: 1, flex: 1, overflow: "hidden", background: "var(--ak-border)" }}>

        {/* ── ORDER FORM ─────────────────────────────────────────── */}
        <div style={{ background: "var(--ak-panel)", display: "flex", flexDirection: "column", overflow: "auto" }}>
          <div className="ak-panel-header">ORDER ENTRY — {selected ?? "NO SYMBOL"}</div>
          <div style={{ padding: "12px", display: "flex", flexDirection: "column", gap: 10 }}>

            <SymbolSelector />

            {/* Direction */}
            <div style={S.field}>
              <div style={S.label}>DIRECTION</div>
              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
                {(["buy", "sell"] as OrderSide[]).map((d) => (
                  <button key={d} onClick={() => setSide(d)} style={{
                    padding: "8px 0", fontWeight: 700, fontSize: 13, borderRadius: 3, cursor: "pointer",
                    border: side === d ? "none" : "1px solid var(--ak-border)",
                    background: side === d
                      ? d === "buy" ? "var(--ak-green)" : "#ff4141"
                      : "var(--ak-bg-2)",
                    color: side === d ? "#000" : "var(--ak-text-dim)",
                    transition: "all 0.15s",
                  }}>
                    {d === "buy" ? "▲ BUY" : "▼ SELL"}
                  </button>
                ))}
              </div>
            </div>

            {/* Order type */}
            <div style={S.field}>
              <div style={S.label}>ORDER TYPE</div>
              <select value={orderType} onChange={(e) => setOrderType(e.target.value as OrderType)} style={S.select}>
                <option value="market">Market Order</option>
                <option value="limit">Limit Order</option>
                <option value="stop">Stop Order</option>
              </select>
            </div>

            {/* Limit price */}
            {orderType !== "market" && (
              <div style={S.field}>
                <div style={S.label}>PRICE</div>
                <input type="number" step="0.01" value={limitPrice} onChange={(e) => setLimitPrice(e.target.value)}
                  placeholder="Enter price" style={S.input} />
              </div>
            )}

            {/* Volume + Risk sizing toggle */}
            <div style={S.field}>
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 3 }}>
                <span style={S.label}>VOLUME (LOT)</span>
                <label style={{ fontSize: 9, color: "var(--ak-text-dim)", display: "flex", alignItems: "center", gap: 4, cursor: "pointer" }}>
                  <input type="checkbox" checked={useRiskSizing} onChange={(e) => setUseRiskSizing(e.target.checked)} />
                  RISK SIZING
                </label>
              </div>
              {useRiskSizing ? (
                <div style={S.row}>
                  <div style={S.field}>
                    <div style={S.label}>RISK %</div>
                    <input type="number" step="0.1" min="0.1" max="10" value={riskPct}
                      onChange={(e) => setRiskPct(e.target.value)} style={S.input} />
                  </div>
                  <div style={S.field}>
                    <div style={S.label}>COMPUTED LOT</div>
                    <div style={{ ...S.input as object, display: "flex", alignItems: "center", color: "var(--ak-green)", fontWeight: 700 }}>{volume}</div>
                  </div>
                </div>
              ) : (
                <input type="number" step="0.01" min="0.01" max="100" value={volume}
                  onChange={(e) => setVolume(e.target.value)} style={S.input} />
              )}
            </div>

            {/* SL / TP */}
            <div style={S.row}>
              <div style={S.field}>
                <div style={S.label}>STOP LOSS</div>
                <input type="number" step="0.01" value={sl} onChange={(e) => setSl(e.target.value)}
                  placeholder="Optional" style={S.input} />
              </div>
              <div style={S.field}>
                <div style={S.label}>TAKE PROFIT</div>
                <input type="number" step="0.01" value={tp} onChange={(e) => setTp(e.target.value)}
                  placeholder="Optional" style={S.input} />
              </div>
            </div>

            {/* Comment */}
            <div style={S.field}>
              <div style={S.label}>COMMENT (OPTIONAL)</div>
              <input type="text" value={comment} onChange={(e) => setComment(e.target.value)}
                placeholder="Strategy tag..." style={S.input} maxLength={32} />
            </div>

            {/* Risk preview */}
            {account && volume && (
              <div style={{ background: "var(--ak-bg-2)", border: "1px solid var(--ak-border)", borderRadius: 3, padding: "8px 10px", fontSize: 10 }}>
                <div style={{ display: "flex", justifyContent: "space-between", marginBottom: 3 }}>
                  <span style={{ color: "var(--ak-text-dim)" }}>ESTIMATED RISK</span>
                  <span style={{ color: "#f0b90b", fontWeight: 700 }}>
                    ${(parseFloat(volume) * 100 * (sl ? Math.abs(parseFloat(sl)) : 15)).toFixed(0)}
                  </span>
                </div>
                <div style={{ display: "flex", justifyContent: "space-between" }}>
                  <span style={{ color: "var(--ak-text-dim)" }}>% OF EQUITY</span>
                  <span style={{ color: "var(--ak-text-dim)" }}>
                    {((parseFloat(volume) * 100 * (sl ? Math.abs(parseFloat(sl)) : 15)) / account.equity * 100).toFixed(2)}%
                  </span>
                </div>
              </div>
            )}

            {/* Submit / Confirm */}
            {!confirm ? (
              <button
                onClick={() => setConfirm(true)}
                disabled={!selected || submitting}
                style={{
                  padding: "10px", fontWeight: 700, fontSize: 13, borderRadius: 3, cursor: "pointer",
                  border: "none", marginTop: 4,
                  background: !selected ? "var(--ak-bg-2)" : side === "buy" ? "var(--ak-green)" : "#ff4141",
                  color: !selected ? "var(--ak-text-dim)" : "#000",
                  transition: "all 0.15s",
                }}
              >
                {side === "buy" ? "▲ PLACE BUY ORDER" : "▼ PLACE SELL ORDER"}
              </button>
            ) : (
              <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                <div style={{
                  background: "rgba(255,65,65,0.1)", border: "1px solid rgba(255,65,65,0.3)",
                  borderRadius: 3, padding: "8px 10px", fontSize: 11, color: "#ff8888", textAlign: "center",
                }}>
                  CONFIRM: {side.toUpperCase()} {volume} {selected} @ {orderType.toUpperCase()}
                </div>
                <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
                  <button onClick={() => setConfirm(false)} style={{
                    padding: "8px", background: "var(--ak-bg-2)", border: "1px solid var(--ak-border)",
                    color: "var(--ak-text-dim)", borderRadius: 3, cursor: "pointer", fontSize: 11,
                  }}>CANCEL</button>
                  <button onClick={submitOrder} disabled={submitting} style={{
                    padding: "8px", background: submitting ? "var(--ak-bg-2)" : side === "buy" ? "var(--ak-green)" : "#ff4141",
                    border: "none", color: "#000", borderRadius: 3,
                    cursor: submitting ? "default" : "pointer", fontWeight: 700, fontSize: 11,
                  }}>
                    {submitting ? "EXECUTING…" : "CONFIRM"}
                  </button>
                </div>
              </div>
            )}

            {/* Result / error */}
            {result && (
              <div style={{ background: "rgba(0,255,65,0.07)", border: "1px solid rgba(0,255,65,0.25)", borderRadius: 3, padding: "8px 10px", fontSize: 10 }}>
                <div style={{ color: "var(--ak-green)", fontWeight: 700, marginBottom: 4 }}>✓ ORDER EXECUTED</div>
                {result.mt5_execution?.ticket && <div>Ticket: {result.mt5_execution.ticket}</div>}
                {result.broker_status && <div>Status: {result.broker_status}</div>}
              </div>
            )}
            {error && (
              <div style={{ background: "rgba(255,65,65,0.1)", border: "1px solid rgba(255,65,65,0.3)", borderRadius: 3, padding: "8px 10px", fontSize: 10, color: "#ff8888" }}>
                ✗ {error}
              </div>
            )}
          </div>
        </div>

        {/* ── ACCOUNT + SLIPPAGE ─────────────────────────────────── */}
        <div style={{ background: "var(--ak-panel)", display: "flex", flexDirection: "column" }}>
          <div className="ak-panel-header">MT5 ACCOUNT</div>
          <div className="ak-panel-body">
            {account ? (
              <>
                <MetricRow label="Equity" value={`${account.equity.toFixed(2)} ${account.currency}`} />
                <MetricRow label="Balance" value={`${account.balance.toFixed(2)} ${account.currency}`} />
                <MetricRow label="Free Margin" value={`${account.free_margin.toFixed(2)} ${account.currency}`} />
                <MetricRow label="Margin Used" value={`${account.margin.toFixed(2)} ${account.currency}`} />
                <MetricRow label="Leverage" value={`1:${account.leverage}`} />
                <MetricRow
                  label="Margin Util."
                  value={`${account.equity > 0 ? ((account.margin / account.equity) * 100).toFixed(1) : "—"}%`}
                />
              </>
            ) : (
              <div style={{ color: "var(--ak-text-dim)", fontSize: 11, padding: "8px 0" }}>Connecting to MT5…</div>
            )}
          </div>

          <div className="ak-panel-header" style={{ borderTop: "1px solid var(--ak-border)" }}>SLIPPAGE ANALYTICS</div>
          <div className="ak-panel-body">
            {slip ? (
              <>
                <MetricRow label="Expected Slippage" value={`${slip.expected_slippage_bps} bps`} negative />
                <MetricRow label="Market Impact" value={`${slip.market_impact_bps} bps`} negative />
                <MetricRow label="Spread Cost" value={`${slip.spread_cost_bps} bps`} negative />
                <MetricRow label="Total Cost" value={`${slip.total_cost_bps} bps`} negative />
              </>
            ) : (
              <div style={{ color: "var(--ak-text-dim)", fontSize: 11, padding: "8px 0" }}>Submit an order to see slippage analytics.</div>
            )}
          </div>
        </div>

        {/* ── OPEN POSITIONS ─────────────────────────────────────── */}
        <div style={{ background: "var(--ak-panel)", display: "flex", flexDirection: "column", overflow: "hidden" }}>
          <div className="ak-panel-header" style={{ display: "flex", justifyContent: "space-between" }}>
            <span>OPEN POSITIONS ({positions.length})</span>
            {positions.length > 0 && (
              <span style={{ color: totalPnl >= 0 ? "var(--ak-green)" : "#ff4141", fontWeight: 700 }}>
                {totalPnl >= 0 ? "+" : ""}${totalPnl.toFixed(2)}
              </span>
            )}
          </div>
          <div style={{ overflowY: "auto", flex: 1 }}>
            {positions.length === 0 ? (
              <div style={{ color: "var(--ak-text-dim)", fontSize: 11, padding: "16px 12px", textAlign: "center" }}>
                No open positions
              </div>
            ) : (
              <table className="ak-scanner-table">
                <thead>
                  <tr>
                    <th>SYMBOL</th><th>SIDE</th><th>VOL</th>
                    <th>OPEN</th><th>CUR</th><th>P&L</th><th></th>
                  </tr>
                </thead>
                <tbody>
                  {positions.map((p) => (
                    <tr key={p.ticket}>
                      <td className="ak-symbol">{p.symbol}</td>
                      <td style={{ color: p.side === "buy" ? "var(--ak-green)" : "#ff4141", fontWeight: 700 }}>
                        {p.side.toUpperCase()}
                      </td>
                      <td>{p.volume.toFixed(2)}</td>
                      <td style={{ fontSize: 10 }}>{p.price_open.toFixed(3)}</td>
                      <td style={{ fontSize: 10 }}>{p.price_current.toFixed(3)}</td>
                      <td style={{ color: pnlColor(p.profit), fontWeight: 600 }}>
                        {p.profit >= 0 ? "+" : ""}${p.profit.toFixed(2)}
                      </td>
                      <td>
                        <button
                          onClick={() => closePosition(p.ticket)}
                          style={{
                            fontSize: 9, padding: "1px 6px", background: "rgba(255,65,65,0.15)",
                            border: "1px solid rgba(255,65,65,0.3)", color: "#ff8888",
                            borderRadius: 2, cursor: "pointer",
                          }}
                        >✕</button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        </div>

      </div>
    </div>
  );
}
