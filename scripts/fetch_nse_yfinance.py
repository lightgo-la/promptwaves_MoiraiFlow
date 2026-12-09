#!/usr/bin/env python3
"""
PromptWaves Hackathon - Live & Historical Indian Market Data Fetcher (NSE .NS)
Uses `yfinance` (free, no API key required) for personal/educational research use.
"""
import json
import math
import sys
from datetime import datetime, timezone

import yfinance as yf

sys.stdout.reconfigure(encoding="utf-8")

DEFAULT_TICKERS = [
    ("^NSEI", "NIFTY 50 Index"),
    ("TCS.NS", "Tata Consultancy Services"),
    ("INFY.NS", "Infosys Ltd"),
    ("RELIANCE.NS", "Reliance Industries"),
    ("HDFCBANK.NS", "HDFC Bank Ltd"),
    ("SUNPHARMA.NS", "Sun Pharmaceutical"),
    ("GOLDBEES.NS", "Nippon India ETF Gold BeES"),
    ("LIQUIDBEES.NS", "Nippon India ETF Liquid BeES"),
]


def safe_float(val, default=0.0):
    try:
        f = float(val)
        return default if (math.isnan(f) or math.isinf(f)) else f
    except Exception:
        return default


def compute_rsi_14(closes):
    if len(closes) < 15:
        return 50.0
    deltas = closes.diff().dropna()
    gains = deltas.clip(lower=0.0).tail(14)
    losses = (-deltas.clip(upper=0.0)).tail(14)
    avg_gain = safe_float(gains.mean(), 0.0)
    avg_loss = safe_float(losses.mean(), 0.0)
    if avg_loss <= 1e-9:
        return 100.0 if avg_gain > 0 else 50.0
    rs = avg_gain / avg_loss
    return 100.0 - (100.0 / (1.0 + rs))


def fetch_nse_snapshot():
    symbols = [t[0] for t in DEFAULT_TICKERS]

    data = yf.download(
        tickers=symbols,
        period="3mo",
        interval="1d",
        group_by="ticker",
        auto_adjust=True,
        progress=False,
        threads=True,
    )

    quotes = []
    for sym, label in DEFAULT_TICKERS:
        try:
            df = data[sym] if len(symbols) > 1 else data
            closes = df["Close"].dropna()
            if len(closes) < 2:
                continue

            last_price = safe_float(closes.iloc[-1])
            prev_price = safe_float(closes.iloc[-2], last_price)
            day_chg = ((last_price - prev_price) / prev_price * 100.0) if prev_price > 0 else 0.0

            idx_1m = max(0, len(closes) - 22)
            price_1m = safe_float(closes.iloc[idx_1m], last_price)
            month_ret = ((last_price - price_1m) / price_1m * 100.0) if price_1m > 0 else 0.0

            rolling_peak = closes.cummax()
            drawdowns = (rolling_peak - closes) / rolling_peak * 100.0
            max_dd = safe_float(drawdowns.max(), 10.0)

            daily_rets = closes.pct_change().dropna()
            vol = safe_float(daily_rets.std() * math.sqrt(252) * 100.0, 15.0)
            rsi_14 = compute_rsi_14(closes)

            recent = [round(safe_float(v), 2) for v in closes.tail(65).tolist() if safe_float(v) > 0]

            quotes.append({
                "ticker": sym,
                "name": label,
                "last_price_inr": round(last_price, 2),
                "day_change_pct": round(day_chg, 2),
                "month_return_pct": round(month_ret, 2),
                "max_drawdown_3m_pct": round(max(1.0, max_dd), 2),
                "annualized_vol_pct": round(vol, 2),
                "rsi_14": round(rsi_14, 1),
                "recent_closes": recent,
            })
        except Exception:
            continue

    now_iso = datetime.now(timezone.utc).strftime("%Y-%m-%d %H:%M:%S UTC")
    payload = {
        "source": "yfinance (Yahoo Finance NSE Live/Historical .NS)",
        "fetched_at": now_iso,
        "quotes": quotes,
    }
    print(json.dumps(payload, ensure_ascii=False))


if __name__ == "__main__":
    fetch_nse_snapshot()
