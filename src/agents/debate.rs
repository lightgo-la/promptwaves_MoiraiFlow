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
                        "Earnings & demand momentum supported by {}: \"{}\"",
                        p.source,
                        shorten(&p.text, 85)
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
                        "Downside margin & credit risk flagged by {}: \"{}\"",
                        p.source,
                        shorten(&p.text, 85)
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
                        "Macro liquidity & rate regime check from {}: \"{}\"",
                        p.source,
                        shorten(&p.text, 85)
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

fn shorten(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let prefix: String = trimmed.chars().take(max_chars).collect();
        format!("{}...", prefix)
    }
}
