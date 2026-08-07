"""
AK-TERMINAL MT5 Institutional Bridge Server.

Requires:
  - MetaTrader 5 terminal running and logged in
  - pip install MetaTrader5 fastapi uvicorn

Usage:
  python bridge/mt5/server.py
"""

from __future__ import annotations

import logging
import os
import re
from datetime import datetime, timezone
from typing import Any

_log = logging.getLogger("ak_terminal.bridge")

import uvicorn
from fastapi import FastAPI, HTTPException
from pydantic import BaseModel, Field

try:
    import MetaTrader5 as mt5
except ImportError as exc:
    raise SystemExit(
        "MetaTrader5 package required: pip install MetaTrader5"
    ) from exc

app = FastAPI(title="AK-TERMINAL MT5 Bridge", version="0.1.0")

MT5_PATH = os.environ.get("MT5_PATH")
_subscribed: set[str] = set()


def _ensure_mt5() -> None:
    """Guarantee MT5 is initialized and connected.

    Checks terminal_info() first — if already live, returns immediately.
    On failure raises HTTP 503 (safe from request handlers only).
    Do NOT let this propagate through FastAPI startup events.
    """
    info = mt5.terminal_info()
    if info is not None and info.connected:
        return  # already live

    kwargs: dict[str, Any] = {}
    if MT5_PATH:
        kwargs["path"] = MT5_PATH

    if not mt5.initialize(**kwargs):
        err = mt5.last_error()
        code = err[0] if isinstance(err, tuple) else err
        hint = (
            " — open MetaTrader 5 and log in to a broker account"
            if code == -6
            else ""
        )
        raise HTTPException(
            status_code=503,
            detail=f"MT5 initialize failed: {err}{hint}",
        )

    info = mt5.terminal_info()
    if info is None or not info.connected:
        mt5.shutdown()
        raise HTTPException(
            status_code=503,
            detail="MT5 initialized but terminal not connected — ensure MT5 is running and logged in",
        )


def _iso(ts: int | float | datetime) -> str:
    if isinstance(ts, datetime):
        return ts.replace(tzinfo=timezone.utc).isoformat()
    return datetime.fromtimestamp(int(ts), tz=timezone.utc).isoformat()


class SubscribeRequest(BaseModel):
    symbols: list[str]


class PlaceOrderRequest(BaseModel):
    account_id: str | None = None
    symbol: str
    side: str
    volume: float
    order_type: str = "market"
    price: float | None = None
    sl: float | None = None
    tp: float | None = None
    comment: str | None = "AK-TERMINAL"


class CloseRequest(BaseModel):
    ticket: int


@app.on_event("startup")
def startup() -> None:
    """Attempt MT5 init at startup but do NOT crash the server if it fails.

    FastAPI startup handlers run outside the HTTP request/response cycle —
    raising HTTPException here kills the entire process rather than returning
    a 503.  We log a warning and let the bridge start in degraded mode.
    Individual endpoints call _ensure_mt5() and will return 503 until the
    user opens MetaTrader 5 and logs in to a broker account.
    """
    try:
        _ensure_mt5()
        _log.info("MT5 initialized at startup")
    except HTTPException as exc:
        _log.warning(
            "MT5 not ready at startup (%s) — "
            "bridge running in degraded mode; will reconnect on first request",
            exc.detail,
        )


@app.on_event("shutdown")
def shutdown() -> None:
    mt5.shutdown()


@app.get("/health")
def health() -> dict[str, Any]:
    """Health check — always returns 200 with the actual MT5 connection state.

    Returns mt5_connected=False (and status='degraded') when the terminal is
    not running or not logged in, so callers can distinguish bridge-down from
    mt5-down.  This endpoint must never raise so that the startup script's
    Wait-Http loop can detect the bridge is alive.
    """
    info = mt5.terminal_info()
    account = mt5.account_info()
    connected = info is not None and info.connected
    return {
        "status": "ok" if connected else "degraded",
        "mt5_connected": connected,
        "terminal": info.name if info else None,
        "account": account.login if account else None,
        "subscribed_symbols": sorted(_subscribed),
    }


@app.post("/disconnect")
def disconnect() -> dict[str, str]:
    mt5.shutdown()
    return {"status": "disconnected"}


_CRYPTO_TICKERS = (
    "BTC", "ETH", "LTC", "BCH", "BNB", "SOL", "DOT", "ADA",
    "XRP", "DOGE", "AVAX", "MATIC", "LINK", "ATOM", "TRX", "TON",
)


