/**
 * AK-TERMINAL — MatchTrader REST + WebSocket Service
 * Compatible con cualquier broker que use la plataforma MatchTrader.
 */

export interface MTAccount {
  login: string; name: string; currency: string;
  balance: number; equity: number; margin: number;
  free_margin: number; margin_level: number;
  leverage: number; server: string; profit: number;
}
export interface MTPosition {
  uuid: string; ticket: number; symbol: string;
  side: "BUY"|"SELL"; volume: number;
  open_price: number; current_price: number;
  sl: number; tp: number; swap: number;
  commission: number; profit: number;
  open_time: string; comment: string;
}
export interface MTPendingOrder {
  uuid: string; ticket: number; symbol: string;
  type: "BUY_LIMIT"|"SELL_LIMIT"|"BUY_STOP"|"SELL_STOP";
  volume: number; price: number; sl: number; tp: number;
  comment: string; placed: string;
}
export interface MTQuote {
  symbol: string; bid: number; ask: number; spread: number; timestamp: string;
}
export interface MTOrderRequest {
  symbol: string; side: "BUY"|"SELL"; volume: number;
  type: "MARKET"|"LIMIT"|"STOP";
  price?: number; sl?: number; tp?: number; comment?: string;
}
export interface MTOrderResult {
  uuid: string; ticket: number; filled_price: number;
  status: "FILLED"|"PENDING"|"REJECTED"; message?: string;
}
export interface MTSymbol {
  name: string; description: string; digits: number;
  contract_size: number; pip_value: number;
  min_volume: number; max_volume: number; volume_step: number; spread: number;
}
export interface MTRiskConfig {
  max_daily_loss_pct: number;
  max_position_lots:  number;
  max_open_positions: number;
  min_rr_ratio:       number;
  max_spread_pips:    number;
  require_sl:         boolean;
}

type CB<T> = (data: T) => void;
const CFG_KEY = "ak_mt_cfg";
const RSK_KEY = "ak_mt_risk";
const RECONNECT_BASE_MS = 1000;
const RECONNECT_MAX_MS = 60_000;

export class MatchTraderService {
  private server = ""; private token: string | null = null;
  private wsUrl = ""; private ws: WebSocket | null = null;
  private reconnTimer: ReturnType<typeof setTimeout> | null = null;
  private reconnAttempts = 0;
  private quoteSubs  = new Map<string, CB<MTQuote>[]>();
  private accountCBs: CB<MTAccount>[] = [];
  private posCBs:     CB<MTPosition[]>[] = [];
  private _account: MTAccount | null = null;
  connected = false;
  riskCfg: MTRiskConfig;

  constructor() {
    try {
      // Session credentials use sessionStorage — token is NOT persisted
      // across browser/app restarts, reducing exposure if the machine
      // is shared or the app isn't properly closed.
      const c = JSON.parse(sessionStorage.getItem(CFG_KEY) ?? "{}");
      this.server = c.server ?? ""; this.token = c.token ?? null;
      this.wsUrl  = c.wsUrl  ?? ""; this.connected = !!this.token;
    } catch (e) { console.warn("[MatchTrader] Failed to restore session:", e); }
    const r = localStorage.getItem(RSK_KEY);
    this.riskCfg = r ? JSON.parse(r) : {
      max_daily_loss_pct: 5, max_position_lots: 0.5,
      max_open_positions: 3, min_rr_ratio: 1.5,
      max_spread_pips: 3,    require_sl: true,
    };
  }

