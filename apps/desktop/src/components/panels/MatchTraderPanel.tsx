/**
 * AK-TERMINAL — MatchTrader Panel
 * Tabs: CONNECT · ACCOUNT · POSITIONS · NEW ORDER · RISK CONFIG
 */
import React, { useCallback, useEffect, useState } from "react";
import {
  matchTrader, MTAccount, MTPosition, MTPendingOrder,
  MTOrderRequest, MTRiskConfig,
} from "../../services/matchTrader";

// ── Shared styles ──────────────────────────────────────────────────────────────
const F: React.CSSProperties = {
  width: "100%", background: "var(--ak-bg-2)", border: "1px solid var(--ak-border)",
  color: "var(--ak-text)", padding: "7px 10px", fontSize: 11,
  fontFamily: "var(--ak-font)", borderRadius: 4, outline: "none",
};
const BTN = (color = "var(--ak-green)"): React.CSSProperties => ({
  padding: "9px 0", width: "100%", background: color, color: "#000",
  border: "none", borderRadius: 4, cursor: "pointer",
  fontWeight: 800, fontSize: 12, fontFamily: "var(--ak-font)", letterSpacing: 0.5,
});
const CARD: React.CSSProperties = {
  background: "var(--ak-dark)", border: "1px solid var(--ak-border)",
  borderRadius: 6, padding: "10px 14px",
};

// ── Connect Tab ────────────────────────────────────────────────────────────────
function ConnectTab({ onConnect }: { onConnect: (acc: MTAccount) => void }) {
  const [server,   setServer]   = useState(localStorage.getItem("ak_mt_server") ?? "");
  const [login,    setLogin]    = useState("");
  const [password, setPassword] = useState("");
  const [loading,  setLoading]  = useState(false);
  const [error,    setError]    = useState<string | null>(null);

  const connect = async () => {
    if (!server || !login || !password) { setError("All fields required"); return; }
    setLoading(true); setError(null);
    try {
      localStorage.setItem("ak_mt_server", server);
      const acc = await matchTrader.login(server, login, password);
      onConnect(acc);
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : String(e));
    } finally { setLoading(false); }
  };

  return (
    <div style={{ maxWidth: 420, margin: "40px auto", display: "flex", flexDirection: "column", gap: 14, padding: "0 20px" }}>
      <div style={{ fontSize: 14, fontWeight: 800, color: "var(--ak-green)" }}>CONNECT TO MATCHTRADER</div>
      <div style={{ fontSize: 10, color: "var(--ak-text-dim)", lineHeight: 1.6 }}>
        Enter your broker's MatchTrader server URL and trading credentials.
        The server URL is provided by your broker (e.g. https://live.yourbroker.com).
      </div>
      {[
        { label: "Server URL", val: server, set: setServer, type: "url",      ph: "https://live.yourbroker.com" },
        { label: "Login",      val: login,  set: setLogin,  type: "text",     ph: "Account number / username"   },
        { label: "Password",   val: password, set: setPassword, type: "password", ph: "••••••••"               },
      ].map(({ label, val, set, type, ph }) => (
        <div key={label} style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          <span style={{ fontSize: 9, color: "var(--ak-text-dim)" }}>{label}</span>
          <input value={val} onChange={(e) => set(e.target.value)} type={type} placeholder={ph} style={F}
            onKeyDown={(e) => e.key === "Enter" && connect()} />
        </div>
      ))}
      {error && <div style={{ fontSize: 10, color: "#ff6b6b", background: "rgba(255,65,65,0.08)", border: "1px solid rgba(255,65,65,0.2)", borderRadius: 4, padding: "8px 10px" }}>⚠ {error}</div>}
      <button onClick={connect} disabled={loading} style={BTN(loading ? "#333" : "var(--ak-green)")}>
        {loading ? "CONNECTING…" : "▶ CONNECT"}
      </button>
      <div style={{ fontSize: 9, color: "var(--ak-text-dim)", lineHeight: 1.7 }}>
        <div style={{ color: "var(--ak-text)", marginBottom: 4, fontWeight: 700 }}>Compatible brokers (MatchTrader platform):</div>
        <div>• Any broker using MatchTrader white-label</div>
        <div>• Supports Demo and Live accounts</div>
        <div>• All credentials stored locally — never sent to AK servers</div>
      </div>
    </div>
  );
}

