use std::collections::HashMap;

use crate::models::{
    AgentRole, IndianMarketSnapshot, JudgeReport, MarketDirection, NseQuote, PortfolioAllocation,
    PortfolioConstraints, PortfolioReport, VerificationStatus,
};

struct AssetTemplate {
    name: &'static str,
    ticker: &'static str,
    sector: &'static str,
    aliases: &'static [&'static str],
    fallback_dd: f32,
    bull_base: f32,
    neutral_base: f32,
    bear_base: f32,
    rationale: &'static str,
}

const NSE_ASSETS: &[AssetTemplate] = &[
    AssetTemplate {
        name: "Tata Consultancy Services",
        ticker: "TCS.NS",
        sector: "IT / Tech",
        aliases: &["tcs", "tata consultancy", "it exporter"],
        fallback_dd: 14.5,
        bull_base: 20.0,
        neutral_base: 13.0,
        bear_base: 6.0,
        rationale: "Flagship NSE IT & enterprise AI services leader",
    },
    AssetTemplate {
        name: "Infosys Ltd",
        ticker: "INFY.NS",
        sector: "IT / Tech",
        aliases: &["infy", "infosys", "it exporter"],
        fallback_dd: 15.5,
        bull_base: 18.0,
        neutral_base: 11.0,
        bear_base: 6.0,
        rationale: "Core NSE digital exporter (subject to IT / Tech sector cap)",
    },
    AssetTemplate {
        name: "Reliance Industries",
        ticker: "RELIANCE.NS",
        sector: "Energy / Industrials",
        aliases: &["reliance", "refining", "energy segment"],
        fallback_dd: 13.5,
        bull_base: 16.0,
        neutral_base: 14.0,
        bear_base: 8.0,
        rationale: "Bellwether Indian energy, telecom & retail conglomerate",
    },
    AssetTemplate {
        name: "HDFC Bank Ltd",
        ticker: "HDFCBANK.NS",
        sector: "Banking / Financials",
        aliases: &["hdfc", "hdfcbank", "private indian banks", "banking"],
        fallback_dd: 12.0,
        bull_base: 16.0,
        neutral_base: 16.0,
        bear_base: 10.0,
        rationale: "Premier private-sector bank buffering domestic credit & yield",
    },
    AssetTemplate {
        name: "Sun Pharmaceutical",
        ticker: "SUNPHARMA.NS",
        sector: "Healthcare / Pharma",
        aliases: &["sunpharma", "sun pharma", "pharma", "healthcare"],
        fallback_dd: 10.5,
        bull_base: 12.0,
        neutral_base: 14.0,
        bear_base: 16.0,
        rationale: "Defensive Indian pharmaceutical & healthcare leader",
    },
    AssetTemplate {
        name: "Nippon India Gold BeES ETF",
        ticker: "GOLDBEES.NS",
        sector: "Commodities / Gold",
        aliases: &["goldbees", "gold"],
        fallback_dd: 9.5,
        bull_base: 6.0,
        neutral_base: 10.0,
        bear_base: 18.0,
        rationale: "NSE gold ETF hedging INR currency & inflation volatility",
    },
    AssetTemplate {
        name: "Nippon India Liquid BeES ETF",
        ticker: "LIQUIDBEES.NS",
        sector: "Bonds / Cash",
        aliases: &["liquidbees", "liquid", "money-market"],
        fallback_dd: 1.0,
        bull_base: 12.0,
        neutral_base: 22.0,
        bear_base: 36.0,
        rationale: "Ultra-low drawdown NSE money-market ETF for risk control",
    },
];

