use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::{FeedSourceType, IndianDataSource, IndianMarketSnapshot, NseQuote, RawFeedItem};

const DEFAULT_NSE_SYMBOLS: &[(&str, &str, &str)] = &[
    ("^NSEI", "NIFTY 50 Index", "NSE_INDEX|Nifty 50"),
    ("TCS.NS", "Tata Consultancy Services", "NSE_EQ|INE467B01029"),
    ("INFY.NS", "Infosys Ltd", "NSE_EQ|INE009A01021"),
    ("RELIANCE.NS", "Reliance Industries", "NSE_EQ|INE002A01018"),
    ("HDFCBANK.NS", "HDFC Bank Ltd", "NSE_EQ|INE040A01034"),
    ("SUNPHARMA.NS", "Sun Pharmaceutical", "NSE_EQ|INE044A01036"),
    ("GOLDBEES.NS", "Nippon India ETF Gold BeES", "NSE_EQ|INF204KB17I5"),
    ("LIQUIDBEES.NS", "Nippon India ETF Liquid BeES", "NSE_EQ|INF732E01037"),
];

#[derive(Debug, Deserialize, Serialize)]
struct ScriptPayload {
    source: String,
    fetched_at: String,
    quotes: Vec<NseQuote>,
}

/// Bundled historical NSE baseline snapshot used at instant startup or offline fallback.
pub fn default_historical_nse_snapshot() -> IndianMarketSnapshot {
    IndianMarketSnapshot {
        source: "Historical NSE Baseline Snapshot (.NS)".to_string(),
        fetched_at: "Historical NSE Reference (3M OHLCV)".to_string(),
        quotes: vec![
            NseQuote {
                ticker: "^NSEI".to_string(),
                name: "NIFTY 50 Index".to_string(),
                last_price_inr: 25963.35,
                day_change_pct: 0.11,
                month_return_pct: 3.73,
                max_drawdown_3m_pct: 5.31,
                annualized_vol_pct: 15.73,
            },
            NseQuote {
                ticker: "TCS.NS".to_string(),
                name: "Tata Consultancy Services".to_string(),
                last_price_inr: 2693.00,
                day_change_pct: 0.97,
                month_return_pct: 7.78,
                max_drawdown_3m_pct: 9.71,
                annualized_vol_pct: 33.31,
            },
            NseQuote {
                ticker: "INFY.NS".to_string(),
                name: "Infosys Ltd".to_string(),
                last_price_inr: 1252.80,
                day_change_pct: 1.94,
                month_return_pct: 6.04,
                max_drawdown_3m_pct: 7.89,
                annualized_vol_pct: 33.10,
            },
            NseQuote {
                ticker: "RELIANCE.NS".to_string(),
                name: "Reliance Industries".to_string(),
                last_price_inr: 1324.90,
                day_change_pct: -0.17,
                month_return_pct: 0.37,
                max_drawdown_3m_pct: 9.46,
                annualized_vol_pct: 31.29,
            },
            NseQuote {
                ticker: "HDFCBANK.NS".to_string(),
                name: "HDFC Bank Ltd".to_string(),
                last_price_inr: 866.50,
                day_change_pct: -0.51,
                month_return_pct: 9.93,
                max_drawdown_3m_pct: 8.02,
                annualized_vol_pct: 25.28,
            },
            NseQuote {
                ticker: "SUNPHARMA.NS".to_string(),
                name: "Sun Pharmaceutical".to_string(),
                last_price_inr: 1937.10,
                day_change_pct: 0.89,
                month_return_pct: 4.15,
                max_drawdown_3m_pct: 6.90,
                annualized_vol_pct: 20.30,
            },
            NseQuote {
                ticker: "GOLDBEES.NS".to_string(),
                name: "Nippon India ETF Gold BeES".to_string(),
                last_price_inr: 105.57,
                day_change_pct: -0.07,
                month_return_pct: -9.15,
                max_drawdown_3m_pct: 20.85,
                annualized_vol_pct: 21.73,
            },
            NseQuote {
                ticker: "LIQUIDBEES.NS".to_string(),
                name: "Nippon India ETF Liquid BeES".to_string(),
                last_price_inr: 1000.00,
                day_change_pct: 0.00,
                month_return_pct: 0.00,
                max_drawdown_3m_pct: 1.00,
                annualized_vol_pct: 0.05,
            },
        ],
    }
}