// ── Account Tab ────────────────────────────────────────────────────────────────
function AccountTab({ account }: { account: MTAccount }) {
  const [fresh, setFresh] = useState(account);
  const [loading, setLoading] = useState(false);

  const refresh = async () => {
    setLoading(true);
    try { setFresh(await matchTrader.getAccount()); } finally { setLoading(false); }
  };
  useEffect(() => {
    const id = setInterval(() => {
      if (typeof document !== "undefined" && !document.hidden) refresh();
    }, 15_000);
    return () => clearInterval(id);
  }, []);

  const ml  = fresh.margin_level;
  const mlC = ml <= 0 ? "var(--ak-text-dim)" : ml < 100 ? "#ff4141" : ml < 150 ? "#f0b90b" : "var(--ak-green)";
  const pnlC = fresh.profit >= 0 ? "var(--ak-green)" : "#ff4141";

  return (
    <div style={{ padding: "16px 14px", display: "flex", flexDirection: "column", gap: 12, overflowY: "auto" }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
        <div>
          <div style={{ fontSize: 9, color: "var(--ak-text-dim)" }}>ACCOUNT</div>
          <div style={{ fontSize: 14, fontWeight: 800, color: "var(--ak-green)" }}>{fresh.name} — {fresh.login}</div>
          <div style={{ fontSize: 10, color: "var(--ak-text-dim)" }}>{fresh.server} · {fresh.currency} · 1:{fresh.leverage}</div>
        </div>
        <button onClick={refresh} disabled={loading} style={{ background: "none", border: "1px solid var(--ak-border)", color: "var(--ak-green)", padding: "4px 12px", borderRadius: 3, cursor: "pointer", fontSize: 10 }}>
          {loading ? "⟳" : "↻ REFRESH"}
        </button>
      </div>

      {/* Margin level bar */}
      <div style={CARD}>
        <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 6 }}>MARGIN LEVEL</div>
        <div style={{ fontSize: 22, fontWeight: 800, color: mlC }}>{ml > 0 ? `${ml.toFixed(0)}%` : "—"}</div>
        <div style={{ height: 6, background: "var(--ak-bg-2)", borderRadius: 3, marginTop: 6, overflow: "hidden" }}>
          <div style={{ height: "100%", width: `${Math.min(ml / 5, 100)}%`, background: mlC, borderRadius: 3, transition: "width 0.3s" }} />
        </div>
        <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginTop: 4 }}>
          {ml < 100 ? "⚠ MARGIN CALL RISK" : ml < 150 ? "⚠ Monitor margin level" : "✓ Safe"}
        </div>
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
        {[
          { label: "Balance",   val: `${fresh.balance.toFixed(2)} ${fresh.currency}`,   color: "var(--ak-text)" },
          { label: "Equity",    val: `${fresh.equity.toFixed(2)} ${fresh.currency}`,    color: fresh.equity >= fresh.balance ? "var(--ak-green)" : "#ff4141" },
          { label: "Margin",    val: `${fresh.margin.toFixed(2)} ${fresh.currency}`,    color: "var(--ak-text-dim)" },
          { label: "Free Margin", val: `${fresh.free_margin.toFixed(2)} ${fresh.currency}`, color: fresh.free_margin > 0 ? "var(--ak-green)" : "#ff4141" },
        ].map(({ label, val, color }) => (
          <div key={label} style={CARD}>
            <div style={{ fontSize: 9, color: "var(--ak-text-dim)" }}>{label}</div>
            <div style={{ fontSize: 13, fontWeight: 700, color, fontFamily: "var(--ak-mono)", marginTop: 3 }}>{val}</div>
          </div>
        ))}
      </div>

      <div style={CARD}>
        <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 6 }}>OPEN P&L</div>
        <div style={{ fontSize: 20, fontWeight: 800, color: pnlC, fontFamily: "var(--ak-mono)" }}>
          {fresh.profit >= 0 ? "+" : ""}{fresh.profit.toFixed(2)} {fresh.currency}
        </div>
        <div style={{ fontSize: 10, color: "var(--ak-text-dim)" }}>
          {fresh.balance > 0 ? `${(fresh.profit / fresh.balance * 100).toFixed(2)}% of balance` : ""}
        </div>
      </div>

      <button onClick={() => { if (confirm("Close ALL open positions? This cannot be undone.")) matchTrader.closeAll(); }}
        style={{ ...BTN("#ff4141"), marginTop: 8 }}>
        ⚡ EMERGENCY — CLOSE ALL POSITIONS
      </button>
    </div>
  );
}

