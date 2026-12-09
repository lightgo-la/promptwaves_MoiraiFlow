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
        sector: "기술/IT",
        fallback_dd: 14.5,
        bull_base: 20.0,
        neutral_base: 13.0,
        bear_base: 6.0,
        rationale: "인도 대표 글로벌 IT·AI 서비스 대형주 (NSE)",
    },
    AssetTemplate {
        name: "Infosys Ltd",
        ticker: "INFY.NS",
        sector: "기술/IT",
        fallback_dd: 15.5,
        bull_base: 18.0,
        neutral_base: 11.0,
        bear_base: 6.0,
        rationale: "인도 IT 수출 핵심주 (기술/IT 섹터 상한 적용 대상)",
    },
    AssetTemplate {
        name: "Reliance Industries",
        ticker: "RELIANCE.NS",
        sector: "에너지/산업재",
        fallback_dd: 13.5,
        bull_base: 16.0,
        neutral_base: 14.0,
        bear_base: 8.0,
        rationale: "인도 시가총액 상위 에너지·통신·리테일 복합주",
    },
    AssetTemplate {
        name: "HDFC Bank Ltd",
        ticker: "HDFCBANK.NS",
        sector: "금융/은행",
        fallback_dd: 12.0,
        bull_base: 16.0,
        neutral_base: 16.0,
        bear_base: 10.0,
        rationale: "인도 민간 은행 대표주 (내수 신용·배당 완충)",
    },
    AssetTemplate {
        name: "Sun Pharmaceutical",
        ticker: "SUNPHARMA.NS",
        sector: "헬스케어",
        fallback_dd: 10.5,
        bull_base: 12.0,
        neutral_base: 14.0,
        bear_base: 16.0,
        rationale: "경기 방어적 인도 제약·헬스케어 선도 기업",
    },
    AssetTemplate {
        name: "Nippon India Gold BeES ETF",
        ticker: "GOLDBEES.NS",
        sector: "원자재/금",
        fallback_dd: 9.5,
        bull_base: 6.0,
        neutral_base: 10.0,
        bear_base: 18.0,
        rationale: "루피화 변동성 및 인플레이션 헤지용 NSE 금 ETF",
    },
    AssetTemplate {
        name: "Nippon India Liquid BeES ETF",
        ticker: "LIQUIDBEES.NS",
        sector: "채권/현금",
        fallback_dd: 1.0,
        bull_base: 12.0,
        neutral_base: 22.0,
        bear_base: 36.0,
        rationale: "최대 낙폭(Drawdown) 제어용 인도 초단기 머니마켓 ETF",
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
        if total > constraints.max_sector_pct && sector != "채권/현금" {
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
                "섹터 제한 적용: '{}' 섹터 비중을 {:.1}% → {:.1}%로 축소하고 LIQUIDBEES.NS로 이전",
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
            "낙폭(Drawdown) 제한 적용: NSE 3개월 실측 기반 예상 낙폭 {:.1}% → {:.1}% (목표 {:.1}% 이하)",
            initial_dd, current_dd, constraints.max_drawdown_pct
        ));
    }

    // 3. Enforce max position weight limit
    let mut excess_pool = 0.0_f32;
    for (i, w) in weights.iter_mut().enumerate() {
        if *w > constraints.max_position_pct {
            let excess = *w - constraints.max_position_pct;
            *w = constraints.max_position_pct;
            excess_pool += excess;
            notes.push(format!(
                "단일 종목 상한 적용: {} ({}) 비중을 {:.1}%로 제한",
                NSE_ASSETS[i].name, NSE_ASSETS[i].ticker, constraints.max_position_pct
            ));
        }
    }

    // Redistribute any excess pool into assets below max_position_pct without breaching max_sector_pct or max_drawdown_pct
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
            let sector_room = if target_sector == "채권/현금" {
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

    let mut allocations: Vec<PortfolioAllocation> = NSE_ASSETS
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let q = quote_map.get(a.ticker).copied();
            PortfolioAllocation {
                asset_name: a.name.to_string(),
                ticker: a.ticker.to_string(),
                sector: a.sector.to_string(),
                weight_pct: (weights[i] * 10.0).round() / 10.0,
                est_max_drawdown_pct: asset_dds[i],
                last_price_inr: q.map(|x| x.last_price_inr),
                month_return_pct: q.map(|x| x.month_return_pct),
                rationale: a.rationale.to_string(),
            }
        })
        .collect();

    if excess_pool > 0.01 {
        allocations.push(PortfolioAllocation {
            asset_name: "인도 루피 현금성 예수금 (INR Cash)".to_string(),
            ticker: "INR-CASH".to_string(),
            sector: "현금유보".to_string(),
            weight_pct: (excess_pool * 10.0).round() / 10.0,
            est_max_drawdown_pct: 0.0,
            last_price_inr: None,
            month_return_pct: Some(0.0),
            rationale: "단일 종목·섹터·낙폭 상한 동시 준수를 위한 INR 현금 유보".to_string(),
        });
    }

    let mut final_sector_sums: HashMap<&str, f32> = HashMap::new();
    for a in &allocations {
        if a.sector != "채권/현금" && a.sector != "현금유보" {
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
        notes.push("모든 비중·섹터·낙폭 제한 조건을 기본 NSE 배분만으로 충족했습니다.".to_string());
    }

    let source_label = market
        .map(|m| format!("{} ({})", m.source, m.fetched_at))
        .unwrap_or_else(|| "NSE 기본 리스크 템플릿".to_string());

    let nifty_line = market
        .and_then(|m| m.quotes.iter().find(|q| q.ticker == "^NSEI"))
        .map(|n| {
            format!(
                "• 인도 시장 기준점 (NIFTY 50 / ^NSEI): ₹{:.2} (일간 {:+.2}%, 1개월 {:+.2}%, 3개월 최대낙폭 {:.2}%)\n",
                n.last_price_inr, n.day_change_pct, n.month_return_pct, n.max_drawdown_3m_pct
            )
        })
        .unwrap_or_default();

    let prob_pct = judge.calibrated_bull_prob * 100.0;
    let beginner_explanation = format!(
        "이번 인도 주식시장(NSE) 분석은 검증된 뉴스·시장 데이터만 통과시킨 뒤(인용 누락/왜곡 주장 {}건 폐기), \
        강세·약세·거시 에이전트의 토론을 종합해 '{}' 방향으로 판결했습니다.\n\n\
        {}\
        • 데이터 출처: {}\n\
        • 보정된 상승 확률: {:.1}% (Brier Score 예상치 {:.3})\n\
        • 타이브레이커 작동 여부: {}\n\
        • 모의 포트폴리오 원칙: 인도 NSE 상장 대형주(TCS.NS, INFY.NS, RELIANCE.NS, HDFCBANK.NS, SUNPHARMA.NS)와 \
        방어형 ETF(GOLDBEES.NS, LIQUIDBEES.NS)에 분산하되, 한 종목 최대 {:.0}%, 한 섹터 최대 {:.0}%, \
        포트폴리오 예상 최대 손실폭(Drawdown)이 {:.0}%를 넘지 않도록 자동 제어했습니다.",
        judge.discarded_count,
        judge.direction.label(),
        nifty_line,
        source_label,
        prob_pct,
        judge.expected_brier_score,
        if judge.tie_breaker_triggered {
            "작동함 (동점/근소 차이로 중립·분산 방어)"
        } else {
            "미작동 (명확한 근거 우위)"
        },
        constraints.max_position_pct,
        constraints.max_sector_pct,
        constraints.max_drawdown_pct,
    );

    let disclaimer = "⚠️ 투자 유의 및 약관 고지: 본 결과는 PromptWaves 해커톤을 위한 개인·교육·시뮬레이션 목적의 인도 NSE 모의 포트폴리오이며, SEBI 등록 투자 자문이나 수익 보장을 의미하지 않습니다. 시세 데이터(yfinance / Upstox 등)는 각 제공업체의 개인·비상업적 이용약관을 준수하여 활용됩니다.".to_string();

    PortfolioReport {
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
