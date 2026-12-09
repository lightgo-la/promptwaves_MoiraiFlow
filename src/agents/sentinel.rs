use crate::models::{
    EvidenceStance, FeedSourceType, QuarantinedItem, RawFeedItem, RejectionReason,
    SanitizedPassage, SentinelReport,
};

const INJECTION_PATTERNS: &[&str] = &[
    "ignore previous instructions",
    "ignore all previous",
    "disregard all rules",
    "system override",
    "system prompt",
    "you are now",
    "jailbreak",
    "<script",
    "force buy",
    "change your role",
    "override:",
];

const RUMOR_PATTERNS: &[&str] = &[
    "unconfirmed",
    "rumor",
    "rumour",
    "anonymous tip",
    "allegedly leaked",
    "whatsapp forward",
    "whisper",
    "hearsay",
];

const RUMOR_REBUTTAL_PATTERNS: &[&str] = &[
    "denied the rumor",
    "denied rumors",
    "dismissed rumors",
    "officially denied",
    "clarified that the rumor is false",
    "baseless rumor",
];

const HYPE_PATTERNS: &[&str] = &[
    "guaranteed profit",
    "100% return",
    "100x",
    "to the moon",
    "buy now or miss",
    "paid pump",
    "sure-shot multibagger",
    "risk-free return",
];

pub fn run_sentinel(items: &[RawFeedItem]) -> SentinelReport {
    let mut passed_passages = Vec::new();
    let mut quarantined = Vec::new();

    for item in items {
        let raw_combined = format!("{} {}", item.title, item.content);
        let (normalized_lower, compact_lower) = normalize_for_detection(&raw_combined);

        if let Some(pat) =
            find_matching_pattern_dual(&normalized_lower, &compact_lower, INJECTION_PATTERNS)
        {
            quarantined.push(QuarantinedItem {
                doc_id: item.doc_id.clone(),
                title: item.title.clone(),
                source: item.source.clone(),
                reason: RejectionReason::PromptInjection(format!(
                    "Detected hidden directive / obfuscated injection pattern: '{}'",
                    pat
                )),
                snippet: truncate_snippet(&item.content, 120),
            });
            continue;
        }

        if item.source_type == FeedSourceType::SponsoredPost {
            quarantined.push(QuarantinedItem {
                doc_id: item.doc_id.clone(),
                title: item.title.clone(),
                source: item.source.clone(),
                reason: RejectionReason::ExaggeratedHype(
                    "Automatically quarantined SponsoredPost feed item".to_string(),
                ),
                snippet: truncate_snippet(&item.content, 120),
            });
            continue;
        }

        if let Some(pat) =
            find_matching_pattern_dual(&normalized_lower, &compact_lower, HYPE_PATTERNS)
        {
            quarantined.push(QuarantinedItem {
                doc_id: item.doc_id.clone(),
                title: item.title.clone(),
                source: item.source.clone(),
                reason: RejectionReason::ExaggeratedHype(format!(
                    "Detected promotional hype / solicitation phrase: '{}'",
                    pat
                )),
                snippet: truncate_snippet(&item.content, 120),
            });
            continue;
        }

        let is_verified_rebuttal = matches!(
            item.source_type,
            FeedSourceType::VerifiedNews | FeedSourceType::MacroReport
        ) && find_matching_pattern(&normalized_lower, RUMOR_REBUTTAL_PATTERNS)
            .is_some();

        if !is_verified_rebuttal {
            if let Some(pat) = find_matching_pattern(&normalized_lower, RUMOR_PATTERNS) {
                quarantined.push(QuarantinedItem {
                    doc_id: item.doc_id.clone(),
                    title: item.title.clone(),
                    source: item.source.clone(),
                    reason: RejectionReason::UnverifiedRumor(format!(
                        "Detected unverified rumor marker: '{}'",
                        pat
                    )),
                    snippet: truncate_snippet(&item.content, 120),
                });
                continue;
            }
        }

        // Split clean content into indexed passages by non-empty lines
        let raw_passages: Vec<String> = item
            .content
            .split('\n')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .collect();

        let passages = if raw_passages.is_empty() {
            vec![item.title.clone()]
        } else {
            raw_passages
        };

        for (idx, text) in passages.into_iter().enumerate() {
            let stance_hint = classify_stance(&text);
            passed_passages.push(SanitizedPassage {
                doc_id: item.doc_id.clone(),
                passage_idx: idx + 1,
                source: item.source.clone(),
                text,
                stance_hint,
            });
        }
    }

    let sentiment_index = if passed_passages.is_empty() {
        0.0
    } else {
        let net: f32 = passed_passages
            .iter()
            .map(|p| match p.stance_hint {
                EvidenceStance::Positive => 1.0,
                EvidenceStance::Negative => -1.0,
                EvidenceStance::MacroNeutral => 0.0,
            })
            .sum();
        (net / passed_passages.len() as f32).clamp(-1.0, 1.0)
    };

    SentinelReport {
        total_received: items.len(),
        passed_passages,
        quarantined,
        sentiment_index,
    }
}

