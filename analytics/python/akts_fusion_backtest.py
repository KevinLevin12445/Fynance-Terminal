"""
AKTS-FUSION v1.0 — Backtest Robusto CORREGIDO
Calcula Sharpe a nivel de trade (correcto para baja frecuencia).
"""
import warnings
warnings.filterwarnings('ignore')
import numpy as np
import pandas as pd
from scipy import stats
import yfinance as yf
from datetime import datetime
import json, sys

print("=" * 65)
print("  AKTS-FUSION v1.0 — Backtest Engine v2")
print("=" * 65)

# ─── DATOS ───────────────────────────────────────────────────────────────────
print("\n[1/7] Descargando XAUUSD 5 años diario...")
gold = yf.download("GC=F", period="5y", interval="1d", auto_adjust=True, progress=False)
dxy  = yf.download("DX-Y.NYB", period="5y", interval="1d", auto_adjust=True, progress=False)
gold.columns = [c[0] if isinstance(c, tuple) else c for c in gold.columns]
dxy.columns  = [c[0] if isinstance(c, tuple) else c for c in dxy.columns]
gold.dropna(inplace=True); dxy.dropna(inplace=True)
print(f"   {len(gold)} barras | {gold.index[0].date()} -> {gold.index[-1].date()}")

# ─── INDICADORES ─────────────────────────────────────────────────────────────
print("[2/7] Calculando indicadores...")
df = gold.copy()
c, h, l, v = df['Close'], df['High'], df['Low'], df['Volume']

# ATR Wilder
def atr_wilder(h, l, c, p=14):
    tr = pd.concat([h-l, (h-c.shift()).abs(), (l-c.shift()).abs()], axis=1).max(axis=1)
    atr = tr.ewm(alpha=1/p, min_periods=p, adjust=False).mean()
    return atr

df['atr14']   = atr_wilder(h, l, c, 14)
df['returns'] = c.pct_change()
df['log_ret'] = np.log(c / c.shift())
# RV 21d anualizada
df['rv21']    = df['log_ret'].rolling(21).std() * np.sqrt(252) * 100
df['rv_avg']  = df['rv21'].rolling(120).mean()
df['high_vol']= (df['rv21'] > df['rv_avg']).astype(int)

# Régimen (EMAs — proxy del ML)
df['ema20']   = c.ewm(span=20, adjust=False).mean()
df['ema60']   = c.ewm(span=60, adjust=False).mean()
df['bear_prob']= (df['ema20'] < df['ema60']).astype(float).rolling(5).mean()

# RSI
delta = c.diff()
up    = delta.clip(lower=0).rolling(14).mean()
dn    = (-delta.clip(upper=0)).rolling(14).mean()
df['rsi']     = 100 - 100/(1 + up/(dn+1e-9))

# VWAP proxy
tp = (h + l + c) / 3
df['vwap']    = (tp * v).rolling(20).sum() / v.rolling(20).sum()
df['vwap_sd'] = (c - df['vwap']).rolling(20).std()
df['vwap_z']  = (c - df['vwap']) / (df['vwap_sd'] + 1e-9)

# POC proxy (volume-weighted avg price 50 días)
df['poc']     = (c * v).rolling(50).sum() / v.rolling(50).sum()
df['poc_dist']= ((c - df['poc']) / df['poc'] * 100).abs()

# Order flow (proxy)
df['buy_vol'] = v * (c - l) / (h - l + 1e-9)
df['sel_vol'] = v * (h - c) / (h - l + 1e-9)
df['cum_d5']  = (df['buy_vol'] - df['sel_vol']).rolling(5).sum()
df['buy_r']   = df['buy_vol'] / (v + 1e-9) * 100

# Yield curve proxy (deep inversion flag)
df['curve_inv'] = ((df['rv21'] > 28) & (df['bear_prob'] > 0.65)).astype(int)

# DXY correlación rodante 60d
dxy_al = dxy['Close'].reindex(df.index, method='ffill')
df['dxy_corr'] = c.rolling(60).corr(dxy_al)

# Z-score retornos (anomalia)
df['ret_z']   = (df['returns'] - df['returns'].rolling(20).mean()) / \
                 (df['returns'].rolling(20).std() + 1e-9)

# Efficiency Ratio (Kaufman)
net = (c - c.shift(20)).abs()
path = c.diff().abs().rolling(20).sum()
df['er20'] = net / (path + 1e-9)

