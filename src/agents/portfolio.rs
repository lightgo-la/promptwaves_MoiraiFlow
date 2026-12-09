use std::collections::HashMap;

use crate::models::{
    IndianMarketSnapshot, JudgeReport, MarketDirection, NseQuote, PortfolioAllocation,
    PortfolioConstraints, PortfolioReport,
};

struct AssetTemplate {
    name: &'static str,
    ticker: &'static str,
    sector: &'static str,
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

    let mut weights: Vec<f32> = NSE_ASSETS
        .iter()
        .map(|a| match judge.direction {
            MarketDirection::Bullish => a.bull_base,
            MarketDirection::NeutralHold => a.neutral_base,
            MarketDirection::Bearish => a.bear_base,
        })
        .collect();

    let mut notes = Vec::new();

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

    // 2. Enforce max drawdown limit by shifting from highest-DD risky NSE assets to LIQUIDBEES.NS
    let mut current_dd = calc_drawdown(&weights, &asset_dds);
    if current_dd > constraints.max_drawdown_pct {
        let initial_dd = current_dd;
        let mut risky_indices: Vec<usize> = (0..safe_idx).collect();
        risky_indices.sort_by(|&a, &b| asset_dds[b].partial_cmp(&asset_dds[a]).unwrap());

        for idx in risky_indices {
            if current_dd <= constraints.max_drawdown_pct {
                break;
            }
            let dd_diff = asset_dds[idx] - asset_dds[safe_idx];
            if dd_diff <= 0.0 || weights[idx] <= 0.0 {
                continue;
            }
            let needed_shift = ((current_dd - constraints.max_drawdown_pct) * 100.0) / dd_diff;
            let actual_shift = needed_shift.min(weights[idx]);
            weights[idx] -= actual_shift;
            weights[safe_idx] += actual_shift;
            current_dd = calc_drawdown(&weights, &asset_dds);
        }
        notes.push(format!(
            "Drawdown guard applied: reduced estimated 3M max drawdown from {:.1}% -> {:.1}% (limit {:.1}%)",
            initial_dd, current_dd, constraints.max_drawdown_pct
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
        let mut current_dd = calc_drawdown(&weights, &asset_dds);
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
                current_dd = calc_drawdown(&weights, &asset_dds);
            }
        }
    }

    const VIRTUAL_CAPITAL_INR: f32 = 1_000_000.0;

    let mut allocations: Vec<PortfolioAllocation> = NSE_ASSETS
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let q = quote_map.get(a.ticker).copied();
            let weight_pct = (weights[i] * 10.0).round() / 10.0;
            PortfolioAllocation {
                asset_name: a.name.to_string(),
                ticker: a.ticker.to_string(),
                sector: a.sector.to_string(),
                weight_pct,
                allocated_inr: (VIRTUAL_CAPITAL_INR * (weight_pct / 100.0)).round(),
                est_max_drawdown_pct: asset_dds[i],
                last_price_inr: q.map(|x| x.last_price_inr),
                month_return_pct: q.map(|x| x.month_return_pct),
                rationale: a.rationale.to_string(),
            }
        })
        .collect();

    if excess_pool > 0.01 {
        let cash_weight_pct = (excess_pool * 10.0).round() / 10.0;
        allocations.push(PortfolioAllocation {
            asset_name: "Unallocated INR Cash Reserve".to_string(),
            ticker: "INR-CASH".to_string(),
            sector: "Cash Reserve".to_string(),
            weight_pct: cash_weight_pct,
            allocated_inr: (VIRTUAL_CAPITAL_INR * (cash_weight_pct / 100.0)).round(),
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
        .all(|&sum| sum <= constraints.max_sector_pct + 0.2);

    let portfolio_est_drawdown_pct = calc_drawdown_allocs(&allocations);
    let constraints_satisfied = portfolio_est_drawdown_pct <= constraints.max_drawdown_pct + 0.15
        && sectors_ok
        && allocations
            .iter()
            .filter(|a| a.ticker != "INR-CASH")
            .all(|a| a.weight_pct <= constraints.max_position_pct + 0.15);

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
                "- Indian Market Benchmark (NIFTY 50 / ^NSEI): INR {:.2} (1D {:+.2}%, 1M {:+.2}%, 3M Max DD {:.2}%)\n",
                n.last_price_inr, n.day_change_pct, n.month_return_pct, n.max_drawdown_3m_pct
            )
        })
        .unwrap_or_default();

    let prob_pct = judge.calibrated_bull_prob * 100.0;
    let beginner_explanation = format!(
        "This Indian market (NSE) analysis filtered out unverified noise and discarded {} uncited/distorted claim(s) \
        before synthesizing the Bull, Bear, and Macro-Quant debate into a '{}' verdict.\n\n\
        {}\
        - Data Source: {}\n\
        - Calibrated Bullish Probability: {:.1}% (Expected Brier Score {:.3})\n\
        - Tie-Breaker Triggered: {}\n\
        - Portfolio Guardrails: Diversifies across NSE large-caps (TCS.NS, INFY.NS, RELIANCE.NS, HDFCBANK.NS, SUNPHARMA.NS) \
        and defensive ETFs (GOLDBEES.NS, LIQUIDBEES.NS) while capping any single position at {:.0}%, any sector at {:.0}%, \
        and total estimated portfolio drawdown at {:.0}%.",
        judge.discarded_count,
        judge.direction.label(),
        nifty_line,
        source_label,
        prob_pct,
        judge.expected_brier_score,
        if judge.tie_breaker_triggered {
            "Yes (deadlock resolved conservatively to Neutral / Hold)"
        } else {
            "No (clear verified evidence lead)"
        },
        constraints.max_position_pct,
        constraints.max_sector_pct,
        constraints.max_drawdown_pct,
    );

    let disclaimer = "DISCLAIMER: This output is a simulated NSE portfolio generated strictly for educational, personal, and PromptWaves hackathon research purposes. It does NOT constitute SEBI-registered investment advice or guarantee returns. Market data (yfinance / Upstox) is used in accordance with each provider's non-commercial personal-use terms.".to_string();

    PortfolioReport {
        virtual_capital_inr: VIRTUAL_CAPITAL_INR,
        allocations,
        portfolio_est_drawdown_pct,
        constraints_satisfied,
        constraint_notes: notes,
        beginner_explanation,
        disclaimer,
    }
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