pub fn fetch_indian_market_data(
    source: IndianDataSource,
    upstox_token: &str,
) -> Result<IndianMarketSnapshot, String> {
    match source {
        IndianDataSource::HistoricalSnapshot => Ok(default_historical_nse_snapshot()),
        IndianDataSource::YFinancePython => {
            fetch_via_yfinance_python().or_else(|py_err| {
                fetch_via_yahoo_rest().map_err(|rest_err| {
                    format!(
                        "yfinance failed ({}) and Yahoo REST fallback failed ({})",
                        py_err, rest_err
                    )
                })
            })
        }
        IndianDataSource::YahooRestDirect => fetch_via_yahoo_rest(),
        IndianDataSource::UpstoxApi => fetch_via_upstox(upstox_token),
    }
}

/// Resolves relative project assets whether launched from project root or `target/debug/*.exe`.
pub fn resolve_project_path(rel: &str) -> PathBuf {
    let direct = PathBuf::from(rel);
    if direct.exists() {
        return direct;
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent();
        for _ in 0..4 {
            if let Some(d) = dir {
                let candidate = d.join(rel);
                if candidate.exists() {
                    return candidate;
                }
                dir = d.parent();
            }
        }
    }
    let manifest_candidate = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
    if manifest_candidate.exists() {
        return manifest_candidate;
    }
    direct
}

fn fetch_via_yfinance_python() -> Result<IndianMarketSnapshot, String> {
    let script_path = resolve_project_path("scripts/fetch_nse_yfinance.py");
    let mut cmd = Command::new("python");
    cmd.arg(&script_path);

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = cmd
        .output()
        .map_err(|e| format!("Failed to invoke Python runtime: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("yfinance script error: {}", stderr.trim()));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let parsed: ScriptPayload = serde_json::from_str(stdout.trim())
        .map_err(|e| format!("Failed to parse yfinance JSON payload: {}", e))?;

    if parsed.quotes.is_empty() {
        return Err("No NSE quotes returned by yfinance.".to_string());
    }

    Ok(IndianMarketSnapshot {
        source: parsed.source,
        fetched_at: parsed.fetched_at,
        quotes: parsed.quotes,
    })
}

fn fetch_via_yahoo_rest() -> Result<IndianMarketSnapshot, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) MoiraiFlow/0.1")
        .build();

    let mut quotes = Vec::new();
    for &(symbol, name, _) in DEFAULT_NSE_SYMBOLS {
        let encoded = symbol.replace('^', "%5E");
        let url = format!(
            "https://query1.finance.yahoo.com/v8/finance/chart/{}?range=3mo&interval=1d",
            encoded
        );
        let Ok(resp) = agent.get(&url).call() else {
            continue;
        };
        let Ok(val) = resp.into_json::<Value>() else {
            continue;
        };
        let Some(closes_arr) =
            val["chart"]["result"][0]["indicators"]["quote"][0]["close"].as_array()
        else {
            continue;
        };
        let closes: Vec<f32> = closes_arr
            .iter()
            .filter_map(|v| v.as_f64().map(|f| f as f32))
            .filter(|f| f.is_finite() && *f > 0.0)
            .collect();

        if let Some(q) = compute_quote_from_closes(symbol, name, &closes) {
            quotes.push(q);
        }
    }

    if quotes.is_empty() {
        return Err("Unable to retrieve NSE quotes from Yahoo Finance REST endpoint.".to_string());
    }

    Ok(IndianMarketSnapshot {
        source: "Yahoo Finance v8 Chart REST (NSE .NS)".to_string(),
        fetched_at: "Live REST Sync".to_string(),
        quotes,
    })
}

