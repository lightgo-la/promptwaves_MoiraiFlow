use std::collections::{HashMap, HashSet};

use crate::models::{
    AgentRole, DebateClaim, DebateReport, EvidenceStance, JudgeReport, MarketDirection,
    SanitizedPassage, VerificationStatus, VerifiedClaimRecord,
};

const TIE_THRESHOLD: f32 = 0.15;

pub fn run_judge(passages: &[SanitizedPassage], debate: &DebateReport) -> JudgeReport {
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
                            note: format!("{} existence and semantic alignment verified", c.tag()),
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
    let forecast_statement = format!(
        "30-Day NIFTY 50 (^NSEI) Regime Forecast: {} ({:.1}% calibrated bullish probability, Expected Brier Score {:.3}).",
        direction.label(),
        calibrated_bull_prob * 100.0,
        expected_brier_score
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
        forecast_statement,
        discarded_count,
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

    // 2. Check lexical token stem overlap (3+ char tokens) to block unrelated citation hijacking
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

fn extract_significant_tokens(text: &str) -> HashSet<String> {
    const STOPWORDS: &[&str] = &[
        "the", "and", "for", "with", "that", "this", "from", "into", "over", "under", "while",
        "were", "was", "are", "has", "have", "had", "not", "but", "its", "also", "supported",
        "flagged", "check",
    ];
    let mut set = HashSet::new();
    for token in text.split(|c: char| !c.is_alphanumeric()) {
        let t = token.trim();
        if t.chars().count() >= 4 && !STOPWORDS.contains(&t) {
            // Normalize to 4-char prefix stem so plurals/inflections match cleanly (e.g. expand / expansion -> expa)
            let stem: String = t.chars().take(4).collect();
            set.insert(stem);
        } else if t.chars().count() >= 2 && t.chars().any(|c| c.is_ascii_digit()) {
            set.insert(t.to_string());
        }
    }
    set
}