// ── Positions Tab ──────────────────────────────────────────────────────────────
function PositionsTab() {
  const [positions, setPositions] = useState<MTPosition[]>([]);
  const [pending,   setPending]   = useState<MTPendingOrder[]>([]);
  const [loading,   setLoading]   = useState(false);
  const [error,     setError]     = useState<string | null>(null);
  const [closing,   setClosing]   = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true); setError(null);
    try {
      const [p, o] = await Promise.all([matchTrader.getPositions(), matchTrader.getPending()]);
      setPositions(p); setPending(o);
    } catch (e: unknown) { setError(e instanceof Error ? e.message : String(e)); }
    finally { setLoading(false); }
  }, []);

  useEffect(() => { load(); const id = setInterval(load, 5000); return () => clearInterval(id); }, [load]);

  const close = async (uuid: string) => {
    if (!confirm("Close this position?")) return;
    setClosing(uuid);
    try { await matchTrader.closePosition(uuid); await load(); }
    catch (e: unknown) { alert(e instanceof Error ? e.message : String(e)); }
    finally { setClosing(null); }
  };

  const cancel = async (uuid: string) => {
    try { await matchTrader.cancelOrder(uuid); await load(); }
    catch (e: unknown) { alert(e instanceof Error ? e.message : String(e)); }
  };

  const totalPnL = positions.reduce((a, p) => a + p.profit, 0);

  return (
    <div style={{ display: "flex", flexDirection: "column", flex: 1, overflow: "hidden" }}>
      <div style={{ padding: "6px 12px", borderBottom: "1px solid var(--ak-border)", display: "flex", alignItems: "center", gap: 10, flexShrink: 0 }}>
        <span style={{ fontSize: 10, fontWeight: 700, color: "var(--ak-text-dim)" }}>OPEN POSITIONS ({positions.length})</span>
        <span style={{ fontSize: 10, fontWeight: 700, color: totalPnL >= 0 ? "var(--ak-green)" : "#ff4141", marginLeft: "auto" }}>
          Net P&L: {totalPnL >= 0 ? "+" : ""}{totalPnL.toFixed(2)}
        </span>
        <button onClick={load} style={{ background: "none", border: "1px solid var(--ak-border)", color: "var(--ak-green)", padding: "2px 8px", borderRadius: 3, cursor: "pointer", fontSize: 9 }}>↻</button>
      </div>
      {error && <div style={{ padding: "6px 12px", fontSize: 10, color: "#ff6b6b" }}>⚠ {error}</div>}
      <div style={{ flex: 1, overflowY: "auto" }}>
        {positions.length === 0 && !loading && <div style={{ padding: 24, color: "var(--ak-text-dim)", fontSize: 11, textAlign: "center" }}>No open positions</div>}
        {positions.map((p) => (
          <div key={p.uuid} style={{ padding: "8px 12px", borderBottom: "1px solid rgba(42,42,42,0.5)", display: "grid", gridTemplateColumns: "70px 50px 60px 1fr 1fr 1fr 70px", gap: 6, alignItems: "center", fontSize: 10 }}>
            <span style={{ fontWeight: 700, color: "var(--ak-text)" }}>{p.symbol}</span>
            <span style={{ color: p.side === "BUY" ? "var(--ak-green)" : "#ff4141", fontWeight: 700 }}>{p.side}</span>
            <span style={{ color: "var(--ak-text-dim)" }}>{p.volume} lot</span>
            <span style={{ fontFamily: "var(--ak-mono)", fontSize: 9 }}>
              <div style={{ color: "var(--ak-text-dim)" }}>Open: {p.open_price.toFixed(5)}</div>
              <div>Now: {p.current_price.toFixed(5)}</div>
            </span>
            <span style={{ fontFamily: "var(--ak-mono)", fontSize: 9 }}>
              <div style={{ color: "#ff4141" }}>SL: {p.sl > 0 ? p.sl.toFixed(5) : "—"}</div>
              <div style={{ color: "var(--ak-green)" }}>TP: {p.tp > 0 ? p.tp.toFixed(5) : "—"}</div>
            </span>
            <span style={{ fontWeight: 800, color: p.profit >= 0 ? "var(--ak-green)" : "#ff4141", fontFamily: "var(--ak-mono)" }}>
              {p.profit >= 0 ? "+" : ""}{p.profit.toFixed(2)}
            </span>
            <button onClick={() => close(p.uuid)} disabled={closing === p.uuid}
              style={{ padding: "3px 6px", background: "rgba(255,65,65,0.15)", border: "1px solid rgba(255,65,65,0.4)", color: "#ff8888", borderRadius: 3, cursor: "pointer", fontSize: 9 }}>
              {closing === p.uuid ? "…" : "CLOSE"}
            </button>
          </div>
        ))}

        {pending.length > 0 && (
          <>
            <div style={{ padding: "6px 12px", borderTop: "1px solid var(--ak-border)", borderBottom: "1px solid var(--ak-border)", fontSize: 9, color: "var(--ak-text-dim)", fontWeight: 700, marginTop: 4 }}>
              PENDING ORDERS ({pending.length})
            </div>
            {pending.map((o) => (
              <div key={o.uuid} style={{ padding: "7px 12px", borderBottom: "1px solid rgba(42,42,42,0.4)", display: "flex", gap: 12, fontSize: 10, alignItems: "center" }}>
                <span style={{ fontWeight: 700 }}>{o.symbol}</span>
                <span style={{ color: "#f0b90b" }}>{o.type}</span>
                <span style={{ color: "var(--ak-text-dim)" }}>{o.volume} lot @ {o.price.toFixed(5)}</span>
                <span style={{ marginLeft: "auto" }}>
                  <button onClick={() => cancel(o.uuid)}
                    style={{ padding: "2px 8px", background: "none", border: "1px solid var(--ak-border)", color: "var(--ak-text-dim)", borderRadius: 3, cursor: "pointer", fontSize: 9 }}>
                    CANCEL
                  </button>
                </span>
              </div>
            ))}
          </>
        )}
      </div>
    </div>
  );
}

