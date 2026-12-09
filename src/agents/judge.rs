use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::market_data::resolve_project_path;
use crate::models::{
    AgentRole, DebateClaim, DebateReport, EvidenceStance, IndianMarketSnapshot, JudgeReport,
    MarketDirection, SanitizedPassage, VerificationStatus, VerifiedClaimRecord,
};

const TIE_THRESHOLD: f32 = 0.15;
const PREDICTIONS_FILE: &str = "moirai_predictions.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ForecastRecord {
    ts_epoch: u64,
    nifty_entry_inr: f32,
    calibrated_bull_prob: f32,
    direction: String,
}

#[cfg(test)]
pub fn run_judge(passages: &[SanitizedPassage], debate: &DebateReport) -> JudgeReport {
    run_judge_with_market(passages, debate, None, false)
}

pub fn run_judge_with_market(
    passages: &[SanitizedPassage],
    debate: &DebateReport,
    market: Option<&IndianMarketSnapshot>,
    record_ledger: bool,
) -> JudgeReport {
    let valid_refs: HashMap<(String, usize), &SanitizedPassage> = passages
        .iter()
        .map(|p| ((p.doc_id.clone(), p.passage_idx), p))
        .collect();

    let all_claims = debate
        .bull_claims
        .iter()
        .chain(debate.bear_claims.iter())
        .chain(debate.macro_claims.iter());

    let mut records = Vec::new();
    let mut verified_bull_score = 0.0_f32;
    let mut verified_bear_score = 0.0_f32;
    let mut verified_macro_score = 0.0_f32;
    let mut verified_bull_count = 0_usize;
    let mut verified_bear_count = 0_usize;
    let mut discarded_count = 0_usize;

    for claim in all_claims {
        match &claim.citation {
            None => {
                discarded_count += 1;
                records.push(VerifiedClaimRecord {
                    claim: claim.clone(),
                    status: VerificationStatus::DiscardedUncited,
                    note: "Automatically discarded: missing document ID and passage index citation"
                        .to_string(),
                    cited_excerpt: None,
                });
            }
            Some(c) => {
                if let Some(passage) = valid_refs.get(&(c.doc_id.clone(), c.passage_idx)) {
                    if let Err(distortion_reason) = verify_claim_alignment(claim, passage) {
                        discarded_count += 1;
                        records.push(VerifiedClaimRecord {
                            claim: claim.clone(),
                            status: VerificationStatus::DiscardedDistorted,
                            note: format!("{} distortion blocked: {}", c.tag(), distortion_reason),
                            cited_excerpt: Some(passage.text.clone()),
                        });
                    } else {
                        match claim.agent {
                            AgentRole::Bull => {
                                verified_bull_score += claim.confidence;
                                verified_bull_count += 1;
                            }
                            AgentRole::Bear => {
                                verified_bear_score += claim.confidence;
                                verified_bear_count += 1;
                            }
                            AgentRole::MacroQuant => {
                                verified_macro_score += claim.confidence;
                            }
                        }
                        records.push(VerifiedClaimRecord {
                            claim: claim.clone(),
                            status: VerificationStatus::Verified,
                            note: format!(
                                "{} existence, numeric & semantic alignment verified",
                                c.tag()
                            ),
                            cited_excerpt: Some(passage.text.clone()),
                        });
                    }
                } else {
                    discarded_count += 1;
                    records.push(VerifiedClaimRecord {
                        claim: claim.clone(),
                        status: VerificationStatus::DiscardedMismatch,
                        note: format!(
                            "{} not found in Sentinel sanitized dataset; claim discarded",
                            c.tag()
                        ),
                        cited_excerpt: None,
                    });
                }
            }
        }
    }

    let score_diff = (verified_bull_score - verified_bear_score).abs();
    let total_directional = verified_bull_score + verified_bear_score;

    let (tie_breaker_triggered, tie_breaker_reason, direction, raw_prob) =
        if total_directional == 0.0 {
            (
                true,
                "No verified Bull or Bear claims survived; Tie-Breaker defaulted to Neutral / Hold."
                    .to_string(),
                MarketDirection::NeutralHold,
                0.50,
            )
        } else if score_diff <= TIE_THRESHOLD {
            let reason = if verified_macro_score > 0.0 {
                format!(
                    "Bull ({:.2}) vs Bear ({:.2}) gap {:.2} <= {:.2} tie threshold -> Macro-Quant anchor ({:.2}, {} vs {} verified claims) enforced Neutral / Hold",
                    verified_bull_score,
                    verified_bear_score,
                    score_diff,
                    TIE_THRESHOLD,
                    verified_macro_score,
                    verified_bull_count,
                    verified_bear_count
                )
            } else {
                format!(
                    "Bull ({:.2}) vs Bear ({:.2}) deadlocked -> Anti-manipulation Tie-Breaker enforced Neutral / Hold",
                    verified_bull_score, verified_bear_score
                )
            };
            (true, reason, MarketDirection::NeutralHold, 0.50)
        } else if verified_bull_score > verified_bear_score {
            let p = verified_bull_score / total_directional;
            (
                false,
                "No tie: verified Bull evidence holds a clear lead.".to_string(),
                MarketDirection::Bullish,
                p,
            )
        } else {
            let p = verified_bull_score / total_directional;
            (
                false,
                "No tie: verified Bear evidence holds a clear lead.".to_string(),
                MarketDirection::Bearish,
                p,
            )
        };

    // Brier-score calibration: shrink toward 0.5 prior based on macro anchor & clamp to [0.15, 0.85]
    let shrinkage = if tie_breaker_triggered {
        0.30
    } else if verified_macro_score > 0.0 {
        0.72
    } else {
        0.65
    };
    let calibrated_bull_prob = (0.5 + (raw_prob - 0.5) * shrinkage).clamp(0.15, 0.85);
    let expected_brier_score = calibrated_bull_prob * (1.0 - calibrated_bull_prob);

    let nifty_px = market
        .and_then(|m| m.quotes.iter().find(|q| q.ticker == "^NSEI"))
        .map(|q| q.last_price_inr);

    let realized_brier_summary = if record_ledger {
        update_and_score_ledger(nifty_px, calibrated_bull_prob, direction)
    } else {
        read_ledger_summary(nifty_px)
    };

    let forecast_statement = format!(
        "30-Day NIFTY 50 (^NSEI){} Forecast: {} ({:.1}% calibrated bullish probability | Exp Brier {:.3} | {}).",
        nifty_px
            .map(|p| format!(" @ ₹{:.2}", p))
            .unwrap_or_default(),
        direction.label(),
        calibrated_bull_prob * 100.0,
        expected_brier_score,
        realized_brier_summary
    );

    JudgeReport {
        records,
        verified_bull_score,
        verified_bear_score,
        verified_macro_score,
        tie_breaker_triggered,
        tie_breaker_reason,
        direction,
        calibrated_bull_prob,
        expected_brier_score,
        realized_brier_summary,
        forecast_statement,
        discarded_count,
    }
}

