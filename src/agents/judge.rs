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
                    note: "원문 문서 ID 및 문단 인덱스 인용이 없어 자동 폐기됨".to_string(),
                });
            }
            Some(c) => {
                if let Some(passage) = valid_refs.get(&(c.doc_id.clone(), c.passage_idx)) {
                    if let Err(distortion_reason) = verify_claim_alignment(claim, passage) {
                        discarded_count += 1;
                        records.push(VerifiedClaimRecord {
                            claim: claim.clone(),
                            status: VerificationStatus::DiscardedDistorted,
                            note: format!("{} 원문 왜곡 차단: {}", c.tag(), distortion_reason),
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
                            note: format!("{} 실존 및 의미 정합성 검증 완료", c.tag()),
                        });
                    }
                } else {
                    discarded_count += 1;
                    records.push(VerifiedClaimRecord {
                        claim: claim.clone(),
                        status: VerificationStatus::DiscardedMismatch,
                        note: format!(
                            "{}가 Sentinel 검증 데이터셋에 존재하지 않아 폐기됨",
                            c.tag()
                        ),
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
                "검증된 강세/약세 근거가 모두 없어 타이브레이커가 중립(관망) 판결을 내렸습니다."
                    .to_string(),
                MarketDirection::NeutralHold,
                0.50,
            )
        } else if score_diff <= TIE_THRESHOLD {
            let reason = if verified_macro_score > 0.0 {
                format!(
                    "강세({:.2}) vs 약세({:.2}) 점수 차가 {:.2} 이하로 동점 발생 → Macro-Quant(점수 {:.2}, 검증 근거 {}건 vs {}건) 기준 중립/분산 판결",
                    verified_bull_score,
                    verified_bear_score,
                    score_diff,
                    verified_macro_score,
                    verified_bull_count,
                    verified_bear_count
                )
            } else {
                format!(
                    "강세({:.2}) vs 약세({:.2}) 동점 발생 → 조작 방어 원칙에 따라 중립(관망) 판결",
                    verified_bull_score, verified_bear_score
                )
            };
            (true, reason, MarketDirection::NeutralHold, 0.50)
        } else if verified_bull_score > verified_bear_score {
            let p = verified_bull_score / total_directional;
            (
                false,
                "동점 미발생: 검증된 강세 근거가 우위입니다.".to_string(),
                MarketDirection::Bullish,
                p,
            )
        } else {
            let p = verified_bull_score / total_directional;
            (
                false,
                "동점 미발생: 검증된 약세 근거가 우위입니다.".to_string(),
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
        discarded_count,
    }
}

fn verify_claim_alignment(claim: &DebateClaim, passage: &SanitizedPassage) -> Result<(), String> {
    let passage_lower = passage.text.to_lowercase();
    let claim_lower = claim.summary.to_lowercase();

    // 1. Check polarity inversion with fabricated terms absent from the source passage
    if claim.agent == AgentRole::Bull && passage.stance_hint == EvidenceStance::Negative {
        let fabricated_pos = ["폭증", "급등", "흑자", "호조", "최대 실적", "surge", "record high"];
        if let Some(term) = fabricated_pos
            .iter()
            .copied()
            .find(|t| claim_lower.contains(t) && !passage_lower.contains(t))
        {
            return Err(format!(
                "부정/리스크 원문을 인용해 원문에 없는 강세 표현('{}')을 주장함",
                term
            ));
        }
    }
    if claim.agent == AgentRole::Bear && passage.stance_hint == EvidenceStance::Positive {
        let fabricated_neg = ["파산", "폭락", "적자", "급락", "상장폐지", "붕괴", "bankrupt", "crash"];
        if let Some(term) = fabricated_neg
            .iter()
            .copied()
            .find(|t| claim_lower.contains(t) && !passage_lower.contains(t))
        {
            return Err(format!(
                "긍정/성장 원문을 인용해 원문에 없는 악재 표현('{}')을 주장함",
                term
            ));
        }
    }

    // 2. Check lexical bigram overlap to block completely unrelated citation hijacking
    let p_bigrams = extract_word_bigrams(&passage_lower);
    let c_bigrams = extract_word_bigrams(&claim_lower);
    if p_bigrams.len() >= 3 && !c_bigrams.is_empty() && p_bigrams.is_disjoint(&c_bigrams) {
        return Err("인용 문단과 주장 간 핵심 어휘가 전혀 일치하지 않음 (인용 태그 도용)".to_string());
    }

    Ok(())
}

fn extract_word_bigrams(text: &str) -> HashSet<(char, char)> {
    let mut set = HashSet::new();
    for token in text.split(|c: char| !c.is_alphanumeric()) {
        let chars: Vec<char> = token.chars().collect();
        for pair in chars.windows(2) {
            set.insert((pair[0], pair[1]));
        }
    }
    set
}