// ── New Order Tab ──────────────────────────────────────────────────────────────
function NewOrderTab({ account }: { account: MTAccount }) {
  const [sym,    setSym]    = useState("XAUUSD");
  const [side,   setSide]   = useState<"BUY"|"SELL">("BUY");
  const [type,   setType]   = useState<"MARKET"|"LIMIT"|"STOP">("MARKET");
  const [vol,    setVol]    = useState(0.01);
  const [price,  setPrice]  = useState(0);
  const [sl,     setSl]     = useState(0);
  const [tp,     setTp]     = useState(0);
  const [comment,setComment]= useState("");
  const [loading, setLoading]= useState(false);
  const [error,   setError]  = useState<string | null>(null);
  const [success, setSuccess]= useState<string | null>(null);
  const [quote,   setQuote]  = useState<{ bid: number; ask: number; spread: number } | null>(null);

  const fetchQuote = useCallback(async () => {
    if (!sym) return;
    try {
      const q = await matchTrader.getQuote(sym);
      setQuote({ bid: q.bid, ask: q.ask, spread: q.spread });
    } catch { /* silent */ }
  }, [sym]);

  useEffect(() => {
    fetchQuote();
    const id = setInterval(() => {
      if (typeof document !== "undefined" && !document.hidden) fetchQuote();
    }, 3_000);
    return () => clearInterval(id);
  }, [fetchQuote]);

  // Auto-calculate risk (unused but kept for reference)
  const _risk = account.equity * (matchTrader.riskCfg.max_daily_loss_pct / 2 / 100); void _risk;
  const entry = quote ? (side === "BUY" ? quote.ask : quote.bid) : 0;
  const slDist = sl > 0 && entry > 0 ? Math.abs(entry - sl) : 0;
  const tpDist = tp > 0 && entry > 0 ? Math.abs(tp - entry) : 0;
  const rr     = slDist > 0 && tpDist > 0 ? tpDist / slDist : 0;
  const rrColor = rr >= matchTrader.riskCfg.min_rr_ratio ? "var(--ak-green)" : rr > 0 ? "#ff4141" : "var(--ak-text-dim)";

  const place = async () => {
    setLoading(true); setError(null); setSuccess(null);
    try {
      const req: MTOrderRequest = { symbol: sym, side, type, volume: vol, comment };
      if (type !== "MARKET") req.price = price;
      if (sl > 0) req.sl = sl;
      if (tp > 0) req.tp = tp;
      const res = await matchTrader.placeOrder(req);
      setSuccess(`✓ Order ${res.status} — Ticket #${res.ticket} @ ${res.filled_price.toFixed(5)}`);
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : String(e));
    } finally { setLoading(false); }
  };

  const INP: React.CSSProperties = { ...F, width: "100%" };
  return (
    <div style={{ padding: "14px", display: "flex", flexDirection: "column", gap: 12, overflowY: "auto" }}>
      {/* Quote strip */}
      {quote && (
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 8 }}>
          {[
            { label: "BID", val: quote.bid.toFixed(5), color: "#ff4141" },
            { label: "ASK", val: quote.ask.toFixed(5), color: "var(--ak-green)" },
            { label: "SPREAD", val: `${quote.spread.toFixed(1)} pips`, color: quote.spread > matchTrader.riskCfg.max_spread_pips ? "#ff4141" : "#f0b90b" },
          ].map(({ label, val, color }) => (
            <div key={label} style={CARD}>
              <div style={{ fontSize: 8, color: "var(--ak-text-dim)" }}>{label}</div>
              <div style={{ fontSize: 13, fontWeight: 800, color, fontFamily: "var(--ak-mono)" }}>{val}</div>
            </div>
          ))}
        </div>
      )}

      {/* Symbol + Side */}
      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
        <div>
          <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 3 }}>SYMBOL</div>
          <input value={sym} onChange={(e) => setSym(e.target.value.toUpperCase())} style={INP} />
        </div>
        <div>
          <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 3 }}>ORDER TYPE</div>
          <select value={type} onChange={(e) => setType(e.target.value as "MARKET"|"LIMIT"|"STOP")} style={{ ...INP }}>
            <option value="MARKET">Market</option>
            <option value="LIMIT">Limit</option>
            <option value="STOP">Stop</option>
          </select>
        </div>
      </div>

      {/* BUY / SELL */}
      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
        {(["BUY", "SELL"] as const).map((s) => (
          <button key={s} onClick={() => setSide(s)} style={{
            padding: "10px", fontWeight: 800, fontSize: 13, fontFamily: "var(--ak-font)",
            background: side === s ? (s === "BUY" ? "var(--ak-green)" : "#ff4141") : "var(--ak-bg-2)",
            color: side === s ? "#000" : (s === "BUY" ? "var(--ak-green)" : "#ff4141"),
            border: `2px solid ${s === "BUY" ? "var(--ak-green)" : "#ff4141"}`,
            borderRadius: 4, cursor: "pointer",
          }}>{s}</button>
        ))}
      </div>

      {/* Volume + Price */}
      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
        {[
          { label: "VOLUME (lots)", val: vol, set: setVol, step: 0.01, min: 0.01 },
          ...(type !== "MARKET" ? [{ label: "PRICE", val: price, set: setPrice, step: 0.00001, min: 0 }] : []),
        ].map(({ label, val, set, step, min }) => (
          <div key={label}>
            <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 3 }}>{label}</div>
            <input type="number" value={val} min={min} step={step}
              onChange={(e) => set(Number(e.target.value))} style={INP} />
          </div>
        ))}
      </div>

      {/* SL / TP */}
      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
        {[
          { label: "STOP LOSS", val: sl, set: setSl, color: "#ff4141" },
          { label: "TAKE PROFIT", val: tp, set: setTp, color: "var(--ak-green)" },
        ].map(({ label, val, set, color }) => (
          <div key={label}>
            <div style={{ fontSize: 9, color, marginBottom: 3, fontWeight: 700 }}>{label}</div>
            <input type="number" value={val} min={0} step={0.00001}
              onChange={(e) => set(Number(e.target.value))} style={{ ...INP, borderColor: color }} />
          </div>
        ))}
      </div>

      {/* R:R indicator */}
      {rr > 0 && (
        <div style={{ display: "flex", gap: 16, fontSize: 10, padding: "8px 12px", background: "var(--ak-dark)", borderRadius: 4 }}>
          <span>R:R = <strong style={{ color: rrColor }}>{rr.toFixed(2)}</strong></span>
          <span style={{ color: "var(--ak-text-dim)" }}>Risk ≈ ${(slDist * vol * 100).toFixed(2)}</span>
          <span style={{ color: "var(--ak-text-dim)" }}>Target ≈ ${(tpDist * vol * 100).toFixed(2)}</span>
          {rr < matchTrader.riskCfg.min_rr_ratio && <span style={{ color: "#ff4141" }}>⚠ Below min R:R ({matchTrader.riskCfg.min_rr_ratio})</span>}
        </div>
      )}

      <div>
        <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 3 }}>COMMENT</div>
        <input value={comment} onChange={(e) => setComment(e.target.value)} placeholder="AK-Terminal" style={INP} />
      </div>

      {error   && <div style={{ fontSize: 10, color: "#ff6b6b", background: "rgba(255,65,65,0.08)", border: "1px solid rgba(255,65,65,0.2)", borderRadius: 4, padding: "8px 10px" }}>⚠ {error}</div>}
      {success && <div style={{ fontSize: 10, color: "var(--ak-green)", background: "rgba(0,212,122,0.08)", border: "1px solid rgba(0,212,122,0.2)", borderRadius: 4, padding: "8px 10px" }}>{success}</div>}

      <button onClick={place} disabled={loading} style={BTN(loading ? "#333" : side === "BUY" ? "var(--ak-green)" : "#ff4141")}>
        {loading ? "PLACING…" : `PLACE ${side} ORDER`}
      </button>

      <div style={{ fontSize: 9, color: "var(--ak-text-dim)", lineHeight: 1.6 }}>
        Max lots: {matchTrader.riskCfg.max_position_lots} · Min R:R: {matchTrader.riskCfg.min_rr_ratio} · SL required: {matchTrader.riskCfg.require_sl ? "YES" : "NO"}
      </div>
    </div>
  );
}