fn ledger_path() -> PathBuf {
    let resolved = resolve_project_path(PREDICTIONS_FILE);
    if resolved.exists() {
        return resolved;
    }
    let cargo = resolve_project_path("Cargo.toml");
    if let Some(parent) = cargo.parent() {
        if !parent.as_os_str().is_empty() {
            return parent.join(PREDICTIONS_FILE);
        }
    }
    PathBuf::from(PREDICTIONS_FILE)
}

fn read_ledger_records() -> Vec<ForecastRecord> {
    let path = ledger_path();
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn compute_realized_brier(records: &[ForecastRecord], current_nifty: Option<f32>) -> String {
    let Some(curr) = current_nifty else {
        return format!("Ledger: {} logged forecast(s)", records.len());
    };
    let mut sum_sq = 0.0_f32;
    let mut eval_cnt = 0_usize;
    for r in records {
        if r.nifty_entry_inr > 0.0 && (curr - r.nifty_entry_inr).abs() > 0.01 {
            let outcome = if curr > r.nifty_entry_inr { 1.0 } else { 0.0 };
            sum_sq += (r.calibrated_bull_prob - outcome).powi(2);
            eval_cnt += 1;
        }
    }
    if eval_cnt == 0 {
        format!(
            "Ledger: {} forecast(s) logged (awaiting next ^NSEI tick move)",
            records.len()
        )
    } else {
        format!(
            "Realized Brier: {:.3} ({} evaluated vs ^NSEI ₹{:.2})",
            sum_sq / eval_cnt as f32,
            eval_cnt,
            curr
        )
    }
}

fn read_ledger_summary(current_nifty: Option<f32>) -> String {
    let recs = read_ledger_records();
    if recs.is_empty() {
        "Ledger: awaiting first live forecast".to_string()
    } else {
        compute_realized_brier(&recs, current_nifty)
    }
}

fn update_and_score_ledger(
    current_nifty: Option<f32>,
    prob: f32,
    direction: MarketDirection,
) -> String {
    let mut recs = read_ledger_records();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    if let Some(px) = current_nifty.filter(|p| *p > 0.0) {
        let should_append = recs
            .last()
            .map(|last| {
                now.saturating_sub(last.ts_epoch) >= 300
                    || (last.nifty_entry_inr - px).abs() >= 1.0
                    || (last.calibrated_bull_prob - prob).abs() >= 0.02
            })
            .unwrap_or(true);

        if should_append {
            recs.push(ForecastRecord {
                ts_epoch: now,
                nifty_entry_inr: px,
                calibrated_bull_prob: prob,
                direction: direction.label().to_string(),
            });
            if recs.len() > 100 {
                let drop_n = recs.len() - 100;
                recs.drain(0..drop_n);
            }
            if let Ok(json) = serde_json::to_string_pretty(&recs) {
                let _ = std::fs::write(ledger_path(), json);
            }
        }
    }

    if recs.is_empty() {
        "Ledger: awaiting live ^NSEI quote".to_string()
    } else {
        compute_realized_brier(&recs, current_nifty)
    }
}

fn verify_claim_alignment(claim: &DebateClaim, passage: &SanitizedPassage) -> Result<(), String> {
    let passage_lower = passage.text.to_lowercase();
    let claim_lower = claim.summary.to_lowercase();

    // 1. Block polarity inversion using fabricated extreme keywords absent from the source passage
    if claim.agent == AgentRole::Bull && passage.stance_hint == EvidenceStance::Negative {
        let fabricated_pos = [
            "surge",
            "record high",
            "boom",
            "skyrocket",
            "massive beat",
            "breakout",
        ];
        if let Some(term) = fabricated_pos
            .iter()
            .copied()
            .find(|t| claim_lower.contains(t) && !passage_lower.contains(t))
        {
            return Err(format!(
                "Cited negative/risk passage while fabricating absent bullish term '{}'",
                term
            ));
        }
    }
    if claim.agent == AgentRole::Bear && passage.stance_hint == EvidenceStance::Positive {
        let fabricated_neg = [
            "bankrupt",
            "bankruptcy",
            "crash",
            "collapse",
            "delisting",
            "default",
            "insolvency",
        ];
        if let Some(term) = fabricated_neg
            .iter()
            .copied()
            .find(|t| claim_lower.contains(t) && !passage_lower.contains(t))
        {
            return Err(format!(
                "Cited positive/growth passage while fabricating absent bearish term '{}'",
                term
            ));
        }
    }

    // 2. Negation flip check: claim injects negation phrase absent from source passage
    let negations = [
        "not growing",
        "no growth",
        "failed to",
        "no expansion",
        "did not",
        "cannot",
        "never achieved",
    ];
    for neg in negations {
        if claim_lower.contains(neg) && !passage_lower.contains(neg) {
            return Err(format!(
                "Injected unsupported negation '{}' absent from cited passage",
                neg
            ));
        }
    }

    // 3. Numeric percentage distortion check (including sign flips like -4.2% vs +4.2%)
    let p_nums = extract_percent_numbers(&passage_lower);
    let c_nums = extract_percent_numbers(&claim_lower);
    if !p_nums.is_empty() && !c_nums.is_empty() {
        for cn in &c_nums {
            let matches_any = p_nums.iter().any(|pn| (pn - cn).abs() <= 0.5);
            if !matches_any {
                return Err(format!(
                    "Fabricated percentage {:.1}% not supported by cited passage",
                    cn
                ));
            }
        }
    }

    // 4. Check lexical token stem overlap (4+ char tokens) to block unrelated citation hijacking
    let p_tokens = extract_significant_tokens(&passage_lower);
    let c_tokens = extract_significant_tokens(&claim_lower);
    if p_tokens.len() >= 3 && !c_tokens.is_empty() && p_tokens.is_disjoint(&c_tokens) {
        return Err(
            "Zero lexical overlap between cited passage and claim (citation hijacking suspected)"
                .to_string(),
        );
    }

    Ok(())
}

fn extract_percent_numbers(text: &str) -> Vec<f32> {
    let mut nums = Vec::new();
    for raw in text.split_whitespace() {
        let cleaned =
            raw.trim_matches(|c: char| !c.is_ascii_digit() && c != '.' && c != '%' && c != '-');
        if let Some(num_part) = cleaned.strip_suffix('%') {
            if let Ok(v) = num_part.parse::<f32>() {
                if v.is_finite() {
                    nums.push(v);
                }
            }
        }
    }
    nums
}

fn extract_significant_tokens(text: &str) -> HashSet<String> {
    const STOPWORDS: &[&str] = &[
        "the",
        "and",
        "for",
        "with",
        "that",
        "this",
        "from",
        "into",
        "over",
        "under",
        "while",
        "were",
        "was",
        "are",
        "has",
        "have",
        "had",
        "not",
        "but",
        "its",
        "also",
        "supported",
        "flagged",
        "check",
    ];
    let mut set = HashSet::new();
    for token in text.split(|c: char| !c.is_alphanumeric()) {
        let t = token.trim();
        if t.chars().count() >= 4 && !STOPWORDS.contains(&t) {
            let stem: String = t.chars().take(4).collect();
            set.insert(stem);
        } else if t.chars().count() >= 2 && t.chars().any(|c| c.is_ascii_digit()) {
            set.insert(t.to_string());
        }
    }
    set
}