def _classify_symbol(name: str, path: str, category: str) -> str:
    upper = name.upper()
    cat = (category or "").lower()
    path_l = (path or "").lower()
    # Strip common broker suffixes (e.g. "AUDCAD.", "EURUSD_ECN", "GBPUSD-raw")
    # so the bare-pair heuristics below still match suffixed symbols.
    core = re.sub(r"^([A-Z]{6})[._\-].*$", r"\1", upper)
    if "crypto" in path_l or cat == "crypto" or any(t in upper for t in _CRYPTO_TICKERS):
        return "crypto"
    if cat in ("forex", "currency"):
        return "forex"
    if "index" in path_l or upper.startswith(("US", "DE", "UK", "JP", "EU")):
        if any(c.isdigit() for c in upper) or upper.endswith("500") or upper.endswith("30"):
            return "index"
    if any(m in upper for m in ("XAU", "XAG", "GOLD", "SILVER")):
        return "metal"
    if any(e in upper for e in ("OIL", "BRENT", "WTI", "NGAS", "GAS")):
        return "energy"
    if "futures" in path_l or "future" in path_l:
        return "future"
    if "stock" in path_l or "equity" in path_l or cat == "stocks":
        return "equity"
    if len(core) == 6 and core.isalpha():
        return "forex"
    return "cfd"


def _symbol_record(s: Any) -> dict[str, Any]:
    info = mt5.symbol_info(s.name) if hasattr(s, "name") else s
    name = info.name if info else s.name
    path = getattr(info, "path", "") or ""
    category = getattr(info, "category", "") or ""
    return {
        "symbol": name,
        "description": getattr(info, "description", name) or name,
        "path": path,
        "category": category,
        "asset_class": _classify_symbol(name, path, category),
        "base_currency": getattr(info, "currency_base", "") or "",
        "quote_currency": getattr(info, "currency_profit", "") or "",
        "digits": getattr(info, "digits", 5),
        "point": getattr(info, "point", 0.00001),
        "tick_size": getattr(info, "trade_tick_size", getattr(info, "point", 0.00001)),
        "lot_min": getattr(info, "volume_min", 0.01),
        "lot_max": getattr(info, "volume_max", 100.0),
        "lot_step": getattr(info, "volume_step", 0.01),
        "contract_size": getattr(info, "trade_contract_size", 1.0),
        "spread": getattr(info, "spread", 0),
        "swap_long": getattr(info, "swap_long", 0.0),
        "swap_short": getattr(info, "swap_short", 0.0),
        "visible": bool(getattr(info, "visible", True)),
        "trade_mode": int(getattr(info, "trade_mode", 0)),
    }


@app.get("/symbols")
def list_symbols(group: str = "", visible_only: bool = True) -> dict[str, Any]:
    _ensure_mt5()
    symbols = mt5.symbols_get(group) if group else mt5.symbols_get()
    if symbols is None:
        raise HTTPException(503, "Failed to fetch symbols from MT5")
    records = []
    for s in symbols:
        rec = _symbol_record(s)
        if visible_only and not rec["visible"]:
            continue
        if rec["trade_mode"] == 0:
            continue
        records.append(rec)
    return {
        "count": len(records),
        "symbols": records,
        "synced_at": datetime.now(tz=timezone.utc).isoformat(),
    }


@app.get("/symbols/{symbol}")
def get_symbol(symbol: str) -> dict[str, Any]:
    _ensure_mt5()
    info = mt5.symbol_info(symbol)
    if info is None:
        raise HTTPException(404, f"Symbol {symbol} not found")
    mt5.symbol_select(symbol, True)
    return _symbol_record(info)


@app.post("/symbols/sync")
def sync_symbols() -> dict[str, Any]:
    _ensure_mt5()
    all_syms = mt5.symbols_get()
    if all_syms is None:
        raise HTTPException(503, "Symbol sync failed")
    tradeable = []
    for s in all_syms:
        rec = _symbol_record(s)
        if rec["visible"] and rec["trade_mode"] != 0:
            mt5.symbol_select(rec["symbol"], True)
            tradeable.append(rec["symbol"])
            _subscribed.add(rec["symbol"])
    return {
        "synced": len(tradeable),
        "symbols": tradeable,
        "synced_at": datetime.now(tz=timezone.utc).isoformat(),
    }


@app.get("/ticks/{symbol}/history")
def tick_history(symbol: str, count: int = 1000) -> list[dict[str, Any]]:
    _ensure_mt5()
    mt5.symbol_select(symbol, True)
    ticks = mt5.copy_ticks_from(symbol, datetime.now(tz=timezone.utc), count, mt5.COPY_TICKS_ALL)
    if ticks is None:
        raise HTTPException(404, f"No tick history for {symbol}")
    return [
        {
            "symbol": symbol,
            "bid": float(t.bid),
            "ask": float(t.ask),
            "last": float(t.last),
            "volume": float(t.volume),
            "time": _iso(int(t.time)),
            "flags": int(t.flags),
        }
        for t in ticks
    ]