// ── Risk Config Tab ────────────────────────────────────────────────────────────
function RiskConfigTab() {
  const [cfg, setCfg] = useState<MTRiskConfig>({ ...matchTrader.riskCfg });
  const [saved, setSaved] = useState(false);
  const save = () => { matchTrader.saveRisk(cfg); setSaved(true); setTimeout(() => setSaved(false), 2000); };

  const fields: { key: keyof MTRiskConfig; label: string; type: "number"|"bool"; min?: number; max?: number; step?: number; desc: string }[] = [
    { key: "max_daily_loss_pct", label: "Max Daily Loss (%)",   type: "number", min: 1, max: 20, step: 0.5, desc: "Halt all trading if daily P&L exceeds this % of balance" },
    { key: "max_position_lots",  label: "Max Position (lots)",  type: "number", min: 0.01, max: 100, step: 0.01, desc: "Maximum size per single order in lots" },
    { key: "max_open_positions", label: "Max Open Positions",   type: "number", min: 1, max: 50, step: 1, desc: "Block new orders when this many positions are open" },
    { key: "min_rr_ratio",       label: "Min R:R Required",     type: "number", min: 0, max: 10, step: 0.25, desc: "Minimum Risk:Reward ratio (0 = disabled)" },
    { key: "max_spread_pips",    label: "Max Spread (pips)",    type: "number", min: 0, max: 20, step: 0.5, desc: "Block orders when spread exceeds this threshold" },
    { key: "require_sl",         label: "Require Stop-Loss",    type: "bool", desc: "Block all orders without a stop-loss defined" },
  ];

  return (
    <div style={{ padding: "14px", display: "flex", flexDirection: "column", gap: 14, overflowY: "auto" }}>
      <div style={{ fontSize: 12, fontWeight: 800, color: "#f0b90b" }}>⚙ RISK GUARDRAILS — LIVE ACCOUNT</div>
      <div style={{ fontSize: 10, color: "var(--ak-text-dim)", lineHeight: 1.6, padding: "8px 10px", background: "rgba(240,185,11,0.06)", border: "1px solid rgba(240,185,11,0.2)", borderRadius: 4 }}>
        These rules run <strong style={{ color: "var(--ak-text)" }}>before every order</strong> is sent to the broker.
        A blocked order shows a red error — no trade is placed until the condition is met.
      </div>
      {fields.map(({ key, label, type, min, max, step, desc }) => (
        <div key={key} style={{ display: "flex", flexDirection: "column", gap: 5 }}>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
            <span style={{ fontSize: 10, color: "var(--ak-text)", fontWeight: 700 }}>{label}</span>
            {type === "bool" ? (
              <button onClick={() => setCfg((c) => ({ ...c, [key]: !c[key] }))} style={{
                padding: "4px 16px", background: cfg[key] ? "var(--ak-green)" : "var(--ak-bg-2)",
                color: cfg[key] ? "#000" : "var(--ak-text-dim)", border: `1px solid ${cfg[key] ? "var(--ak-green)" : "var(--ak-border)"}`,
                borderRadius: 3, cursor: "pointer", fontWeight: 700, fontSize: 10,
              }}>
                {cfg[key] ? "ENABLED" : "DISABLED"}
              </button>
            ) : (
              <input type="number" value={Number(cfg[key])} min={min} max={max} step={step}
                onChange={(e) => setCfg((c) => ({ ...c, [key]: Number(e.target.value) }))}
                style={{ ...F, width: 100 }} />
            )}
          </div>
          <div style={{ fontSize: 9, color: "var(--ak-text-dim)" }}>{desc}</div>
        </div>
      ))}
      <button onClick={save} style={BTN(saved ? "#00d4aa" : "#f0b90b")}>
        {saved ? "✓ SAVED" : "SAVE RISK CONFIG"}
      </button>
    </div>
  );
}

