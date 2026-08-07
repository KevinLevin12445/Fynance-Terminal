pub fn sma(prices: &[f64], period: usize) -> Option<f64> {
    if prices.len() < period {
        return None;
    }
    let slice = &prices[prices.len() - period..];
    Some(slice.iter().sum::<f64>() / period as f64)
}

pub fn ema(prices: &[f64], period: usize) -> Option<f64> {
    if prices.is_empty() {
        return None;
    }
    let k = 2.0 / (period as f64 + 1.0);
    let mut ema_val = prices[0];
    for &price in &prices[1..] {
        ema_val = price * k + ema_val * (1.0 - k);
    }
    Some(ema_val)
}

pub fn rsi(prices: &[f64], period: usize) -> Option<f64> {
    if prices.len() < period + 1 {
        return None;
    }
    let changes: Vec<f64> = prices.windows(2).map(|w| w[1] - w[0]).collect();
    let gains: f64 = changes.iter().map(|c| c.max(0.0)).sum::<f64>() / period as f64;
    let losses: f64 = changes.iter().map(|c| (-c).max(0.0)).sum::<f64>() / period as f64;
    if losses < 1e-10 {
        return Some(100.0);
    }
    let rs = gains / losses;
    Some(100.0 - 100.0 / (1.0 + rs))
}

pub fn bollinger_bands(prices: &[f64], period: usize, std_mult: f64) -> Option<(f64, f64, f64)> {
    let mid = sma(prices, period)?;
    let slice = &prices[prices.len() - period..];
    let var = slice.iter().map(|p| (p - mid).powi(2)).sum::<f64>() / period as f64;
    let std = var.sqrt();
    Some((mid + std_mult * std, mid, mid - std_mult * std))
}

/// Kaufman Efficiency Ratio: net directional move / sum of absolute bar-to-bar moves.
/// Bounded [0, 1]. High ER (~0.4-1.0) => trending/efficient market.
/// Low ER (~0.0-0.25) => choppy/mean-reverting market.
pub fn efficiency_ratio(prices: &[f64], period: usize) -> Option<f64> {
    if prices.len() < period + 1 {
        return None;
    }
    let n = prices.len();
    let net_change = (prices[n - 1] - prices[n - 1 - period]).abs();
    let volatility: f64 = prices[n - 1 - period..]
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .sum();
    if volatility < 1e-10 {
        return Some(0.0);
    }
    Some((net_change / volatility).min(1.0))
}

/// Donchian channel computed over the `period` bars *preceding* the most recent bar
/// (current bar excluded), to avoid lookahead bias when used for breakout detection.
pub fn donchian_channel(highs: &[f64], lows: &[f64], period: usize) -> Option<(f64, f64)> {
    let n = highs.len().min(lows.len());
    if n < period + 1 {
        return None;
    }
    let start = n - 1 - period;
    let end = n - 1;
    let highest = highs[start..end].iter().cloned().fold(f64::MIN, f64::max);
    let lowest = lows[start..end].iter().cloned().fold(f64::MAX, f64::min);
    Some((highest, lowest))
}

/// Standard z-score of the most recent price vs. the rolling mean/std over `period`.
pub fn zscore(prices: &[f64], period: usize) -> Option<f64> {
    if prices.len() < period {
        return None;
    }
    let slice = &prices[prices.len() - period..];
    let mean = slice.iter().sum::<f64>() / period as f64;
    let var = slice.iter().map(|p| (p - mean).powi(2)).sum::<f64>() / period as f64;
    let std = var.sqrt();
    if std < 1e-10 {
        return Some(0.0);
    }
    Some((prices[prices.len() - 1] - mean) / std)
}

/// Fraction of `history` strictly below `current` — used to rank current volatility
/// (e.g. ATR) against its recent distribution to detect abnormal vol regimes.
pub fn percentile_rank(history: &[f64], current: f64) -> f64 {
    if history.is_empty() {
        return 0.5;
    }
    let count_below = history.iter().filter(|&&v| v < current).count();
    count_below as f64 / history.len() as f64
}