@app.post("/subscribe")
def subscribe(req: SubscribeRequest) -> dict[str, Any]:
    _ensure_mt5()
    for sym in req.symbols:
        if not mt5.symbol_select(sym, True):
            raise HTTPException(400, f"Cannot select symbol {sym}")
        _subscribed.add(sym)
    return {"subscribed": sorted(_subscribed)}


@app.get("/tick/{symbol}")
def get_tick(symbol: str) -> dict[str, Any]:
    _ensure_mt5()
    mt5.symbol_select(symbol, True)
    tick = mt5.symbol_info_tick(symbol)
    if tick is None:
        raise HTTPException(404, f"No tick for {symbol}")
    return {
        "symbol": symbol,
        "bid": tick.bid,
        "ask": tick.ask,
        "last": tick.last,
        "volume": tick.volume,
        "time": _iso(tick.time),
    }


@app.get("/ohlc/{symbol}")
def get_ohlc(symbol: str, timeframe: str = "M1", count: int = 100) -> list[dict[str, Any]]:
    _ensure_mt5()
    tf_map = {
        "M1": mt5.TIMEFRAME_M1,
        "M5": mt5.TIMEFRAME_M5,
        "M15": mt5.TIMEFRAME_M15,
        "M30": mt5.TIMEFRAME_M30,
        "H1": mt5.TIMEFRAME_H1,
        "H4": mt5.TIMEFRAME_H4,
        "D1": mt5.TIMEFRAME_D1,
        "W1": mt5.TIMEFRAME_W1,
        "MN1": mt5.TIMEFRAME_MN1,
    }
    tf = tf_map.get(timeframe.upper(), mt5.TIMEFRAME_M1)
    mt5.symbol_select(symbol, True)
    rates = mt5.copy_rates_from_pos(symbol, tf, 0, count)
    if rates is None:
        raise HTTPException(404, f"No OHLC for {symbol}")
    return [
        {
            "time": _iso(int(r["time"])),
            "open": float(r["open"]),
            "high": float(r["high"]),
            "low": float(r["low"]),
            "close": float(r["close"]),
            "volume": float(r["tick_volume"]),
            "spread": int(r["spread"]),
        }
        for r in rates
    ]


@app.get("/dom/{symbol}")
def get_dom(symbol: str) -> dict[str, Any]:
    _ensure_mt5()
    mt5.symbol_select(symbol, True)
    book = mt5.market_book_get(symbol)
    if book is None:
        tick = mt5.symbol_info_tick(symbol)
        if tick is None:
            raise HTTPException(404, f"No DOM for {symbol}")
        return {
            "symbol": symbol,
            "bids": [{"price": tick.bid, "volume": 1.0}],
            "asks": [{"price": tick.ask, "volume": 1.0}],
            "timestamp": _iso(tick.time),
        }
    bids = [{"price": e.price, "volume": float(e.volume)} for e in book if e.type == mt5.BOOK_TYPE_BUY]
    asks = [{"price": e.price, "volume": float(e.volume)} for e in book if e.type == mt5.BOOK_TYPE_SELL]
    return {
        "symbol": symbol,
        "bids": bids,
        "asks": asks,
        "timestamp": datetime.now(tz=timezone.utc).isoformat(),
    }


@app.get("/account")
@app.get("/account/{account_id}")
def get_account(account_id: str = "default") -> dict[str, Any]:
    _ensure_mt5()
    acc = mt5.account_info()
    if acc is None:
        raise HTTPException(503, "No account info")
    return {
        "login": acc.login,
        "name": acc.name,
        "server": acc.server,
        "currency": acc.currency,
        "balance": acc.balance,
        "equity": acc.equity,
        "margin": acc.margin,
        "free_margin": acc.margin_free,
        "leverage": acc.leverage,
    }


@app.get("/accounts")
def list_accounts() -> list[dict[str, Any]]:
    return [get_account()]


@app.get("/positions")
@app.get("/positions/{account_id}")
def get_positions(account_id: str = "default") -> list[dict[str, Any]]:
    _ensure_mt5()
    positions = mt5.positions_get()
    if positions is None:
        return []
    return [
        {
            "ticket": p.ticket,
            "symbol": p.symbol,
            "side": "buy" if p.type == mt5.ORDER_TYPE_BUY else "sell",
            "volume": p.volume,
            "price_open": p.price_open,
            "price_current": p.price_current,
            "profit": p.profit,
            "swap": p.swap,
            "time": _iso(p.time),
        }
        for p in positions
    ]