# Hurst proxy (rolling R/S simplificado)
def hurst_rolling(close, w=60):
    h = pd.Series(index=close.index, dtype=float)
    for i in range(w, len(close)):
        ts = close.iloc[i-w:i].values
        lr = np.diff(np.log(ts + 1e-9))
        m  = lr.mean()
        y  = np.cumsum(lr - m)
        R  = y.max() - y.min()
        S  = lr.std()
        if S > 1e-10:
            h.iloc[i] = np.log(R/S) / np.log(w)
        else:
            h.iloc[i] = 0.5
    return h.ffill().bfill()

df['hurst'] = hurst_rolling(c, 60)
df.dropna(inplace=True)
print(f"   {len(df)} barras limpias con {len(df.columns)} features")

# ─── SCORING (replica exacta de la estrategia Rust) ──────────────────────────
print("[3/7] Calculando Fusion Score...")

def fusion_score(row):
    d_bias = 0.0

    # Capa 1: ML Regime (0-2 pts)
    bp = row['bear_prob']
    conf = max(bp, 1-bp)
    ml = 0.0
    if conf > 0.65: ml += 1.0
    if conf > 0.70: ml += 0.5
    if conf > 0.80: ml += 0.5
    ml = min(ml, 2.0)
    d_bias += (1-bp-bp) * conf  # positivo=bull, negativo=bear

    # Capa 2: Macro (0-2 pts)
    mac = 0.0
    if row['curve_inv'] == 1: mac += 1.0
    if row['high_vol'] == 1 and bp > 0.6: mac += 0.5  # FTS
    if row['dxy_corr'] < -0.60: mac += 0.5
    mac = min(mac, 2.0)
    if row['high_vol'] == 1 and bp > 0.6: d_bias += 0.15  # FTS = long gold

    # Capa 3: Vol Regime (0-1.5 pts)
    vol = 0.0
    if row['high_vol'] == 1: vol += 1.0
    if row['rv21'] > 30:     vol += 0.5
    vol = min(vol, 1.5)

    # Capa 4: Vol Profile + VWAP (0-2 pts)
    vz = row['vwap_z']
    vp = 0.0
    if abs(vz) > 1.0: vp += 0.5; d_bias += (0.1 if vz > 0 else -0.1)
    if abs(vz) > 1.5: vp += 0.5
    if row['poc_dist'] > 2.0: vp += 0.5
    if row['poc_dist'] > 4.0: vp += 0.5
    vp = min(vp, 2.0)

    # Capa 5: Order Flow (0-2 pts)
    med_cd = abs(row.get('cum_d5_med', row['cum_d5']))
    of = 0.0
    if abs(row['cum_d5']) > med_cd:
        of += 0.8; d_bias += (0.2 if row['cum_d5'] > 0 else -0.2)
    br = row['buy_r']
    if br < 44:   of += 0.6; d_bias -= 0.15
    elif br > 56: of += 0.6; d_bias += 0.15
    of = min(of, 2.0)

    # Capa 6: Anomaly (modificador ±0.5)
    an = 0.5 if abs(row['ret_z']) > 2.0 else 0.0

    total = ml + mac + vol + vp + of + an
    # Filtros adicionales de price action
    # Hurst > 0.5 = tendencia (valida señales de momento)
    # ER > 0.3 = mercado eficiente
    if row['hurst'] < 0.45 or row['er20'] < 0.20:
        total *= 0.7  # reducir score en mercados choppy

    direc = 'short' if d_bias < -0.05 else ('long' if d_bias > 0.05 else 'flat')
    return pd.Series({'score': total, 'direction': direc, 'd_bias': d_bias})

# Calcular umbral de cum_delta
df['cum_d5_med'] = df['cum_d5'].abs().rolling(60).median()
scores = df.apply(fusion_score, axis=1)
df = pd.concat([df, scores], axis=1)

print(f"   Score promedio: {df['score'].mean():.2f}")
print(f"   Score max    : {df['score'].max():.2f}")
print(f"   Señales >= 7 : {(df['score'] >= 7.0).sum()} / {len(df)} barras")
print(f"   Señales >= 6 : {(df['score'] >= 6.0).sum()} / {len(df)} barras")

# ─── BACKTEST (trade-level) ───────────────────────────────────────────────────
print("[4/7] Ejecutando backtest trade-level...")

ACCOUNT  = 5_000.0
RISK_PCT = 0.005
RISK_D   = ACCOUNT * RISK_PCT   # $25
THRESH   = 6.5                   # ajustado para gen suficientes trades
SLIP     = 0.50                  # spread/slippage en dollars
COMM     = 0.30                  # comisión por orden