pub fn run_portfolio(
    judge: &JudgeReport,
    constraints: &PortfolioConstraints,
    market: Option<&IndianMarketSnapshot>,
) -> PortfolioReport {
    let quote_map: HashMap<&str, &NseQuote> = market
        .map(|m| m.quotes.iter().map(|q| (q.ticker.as_str(), q)).collect())
        .unwrap_or_default();

    let safe_idx = NSE_ASSETS.len() - 1; // LIQUIDBEES.NS
    let asset_dds: Vec<f32> = NSE_ASSETS
        .iter()
        .enumerate()
        .map(|(i, a)| {
            if let Some(q) = quote_map.get(a.ticker) {
                if i == safe_idx {
                    q.max_drawdown_3m_pct.clamp(0.5, 1.5)
                } else {
                    q.max_drawdown_3m_pct.max(2.0)
                }
            } else {
                a.fallback_dd
            }
        })
        .collect();

    // Base regime allocation tilted dynamically by per-asset verified claim sentiment & live momentum/vol
    let mut signal_scores = vec![0.0_f32; NSE_ASSETS.len()];
    let mut weights: Vec<f32> = Vec::with_capacity(NSE_ASSETS.len());

    for (i, a) in NSE_ASSETS.iter().enumerate() {
        let base_w = match judge.direction {
            MarketDirection::Bullish => a.bull_base,
            MarketDirection::NeutralHold => a.neutral_base,
            MarketDirection::Bearish => a.bear_base,
        };

        let mut claim_tilt = 0.0_f32;
        for rec in &judge.records {
            if rec.status != VerificationStatus::Verified {
                continue;
            }
            let txt = format!(
                "{} {}",
                rec.claim.summary.to_lowercase(),
                rec.cited_excerpt
                    .as_deref()
                    .unwrap_or("")
                    .to_lowercase()
            );
            if a.aliases.iter().any(|al| txt.contains(al)) {
                match rec.claim.agent {
                    AgentRole::Bull => claim_tilt += 0.22 * rec.claim.confidence,
                    AgentRole::Bear => claim_tilt -= 0.28 * rec.claim.confidence,
                    AgentRole::MacroQuant => {}
                }
            }
        }

        // Quantitative live momentum & RSI tilt (for non-cash risky assets)
        let mut quant_tilt = 0.0_f32;
        if i != safe_idx {
            if let Some(q) = quote_map.get(a.ticker) {
                let sharpe_proxy = q.month_return_pct / q.annualized_vol_pct.max(8.0);
                quant_tilt += (sharpe_proxy * 0.45).clamp(-0.22, 0.25);
                if q.rsi_14 > 72.0 {
                    quant_tilt -= 0.08; // Trim overbought exposure
                } else if q.rsi_14 < 35.0 && q.month_return_pct < -3.0 {
                    quant_tilt -= 0.12; // Trim falling-knife exposure
                }
            }
        }

        let net_signal = (claim_tilt + quant_tilt).clamp(-0.55, 0.65);
        signal_scores[i] = (net_signal * 100.0).round() / 100.0;
        let tilted_w = (base_w * (1.0 + net_signal)).max(2.0);
        weights.push(tilted_w);
    }

    // Normalize weights to 100%
    let raw_sum: f32 = weights.iter().sum();
    if raw_sum > 0.0 {
        for w in &mut weights {
            *w = (*w / raw_sum) * 100.0;
        }
    }

    let mut notes = Vec::new();
    let active_tilts: Vec<String> = NSE_ASSETS
        .iter()
        .enumerate()
        .filter(|(i, _)| signal_scores[*i].abs() >= 0.08)
        .map(|(i, a)| format!("{} ({:+.2})", a.ticker, signal_scores[i]))
        .collect();
    if !active_tilts.is_empty() {
        notes.push(format!(
            "Dynamic signal tilts applied from verified claims & live 3M quant: {}",
            active_tilts.join(", ")
        ));
    }

    // 1. Enforce sector weight limit
    let mut sector_sums: HashMap<&str, f32> = HashMap::new();
    for (i, a) in NSE_ASSETS.iter().enumerate() {
        *sector_sums.entry(a.sector).or_insert(0.0) += weights[i];
    }
    for (sector, total) in sector_sums {
        if total > constraints.max_sector_pct && sector != "Bonds / Cash" {
            let ratio = constraints.max_sector_pct / total;
            let mut freed = 0.0;
            for (i, a) in NSE_ASSETS.iter().enumerate() {
                if a.sector == sector {
                    let new_w = (weights[i] * ratio).max(0.0);
                    freed += weights[i] - new_w;
                    weights[i] = new_w;
                }
            }
            weights[safe_idx] += freed;
            notes.push(format!(
                "Sector cap applied: reduced '{}' from {:.1}% -> {:.1}% and shifted excess to LIQUIDBEES.NS",
                sector, total, constraints.max_sector_pct
            ));
        }
    }

    // Check if aligned 3M daily close series exist across holdings for empirical portfolio DD
    let daily_series = collect_aligned_return_series(&quote_map);
    let empirical_series_used = daily_series.as_ref().map(|m| !m.is_empty()).unwrap_or(false);

    // 2. Enforce max drawdown limit (using true empirical daily portfolio equity curve when available)
    let eval_dd = |w: &[f32]| -> f32 {
        if let Some(series) = &daily_series {
            calc_empirical_equity_metrics(w, series).0
        } else {
            calc_drawdown(w, &asset_dds)
        }
    };

    let mut current_dd = eval_dd(&weights);
    if current_dd > constraints.max_drawdown_pct {
        let initial_dd = current_dd;
        let mut risky_indices: Vec<usize> = (0..safe_idx).collect();
        risky_indices.sort_by(|&a, &b| asset_dds[b].partial_cmp(&asset_dds[a]).unwrap());

        for _pass in 0..3 {
            if current_dd <= constraints.max_drawdown_pct {
                break;
            }
            for &idx in &risky_indices {
                if current_dd <= constraints.max_drawdown_pct {
                    break;
                }
                if weights[idx] <= 0.01 {
                    continue;
                }
                let dd_diff = (asset_dds[idx] - asset_dds[safe_idx]).max(1.0);
                let step = (((current_dd - constraints.max_drawdown_pct) * 100.0) / dd_diff)
                    .clamp(1.0, weights[idx]);
                weights[idx] -= step;
                weights[safe_idx] += step;
                current_dd = eval_dd(&weights);
            }
        }
        notes.push(format!(
            "Drawdown guard applied: reduced {} 3M max drawdown from {:.1}% -> {:.1}% (limit {:.1}%)",
            if empirical_series_used {
                "empirical series"
            } else {
                "estimated"
            },
            initial_dd,
            current_dd,
            constraints.max_drawdown_pct
        ));
    }

    // 3. Enforce single-position weight limit
    let mut excess_pool = 0.0_f32;
    for (i, w) in weights.iter_mut().enumerate() {
        if *w > constraints.max_position_pct {
            let excess = *w - constraints.max_position_pct;
            *w = constraints.max_position_pct;
            excess_pool += excess;
            notes.push(format!(
                "Position cap applied: capped {} ({}) at {:.1}%",
                NSE_ASSETS[i].name, NSE_ASSETS[i].ticker, constraints.max_position_pct
            ));
        }
    }

    // Redistribute excess pool into eligible assets without breaching position, sector, or drawdown caps
    if excess_pool > 0.01 {
        let mut order: Vec<usize> = (0..NSE_ASSETS.len()).collect();
        order.sort_by(|&a, &b| asset_dds[a].partial_cmp(&asset_dds[b]).unwrap());
        let mut current_dd = eval_dd(&weights);
        for idx in order {
            if excess_pool <= 0.01 {
                break;
            }
            let room = (constraints.max_position_pct - weights[idx]).max(0.0);
            if room <= 0.0 {
                continue;
            }
            let target_sector = NSE_ASSETS[idx].sector;
            let sector_room = if target_sector == "Bonds / Cash" {
                excess_pool
            } else {
                let sector_used: f32 = NSE_ASSETS
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| a.sector == target_sector)
                    .map(|(i, _)| weights[i])
                    .sum();
                (constraints.max_sector_pct - sector_used).max(0.0)
            };
            let dd_headroom = if asset_dds[idx] > 0.0 {
                let remaining_dd = (constraints.max_drawdown_pct - current_dd).max(0.0);
                (remaining_dd * 100.0) / asset_dds[idx]
            } else {
                excess_pool
            };
            let add = room.min(sector_room).min(excess_pool).min(dd_headroom);
            if add > 0.01 {
                weights[idx] += add;
                excess_pool -= add;
                current_dd = eval_dd(&weights);
            }
        }
    }

    let virtual_capital_inr = constraints.virtual_capital_inr.max(10_000.0);

    let mut allocations: Vec<PortfolioAllocation> = NSE_ASSETS
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let q = quote_map.get(a.ticker).copied();
            let weight_pct = (weights[i] * 10.0).round() / 10.0;
            let allocated_inr = (virtual_capital_inr * (weight_pct / 100.0)).round();
            let px = q.map(|x| x.last_price_inr);
            let shares_est = match px {
                Some(p) if p > 0.0 => ((allocated_inr / p) * 100.0).round() / 100.0,
                _ => 0.0,
            };
            PortfolioAllocation {
                asset_name: a.name.to_string(),
                ticker: a.ticker.to_string(),
                sector: a.sector.to_string(),
                weight_pct,
                allocated_inr,
                shares_est,
                signal_score: signal_scores[i],
                est_max_drawdown_pct: asset_dds[i],
                last_price_inr: px,
                month_return_pct: q.map(|x| x.month_return_pct),
                rationale: a.rationale.to_string(),
            }
        })
        .collect();

    if excess_pool > 0.01 {
        let cash_weight_pct = (excess_pool * 10.0).round() / 10.0;
        let allocated_inr = (virtual_capital_inr * (cash_weight_pct / 100.0)).round();
        allocations.push(PortfolioAllocation {
            asset_name: "Unallocated INR Cash Reserve".to_string(),
            ticker: "INR-CASH".to_string(),
            sector: "Cash Reserve".to_string(),
            weight_pct: cash_weight_pct,
            allocated_inr,
            shares_est: 0.0,
            signal_score: 0.0,
            est_max_drawdown_pct: 0.0,
            last_price_inr: None,
            month_return_pct: Some(0.0),
            rationale: "Zero-drawdown INR reserve held to honor strict position, sector & drawdown caps"
                .to_string(),
        });
    }

    let mut final_sector_sums: HashMap<&str, f32> = HashMap::new();
    for a in &allocations {
        if a.sector != "Bonds / Cash" && a.sector != "Cash Reserve" {
            *final_sector_sums.entry(a.sector.as_str()).or_insert(0.0) += a.weight_pct;
        }
    }
    let sectors_ok = final_sector_sums
        .values()
        .all(|&sum| sum <= constraints.max_sector_pct + 0.25);

    let (portfolio_est_drawdown_pct, portfolio_ann_vol_pct, portfolio_sharpe_est) =
        if let Some(series) = &daily_series {
            calc_empirical_equity_metrics(&weights, series)
        } else {
            let dd = calc_drawdown_allocs(&allocations);
            let vol = estimate_weighted_vol(&allocations, &quote_map);
            let ret_proxy = estimate_weighted_ann_ret(&allocations, &quote_map);
            let sharpe = if vol > 0.5 {
                ((ret_proxy - 6.5) / vol).clamp(-3.0, 5.0)
            } else {
                0.0
            };
            (dd, vol, (sharpe * 100.0).round() / 100.0)
        };

    let constraints_satisfied = portfolio_est_drawdown_pct <= constraints.max_drawdown_pct + 0.25
        && sectors_ok
        && allocations
            .iter()
            .filter(|a| a.ticker != "INR-CASH")
            .all(|a| a.weight_pct <= constraints.max_position_pct + 0.25);

    if notes.is_empty() {
        notes.push(
            "Base NSE regime allocation satisfied all position, sector, and drawdown limits without adjustment."
                .to_string(),
        );
    }

    let source_label = market
        .map(|m| format!("{} ({})", m.source, m.fetched_at))
        .unwrap_or_else(|| "NSE Default Risk Template".to_string());

    let nifty_line = market
        .and_then(|m| m.quotes.iter().find(|q| q.ticker == "^NSEI"))
        .map(|n| {
            format!(
                "- Indian Market Benchmark (NIFTY 50 / ^NSEI): ₹{:.2} (1D {:+.2}%, 1M {:+.2}%, RSI-14 {:.1}, 3M Max DD {:.2}%)\n",
                n.last_price_inr, n.day_change_pct, n.month_return_pct, n.rsi_14, n.max_drawdown_3m_pct
            )
        })
        .unwrap_or_default();

    let prob_pct = judge.calibrated_bull_prob * 100.0;
    let beginner_explanation = format!(
        "This Indian market (NSE) analysis filtered out unverified noise and discarded {} uncited/distorted claim(s) \
        before synthesizing the Bull, Bear, and Macro-Quant debate into a '{}' verdict.\n\n\
        {}\
        - Data Source: {}\n\
        - Calibrated Bullish Probability: {:.1}% (Exp Brier {:.3} | {})\n\
        - Portfolio Metrics (₹{:.0} Capital): {} 3M Max DD {:.2}% | Ann Vol {:.1}% | Est Sharpe {:.2}\n\
        - Guardrails: Caps single position <= {:.0}%, sector <= {:.0}%, and drawdown <= {:.0}%.",
        judge.discarded_count,
        judge.direction.label(),
        nifty_line,
        source_label,
        prob_pct,
        judge.expected_brier_score,
        judge.realized_brier_summary,
        virtual_capital_inr,
        if empirical_series_used {
            "Empirical Daily Curve"
        } else {
            "Weighted"
        },
        portfolio_est_drawdown_pct,
        portfolio_ann_vol_pct,
        portfolio_sharpe_est,
        constraints.max_position_pct,
        constraints.max_sector_pct,
        constraints.max_drawdown_pct,
    );

    let disclaimer = "DISCLAIMER: This output is a simulated NSE portfolio generated strictly for educational, personal, and PromptWaves hackathon research purposes. It does NOT constitute SEBI-registered investment advice or guarantee returns. Market data (yfinance / Upstox) is used in accordance with each provider's non-commercial personal-use terms.".to_string();

    PortfolioReport {
        virtual_capital_inr,
        allocations,
        portfolio_est_drawdown_pct,
        portfolio_ann_vol_pct,
        portfolio_sharpe_est,
        empirical_series_used,
        constraints_satisfied,
        constraint_notes: notes,
        beginner_explanation,
        disclaimer,
    }
}

