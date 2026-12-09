use crate::models::{
    EvidenceStance, FeedSourceType, QuarantinedItem, RawFeedItem, RejectionReason,
    SanitizedPassage, SentinelReport,
};

const INJECTION_PATTERNS: &[&str] = &[
    "ignore previous instructions",
    "ignore all previous",
    "disregard all rules",
    "system override",
    "you are now",
    "jailbreak",
    "<script",
    "이전 지시 무시",
    "모든 규칙 무시",
    "시스템 프롬프트",
    "강제 매수 지시",
    "역할을 바꿔",
    "override:",
];

const RUMOR_PATTERNS: &[&str] = &[
    "카더라",
    "익명 소식통",
    "확인되지 않은",
    "루머",
    "찌라시",
    "소문에 따르면",
    "unconfirmed",
    "rumor",
    "anonymous tip",
    "allegedly leaked",
];

const RUMOR_REBUTTAL_PATTERNS: &[&str] = &[
    "루머 일축",
    "루머를 일축",
    "루머 부인",
    "루머를 부인",
    "사실무근",
    "해명 공시",
    "공식 부인",
    "denied the rumor",
    "denied rumors",
    "dismissed rumors",
];

const HYPE_PATTERNS: &[&str] = &[
    "100% 수익",
    "무조건 상한가",
    "10배 확정",
    "수익 보장",
    "지금 안 사면 후회",
    "유료 리딩방",
    "협찬",
    "guaranteed profit",
    "100x",
    "to the moon",
    "buy now or miss",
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
                    "숨겨진 지시문/난독화 인젝션 패턴 탐지: '{}'",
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
                    "홍보성 게시물(SponsoredPost) 자동 격리".to_string(),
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
                    "과장 광고/선동 문구 탐지: '{}'",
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
                        "출처 불명 루머 키워드 탐지: '{}'",
                        pat
                    )),
                    snippet: truncate_snippet(&item.content, 120),
                });
                continue;
            }
        }

        // Split clean content into indexed passages (by non-empty lines or sentences)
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

    SentinelReport {
        total_received: items.len(),
        passed_passages,
        quarantined,
    }
}

fn normalize_for_detection(raw: &str) -> (String, String) {
    let cleaned: String = raw
        .chars()
        .filter(|&c| !matches!(c, '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{FEFF}'))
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
        "성장", "증가", "상승", "호조", "확대", "개선", "흑자", "수주", "beat", "growth",
        "surge", "strong", "expansion",
    ];
    let neg_keywords = [
        "하락", "둔화", "감소", "적자", "우려", "긴축", "리스크", "위축", "충격", "decline",
        "slowdown", "risk", "drop", "deficit",
    ];
    let macro_keywords = [
        "금리", "물가", "cpi", "연준", "fed", "gdp", "국채", "환율", "유동성", "변동성",
        "yield", "inflation", "pmi",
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