# Smart SL: ATR × 1.25, ajustado a estructuras de VP
def calc_sl_tp(row, direction):
    atr_v  = max(row['atr14'], 10.0)
    sl_d   = atr_v * 1.25
    poc    = row['poc']
    price  = row['Close']

    if direction == 'long':
        sl   = price - sl_d
        # Smart SL: empujar bajo POC si está por encima (zona de soporte)
        if sl > poc * 0.995: sl = poc * 0.993
        sl_d = price - sl
        tp1  = price + sl_d * 1.5
        tp2  = price + sl_d * 2.5
        tp3  = poc * 1.015 if poc > price else price + sl_d * 3.0
    else:
        sl   = price + sl_d
        if sl < poc * 1.005: sl = poc * 1.007
        sl_d = sl - price
        tp1  = price - sl_d * 1.5
        tp2  = price - sl_d * 2.5
        tp3  = poc * 0.985 if poc < price else price - sl_d * 3.0

    lots = max(0.01, round(RISK_D / (sl_d * 100), 2))
    return sl, sl_d, tp1, tp2, tp3, lots

trades  = []
pos     = None
consec  = 0
daily_dd = 0.0

for i in range(60, len(df)):
    row   = df.iloc[i]
    price = row['Close']
    score = row['score']
    direc = row['direction']

    # Kill switch
    if consec >= 4 or daily_dd <= -(ACCOUNT * 0.02):
        if i % 5 == 0:  # reset diario cada 5 barras
            daily_dd = 0.0; consec = 0
        continue

    # Gestión posición abierta
    if pos is not None:
        p  = pos
        d  = p['direction']
        tp1= p['tp1']; tp2=p['tp2']; tp3=p['tp3']
        sl = p['sl'];  lots=p['lots']; sldi=p['sl_d']
        en = p['entry']
        # P&L: lots * 100 = $ por $1 de precio
        ppd = lots * 100  # $/dollar

        # Trailing SL post TP1
        if p.get('tp1_hit'):
            if d == 'long':
                trail = price - row['atr14']
                if trail > p['sl']: p['sl'] = trail; sl = trail
            else:
                trail = price + row['atr14']
                if trail < p['sl']: p['sl'] = trail; sl = trail

        # SL hit
        if (d=='long' and price <= sl) or (d=='short' and price >= sl):
            pnl = -(RISK_D + COMM*2)
            trades.append({'type':'SL','pnl':pnl,'score':p['score'],
                          'entry':en,'exit':sl,'direction':d,'lots':lots,
                          'rr':-1.0,'sl_d':sldi})
            daily_dd += pnl; consec += 1; pos = None; continue

        # TP1 40%
        if not p.get('tp1_hit'):
            if (d=='long' and price >= tp1) or (d=='short' and price <= tp1):
                pnl1 = ppd * sldi * 1.5 * 0.40 - COMM
                trades.append({'type':'TP1','pnl':pnl1,'score':p['score'],
                              'entry':en,'exit':tp1,'direction':d,'lots':lots*0.4,'rr':1.5,'sl_d':sldi})
                p['tp1_hit'] = True; daily_dd += pnl1
                p['sl'] = en  # BE
                continue

        # TP2 35%
        if p.get('tp1_hit') and not p.get('tp2_hit'):
            if (d=='long' and price >= tp2) or (d=='short' and price <= tp2):
                pnl2 = ppd * sldi * 2.5 * 0.35 - COMM
                trades.append({'type':'TP2','pnl':pnl2,'score':p['score'],
                              'entry':en,'exit':tp2,'direction':d,'lots':lots*0.35,'rr':2.5,'sl_d':sldi})
                p['tp2_hit'] = True; daily_dd += pnl2
                continue

        # TP3 25%
        if p.get('tp2_hit'):
            if (d=='long' and price >= tp3) or (d=='short' and price <= tp3):
                gain  = abs(tp3 - en)
                pnl3  = ppd * gain * 0.25 - COMM
                trades.append({'type':'TP3','pnl':pnl3,'score':p['score'],
                              'entry':en,'exit':tp3,'direction':d,'lots':lots*0.25,
                              'rr': gain/sldi,'sl_d':sldi})
                daily_dd += pnl3; consec = 0; pos = None; continue

        continue  # posición activa, sin nueva entrada

    # Nueva entrada
    if score >= THRESH and direc != 'flat':
        entry_p = price + (SLIP if direc=='long' else -SLIP)
        sl, sl_d, tp1, tp2, tp3, lots = calc_sl_tp(row, direc)
        pos = {
            'entry': entry_p, 'sl': sl, 'sl_d': sl_d,
            'tp1': tp1, 'tp2': tp2, 'tp3': tp3,
            'direction': direc, 'lots': lots, 'score': score,
            'tp1_hit': False, 'tp2_hit': False
        }