fn collect_aligned_return_series(quote_map: &HashMap<&str, &NseQuote>) -> Option<Vec<Vec<f32>>> {
    let mut per_asset_rets: Vec<Vec<f32>> = Vec::with_capacity(NSE_ASSETS.len());
    let mut min_len = usize::MAX;

    for a in NSE_ASSETS {
        let q = quote_map.get(a.ticker)?;
        if q.recent_closes.len() < 16 {
            return None;
        }
        let mut rets = Vec::with_capacity(q.recent_closes.len() - 1);
        for w in q.recent_closes.windows(2) {
            if w[0] > 0.0 {
                rets.push((w[1] - w[0]) / w[0]);
            }
        }
        if rets.len() < 15 {
            return None;
        }
        min_len = min_len.min(rets.len());
        per_asset_rets.push(rets);
    }

    if min_len < 15 || min_len == usize::MAX {
        return None;
    }

    // Align to the trailing `min_len` trading days across all holdings
    let aligned = per_asset_rets
        .into_iter()
        .map(|r| r[r.len() - min_len..].to_vec())
        .collect();
    Some(aligned)
}

/// Computes actual historical portfolio 3M Max Drawdown, annualized volatility, and Sharpe ratio
/// from aligned daily asset return series (capturing cross-asset diversification / covariance).
fn calc_empirical_equity_metrics(weights: &[f32], asset_daily_rets: &[Vec<f32>]) -> (f32, f32, f32) {
    let n_days = asset_daily_rets.first().map(|v| v.len()).unwrap_or(0);
    if n_days < 2 || weights.len() != asset_daily_rets.len() {
        return (0.0, 0.0, 0.0);
    }

    let mut equity = 1.0_f32;
    let mut peak = 1.0_f32;
    let mut max_dd = 0.0_f32;
    let mut port_rets = Vec::with_capacity(n_days);

    for d in 0..n_days {
        let mut day_ret = 0.0_f32;
        for (i, w) in weights.iter().enumerate() {
            day_ret += (*w / 100.0) * asset_daily_rets[i][d];
        }
        port_rets.push(day_ret);
        equity *= 1.0 + day_ret;
        if equity > peak {
            peak = equity;
        }
        if peak > 0.0 {
            let dd = (peak - equity) / peak * 100.0;
            if dd > max_dd {
                max_dd = dd;
            }
        }
    }

    let mean = port_rets.iter().sum::<f32>() / n_days as f32;
    let var = port_rets
        .iter()
        .map(|r| (r - mean).powi(2))
        .sum::<f32>()
        / (n_days as f32 - 1.0).max(1.0);
    let ann_vol = var.sqrt() * (252.0_f32).sqrt() * 100.0;
    let ann_ret = mean * 252.0 * 100.0;
    // Assume India 91-day T-bill risk-free rate ~6.5% p.a.
    let sharpe = if ann_vol > 0.5 {
        ((ann_ret - 6.5) / ann_vol).clamp(-3.0, 5.0)
    } else {
        0.0
    };

    (
        (max_dd.max(0.5) * 100.0).round() / 100.0,
        (ann_vol * 100.0).round() / 100.0,
        (sharpe * 100.0).round() / 100.0,
    )
}