fn fetch_via_upstox(explicit_token: &str) -> Result<IndianMarketSnapshot, String> {
    let token = if !explicit_token.trim().is_empty() {
        explicit_token.trim().to_string()
    } else {
        std::env::var("UPSTOX_ACCESS_TOKEN").unwrap_or_default()
    };

    if token.is_empty() {
        return Err(
            "Upstox Access Token is empty (enter in Settings or set UPSTOX_ACCESS_TOKEN env var; personal use only)."
                .to_string(),
        );
    }

    let keys: Vec<&str> = DEFAULT_NSE_SYMBOLS.iter().map(|t| t.2).collect();
    let url = format!(
        "https://api.upstox.com/v2/market-quote/ltp?instrument_key={}",
        keys.join(",")
    );

    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .build();

    let resp = agent
        .get(&url)
        .set("Accept", "application/json")
        .set("Authorization", &format!("Bearer {}", token))
        .call()
        .map_err(|e| format!("Upstox API call failed: {}", e))?;

    let val: Value = resp
        .into_json()
        .map_err(|e| format!("Failed to parse Upstox JSON response: {}", e))?;

    let mut base = default_historical_nse_snapshot();
    base.source = "Upstox Developer API v2 (Personal Use Only)".to_string();
    base.fetched_at = "Live Upstox LTP + 3M Historical Risk".to_string();

    if let Some(data_obj) = val["data"].as_object() {
        for &(sym, _, inst_key) in DEFAULT_NSE_SYMBOLS {
            let colon_key = inst_key.replace('|', ":");
            let ltp = data_obj
                .get(inst_key)
                .or_else(|| data_obj.get(&colon_key))
                .and_then(|v| v["last_price"].as_f64())
                .map(|f| f as f32);

            if let Some(price) = ltp {
                if let Some(q) = base.quotes.iter_mut().find(|q| q.ticker == sym) {
                    q.last_price_inr = price;
                }
            }
        }
    }

    Ok(base)
}

pub fn compute_quote_from_closes(symbol: &str, name: &str, closes: &[f32]) -> Option<NseQuote> {
    if closes.len() < 2 {
        return None;
    }
    let last = *closes.last()?;
    let prev = closes[closes.len() - 2];
    let day_chg = if prev > 0.0 {
        (last - prev) / prev * 100.0
    } else {
        0.0
    };

    let idx_1m = closes.len().saturating_sub(22);
    let p_1m = closes[idx_1m];
    let month_ret = if p_1m > 0.0 {
        (last - p_1m) / p_1m * 100.0
    } else {
        0.0
    };

    let mut peak = closes[0];
    let mut max_dd = 0.0_f32;
    for &c in closes {
        if c > peak {
            peak = c;
        }
        if peak > 0.0 {
            let dd = (peak - c) / peak * 100.0;
            if dd > max_dd {
                max_dd = dd;
            }
        }
    }

    let mut rets = Vec::with_capacity(closes.len() - 1);
    for w in closes.windows(2) {
        if w[0] > 0.0 {
            rets.push((w[1] - w[0]) / w[0]);
        }
    }
    let mean = if rets.is_empty() {
        0.0
    } else {
        rets.iter().sum::<f32>() / rets.len() as f32
    };
    let var = if rets.len() > 1 {
        rets.iter().map(|r| (r - mean).powi(2)).sum::<f32>() / (rets.len() as f32 - 1.0)
    } else {
        0.0
    };
    let vol = var.sqrt() * (252.0_f32).sqrt() * 100.0;

    Some(NseQuote {
        ticker: symbol.to_string(),
        name: name.to_string(),
        last_price_inr: (last * 100.0).round() / 100.0,
        day_change_pct: (day_chg * 100.0).round() / 100.0,
        month_return_pct: (month_ret * 100.0).round() / 100.0,
        max_drawdown_3m_pct: ((max_dd.max(1.0)) * 100.0).round() / 100.0,
        annualized_vol_pct: (vol * 100.0).round() / 100.0,
    })
}