  // ── Auth ────────────────────────────────────────────────────────────────────
  async login(server: string, login: string, password: string): Promise<MTAccount> {
    const base = server.replace(/\/$/, "");
    const r = await fetch(`${base}/api/auth/login`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ login, password }),
    });
    if (!r.ok) throw new Error(`Auth ${r.status}: ${await r.text()}`);
    const d = await r.json();
    this.token = d.token ?? d.accessToken ?? d.sessionId ?? null;
    if (!this.token) throw new Error("No token in response — verify credentials");
    this.server = base;
    this.wsUrl  = d.wsUrl ?? base.replace(/^http/, "ws") + "/streaming";
    this.connected = true;
    sessionStorage.setItem(CFG_KEY, JSON.stringify({ server: this.server, token: this.token, wsUrl: this.wsUrl }));
    this._account = await this.getAccount();
    this.connectStream();
    return this._account;
  }

  logout() {
    if (this.reconnTimer) clearTimeout(this.reconnTimer);
    this.ws?.close(); this.ws = null;
    this.token = null; this.connected = false; this._account = null;
    sessionStorage.removeItem(CFG_KEY);
    this.reconnAttempts = 0;
  }

  isConnected(): boolean { return this.connected && !!this.token; }
  cachedAccount() { return this._account; }
  saveRisk(c: MTRiskConfig) { this.riskCfg = c; localStorage.setItem(RSK_KEY, JSON.stringify(c)); }

  // ── HTTP ────────────────────────────────────────────────────────────────────
  private async get<T>(path: string): Promise<T> {
    if (!this.token) throw new Error("Not authenticated");
    const r = await fetch(`${this.server}${path}`, {
      headers: { Authorization: `Bearer ${this.token}` },
    });
    if (r.status === 401) { this.connected = false; throw new Error("Session expired — reconnect"); }
    if (!r.ok) throw new Error(`${r.status} ${await r.text()}`);
    return r.json();
  }
  private async send<T>(method: string, path: string, body?: unknown): Promise<T> {
    if (!this.token) throw new Error("Not authenticated");
    const r = await fetch(`${this.server}${path}`, {
      method,
      headers: { Authorization: `Bearer ${this.token}`, "Content-Type": "application/json" },
      body: body ? JSON.stringify(body) : undefined,
    });
    if (r.status === 401) { this.connected = false; throw new Error("Session expired"); }
    if (!r.ok) throw new Error(`${r.status} ${await r.text()}`);
    return method === "DELETE" ? (null as T) : r.json();
  }

  // ── REST API ────────────────────────────────────────────────────────────────
  async getAccount():       Promise<MTAccount>      { const a = await this.get<MTAccount>("/api/account"); this._account = a; return a; }
  async getPositions():     Promise<MTPosition[]>   { return this.get("/api/positions"); }
  async getPending():       Promise<MTPendingOrder[]>{ return this.get("/api/orders"); }
  async getSymbols():       Promise<MTSymbol[]>     { return this.get("/api/instruments"); }
  async getQuote(sym: string): Promise<MTQuote>     { return this.get(`/api/quotes/${sym}`); }
  async cancelOrder(uuid: string): Promise<void>    { return this.send("DELETE", `/api/orders/${uuid}`); }
  async closePosition(uuid: string): Promise<void>  { return this.send("DELETE", `/api/positions/${uuid}`); }
  async closeAll(): Promise<void> {
    const ps = await this.getPositions();
    await Promise.all(ps.map((p) => this.closePosition(p.uuid).catch(console.error)));
  }

  // ── Pre-trade risk validation ───────────────────────────────────────────────
  async validateOrder(req: MTOrderRequest, quote?: MTQuote): Promise<string | null> {
    const acc = this._account;
    if (!acc) return "Account data unavailable";

    // Daily loss guard
    const dailyLossLimit = acc.balance * (this.riskCfg.max_daily_loss_pct / 100);
    if (acc.profit < 0 && Math.abs(acc.profit) >= dailyLossLimit)
      return `DAILY LOSS LIMIT HIT: ${acc.profit.toFixed(2)} ${acc.currency} (limit ${dailyLossLimit.toFixed(2)})`;

    // Size guard
    if (req.volume > this.riskCfg.max_position_lots)
      return `Position too large: ${req.volume} lots (max ${this.riskCfg.max_position_lots})`;

    // SL required
    if (this.riskCfg.require_sl && (!req.sl || req.sl === 0))
      return "Stop-loss is REQUIRED for live account — set SL before placing order";

    // R:R check
    if (req.sl && req.tp && this.riskCfg.min_rr_ratio > 0) {
      const entry = quote ? (req.side === "BUY" ? quote.ask : quote.bid) : 0;
      if (entry > 0) {
        const risk   = Math.abs(entry - req.sl);
        const reward = Math.abs(req.tp  - entry);
        const rr     = risk > 0 ? reward / risk : 0;
        if (rr < this.riskCfg.min_rr_ratio)
          return `R:R too low: ${rr.toFixed(2)} (minimum ${this.riskCfg.min_rr_ratio})`;
      }
    }

    // Spread guard
    if (quote && this.riskCfg.max_spread_pips > 0) {
      if (quote.spread > this.riskCfg.max_spread_pips)
        return `Spread too wide: ${quote.spread.toFixed(1)} pips (max ${this.riskCfg.max_spread_pips})`;
    }

    // Max concurrent positions
    try {
      const positions = await this.getPositions();
      if (positions.length >= this.riskCfg.max_open_positions)
        return `Max open positions reached: ${positions.length} / ${this.riskCfg.max_open_positions}`;
    } catch (e) { console.warn("[MatchTrader] Position check failed during validation:", e); }

    // Margin guard
    if (acc.margin_level > 0 && acc.margin_level < 150)
      return `Margin level critical: ${acc.margin_level.toFixed(0)}% — close positions before trading`;

    return null; // PASS
  }

  async placeOrder(req: MTOrderRequest): Promise<MTOrderResult> {
    const quote = await this.getQuote(req.symbol).catch(() => undefined);
    const err   = await this.validateOrder(req, quote);
    if (err) throw new Error(`[RISK BLOCK] ${err}`);
    return this.send("POST", "/api/orders", req);
  }

  // ── WebSocket streaming ─────────────────────────────────────────────────────
  connectStream() {
    if (!this.wsUrl || !this.token) return;
    if (this.ws?.readyState === WebSocket.OPEN) return;
    try {
      // NOTE: token in query string is visible in server logs and proxies.
      // Preferred approach is WS subprotocol auth, but MatchTrader's API
      // requires query-string tokens. Mitigated by using wss: in production.
      this.ws = new WebSocket(`${this.wsUrl}?token=${this.token}`);
      this.ws.onopen = () => {
        this.reconnAttempts = 0; // Reset backoff on successful connection
        for (const sym of this.quoteSubs.keys())
          this.ws?.send(JSON.stringify({ action: "SUBSCRIBE", type: "QUOTE", symbol: sym }));
        if (this.posCBs.length)     this.ws?.send(JSON.stringify({ action: "SUBSCRIBE", type: "POSITIONS" }));
        if (this.accountCBs.length) this.ws?.send(JSON.stringify({ action: "SUBSCRIBE", type: "ACCOUNT" }));
      };
      this.ws.onmessage = (ev) => {
        try {
          const msg = JSON.parse(ev.data as string);
          if (msg.type === "QUOTE")     { (this.quoteSubs.get(msg.symbol) ?? []).forEach((cb) => cb(msg.data)); }
          if (msg.type === "POSITIONS") { this.posCBs.forEach((cb) => cb(msg.data)); }
          if (msg.type === "ACCOUNT")   { this._account = msg.data; this.accountCBs.forEach((cb) => cb(msg.data)); }
        } catch (e) { console.warn("[MatchTrader WS] message parse error:", e); }
      };
      this.ws.onclose = () => {
        this.ws = null;
        // Exponential backoff: 1s, 2s, 4s, 8s, ... capped at 60s
        const delay = Math.min(RECONNECT_BASE_MS * Math.pow(2, this.reconnAttempts), RECONNECT_MAX_MS);
        this.reconnAttempts++;
        console.warn(`[MatchTrader WS] closed — reconnecting in ${delay}ms (attempt ${this.reconnAttempts})`);
        this.reconnTimer = setTimeout(() => this.connectStream(), delay);
      };
    } catch (e) { console.error("[MatchTrader WS]", e); }
  }

  subscribeQuote(sym: string, cb: CB<MTQuote>): () => void {
    if (!this.quoteSubs.has(sym)) {
      this.quoteSubs.set(sym, []);
      this.ws?.send(JSON.stringify({ action: "SUBSCRIBE", type: "QUOTE", symbol: sym }));
    }
    this.quoteSubs.get(sym)!.push(cb);
    this.connectStream();
    return () => { const a = this.quoteSubs.get(sym) ?? []; a.splice(a.indexOf(cb), 1); };
  }
  subscribeAccount(cb: CB<MTAccount>): () => void {
    this.accountCBs.push(cb);
    this.ws?.send(JSON.stringify({ action: "SUBSCRIBE", type: "ACCOUNT" }));
    this.connectStream();
    return () => { this.accountCBs.splice(this.accountCBs.indexOf(cb), 1); };
  }
  subscribePositions(cb: CB<MTPosition[]>): () => void {
    this.posCBs.push(cb);
    this.ws?.send(JSON.stringify({ action: "SUBSCRIBE", type: "POSITIONS" }));
    this.connectStream();
    return () => { this.posCBs.splice(this.posCBs.indexOf(cb), 1); };
  }
}

// Singleton global
export const matchTrader = new MatchTraderService();
