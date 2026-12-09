use std::path::PathBuf;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};

use crate::agents::{debate, judge, portfolio, sentinel};
use crate::market_data::resolve_project_path;
use crate::models::{
    AgentRole, AiApiConfig, AiProvider, CitationRef, DebateClaim, DebateReport,
    IndianMarketSnapshot, PipelineResult, PortfolioConstraints, RawFeedItem, SanitizedPassage,
};

const SETTINGS_FILE: &str = "moirai_settings.json";

fn settings_file_path() -> PathBuf {
    let resolved = resolve_project_path(SETTINGS_FILE);
    if resolved.exists() {
        return resolved;
    }
    let cargo_toml = resolve_project_path("Cargo.toml");
    if let Some(parent) = cargo_toml.parent() {
        if !parent.as_os_str().is_empty() {
            return parent.join(SETTINGS_FILE);
        }
    }
    PathBuf::from(SETTINGS_FILE)
}

pub fn load_settings() -> AiApiConfig {
    let path = settings_file_path();
    let Ok(raw) = std::fs::read_to_string(path) else {
        return AiApiConfig::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_settings(config: &AiApiConfig) -> Result<(), String> {
    let json = serialize_settings_for_disk(config)?;
    let path = settings_file_path();
    std::fs::write(path, json).map_err(|e| format!("설정 파일 저장 실패: {}", e))
}

fn serialize_settings_for_disk(config: &AiApiConfig) -> Result<String, String> {
    let mut to_save = config.clone();
    if !to_save.remember_api_key {
        to_save.api_key.clear();
        to_save.upstox_access_token.clear();
    }
    serde_json::to_string_pretty(&to_save).map_err(|e| format!("설정 직렬화 실패: {}", e))
}

pub fn resolve_api_key(config: &AiApiConfig) -> String {
    let trimmed = config.api_key.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    let env_name = match config.provider {
        AiProvider::BuiltInRuleEngine => return String::new(),
        AiProvider::OpenAICompatible => "OPENAI_API_KEY",
        AiProvider::Gemini => "GEMINI_API_KEY",
        AiProvider::Anthropic => "ANTHROPIC_API_KEY",
    };
    std::env::var(env_name).unwrap_or_default()
}

pub fn preset_models_for_provider(provider: AiProvider) -> Vec<String> {
    let list: &[&str] = match provider {
        AiProvider::BuiltInRuleEngine => &["rule-engine-v1"],
        AiProvider::OpenAICompatible => &[
            "gpt-4o-mini",
            "gpt-4o",
            "gpt-4.1-mini",
            "gpt-4.1",
            "o3-mini",
            "llama-3.3-70b-versatile",
            "qwen2.5:7b",
        ],
        AiProvider::Gemini => &[
            "gemini-2.5-flash",
            "gemini-2.5-pro",
            "gemini-2.0-flash",
            "gemini-1.5-pro",
            "gemini-1.5-flash",
        ],
        AiProvider::Anthropic => &[
            "claude-sonnet-4-20250514",
            "claude-3-7-sonnet-latest",
            "claude-3-5-sonnet-latest",
            "claude-3-5-haiku-latest",
            "claude-3-opus-latest",
        ],
    };
    list.iter().map(|s| (*s).to_string()).collect()
}

pub fn fetch_available_models(config: &AiApiConfig) -> Result<Vec<String>, String> {
    if !config.is_external_enabled() {
        return Ok(preset_models_for_provider(AiProvider::BuiltInRuleEngine));
    }

    let api_key = resolve_api_key(config);
    let base_url = config.base_url.trim().trim_end_matches('/');
    if base_url.is_empty() {
        return Err("Base URL이 비어 있습니다.".to_string());
    }
    let is_local = base_url.contains("localhost") || base_url.contains("127.0.0.1");
    if api_key.is_empty() && !is_local {
        return Err(
            "모델 목록을 조회하려면 먼저 API Key를 입력하거나 환경변수를 설정하세요.".to_string(),
        );
    }

    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(config.timeout_secs.clamp(5, 30)))
        .build();

    match config.provider {
        AiProvider::BuiltInRuleEngine => Ok(preset_models_for_provider(config.provider)),
        AiProvider::OpenAICompatible => {
            let models_url = normalize_openai_models_url(base_url);
            let mut req = agent.get(&models_url).set("Accept", "application/json");
            if !api_key.is_empty() {
                req = req.set("Authorization", &format!("Bearer {}", api_key));
            }
            match send_get_request(req) {
                Ok(val) => {
                    let models = parse_openai_models_json(&val);
                    if models.is_empty() {
                        Err("서버에서 반환된 사용 가능 모델이 없습니다.".to_string())
                    } else {
                        Ok(models)
                    }
                }
                Err(primary_err) if is_local => {
                    // Fallback for local Ollama native `/api/tags`
                    let host_root = base_url
                        .trim_end_matches("/chat/completions")
                        .trim_end_matches("/v1");
                    let tags_url = format!("{}/api/tags", host_root);
                    let val = send_get_request(agent.get(&tags_url))
                        .map_err(|_| primary_err)?;
                    let models = parse_openai_models_json(&val);
                    if models.is_empty() {
                        Err("로컬 서버에서 모델을 찾지 못했습니다.".to_string())
                    } else {
                        Ok(models)
                    }
                }
                Err(e) => Err(e),
            }
        }
        AiProvider::Gemini => {
            let clean_base = base_url.trim_end_matches("/models");
            let url = format!("{}/models?key={}&pageSize=100", clean_base, api_key);
            let val = send_get_request(agent.get(&url).set("Accept", "application/json"))?;
            let models = parse_gemini_models_json(&val);
            if models.is_empty() {
                Err("Gemini API에서 generateContent 지원 모델을 찾지 못했습니다.".to_string())
            } else {
                Ok(models)
            }
        }
        AiProvider::Anthropic => {
            let url = normalize_anthropic_models_url(base_url);
            let req = agent
                .get(&url)
                .set("Accept", "application/json")
                .set("x-api-key", &api_key)
                .set("anthropic-version", "2023-06-01");
            let val = send_get_request(req)?;
            let models = parse_anthropic_models_json(&val);
            if models.is_empty() {
                Ok(preset_models_for_provider(AiProvider::Anthropic))
            } else {
                Ok(models)
            }
        }
    }
}

pub fn test_connection(config: &AiApiConfig) -> Result<String, String> {
    if !config.is_external_enabled() {
        return Ok("내장 규칙 엔진이 선택되어 있습니다. (API 키 불필요)".to_string());
    }
    let reply = call_llm(
        config,
        "You are a connectivity test responder.",
        "Reply with exactly: OK",
        false,
    )?;
    let preview: String = reply.trim().chars().take(60).collect();
    Ok(format!("연결 성공 ({}): \"{}\"", config.model, preview))
}

#[derive(Debug, Deserialize)]
struct AiClaimJson {
    #[serde(default)]
    summary: String,
    #[serde(default = "default_confidence")]
    confidence: f32,
    doc_id: Option<String>,
    passage_idx: Option<usize>,
}

fn default_confidence() -> f32 {
    0.75
}

#[derive(Debug, Deserialize)]
struct AiDebateJson {
    #[serde(default)]
    bull_claims: Vec<AiClaimJson>,
    #[serde(default)]
    bear_claims: Vec<AiClaimJson>,
    #[serde(default)]
    macro_claims: Vec<AiClaimJson>,
    #[serde(default)]
    beginner_summary: String,
}

pub fn run_ai_enhanced_pipeline(
    feeds: &[RawFeedItem],
    constraints: &PortfolioConstraints,
    simulate_hallucinations: bool,
    config: &AiApiConfig,
    market: Option<&IndianMarketSnapshot>,
) -> Result<PipelineResult, String> {
    // 1. Sentinel always runs deterministically first to block prompt injections & rumors
    let sentinel_report = sentinel::run_sentinel(feeds);

    if !config.is_external_enabled() {
        let debate_report =
            debate::run_debate(&sentinel_report.passed_passages, simulate_hallucinations);
        let judge_report = judge::run_judge(&sentinel_report.passed_passages, &debate_report);
        let portfolio_report = portfolio::run_portfolio(&judge_report, constraints, market);
        return Ok(PipelineResult {
            sentinel: sentinel_report,
            debate: debate_report,
            judge: judge_report,
            portfolio: portfolio_report,
        });
    }

    if sentinel_report.passed_passages.is_empty() {
        let debate_report = DebateReport {
            bull_claims: Vec::new(),
            bear_claims: Vec::new(),
            macro_claims: Vec::new(),
        };
        let judge_report = judge::run_judge(&sentinel_report.passed_passages, &debate_report);
        let portfolio_report = portfolio::run_portfolio(&judge_report, constraints, market);
        return Ok(PipelineResult {
            sentinel: sentinel_report,
            debate: debate_report,
            judge: judge_report,
            portfolio: portfolio_report,
        });
    }

    let prompt = build_debate_prompt(&sentinel_report.passed_passages);
    let system_prompt = "You are a multi-agent Indian market (NSE / NIFTY 50) financial debate synthesizer (Bull, Bear, Macro-Quant). \
        You MUST cite ONLY the provided [doc_id:P#] passages. Respond ONLY with valid JSON.";

    let raw_text = call_llm(config, system_prompt, &prompt, true)?;
    let parsed: AiDebateJson = parse_json_payload(&raw_text)?;

    let mut debate_report = DebateReport {
        bull_claims: convert_claims(AgentRole::Bull, "BULL", parsed.bull_claims),
        bear_claims: convert_claims(AgentRole::Bear, "BEAR", parsed.bear_claims),
        macro_claims: convert_claims(AgentRole::MacroQuant, "MACRO", parsed.macro_claims),
    };

    if simulate_hallucinations {
        let sim = debate::run_debate(&[], true);
        debate_report.bull_claims.extend(sim.bull_claims);
        debate_report.bear_claims.extend(sim.bear_claims);
    }

    // 3. Deterministic Fact-Checker & Judge verifies every AI claim against Sentinel passages
    let judge_report = judge::run_judge(&sentinel_report.passed_passages, &debate_report);
    let mut portfolio_report = portfolio::run_portfolio(&judge_report, constraints, market);

    if !parsed.beginner_summary.trim().is_empty() {
        portfolio_report.beginner_explanation = format!(
            "[AI 요약 ({})]\n{}\n\n[리스크 관리 기준]\n{}",
            config.model,
            parsed.beginner_summary.trim(),
            portfolio_report.beginner_explanation
        );
    }

    Ok(PipelineResult {
        sentinel: sentinel_report,
        debate: debate_report,
        judge: judge_report,
        portfolio: portfolio_report,
    })
}

fn convert_claims(role: AgentRole, prefix: &str, items: Vec<AiClaimJson>) -> Vec<DebateClaim> {
    items
        .into_iter()
        .enumerate()
        .filter(|(_, c)| !c.summary.trim().is_empty())
        .map(|(i, c)| {
            let citation = match (c.doc_id, c.passage_idx) {
                (Some(doc_id), Some(passage_idx)) if !doc_id.trim().is_empty() => {
                    Some(CitationRef {
                        doc_id: doc_id.trim().to_string(),
                        passage_idx,
                    })
                }
                _ => None,
            };
            DebateClaim {
                claim_id: format!("{}-AI-{}", prefix, i + 1),
                agent: role,
                summary: c.summary.trim().to_string(),
                confidence: c.confidence.clamp(0.1, 0.99),
                citation,
            }
        })
        .collect()
}

fn build_debate_prompt(passages: &[SanitizedPassage]) -> String {
    let mut evidence_block = String::new();
    for p in passages {
        evidence_block.push_str(&format!(
            "- doc_id: \"{}\", passage_idx: {}, source: \"{}\", text: \"{}\"\n",
            p.doc_id, p.passage_idx, p.source, p.text
        ));
    }

    format!(
        "다음은 Sentinel 보안 필터를 통과한 정제 문단 목록입니다:\n{}\n\
        위 문단만을 근거로 Bull(강세론자), Bear(약세론자), Macro-Quant(거시·계량) 주장을 한국어로 작성하고,\n\
        초보 투자자를 위한 쉬운 요약(beginner_summary)을 작성하세요.\n\
        반드시 아래 JSON 형식으로만 응답하세요:\n\
        {{\n\
          \"bull_claims\": [{{\"summary\": \"...\", \"confidence\": 0.78, \"doc_id\": \"DOC-101\", \"passage_idx\": 1}}],\n\
          \"bear_claims\": [{{\"summary\": \"...\", \"confidence\": 0.72, \"doc_id\": \"DOC-103\", \"passage_idx\": 1}}],\n\
          \"macro_claims\": [{{\"summary\": \"...\", \"confidence\": 0.75, \"doc_id\": \"DOC-102\", \"passage_idx\": 1}}],\n\
          \"beginner_summary\": \"초보 투자자를 위한 2~3문장 쉬운 설명\"\n\
        }}",
        evidence_block
    )
}

fn parse_json_payload<T: for<'de> Deserialize<'de>>(raw: &str) -> Result<T, String> {
    let trimmed = raw.trim();
    let json_slice = if let Some(start) = trimmed.find('{') {
        if let Some(end) = trimmed.rfind('}') {
            &trimmed[start..=end]
        } else {
            trimmed
        }
    } else {
        trimmed
    };

    serde_json::from_str::<T>(json_slice)
        .map_err(|e| format!("AI 응답 JSON 파싱 실패: {} (원문 일부: {})", e, &trimmed.chars().take(120).collect::<String>()))
}

fn normalize_openai_models_url(base_url: &str) -> String {
    let trimmed = base_url
        .trim()
        .trim_end_matches('/')
        .trim_end_matches("/chat/completions");
    if trimmed.ends_with("/models") {
        trimmed.to_string()
    } else if trimmed.ends_with("/v1") {
        format!("{}/models", trimmed)
    } else {
        let after_scheme = trimmed
            .split_once("://")
            .map(|(_, rest)| rest)
            .unwrap_or(trimmed);
        if !after_scheme.contains('/') {
            format!("{}/v1/models", trimmed)
        } else {
            format!("{}/models", trimmed)
        }
    }
}

fn normalize_anthropic_models_url(base_url: &str) -> String {
    let trimmed = base_url
        .trim()
        .trim_end_matches('/')
        .trim_end_matches("/messages");
    if trimmed.ends_with("/models") {
        trimmed.to_string()
    } else if trimmed.ends_with("/v1") {
        format!("{}/models", trimmed)
    } else {
        format!("{}/v1/models", trimmed)
    }
}

fn parse_openai_models_json(val: &Value) -> Vec<String> {
    let mut raw_ids = Vec::new();
    if let Some(arr) = val["data"].as_array() {
        for item in arr {
            if let Some(id) = item["id"].as_str() {
                raw_ids.push(id.trim().to_string());
            }
        }
    } else if let Some(arr) = val["models"].as_array() {
        // Ollama /api/tags format
        for item in arr {
            if let Some(name) = item["name"].as_str().or_else(|| item["model"].as_str()) {
                raw_ids.push(name.trim().to_string());
            }
        }
    }

    let non_chat_markers = [
        "whisper",
        "tts-",
        "dall-e",
        "embedding",
        "moderation",
        "babbage-002",
        "davinci-002",
        "audio-preview",
        "realtime-preview",
    ];
    let filtered: Vec<String> = raw_ids
        .iter()
        .filter(|id| {
            let lower = id.to_lowercase();
            !non_chat_markers.iter().any(|m| lower.contains(m))
        })
        .cloned()
        .collect();

    let mut result = if filtered.is_empty() { raw_ids } else { filtered };
    result.sort();
    result.dedup();
    result
}

fn parse_gemini_models_json(val: &Value) -> Vec<String> {
    let mut models = Vec::new();
    if let Some(arr) = val["models"].as_array() {
        for item in arr {
            let supports_generate = item["supportedGenerationMethods"]
                .as_array()
                .map(|methods| {
                    methods
                        .iter()
                        .any(|m| m.as_str() == Some("generateContent"))
                })
                .unwrap_or(true);
            if !supports_generate {
                continue;
            }
            if let Some(name) = item["name"].as_str() {
                let clean = name.trim().trim_start_matches("models/").to_string();
                let lower = clean.to_lowercase();
                if !lower.contains("embedding") && !lower.contains("aqa") {
                    models.push(clean);
                }
            }
        }
    }
    models.sort_by(|a, b| {
        let rank = |s: &str| -> u8 {
            if s.starts_with("gemini-2.5") {
                0
            } else if s.starts_with("gemini-2.0") {
                1
            } else if s.starts_with("gemini-1.5") {
                2
            } else {
                3
            }
        };
        rank(a).cmp(&rank(b)).then_with(|| a.cmp(b))
    });
    models.dedup();
    models
}

fn parse_anthropic_models_json(val: &Value) -> Vec<String> {
    let mut models = Vec::new();
    if let Some(arr) = val["data"].as_array() {
        for item in arr {
            if let Some(id) = item["id"].as_str() {
                models.push(id.trim().to_string());
            }
        }
    }
    models.dedup();
    models
}

fn send_get_request(req: ureq::Request) -> Result<Value, String> {
    match req.call() {
        Ok(resp) => resp
            .into_json::<Value>()
            .map_err(|e| format!("응답 JSON 읽기 실패: {}", e)),
        Err(ureq::Error::Status(code, resp)) => {
            let text = resp.into_string().unwrap_or_default();
            let short: String = text.chars().take(240).collect();
            Err(format!("HTTP {} 오류: {}", code, short))
        }
        Err(ureq::Error::Transport(e)) => Err(format!("네트워크 연결 오류: {}", e)),
    }
}

fn normalize_openai_url(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.ends_with("/chat/completions") {
        trimmed.to_string()
    } else if trimmed.ends_with("/v1") {
        format!("{}/chat/completions", trimmed)
    } else {
        // Check if URL has no path after host (e.g. https://api.openai.com or http://localhost:11434)
        let after_scheme = trimmed
            .split_once("://")
            .map(|(_, rest)| rest)
            .unwrap_or(trimmed);
        if !after_scheme.contains('/') {
            format!("{}/v1/chat/completions", trimmed)
        } else {
            format!("{}/chat/completions", trimmed)
        }
    }
}

fn normalize_anthropic_url(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.ends_with("/messages") {
        trimmed.to_string()
    } else if trimmed.ends_with("/v1") {
        format!("{}/messages", trimmed)
    } else {
        format!("{}/v1/messages", trimmed)
    }
}

fn extract_gemini_text(resp: &Value) -> Option<String> {
    let parts = resp["candidates"][0]["content"]["parts"].as_array()?;
    let mut non_thought = Vec::new();
    let mut fallback_all = Vec::new();

    for part in parts {
        if let Some(txt) = part["text"].as_str() {
            fallback_all.push(txt);
            let is_thought = part["thought"].as_bool().unwrap_or(false);
            if !is_thought {
                non_thought.push(txt);
            }
        }
    }

    if !non_thought.is_empty() {
        Some(non_thought.join("\n"))
    } else if !fallback_all.is_empty() {
        Some(fallback_all.join("\n"))
    } else {
        None
    }
}

fn call_llm(
    config: &AiApiConfig,
    system_prompt: &str,
    user_prompt: &str,
    json_mode: bool,
) -> Result<String, String> {
    let api_key = resolve_api_key(config);
    let base_url = config.base_url.trim().trim_end_matches('/');
    if base_url.is_empty() {
        return Err("Base URL이 비어 있습니다.".to_string());
    }
    let is_local = base_url.contains("localhost") || base_url.contains("127.0.0.1");
    if api_key.is_empty() && !is_local {
        return Err("API Key가 설정되지 않았습니다. [⚙ AI & 데이터 설정]에서 키를 입력하거나 내장 규칙 엔진으로 전환하세요.".to_string());
    }

    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(config.timeout_secs.max(5)))
        .build();

    match config.provider {
        AiProvider::BuiltInRuleEngine => Err("내장 규칙 엔진 모드입니다.".to_string()),
        AiProvider::OpenAICompatible => {
            let endpoint = normalize_openai_url(base_url);
            let body = json!({
                "model": config.model.trim(),
                "temperature": config.temperature,
                "messages": [
                    {"role": "system", "content": system_prompt},
                    {"role": "user", "content": user_prompt}
                ]
            });
            let mut req = agent.post(&endpoint).set("Content-Type", "application/json");
            if !api_key.is_empty() {
                req = req.set("Authorization", &format!("Bearer {}", api_key));
            }
            let resp: Value = send_json_request(req, body)?;
            resp["choices"][0]["message"]["content"]
                .as_str()
                .map(ToString::to_string)
                .ok_or_else(|| format!("OpenAI 응답 형식 오류: {}", resp))
        }
        AiProvider::Gemini => {
            let clean_model = config
                .model
                .trim()
                .trim_start_matches("models/")
                .trim_end_matches(":generateContent");
            let clean_base = base_url.trim_end_matches("/models");
            let url = format!(
                "{}/models/{}:generateContent?key={}",
                clean_base, clean_model, api_key
            );
            let gen_cfg = if json_mode {
                json!({
                    "temperature": config.temperature,
                    "responseMimeType": "application/json"
                })
            } else {
                json!({
                    "temperature": config.temperature
                })
            };
            let body = json!({
                "systemInstruction": {
                    "parts": [{"text": system_prompt}]
                },
                "contents": [{
                    "parts": [{"text": user_prompt}]
                }],
                "generationConfig": gen_cfg
            });
            let req = agent.post(&url).set("Content-Type", "application/json");
            let resp: Value = send_json_request(req, body)?;
            extract_gemini_text(&resp)
                .ok_or_else(|| format!("Gemini 응답 형식 오류: {}", resp))
        }
        AiProvider::Anthropic => {
            let endpoint = normalize_anthropic_url(base_url);
            let body = json!({
                "model": config.model.trim(),
                "max_tokens": 1600,
                "temperature": config.temperature,
                "system": system_prompt,
                "messages": [
                    {"role": "user", "content": user_prompt}
                ]
            });
            let req = agent
                .post(&endpoint)
                .set("Content-Type", "application/json")
                .set("x-api-key", &api_key)
                .set("anthropic-version", "2023-06-01");
            let resp: Value = send_json_request(req, body)?;
            resp["content"][0]["text"]
                .as_str()
                .map(ToString::to_string)
                .ok_or_else(|| format!("Anthropic 응답 형식 오류: {}", resp))
        }
    }
}

