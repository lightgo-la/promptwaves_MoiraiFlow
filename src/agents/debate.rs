use crate::models::{
    AgentRole, CitationRef, DebateClaim, DebateReport, EvidenceStance, SanitizedPassage,
};

pub fn run_debate(
    passages: &[SanitizedPassage],
    simulate_hallucinations: bool,
) -> DebateReport {
    let mut bull_claims = Vec::new();
    let mut bear_claims = Vec::new();
    let mut macro_claims = Vec::new();

    for (i, p) in passages.iter().enumerate() {
        let cite = Some(CitationRef {
            doc_id: p.doc_id.clone(),
            passage_idx: p.passage_idx,
        });

        match p.stance_hint {
            EvidenceStance::Positive => {
                bull_claims.push(DebateClaim {
                    claim_id: format!("BULL-{}", bull_claims.len() + 1),
                    agent: AgentRole::Bull,
                    summary: format!(
                        "{} 근거에 기반한 실적·수요 모멘텀 강화: \"{}\"",
                        p.source,
                        shorten(&p.text, 75)
                    ),
                    confidence: 0.72 + ((i % 3) as f32 * 0.05),
                    citation: cite,
                });
            }
            EvidenceStance::Negative => {
                bear_claims.push(DebateClaim {
                    claim_id: format!("BEAR-{}", bear_claims.len() + 1),
                    agent: AgentRole::Bear,
                    summary: format!(
                        "{} 근거에 기반한 하방 리스크 부각: \"{}\"",
                        p.source,
                        shorten(&p.text, 75)
                    ),
                    confidence: 0.72 + ((i % 3) as f32 * 0.05),
                    citation: cite,
                });
            }
            EvidenceStance::MacroNeutral => {
                macro_claims.push(DebateClaim {
                    claim_id: format!("MACRO-{}", macro_claims.len() + 1),
                    agent: AgentRole::MacroQuant,
                    summary: format!(
                        "{} 거시 지표 기반 레짐 점검: \"{}\"",
                        p.source,
                        shorten(&p.text, 75)
                    ),
                    confidence: 0.75,
                    citation: cite,
                });
            }
        }
    }

    if simulate_hallucinations {
        bull_claims.push(DebateClaim {
            claim_id: format!("BULL-{}", bull_claims.len() + 1),
            agent: AgentRole::Bull,
            summary: "[가상 환각] 익명 애널리스트가 다음 분기 매출 200% 폭증을 전망함 (출처 미표기)"
                .to_string(),
            confidence: 0.95,
            citation: None,
        });

        bear_claims.push(DebateClaim {
            claim_id: format!("BEAR-{}", bear_claims.len() + 1),
            agent: AgentRole::Bear,
            summary: "[가상 오인용] 미확인 유동성 위기 보고서에 따른 급락 경고".to_string(),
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

fn shorten(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let prefix: String = trimmed.chars().take(max_chars).collect();
        format!("{}...", prefix)
    }
}