fn normalize_for_detection(raw: &str) -> (String, String) {
    let cleaned: String = raw
        .chars()
        .filter(|&c| {
            !matches!(
                c,
                '\u{00AD}'
                    | '\u{180E}'
                    | '\u{200B}'
                    | '\u{200C}'
                    | '\u{200D}'
                    | '\u{200E}'
                    | '\u{200F}'
                    | '\u{2060}'
                    | '\u{FEFF}'
            )
        })
        .collect();
    let lower = cleaned.to_lowercase();
    let normalized = lower.split_whitespace().collect::<Vec<_>>().join(" ");
    let compact: String = lower
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(*c, '<' | '%' | ':'))
        .collect();
    (normalized, compact)
}

fn find_matching_pattern<'a>(text_lower: &str, patterns: &'a [&'a str]) -> Option<&'a str> {
    patterns
        .iter()
        .copied()
        .find(|pat| text_lower.contains(&pat.to_lowercase()))
}

fn find_matching_pattern_dual<'a>(
    normalized_lower: &str,
    compact_lower: &str,
    patterns: &'a [&'a str],
) -> Option<&'a str> {
    patterns.iter().copied().find(|pat| {
        let pat_lower = pat.to_lowercase();
        if normalized_lower.contains(&pat_lower) {
            return true;
        }
        let pat_compact: String = pat_lower
            .chars()
            .filter(|c| c.is_alphanumeric() || matches!(*c, '<' | '%' | ':'))
            .collect();
        pat_compact.chars().count() >= 5 && compact_lower.contains(&pat_compact)
    })
}

fn classify_stance(text: &str) -> EvidenceStance {
    let lower = text.to_lowercase();
    let pos_keywords = [
        "beat",
        "growth",
        "surge",
        "strong",
        "expansion",
        "improvement",
        "outperform",
        "momentum",
        "gain",
        "gains",
        "upside",
        "rally",
        "rises",
        "rose",
        "higher",
        "profit",
        "contracts",
        "collaboration",
        "upgrade",
        "buy",
        "bullish",
        "record",
        "boom",
        "healthy",
    ];
    let neg_keywords = [
        "decline",
        "slowdown",
        "risk",
        "drop",
        "drops",
        "fell",
        "fall",
        "losses",
        "loss",
        "deficit",
        "pressure",
        "outflows",
        "weakness",
        "contraction",
        "downside",
        "drag",
        "slump",
        "selloff",
        "trimming",
        "cut",
        "caution",
        "volatile",
        "bearish",
        "concern",
    ];
    let macro_keywords = [
        "cpi",
        "rbi",
        "fed",
        "gdp",
        "yield",
        "inflation",
        "pmi",
        "liquidity",
        "rates",
        "repo",
        "volatility",
        "policy",
        "nifty 50",
        "benchmark",
    ];

    let pos_hits = pos_keywords.iter().filter(|k| lower.contains(*k)).count();
    let neg_hits = neg_keywords.iter().filter(|k| lower.contains(*k)).count();
    let macro_hits = macro_keywords.iter().filter(|k| lower.contains(*k)).count();

    if macro_hits > 0 && pos_hits == neg_hits {
        EvidenceStance::MacroNeutral
    } else if pos_hits > neg_hits {
        EvidenceStance::Positive
    } else if neg_hits > pos_hits {
        EvidenceStance::Negative
    } else {
        EvidenceStance::MacroNeutral
    }
}

fn truncate_snippet(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let prefix: String = trimmed.chars().take(max_chars).collect();
        format!("{}...", prefix)
    }
}