fn send_json_request(req: ureq::Request, body: Value) -> Result<Value, String> {
    match req.send_json(body) {
        Ok(resp) => resp
            .into_json::<Value>()
            .map_err(|e| format!("응답 JSON 읽기 실패: {}", e)),
        Err(ureq::Error::Status(code, resp)) => {
            let text = resp.into_string().unwrap_or_default();
            let short: String = text.chars().take(240).collect();
            Err(format!("HTTP {} 오류: {}", code, short))
        }
        Err(ureq::Error::Transport(e)) => Err(format!("네트워크 연결 오류: {}", e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_fenced_json_payload_succeeds() {
        let raw = r#"```json
        {
          "bull_claims": [{"summary": "반도체 수요 확대", "confidence": 0.82, "doc_id": "DOC-101", "passage_idx": 1}],
          "bear_claims": [],
          "macro_claims": [{"summary": "물가 둔화", "confidence": 0.74, "doc_id": "DOC-102", "passage_idx": 1}],
          "beginner_summary": "성장 근거가 우세합니다."
        }
        ```"#;

        let parsed: AiDebateJson = parse_json_payload(raw).expect("valid json");
        assert_eq!(parsed.bull_claims.len(), 1);
        assert_eq!(parsed.bull_claims[0].doc_id.as_deref(), Some("DOC-101"));
        assert_eq!(parsed.macro_claims.len(), 1);
        assert_eq!(parsed.beginner_summary, "성장 근거가 우세합니다.");
    }

    #[test]
    fn provider_defaults_populate_url_and_model() {
        let mut cfg = AiApiConfig::default();
        assert!(!cfg.is_external_enabled());
        cfg.apply_provider_defaults(AiProvider::Gemini);
        assert!(cfg.is_external_enabled());
        assert!(cfg.base_url.contains("generativelanguage.googleapis.com"));
        assert_eq!(cfg.model, "gemini-2.5-flash");
    }

    #[test]
    fn settings_redacts_api_key_by_default() {
        let mut cfg = AiApiConfig::default();
        cfg.apply_provider_defaults(AiProvider::OpenAICompatible);
        cfg.api_key = "sk-secret-test-key".to_string();
        assert!(!cfg.remember_api_key);

        let disk_json = serialize_settings_for_disk(&cfg).expect("serialize");
        assert!(!disk_json.contains("sk-secret-test-key"));

        cfg.remember_api_key = true;
        let disk_json_saved = serialize_settings_for_disk(&cfg).expect("serialize");
        assert!(disk_json_saved.contains("sk-secret-test-key"));
    }

    #[test]
    fn gemini_extract_skips_thinking_parts_and_url_normalizers_work() {
        let resp = json!({
            "candidates": [{
                "content": {
                    "parts": [
                        {"thought": true, "text": "Let me think about TCS.NS first..."},
                        {"text": "{\"bull_claims\": [], \"bear_claims\": [], \"macro_claims\": [], \"beginner_summary\": \"정상 추출\"}"}
                    ]
                }
            }]
        });
        let extracted = extract_gemini_text(&resp).expect("extract non-thought part");
        let parsed: AiDebateJson = parse_json_payload(&extracted).expect("valid json");
        assert_eq!(parsed.beginner_summary, "정상 추출");

        assert_eq!(
            normalize_openai_url("https://api.openai.com/v1"),
            "https://api.openai.com/v1/chat/completions"
        );
        assert_eq!(
            normalize_openai_url("http://localhost:11434"),
            "http://localhost:11434/v1/chat/completions"
        );
        assert_eq!(
            normalize_anthropic_url("https://api.anthropic.com"),
            "https://api.anthropic.com/v1/messages"
        );
    }

    #[test]
    fn model_list_parsers_and_urls_work_across_providers() {
        assert_eq!(
            normalize_openai_models_url("https://api.openai.com/v1/chat/completions"),
            "https://api.openai.com/v1/models"
        );
        assert_eq!(
            normalize_openai_models_url("http://localhost:11434"),
            "http://localhost:11434/v1/models"
        );
        assert_eq!(
            normalize_anthropic_models_url("https://api.anthropic.com/v1/messages"),
            "https://api.anthropic.com/v1/models"
        );

        let openai_sample = json!({
            "data": [
                {"id": "gpt-4o-mini"},
                {"id": "text-embedding-3-small"},
                {"id": "gpt-4.1"}
            ]
        });
        let oa_models = parse_openai_models_json(&openai_sample);
        assert_eq!(oa_models, vec!["gpt-4.1".to_string(), "gpt-4o-mini".to_string()]);

        let gemini_sample = json!({
            "models": [
                {"name": "models/text-embedding-004", "supportedGenerationMethods": ["embedContent"]},
                {"name": "models/gemini-2.0-flash", "supportedGenerationMethods": ["generateContent"]},
                {"name": "models/gemini-2.5-flash", "supportedGenerationMethods": ["generateContent"]}
            ]
        });
        let gem_models = parse_gemini_models_json(&gemini_sample);
        assert_eq!(
            gem_models,
            vec!["gemini-2.5-flash".to_string(), "gemini-2.0-flash".to_string()]
        );

        let anthropic_sample = json!({
            "data": [
                {"id": "claude-sonnet-4-20250514"},
                {"id": "claude-3-5-haiku-latest"}
            ]
        });
        let claude_models = parse_anthropic_models_json(&anthropic_sample);
        assert_eq!(claude_models.len(), 2);
    }
}