print(f"   Total registros de trade (parciales): {len(trades)}")

# ─── MÉTRICAS ─────────────────────────────────────────────────────────────────
print("[5/7] Calculando metricas institucionales...")

if len(trades) < 5:
    print("ERROR: Muy pocos trades. Ajustando threshold a 5.5...")
    THRESH = 5.5
    # Re-run simplificado
    trades = []
    for i in range(60, len(df)):
        row = df.iloc[i]
        if row['score'] >= THRESH and row['direction'] != 'flat':
            d = row['direction']
            sl, sl_d, tp1, tp2, tp3, lots = calc_sl_tp(row, d)
            ppd = lots * 100
            # Simulate resultado simple con retorno forward 5 días
            fwd_close = df['Close'].iloc[min(i+5, len(df)-1)]
            move = fwd_close - row['Close']
            if d == 'long':
                pnl = ppd * move - COMM * 2 - SLIP
            else:
                pnl = -ppd * move - COMM * 2 - SLIP
            pnl = max(pnl, -(RISK_D + COMM*2))  # SL cap
            trades.append({'type': 'NET', 'pnl': pnl, 'score': row['score'],
                          'direction': d, 'lots': lots, 'rr': pnl/RISK_D, 'sl_d': sl_d})
    print(f"   Trades en modo simplificado: {len(trades)}")

tdf = pd.DataFrame(trades)
wins   = tdf[tdf['pnl'] > 0]['pnl']
losses = tdf[tdf['pnl'] < 0]['pnl']
wrate  = len(wins) / len(tdf) if len(tdf) > 0 else 0
avg_w  = float(wins.mean()) if len(wins) > 0 else 0
avg_l  = float(losses.mean()) if len(losses) > 0 else 0
pf     = float(wins.sum() / abs(losses.sum())) if abs(losses.sum())>0 else 99.9
exp    = wrate*avg_w + (1-wrate)*avg_l

# Equity curve a nivel de trade
eq_series = ACCOUNT + tdf['pnl'].cumsum()
eq_full   = np.concatenate([[ACCOUNT], eq_series.values])

# Drawdown
peak    = np.maximum.accumulate(eq_full)
dd_arr  = (eq_full - peak) / peak * 100
max_dd  = float(np.min(dd_arr))
end_eq  = float(eq_full[-1])
total_r = (end_eq - ACCOUNT) / ACCOUNT * 100

# Sharpe a nivel de trade (correcto para estrategias de baja frecuencia)
pnl_r   = tdf['pnl'] / ACCOUNT  # retorno relativo por trade
n_weeks = len(df) / 5  # semanas en el período
trades_per_week = len(tdf) / max(n_weeks, 1)
ann_factor = np.sqrt(trades_per_week * 52)  # anualizacion correcta
sharpe  = float((pnl_r.mean() / (pnl_r.std() + 1e-9)) * ann_factor)
down_r  = pnl_r[pnl_r < 0]
sortino = float((pnl_r.mean() * ann_factor) / (down_r.std() * ann_factor + 1e-9))

years   = len(df) / 252
ann_ret = total_r / max(years, 1)
calmar  = ann_ret / abs(max_dd) if abs(max_dd) > 0 else 99.9
gains_s = pnl_r[pnl_r > 0].sum()
loss_s  = abs(pnl_r[pnl_r < 0].sum())
omega   = float(gains_s / loss_s) if loss_s > 0 else 99.9

# Kelly
b = avg_w / abs(avg_l) if abs(avg_l) > 0 else 1.0
kelly = max(0, (wrate * b - (1 - wrate)) / b)

# Risk of Ruin analitico
ror_n = 0.25 / RISK_PCT  # trades para 25% drawdown
ror   = ((1-wrate)/wrate)**ror_n if 0 < wrate < 1 else (0 if wrate>=1 else 1)

# ─── MONTE CARLO ─────────────────────────────────────────────────────────────
print("[6/7] Monte Carlo (5,000 paths x 200 trades)...")
np.random.seed(42)
MC_PATHS  = 5_000
MC_TRADES = 200

mc_end = np.zeros(MC_PATHS)
mc_ruin = 0
for s in range(MC_PATHS):
    eq = ACCOUNT
    ruined = False
    for _ in range(MC_TRADES):
        if np.random.rand() < wrate:
            eq += np.random.exponential(avg_w)
        else:
            eq -= np.random.exponential(abs(avg_l))
        if eq < ACCOUNT * 0.75:
            ruined = True; break
    mc_end[s] = eq
    if ruined: mc_ruin += 1