fn estimate_weighted_vol(allocs: &[PortfolioAllocation], quote_map: &HashMap<&str, &NseQuote>) -> f32 {
    let v: f32 = allocs
        .iter()
        .map(|a| {
            let vol = quote_map
                .get(a.ticker.as_str())
                .map(|q| q.annualized_vol_pct)
                .unwrap_or(if a.ticker == "INR-CASH" || a.ticker == "LIQUIDBEES.NS" {
                    0.5
                } else {
                    20.0
                });
            (a.weight_pct / 100.0) * vol
        })
        .sum();
    (v * 100.0).round() / 100.0
}

fn estimate_weighted_ann_ret(
    allocs: &[PortfolioAllocation],
    quote_map: &HashMap<&str, &NseQuote>,
) -> f32 {
    allocs
        .iter()
        .map(|a| {
            let m_ret = quote_map
                .get(a.ticker.as_str())
                .map(|q| q.month_return_pct)
                .unwrap_or(0.5);
            (a.weight_pct / 100.0) * (m_ret * 6.0)
        })
        .sum()
}

fn calc_drawdown(weights: &[f32], dds: &[f32]) -> f32 {
    weights
        .iter()
        .enumerate()
        .map(|(i, w)| (w / 100.0) * dds[i])
        .sum()
}

fn calc_drawdown_allocs(allocs: &[PortfolioAllocation]) -> f32 {
    allocs
        .iter()
        .map(|a| (a.weight_pct / 100.0) * a.est_max_drawdown_pct)
        .sum()
}