pub fn atr(highs: &[f64], lows: &[f64], closes: &[f64], period: usize) -> Option<f64> {
    let n = highs.len().min(lows.len()).min(closes.len());
    if n < period + 1 {
        return None;
    }
    let trs: Vec<f64> = (1..n)
        .map(|i| {
            let hl = highs[i] - lows[i];
            let hc = (highs[i] - closes[i - 1]).abs();
            let lc = (lows[i] - closes[i - 1]).abs();
            hl.max(hc).max(lc)
        })
        .collect();
    Some(trs[trs.len() - period..].iter().sum::<f64>() / period as f64)
}

/// Wilder-smoothed ATR (same formula MetaTrader uses internally).
pub fn atr_wilder(highs: &[f64], lows: &[f64], closes: &[f64], period: usize) -> Option<f64> {
    let n = highs.len().min(lows.len()).min(closes.len());
    if n < period + 1 {
        return None;
    }
    let trs: Vec<f64> = (1..n)
        .map(|i| {
            let hl = highs[i] - lows[i];
            let hc = (highs[i] - closes[i - 1]).abs();
            let lc = (lows[i] - closes[i - 1]).abs();
            hl.max(hc).max(lc)
        })
        .collect();
    // Seed with simple average of first `period` TRs
    let mut atr_val: f64 = trs[..period].iter().sum::<f64>() / period as f64;
    let alpha = 1.0 / period as f64;
    for &tr in &trs[period..] {
        atr_val = atr_val * (1.0 - alpha) + tr * alpha;
    }
    Some(atr_val)
}

/// ADX — Average Directional Index (Wilder smoothing).
/// Returns ADX value only. Needs ≥ 2×period+1 bars.
/// ADX > 25 = strong trend, ADX < 20 = ranging/choppy.
pub fn adx(highs: &[f64], lows: &[f64], closes: &[f64], period: usize) -> Option<f64> {
    let n = highs.len().min(lows.len()).min(closes.len());
    if n < 2 * period + 1 {
        return None;
    }
    let smooth = period as f64;

    let mut plus_dm_v: Vec<f64> = Vec::with_capacity(n - 1);
    let mut minus_dm_v: Vec<f64> = Vec::with_capacity(n - 1);
    let mut tr_v: Vec<f64> = Vec::with_capacity(n - 1);

    for i in 1..n {
        let up   = highs[i]  - highs[i - 1];
        let down = lows[i - 1] - lows[i];
        plus_dm_v.push( if up   > down && up   > 0.0 { up   } else { 0.0 });
        minus_dm_v.push(if down > up   && down > 0.0 { down } else { 0.0 });
        let hl = highs[i] - lows[i];
        let hc = (highs[i] - closes[i - 1]).abs();
        let lc = (lows[i]  - closes[i - 1]).abs();
        tr_v.push(hl.max(hc).max(lc));
    }

    // Wilder initial sums
    let mut atr_w: f64 = tr_v[..period].iter().sum();
    let mut pdm_w: f64 = plus_dm_v[..period].iter().sum();
    let mut mdm_w: f64 = minus_dm_v[..period].iter().sum();

    let di = |dm: f64, a: f64| if a > 1e-10 { 100.0 * dm / a } else { 0.0 };
    let dx  = |p: f64, m: f64| -> f64 {
        let s = p + m;
        if s > 1e-10 { 100.0 * (p - m).abs() / s } else { 0.0 }
    };

    let mut dx_vals: Vec<f64> = vec![dx(di(pdm_w, atr_w), di(mdm_w, atr_w))];

    for i in period..tr_v.len() {
        atr_w = atr_w - atr_w / smooth + tr_v[i];
        pdm_w = pdm_w - pdm_w / smooth + plus_dm_v[i];
        mdm_w = mdm_w - mdm_w / smooth + minus_dm_v[i];
        dx_vals.push(dx(di(pdm_w, atr_w), di(mdm_w, atr_w)));
    }

    if dx_vals.len() < period {
        return None;
    }
    // ADX = simple average of last `period` DX values
    Some(dx_vals[dx_vals.len() - period..].iter().sum::<f64>() / period as f64)
}