/// Converts live or historical NSE snapshot metrics into grounded `RawFeedItem` documents
/// so Sentinel, Bull/Bear/Macro-Quant, and Fact-Checker debate verifiable Indian market numbers.
pub fn build_live_nse_feed_items(snapshot: &IndianMarketSnapshot) -> Vec<RawFeedItem> {
    let mut items = Vec::new();

    if let Some(nifty) = snapshot.quotes.iter().find(|q| q.ticker == "^NSEI") {
        let regime_desc = if nifty.month_return_pct >= 2.0 {
            "steady liquidity and index expansion"
        } else if nifty.month_return_pct <= -2.0 {
            "elevated volatility and downside macro pressure"
        } else {
            "balanced liquidity and range-bound rate expectations"
        };
        items.push(RawFeedItem {
            doc_id: "NSE-NIFTY50".to_string(),
            title: format!(
                "India NIFTY 50 (^NSEI) Benchmark at INR {:.2} ({:+.2}%)",
                nifty.last_price_inr, nifty.day_change_pct
            ),
            source: snapshot.source.clone(),
            source_type: FeedSourceType::MacroReport,
            content: format!(
                "National Stock Exchange of India benchmark NIFTY 50 (^NSEI) traded at INR {:.2} (1D {:+.2}%, 1M {:+.2}%), reflecting {}.\nEmpirical 3-month max drawdown measured {:.2}% with annualized volatility of {:.2}% across the Indian macro liquidity regime.",
                nifty.last_price_inr,
                nifty.day_change_pct,
                nifty.month_return_pct,
                regime_desc,
                nifty.max_drawdown_3m_pct,
                nifty.annualized_vol_pct
            ),
        });
    }

    let equities: Vec<&NseQuote> = snapshot
        .quotes
        .iter()
        .filter(|q| {
            q.ticker.ends_with(".NS")
                && q.ticker != "LIQUIDBEES.NS"
                && q.ticker != "GOLDBEES.NS"
        })
        .collect();

    let mut pos_lines = Vec::new();
    let mut neg_lines = Vec::new();

    for q in equities {
        if q.month_return_pct >= 1.5 {
            pos_lines.push(format!(
                "{} ({}) closed at INR {:.2} (1M {:+.2}%, 1D {:+.2}%), demonstrating strong growth momentum and relative outperformance.",
                q.name, q.ticker, q.last_price_inr, q.month_return_pct, q.day_change_pct
            ));
        } else {
            neg_lines.push(format!(
                "{} ({}) traded at INR {:.2} (1M {:+.2}%, 3M drawdown {:.2}%), signaling momentum slowdown and near-term downside risk pressure.",
                q.name, q.ticker, q.last_price_inr, q.month_return_pct, q.max_drawdown_3m_pct
            ));
        }
    }

    if !pos_lines.is_empty() {
        items.push(RawFeedItem {
            doc_id: "NSE-EQ-POS".to_string(),
            title: "NSE Large-Cap Momentum & Outperformance Report".to_string(),
            source: snapshot.source.clone(),
            source_type: FeedSourceType::VerifiedNews,
            content: pos_lines.join("\n"),
        });
    }

    if !neg_lines.is_empty() {
        items.push(RawFeedItem {
            doc_id: "NSE-EQ-RISK".to_string(),
            title: "NSE Sector Volatility & Margin Slowdown Watch".to_string(),
            source: snapshot.source.clone(),
            source_type: FeedSourceType::VerifiedNews,
            content: neg_lines.join("\n"),
        });
    }

    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_quote_metrics_and_live_feeds_from_closes() {
        let closes = vec![
            1000.0, 1020.0, 1050.0, 990.0, 1010.0, 1040.0, 1080.0, 1100.0,
        ];
        let q = compute_quote_from_closes("RELIANCE.NS", "Reliance Industries", &closes)
            .expect("valid quote");
        assert_eq!(q.ticker, "RELIANCE.NS");
        assert!((q.last_price_inr - 1100.0).abs() < 0.01);
        assert!(q.max_drawdown_3m_pct >= 5.7);

        let snap = default_historical_nse_snapshot();
        let feeds = build_live_nse_feed_items(&snap);
        assert!(!feeds.is_empty());
        assert!(feeds.iter().any(|f| f.doc_id == "NSE-NIFTY50"));
    }

    #[test]
    fn nse_snapshot_drives_indian_portfolio_with_inr_prices() {
        use crate::agents::run_pipeline_with_market;
        use crate::models::PortfolioConstraints;

        let snap = default_historical_nse_snapshot();
        let feeds = build_live_nse_feed_items(&snap);
        let constraints = PortfolioConstraints::default();
        let res = run_pipeline_with_market(&feeds, &constraints, false, Some(&snap));

        assert!(res.portfolio.constraints_satisfied);
        assert!(res
            .portfolio
            .allocations
            .iter()
            .any(|a| a.ticker == "TCS.NS" && a.last_price_inr.is_some()));
        assert!(res
            .portfolio
            .allocations
            .iter()
            .any(|a| a.ticker == "LIQUIDBEES.NS"));
    }
}