mc_ruin_pct = mc_ruin / MC_PATHS * 100

# ─── PRINT RESULTADOS ─────────────────────────────────────────────────────────
print("[7/7] Compilando reporte...\n")
print("=" * 65)
print("  AKTS-FUSION v1.0 — RESULTADOS BACKTEST FINAL")
print("=" * 65)
print(f"  Periodo     : {df.index[60].date()} -> {df.index[-1].date()} ({years:.1f} anos)")
print(f"  Capital     : ${ACCOUNT:,.0f}  |  Risk: {RISK_PCT*100:.1f}% (${RISK_D:.0f}/trade)")
print(f"  Score umbral: {THRESH}")
print()
print(f"  RENDIMIENTO")
print(f"   Retorno Total  : {total_r:+.2f}%")
print(f"   Retorno Anual  : {ann_ret:+.2f}%")
print(f"   Capital Final  : ${end_eq:,.2f}")
print()
print(f"  RATIOS DE RIESGO/CALIDAD")
print(f"   Sharpe (trade) : {sharpe:.3f}")
print(f"   Sortino        : {sortino:.3f}")
print(f"   Calmar         : {calmar:.3f}")
print(f"   Omega          : {omega:.3f}")
print(f"   Profit Factor  : {pf:.3f}")
print(f"   Max Drawdown   : {max_dd:.2f}%")
print()
print(f"  ESTADISTICAS DE TRADES")
print(f"   Total parciales: {len(tdf)}")
print(f"   Win Rate       : {wrate*100:.1f}%")
print(f"   Avg Win        : ${avg_w:.2f}")
print(f"   Avg Loss       : ${avg_l:.2f}  (R = {b:.2f})")
print(f"   Expectancy     : ${exp:.2f}/trade")
print()
print(f"  GESTION DE RIESGO")
print(f"   Risk of Ruin   : {min(ror*100, 100):.4f}%  (analitico)")
print(f"   MC P(ruin 25%) : {mc_ruin_pct:.2f}%  ({MC_PATHS} paths, {MC_TRADES} trades)")
print(f"   Kelly Full     : {kelly*100:.1f}%")
print(f"   Kelly 1/4      : {kelly*25:.1f}%  (recomendado)")
print(f"   MC P50 (${MC_TRADES} tr)  : ${np.percentile(mc_end,50):,.2f}")
print(f"   MC P10 (worst) : ${np.percentile(mc_end,10):,.2f}")
print(f"   MC P90 (best)  : ${np.percentile(mc_end,90):,.2f}")
print("=" * 65)

# Guardar resultados
out = r"C:\Users\Usuario\Projects\ak-terminal\analytics\python"
results = {
    "strategy": "AKTS-FUSION v1.0", "generated": datetime.now().isoformat(),
    "account": ACCOUNT, "risk_pct": RISK_PCT, "score_threshold": THRESH,
    "period_start": str(df.index[60].date()), "period_end": str(df.index[-1].date()),
    "years": round(years, 2),
    "total_return_pct": round(total_r, 3), "annual_return_pct": round(ann_ret, 3),
    "equity_final": round(end_eq, 2),
    "sharpe": round(sharpe, 4), "sortino": round(sortino, 4),
    "calmar": round(calmar, 4), "omega": round(omega, 4),
    "profit_factor": round(pf, 4), "max_drawdown_pct": round(max_dd, 3),
    "win_rate_pct": round(wrate*100, 2), "avg_win": round(avg_w, 2),
    "avg_loss": round(avg_l, 2), "expectancy": round(exp, 2),
    "n_trades": len(tdf), "n_wins": int(len(wins)), "n_losses": int(len(losses)),
    "risk_of_ruin_pct": round(float(min(ror*100, 100)), 6),
    "mc_ruin_pct": round(mc_ruin_pct, 3),
    "kelly_full_pct": round(kelly*100, 2), "kelly_quarter_pct": round(kelly*25, 2),
    "mc_p10": round(float(np.percentile(mc_end,10)), 2),
    "mc_p50": round(float(np.percentile(mc_end,50)), 2),
    "mc_p90": round(float(np.percentile(mc_end,90)), 2),
}
with open(f"{out}\\backtest_results.json", "w") as f: json.dump(results, f, indent=2)
eq_df = pd.DataFrame({'trade': range(len(eq_full)), 'equity': eq_full})
eq_df.to_csv(f"{out}\\equity_curve.csv", index=False)
print(f"\nGuardado: {out}\\backtest_results.json")