/// Rate of Change: ((close[n-1] - close[n-1-period]) / close[n-1-period]) × 100
pub fn roc(prices: &[f64], period: usize) -> Option<f64> {
    let n = prices.len();
    if n < period + 1 {
        return None;
    }
    let prev = prices[n - 1 - period];
    if prev.abs() < 1e-10 {
        return Some(0.0);
    }
    Some((prices[n - 1] - prev) / prev * 100.0)
}

/// Full EMA vector — length matches `prices`, first `period-1` values are NaN.
/// Seeded with the simple average of the first `period` values (no lookahead).
pub fn ema_series(prices: &[f64], period: usize) -> Vec<f64> {
    let k = 2.0 / (period as f64 + 1.0);
    let mut out = vec![f64::NAN; prices.len()];
    if prices.len() < period {
        return out;
    }
    out[period - 1] = prices[..period].iter().sum::<f64>() / period as f64;
    for i in period..prices.len() {
        out[i] = prices[i] * k + out[i - 1] * (1.0 - k);
    }
    out
}

/// Simplified Hurst Exponent via R/S analysis over the last `window` log-returns.
/// H < 0.45  → mean-reverting  (use mean-reversion strategies)
/// H ≈ 0.50  → random walk     (no systematic edge)
/// H > 0.55  → trending        (use trend-following strategies)
/// Returns None if insufficient data or `window < 32`.
pub fn hurst_exponent(prices: &[f64], window: usize) -> Option<f64> {
    let n = prices.len();
    if n < window || window < 32 {
        return None;
    }
    let slice = &prices[n - window..];

    // Log-returns
    let lr: Vec<f64> = slice.windows(2).map(|w| {
        if w[0].abs() > 1e-10 { (w[1] / w[0]).ln() } else { 0.0 }
    }).collect();

    let m = lr.len();
    if m < 16 {
        return None;
    }

    // Lags: 8, 16, 32, 64 (filtered to ≤ m/2)
    let lags: Vec<usize> = [8usize, 16, 32, 64]
        .iter()
        .filter(|&&l| l <= m / 2)
        .copied()
        .collect();

    if lags.len() < 2 {
        return None;
    }

    let mut log_lags: Vec<f64> = Vec::new();
    let mut log_rs:   Vec<f64> = Vec::new();

    for &lag in &lags {
        let mut rs_vals: Vec<f64> = Vec::new();
        let mut start = 0;
        while start + lag <= m {
            let sub = &lr[start..start + lag];
            let mean = sub.iter().sum::<f64>() / lag as f64;
            let mut cum: f64 = 0.0;
            let mut min_c: f64 = 0.0;
            let mut max_c: f64 = 0.0;
            for &r in sub {
                cum += r - mean;
                min_c = min_c.min(cum);
                max_c = max_c.max(cum);
            }
            let range = max_c - min_c;
            let std = {
                let v = sub.iter().map(|&r| (r - mean).powi(2)).sum::<f64>() / lag as f64;
                v.sqrt()
            };
            if std > 1e-10 {
                rs_vals.push(range / std);
            }
            start += lag;
        }
        if !rs_vals.is_empty() {
            let avg = rs_vals.iter().sum::<f64>() / rs_vals.len() as f64;
            if avg > 0.0 {
                log_lags.push((lag as f64).ln());
                log_rs.push(avg.ln());
            }
        }
    }

    if log_lags.len() < 2 {
        return None;
    }

    // OLS slope = Hurst exponent
    let np = log_lags.len() as f64;
    let mx = log_lags.iter().sum::<f64>() / np;
    let my = log_rs.iter().sum::<f64>()   / np;
    let num = log_lags.iter().zip(log_rs.iter()).map(|(x, y)| (x - mx) * (y - my)).sum::<f64>();
    let den = log_lags.iter().map(|x| (x - mx).powi(2)).sum::<f64>();
    if den < 1e-10 {
        return None;
    }
    Some((num / den).clamp(0.0, 1.0))
}
