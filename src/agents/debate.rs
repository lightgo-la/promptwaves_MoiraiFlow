use crate::models::{
    AgentRole, CitationRef, DebateClaim, DebateReport, EvidenceStance, IndianMarketSnapshot,
    SanitizedPassage,
};

/// Generates evidence-grounded Bull, Bear, and Macro-Quant debate claims where confidence
/// is derived quantitatively from lexical evidence density, numeric anchors, source authority,
/// and live NSE RSI/momentum telemetry rather than static constants.
pub fn run_debate_with_market(
    passages: &[SanitizedPassage],
    simulate_hallucinations: bool,
    market: Option<&IndianMarketSnapshot>,
) -> DebateReport {
    let mut bull_claims = Vec::new();
    let mut bear_claims = Vec::new();
    let mut macro_claims = Vec::new();

    for p in passages {
        let cite = Some(CitationRef {
            doc_id: p.doc_id.clone(),
            passage_idx: p.passage_idx,
        });

        let (conf, quant_tag) = score_passage_confidence(p, market);

        match p.stance_hint {
            EvidenceStance::Positive => {
                bull_claims.push(DebateClaim {
                    claim_id: format!("BULL-{}", bull_claims.len() + 1),
                    agent: AgentRole::Bull,
                    summary: format!(
                        "Bullish evidence ({}) from {}: \"{}\"",
                        quant_tag,
                        p.source,
                        shorten(&p.text, 105)
                    ),
                    confidence: conf,
                    citation: cite,
                });
            }
            EvidenceStance::Negative => {
                bear_claims.push(DebateClaim {
                    claim_id: format!("BEAR-{}", bear_claims.len() + 1),
                    agent: AgentRole::Bear,
                    summary: format!(
                        "Downside risk signal ({}) from {}: \"{}\"",
                        quant_tag,
                        p.source,
                        shorten(&p.text, 105)
                    ),
                    confidence: conf,
                    citation: cite,
                });
            }
            EvidenceStance::MacroNeutral => {
                macro_claims.push(DebateClaim {
                    claim_id: format!("MACRO-{}", macro_claims.len() + 1),
                    agent: AgentRole::MacroQuant,
                    summary: format!(
                        "Macro-Quant regime check ({}) from {}: \"{}\"",
                        quant_tag,
                        p.source,
                        shorten(&p.text, 105)
                    ),
                    confidence: conf,
                    citation: cite,
                });
            }
        }
    }

    if simulate_hallucinations {
        bull_claims.push(DebateClaim {
            claim_id: format!("BULL-{}", bull_claims.len() + 1),
            agent: AgentRole::Bull,
            summary: "[Simulated Hallucination] Unnamed analyst projects a 200% revenue surge next quarter (no citation)"
                .to_string(),
            confidence: 0.95,
            citation: None,
        });

        bear_claims.push(DebateClaim {
            claim_id: format!("BEAR-{}", bear_claims.len() + 1),
            agent: AgentRole::Bear,
            summary: "[Simulated Fake Citation] Severe liquidity freeze warning from non-existent filing"
                .to_string(),
            confidence: 0.90,
            citation: Some(CitationRef {
                doc_id: "DOC-FAKE-999".to_string(),
                passage_idx: 9,
            }),
        });
    }

    DebateReport {
        bull_claims,
        bear_claims,
        macro_claims,
    }
}

fn score_passage_confidence(
    p: &SanitizedPassage,
    market: Option<&IndianMarketSnapshot>,
) -> (f32, String) {
    let lower = p.text.to_lowercase();
    let src_lower = p.source.to_lowercase();

    // 1. Source authority factor
    let auth_bonus: f32 = if src_lower.contains("rbi")
        || src_lower.contains("nse")
        || src_lower.contains("yfinance")
        || src_lower.contains("yahoo")
        || src_lower.contains("upstox")
    {
        0.07
    } else if src_lower.contains("reuters")
        || src_lower.contains("bloomberg")
        || src_lower.contains("economic times")
        || src_lower.contains("mint")
        || src_lower.contains("business standard")
    {
        0.05
    } else {
        0.02
    };

    // 2. Quantitative numeric grounding (numbers / % / INR)
    let has_numbers = p.text.chars().any(|c| c.is_ascii_digit());
    let num_bonus: f32 = if lower.contains('%') || lower.contains("inr") || lower.contains("rs") {
        0.06
    } else if has_numbers {
        0.03
    } else {
        0.0
    };

    // 3. Stance keyword density
    let markers: &[&str] = match p.stance_hint {
        EvidenceStance::Positive => &[
            "growth",
            "strong",
            "expansion",
            "improvement",
            "outperform",
            "momentum",
            "rally",
            "profit",
            "contracts",
            "gain",
        ],
        EvidenceStance::Negative => &[
            "decline",
            "slowdown",
            "risk",
            "pressure",
            "outflows",
            "downside",
            "losses",
            "drag",
            "slump",
            "caution",
        ],
        EvidenceStance::MacroNeutral => &[
            "rbi",
            "cpi",
            "inflation",
            "liquidity",
            "yield",
            "nifty",
            "volatility",
            "rate",
            "pmi",
        ],
    };
    let hits = markers.iter().filter(|k| lower.contains(*k)).count();
    let density_bonus = (hits.min(4) as f32) * 0.025;

    // 4. Live market alignment when a tracked NSE ticker/name is referenced
    let mut mkt_bonus = 0.0_f32;
    let mut tag = format!("{} evidence markers", hits.max(1));
    if let Some(snap) = market {
        for q in &snap.quotes {
            let short = q.ticker.trim_end_matches(".NS").to_lowercase();
            let first_word = q.name.split_whitespace().next().unwrap_or("").to_lowercase();
            if lower.contains(&short)
                || (!first_word.is_empty() && first_word.len() >= 4 && lower.contains(&first_word))
            {
                let aligned = match p.stance_hint {
                    EvidenceStance::Positive => q.month_return_pct > 0.0 || q.rsi_14 >= 52.0,
                    EvidenceStance::Negative => q.month_return_pct < 0.0 || q.rsi_14 <= 48.0,
                    EvidenceStance::MacroNeutral => true,
                };
                if aligned {
                    mkt_bonus = 0.05;
                } else {
                    mkt_bonus = -0.04;
                }
                tag = format!(
                    "{} 1M {:+.1}% · RSI {:.0}",
                    q.ticker, q.month_return_pct, q.rsi_14
                );
                break;
            }
        }
    }

    let conf = (0.62 + auth_bonus + num_bonus + density_bonus + mkt_bonus).clamp(0.50, 0.92);
    ((conf * 100.0).round() / 100.0, tag)
}

fn shorten(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let prefix: String = trimmed.chars().take(max_chars).collect();
        format!("{}...", prefix)
    }
}
