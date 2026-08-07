# AKTS-FUSION v1.0 — QuantConnect Lean Algorithm
# Compatible con QuantConnect Cloud y LEAN local
# Instrumento: XAUUSD via OANDA CFD | Timeframe: Diario + H1
# Cuenta: $5,000 | Risk: 0.5% por trade

from AlgorithmImports import *
import numpy as np
from collections import deque

class AktsFusionAlgorithm(QCAlgorithm):

    def Initialize(self):
        self.SetStartDate(2021, 1, 1)
        self.SetEndDate(2026, 6, 19)
        self.SetCash(5_000)

        # ── INSTRUMENTOS ──────────────────────────────────────────────────────
        # XAU via OANDA (CFD en QC)
        self.xau = self.AddForex("XAUUSD", Resolution.Daily, Market.Oanda)
        self.xau.SetDataNormalizationMode(DataNormalizationMode.Raw)
        self.xau_symbol = self.xau.Symbol

        # DXY proxy: UUP ETF (dollar strength)
        self.uup = self.AddEquity("UUP", Resolution.Daily)
        self.uup_symbol = self.uup.Symbol

        # ── INDICADORES ───────────────────────────────────────────────────────
        # ATR Wilder 14 períodos
        self.atr = self.ATR(self.xau_symbol, 14, MovingAverageType.Wilders)

        # EMA para régimen
        self.ema20 = self.EMA(self.xau_symbol, 20)
        self.ema60 = self.EMA(self.xau_symbol, 60)

        # RSI
        self.rsi = self.RSI(self.xau_symbol, 14)

        # Bollinger Bands (proxy vol regime)
        self.bb = self.BB(self.xau_symbol, 20, 2.0)

        # Correlación rodante DXY (ventana manual)
        self.xau_prices = deque(maxlen=60)
        self.uup_prices = deque(maxlen=60)

        # Ring buffers para scoring
        self.close_buf    = deque(maxlen=200)
        self.vol_buf      = deque(maxlen=200)
        self.rv_buf       = deque(maxlen=120)  # vol realizada 21d
        self.returns_buf  = deque(maxlen=25)   # para z-score returns

        # ── PARÁMETROS DE RIESGO ─────────────────────────────────────────────
        self.RISK_PCT   = 0.005    # 0.5% por trade
        self.RISK_D     = 5_000 * self.RISK_PCT  # $25
        self.SCORE_THRESH = 6.5
        self.SLIP_D     = 0.50     # slippage estimado
        self.MAX_CONSEC = 4        # kill switch

        # ── ESTADO ───────────────────────────────────────────────────────────
        self.position_open  = False
        self.entry_price    = 0.0
        self.stop_loss      = 0.0
        self.take_profit_1  = 0.0
        self.take_profit_2  = 0.0
        self.take_profit_3  = 0.0
        self.pos_direction  = 0    # 1=long, -1=short
        self.sl_distance    = 0.0
        self.tp1_hit        = False
        self.tp2_hit        = False
        self.size_total     = 0.0
        self.consec_losses  = 0
        self.daily_pnl      = 0.0

        # Tracking de métricas
        self.trade_log      = []
        self.peak_equity    = 5_000.0

        # Warm-up
        self.SetWarmUp(70, Resolution.Daily)

        self.Log("AKTS-FUSION v1.0 inicializado | Risk 0.5% | Thresh 6.5")

    # ─────────────────────────────────────────────────────────────────────────
    def OnData(self, data):
        if self.IsWarmingUp:
            return
        if not data.ContainsKey(self.xau_symbol):
            return

        bar   = data[self.xau_symbol]
        price = float(bar.Close)
        high  = float(bar.High)
        low   = float(bar.Low)

        # Actualizar buffers
        if len(self.close_buf) > 1:
            ret = (price - self.close_buf[-1]) / self.close_buf[-1]
            self.returns_buf.append(ret)
            self.vol_buf.append(abs(ret))

        self.close_buf.append(price)

        # Precios DXY
        if data.ContainsKey(self.uup_symbol):
            self.xau_prices.append(price)
            self.uup_prices.append(float(data[self.uup_symbol].Close))

        # Indicadores listos?
        if not (self.atr.IsReady and self.ema20.IsReady and
                self.ema60.IsReady and self.rsi.IsReady and self.bb.IsReady):
            return

        # Kill switch diario
        eq = float(self.Portfolio.TotalPortfolioValue)
        if self.consec_losses >= self.MAX_CONSEC:
            return
        if self.daily_pnl <= -(eq * 0.02):
            return

        # ── GESTIÓN DE POSICIÓN ABIERTA ──────────────────────────────────────
        if self.position_open:
            self._manage_position(price, high, low, eq)
            return

        # ── CALCULAR FUSION SCORE ─────────────────────────────────────────────
        score, direction = self._compute_score(price)
        self.Log(f"Score: {score:.2f} | Dir: {direction} | Price: {price:.2f}")

        if score < self.SCORE_THRESH or direction == 0:
            return

        # ── ABRIR POSICIÓN ────────────────────────────────────────────────────
        atr_val  = float(self.atr.Current.Value)
        sl_dist  = max(atr_val * 1.25, 15.0)
        poc_est  = self._calc_poc()

        if direction == 1:   # LONG
            sl  = price - sl_dist
            tp1 = price + sl_dist * 1.5
            tp2 = price + sl_dist * 2.5
            tp3 = poc_est if poc_est > price else price + sl_dist * 3.0
        else:                # SHORT
            sl  = price + sl_dist
            tp1 = price - sl_dist * 1.5
            tp2 = price - sl_dist * 2.5
            tp3 = poc_est if poc_est < price else price - sl_dist * 3.0

        # Tamaño de posición
        # En QC OANDA XAUUSD: 1 unidad ≈ 1 oz gold
        # P&L ≈ units × price_change
        # Risk$ = sl_dist × units → units = risk$ / sl_dist
        units = int(self.RISK_D / sl_dist)  # oz
        units = max(1, units)

        if direction == 1:
            self.MarketOrder(self.xau_symbol, units)
        else:
            self.MarketOrder(self.xau_symbol, -units)

        self.position_open = True
        self.entry_price   = price
        self.stop_loss     = sl
        self.take_profit_1 = tp1
        self.take_profit_2 = tp2
        self.take_profit_3 = tp3
        self.pos_direction = direction
        self.sl_distance   = sl_dist
        self.size_total    = units
        self.tp1_hit       = False
        self.tp2_hit       = False

        self.Log(f"ENTRADA {['','LONG','SHORT'][abs(direction)+direction-1]} "
                 f"@ {price:.2f} | SL: {sl:.2f} | TP1: {tp1:.2f} | "
                 f"TP2: {tp2:.2f} | Score: {score:.2f}")

    # ─────────────────────────────────────────────────────────────────────────
    def _manage_position(self, price, high, low, equity):
        """Gestiona TP parciales y SL de posición abierta."""
        d  = self.pos_direction
        sl = self.stop_loss
        tp1= self.take_profit_1
        tp2= self.take_profit_2
        tp3= self.take_profit_3

        # Trailing SL post TP1
        if self.tp1_hit:
            atr_v = float(self.atr.Current.Value)
            if d == 1:
                trail = price - atr_v
                if trail > self.stop_loss:
                    self.stop_loss = trail
            else:
                trail = price + atr_v
                if trail < self.stop_loss:
                    self.stop_loss = trail
            sl = self.stop_loss

        # Check SL
        sl_hit = (d == 1 and price <= sl) or (d == -1 and price >= sl)
        if sl_hit:
            self.Liquidate(self.xau_symbol)
            pnl = -self.RISK_D
            self.daily_pnl    += pnl
            self.consec_losses += 1
            self.position_open = False
            self.peak_equity   = max(self.peak_equity, equity)
            self.Log(f"SL HIT @ {price:.2f} | PnL: ${pnl:.2f} | Consec: {self.consec_losses}")
            return

        # TP1 (40% cierre)
        if not self.tp1_hit:
            tp1_hit = (d == 1 and price >= tp1) or (d == -1 and price <= tp1)
            if tp1_hit:
                close_qty = int(self.size_total * 0.40)
                if close_qty > 0:
                    self.MarketOrder(self.xau_symbol, -d * close_qty)
                pnl1 = self.sl_distance * 1.5 * 0.40 * close_qty
                self.daily_pnl += pnl1
                self.consec_losses = 0
                self.tp1_hit = True
                self.stop_loss = self.entry_price  # mover SL a BE
                self.Log(f"TP1 HIT @ {price:.2f} | Parcial PnL: ${pnl1:.2f}")
            return

        # TP2 (35% cierre)
        if self.tp1_hit and not self.tp2_hit:
            tp2_hit = (d == 1 and price >= tp2) or (d == -1 and price <= tp2)
            if tp2_hit:
                close_qty = int(self.size_total * 0.35)
                if close_qty > 0:
                    self.MarketOrder(self.xau_symbol, -d * close_qty)
                pnl2 = self.sl_distance * 2.5 * 0.35 * close_qty
                self.daily_pnl += pnl2
                self.tp2_hit   = True
                self.Log(f"TP2 HIT @ {price:.2f} | Parcial PnL: ${pnl2:.2f}")
            return

        # TP3 / POC (25% restante)
        if self.tp2_hit:
            tp3_hit = (d == 1 and price >= tp3) or (d == -1 and price <= tp3)
            if tp3_hit:
                self.Liquidate(self.xau_symbol)
                pnl3 = abs(tp3 - self.entry_price) * 0.25 * self.size_total * 0.25
                self.daily_pnl    += pnl3
                self.consec_losses = 0
                self.position_open = False
                self.Log(f"TP3/POC HIT @ {price:.2f} | Final PnL: ${pnl3:.2f}")

    # ─────────────────────────────────────────────────────────────────────────
    def _compute_score(self, price):
        """
        Replica el Fusion Score del strategy Rust.
        Retorna (score, direction) donde direction: 1=long, -1=short, 0=flat
        """
        closes = list(self.close_buf)
        if len(closes) < 60:
            return 0.0, 0

        d_bias = 0.0

        # ── Capa 1: ML Regime (0-2 pts) ──────────────────────────────────────
        ema20 = float(self.ema20.Current.Value)
        ema60 = float(self.ema60.Current.Value)
        bear_prob = 1.0 if ema20 < ema60 else 0.0
        # Suavizado 5 barras
        recent = closes[-5:]
        bear_c = sum(1 for p in recent if p < ema60) / len(recent)
        bear_prob = 0.7 * bear_prob + 0.3 * bear_c
        conf = max(bear_prob, 1 - bear_prob)

        ml = 0.0
        if conf > 0.65: ml += 1.0
        if conf > 0.70: ml += 0.5
        if conf > 0.80: ml += 0.5
        ml = min(ml, 2.0)
        d_bias += (1 - 2 * bear_prob) * conf

        # ── Capa 2: Macro (0-2 pts) ───────────────────────────────────────────
        rv21 = self._realized_vol(21)
        high_vol = rv21 > self._realized_vol_avg(120)
        mac = 0.0
        if rv21 > 0.20 * 100: mac += 1.0  # vol alta = inversión proxy
        fts = high_vol and bear_prob > 0.6
        if fts: mac += 0.5; d_bias += 0.15  # flight-to-safety gold
        dxy_corr = self._calc_dxy_corr()
        if dxy_corr < -0.60: mac += 0.5
        mac = min(mac, 2.0)

        # ── Capa 3: Vol Regime (0-1.5 pts) ───────────────────────────────────
        vol = 0.0
        if high_vol: vol += 1.0
        if rv21 > 30: vol += 0.5
        vol = min(vol, 1.5)

        # ── Capa 4: Vol Profile + VWAP (0-2 pts) ─────────────────────────────
        vwap = self._calc_vwap(20)
        vwap_sd = np.std(closes[-20:]) if len(closes) >= 20 else 1.0
        vwap_z = (price - vwap) / (vwap_sd + 1e-9)
        poc = self._calc_poc()
        poc_dist = abs(price - poc) / poc * 100 if poc > 0 else 0

        vp = 0.0
        if abs(vwap_z) > 1.0:
            vp += 0.5; d_bias += (0.1 if vwap_z > 0 else -0.1)
        if abs(vwap_z) > 1.5: vp += 0.5
        if poc_dist > 2.0: vp += 0.5
        if poc_dist > 4.0: vp += 0.5
        vp = min(vp, 2.0)

        # ── Capa 5: Order Flow proxy (0-2 pts) ───────────────────────────────
        of = 0.0
        bb_upper = float(self.bb.UpperBand.Current.Value)
        bb_lower = float(self.bb.LowerBand.Current.Value)
        bb_mid   = float(self.bb.MiddleBand.Current.Value)
        if price < bb_lower:
            of += 1.4; d_bias += 0.3  # oversold = compras agresivas esperadas
        elif price > bb_upper:
            of += 1.4; d_bias -= 0.3  # overbought = ventas
        rsi_v = float(self.rsi.Current.Value)
        if rsi_v < 35:    of += 0.6; d_bias += 0.2
        elif rsi_v > 65:  of += 0.6; d_bias -= 0.2
        of = min(of, 2.0)

        # ── Capa 6: Return Anomaly (±0.5) ─────────────────────────────────────
        ret_z = self._return_zscore()
        an = 0.5 if abs(ret_z) > 2.0 else 0.0

        total = ml + mac + vol + vp + of + an

        direction = -1 if d_bias < -0.05 else (1 if d_bias > 0.05 else 0)
        return total, direction

    # ─────────────────────────────────────────────────────────────────────────
    def _realized_vol(self, period=21):
        rets = list(self.returns_buf)[-period:]
        if len(rets) < 5: return 15.0
        return float(np.std(rets) * np.sqrt(252) * 100)

    def _realized_vol_avg(self, window=120):
        all_v = list(self.vol_buf)[-window:]
        if not all_v: return 15.0
        return float(np.mean(all_v) * np.sqrt(252) * 100)

    def _calc_dxy_corr(self):
        if len(self.xau_prices) < 30:
            return -0.5  # default correlación negativa esperada
        xa = np.array(list(self.xau_prices))
        ua = np.array(list(self.uup_prices))
        if len(xa) != len(ua): return -0.5
        r  = float(np.corrcoef(xa, ua)[0, 1])
        return r if not np.isnan(r) else -0.5

    def _calc_vwap(self, period=20):
        closes = list(self.close_buf)[-period:]
        return float(np.mean(closes)) if closes else 0.0

    def _calc_poc(self):
        closes = list(self.close_buf)[-50:]
        return float(np.mean(closes)) if closes else 0.0

    def _return_zscore(self):
        rets = list(self.returns_buf)[-20:]
        if len(rets) < 5: return 0.0
        arr = np.array(rets)
        m, s = arr.mean(), arr.std()
        return float((arr[-1] - m) / (s + 1e-9))

    # ─────────────────────────────────────────────────────────────────────────
    def OnEndOfDay(self, symbol):
        """Reset daily P&L tracker."""
        self.daily_pnl = 0.0

    def OnEndOfAlgorithm(self):
        eq = float(self.Portfolio.TotalPortfolioValue)
        ret = (eq - 5000) / 5000 * 100
        self.Log(f"AKTS-FUSION FINAL | Capital: ${eq:,.2f} | Return: {ret:+.2f}%")