// ── Main Panel ─────────────────────────────────────────────────────────────────
type MTab = "connect"|"account"|"positions"|"order"|"risk";

export default function MatchTraderPanel() {
  const [account,  setAccount]  = useState<MTAccount | null>(matchTrader.cachedAccount());
  const [activeTab, setTab]     = useState<MTab>(matchTrader.isConnected() ? "account" : "connect");

  // Subscribe to live account updates
  useEffect(() => {
    if (!matchTrader.isConnected()) return;
    return matchTrader.subscribeAccount((a) => setAccount(a));
  }, []);

  const tabs: { id: MTab; label: string; disabled?: boolean }[] = [
    { id: "connect",   label: "⊕ CONNECT" },
    { id: "account",   label: "ACCOUNT",   disabled: !account },
    { id: "positions", label: "POSITIONS", disabled: !account },
    { id: "order",     label: "NEW ORDER", disabled: !account },
    { id: "risk",      label: "⚙ RISK"   },
  ];

  return (
    <div style={{ display: "flex", flexDirection: "column", flex: 1, overflow: "hidden" }}>
      {/* Header */}
      <div style={{ background: "var(--ak-panel)", borderBottom: "1px solid var(--ak-border)", padding: "5px 12px", display: "flex", alignItems: "center", gap: 10, flexShrink: 0 }}>
        <span style={{ fontSize: 11, fontWeight: 800, color: matchTrader.isConnected() ? "var(--ak-green)" : "#ff4141" }}>
          {matchTrader.isConnected() ? "● MATCHTRADER CONNECTED" : "○ MATCHTRADER OFFLINE"}
        </span>
        {account && (
          <span style={{ fontSize: 10, color: "var(--ak-text-dim)" }}>
            {account.name} · {account.currency} · Balance: {account.balance.toFixed(2)}
          </span>
        )}
        {matchTrader.isConnected() && (
          <button onClick={() => { matchTrader.logout(); setAccount(null); setTab("connect"); }}
            style={{ marginLeft: "auto", background: "none", border: "1px solid var(--ak-border)", color: "var(--ak-text-dim)", padding: "2px 10px", borderRadius: 3, cursor: "pointer", fontSize: 9 }}>
            DISCONNECT
          </button>
        )}
      </div>

      {/* Tab bar */}
      <div style={{ display: "flex", borderBottom: "1px solid var(--ak-border)", background: "var(--ak-panel)", flexShrink: 0 }}>
        {tabs.map((t) => (
          <button key={t.id} onClick={() => !t.disabled && setTab(t.id)} style={{
            padding: "6px 16px", background: "none", border: "none",
            cursor: t.disabled ? "not-allowed" : "pointer",
            fontFamily: "var(--ak-font)", fontSize: 10, fontWeight: 700,
            color: t.disabled ? "rgba(100,100,100,0.4)" : activeTab === t.id ? "#f0b90b" : "var(--ak-text-dim)",
            borderBottom: activeTab === t.id ? "2px solid #f0b90b" : "2px solid transparent",
          }}>{t.label}</button>
        ))}
      </div>

      {/* Content */}
      <div style={{ flex: 1, overflow: "hidden", display: "flex", flexDirection: "column", background: "var(--ak-panel)" }}>
        {activeTab === "connect"   && <ConnectTab onConnect={(acc) => { setAccount(acc); setTab("account"); }} />}
        {activeTab === "account"   && account && <AccountTab account={account} />}
        {activeTab === "positions" && account && <PositionsTab />}
        {activeTab === "order"     && account && <NewOrderTab account={account} />}
        {activeTab === "risk"      && <RiskConfigTab />}
      </div>
    </div>
  );
}