@app.get("/orders")
@app.get("/orders/{account_id}")
def get_orders(account_id: str = "default") -> list[dict[str, Any]]:
    _ensure_mt5()
    orders = mt5.orders_get()
    if orders is None:
        return []
    type_names = {
        mt5.ORDER_TYPE_BUY: "buy",
        mt5.ORDER_TYPE_SELL: "sell",
        mt5.ORDER_TYPE_BUY_LIMIT: "buy_limit",
        mt5.ORDER_TYPE_SELL_LIMIT: "sell_limit",
        mt5.ORDER_TYPE_BUY_STOP: "buy_stop",
        mt5.ORDER_TYPE_SELL_STOP: "sell_stop",
    }
    return [
        {
            "ticket": o.ticket,
            "symbol": o.symbol,
            "order_type": type_names.get(o.type, str(o.type)),
            "volume": o.volume_current,
            "price_open": o.price_open,
            "sl": o.sl,
            "tp": o.tp,
            "state": str(o.state),
            "time_setup": _iso(o.time_setup),
        }
        for o in orders
    ]


@app.get("/history/{account_id}")
def get_history(
    account_id: str,
    from_date: str = "",
    to: str = "",
) -> list[dict[str, Any]]:
    _ensure_mt5()
    if not from_date or not to:
        raise HTTPException(400, "from_date and to query params required")
    start = datetime.fromisoformat(from_date.replace("Z", "+00:00"))
    end = datetime.fromisoformat(to.replace("Z", "+00:00"))
    deals = mt5.history_deals_get(start, end)
    if deals is None:
        return []
    return [
        {
            "ticket": d.ticket,
            "order": d.order,
            "symbol": d.symbol,
            "side": "buy" if d.type == mt5.DEAL_TYPE_BUY else "sell",
            "volume": d.volume,
            "price": d.price,
            "profit": d.profit,
            "commission": d.commission,
            "time": _iso(d.time),
        }
        for d in deals
    ]


@app.post("/order")
def place_order(req: PlaceOrderRequest) -> dict[str, Any]:
    _ensure_mt5()
    mt5.symbol_select(req.symbol, True)
    info = mt5.symbol_info(req.symbol)
    if info is None:
        raise HTTPException(400, f"Unknown symbol {req.symbol}")

    tick = mt5.symbol_info_tick(req.symbol)
    if tick is None:
        raise HTTPException(400, f"No tick for {req.symbol}")

    is_buy = req.side.lower() == "buy"
    if req.order_type.lower() == "market":
        order_type = mt5.ORDER_TYPE_BUY if is_buy else mt5.ORDER_TYPE_SELL
        price = tick.ask if is_buy else tick.bid
    else:
        order_type = mt5.ORDER_TYPE_BUY_LIMIT if is_buy else mt5.ORDER_TYPE_SELL_LIMIT
        price = req.price or (tick.ask if is_buy else tick.bid)

    request = {
        "action": mt5.TRADE_ACTION_DEAL,
        "symbol": req.symbol,
        "volume": req.volume,
        "type": order_type,
        "price": price,
        "sl": req.sl or 0.0,
        "tp": req.tp or 0.0,
        "deviation": 20,
        "magic": 20260609,
        "comment": req.comment or "AK-TERMINAL",
        "type_time": mt5.ORDER_TIME_GTC,
        "type_filling": mt5.ORDER_FILLING_IOC,
    }

    result = mt5.order_send(request)
    if result is None:
        raise HTTPException(500, f"order_send failed: {mt5.last_error()}")

    return {
        "ticket": result.order,
        "retcode": result.retcode,
        "message": result.comment,
    }


@app.post("/close")
def close_position(req: CloseRequest) -> dict[str, Any]:
    _ensure_mt5()
    positions = mt5.positions_get(ticket=req.ticket)
    if not positions:
        raise HTTPException(404, f"Position {req.ticket} not found")
    pos = positions[0]
    tick = mt5.symbol_info_tick(pos.symbol)
    if tick is None:
        raise HTTPException(400, "No tick")

    is_buy = pos.type == mt5.ORDER_TYPE_BUY
    request = {
        "action": mt5.TRADE_ACTION_DEAL,
        "symbol": pos.symbol,
        "volume": pos.volume,
        "type": mt5.ORDER_TYPE_SELL if is_buy else mt5.ORDER_TYPE_BUY,
        "position": pos.ticket,
        "price": tick.bid if is_buy else tick.ask,
        "deviation": 20,
        "magic": 20260609,
        "comment": "AK-TERMINAL close",
        "type_time": mt5.ORDER_TIME_GTC,
        "type_filling": mt5.ORDER_FILLING_IOC,
    }
    result = mt5.order_send(request)
    if result is None:
        raise HTTPException(500, f"close failed: {mt5.last_error()}")
    return {
        "ticket": result.order,
        "retcode": result.retcode,
        "message": result.comment,
    }


if __name__ == "__main__":
    port = int(os.environ.get("MT5_BRIDGE_PORT", "8228"))
    uvicorn.run(app, host="0.0.0.0", port=port)
