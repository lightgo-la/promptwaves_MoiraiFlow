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
    std::fs::write(path, json).map_err(|e| format!("Failed to write settings file: {}", e))
}

fn serialize_settings_for_disk(config: &AiApiConfig) -> Result<String, String> {
    let mut to_save = config.clone();
    if !to_save.remember_api_key {
        to_save.api_key.clear();
        to_save.upstox_access_token.clear();
    }
    serde_json::to_string_pretty(&to_save)
        .map_err(|e| format!("Failed to serialize settings: {}", e))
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
            "gpt-5.4",
            "gpt-5.4-mini",
            "gpt-5.4-nano",
            "gpt-5.2",
            "gpt-5.2-pro",
            "gpt-5",
            "gpt-5-mini",
            "gpt-5-nano",
            "gpt-4.1",
            "gpt-4.1-mini",
            "openai/gpt-oss-120b",
            "openai/gpt-oss-20b",
            "qwen/qwen3.8-27b",
            "deepseek-r1-distill-llama-70b",
            "llama-3.3-70b-versatile",
            "qwen3.8:27b",
        ],
        AiProvider::Gemini => &[
            "gemini-4-carbon",
            "gemini-4-neon",
            "gemini-4-hydrogen",
            "gemini-4-argon",
            "gemini-3.8-flash",
            "gemini-3.5-flash-lite",
            "gemini-3.1-pro-preview",
            "gemini-3-flash-preview",
            "gemini-2.5-pro",
            "gemini-2.5-flash",
        ],
        AiProvider::Anthropic => &[
            "claude-sonnet-5-5",
            "claude-opus-5-5",
            "claude-haiku-5-5",
            "claude-fable-5-2",
            "claude-sonnet-5",
            "claude-opus-5",
            "claude-sonnet-4-6",
            "claude-opus-4-6",
            "claude-haiku-4-5",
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
        return Err("Base URL is empty.".to_string());
    }
    let is_local = base_url.contains("localhost") || base_url.contains("127.0.0.1");
    if api_key.is_empty() && !is_local {
        return Err(
            "Enter an API Key or configure the corresponding environment variable before querying models."
                .to_string(),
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
                        Err("No chat-capable models returned by server.".to_string())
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
                    let val = send_get_request(agent.get(&tags_url)).map_err(|_| primary_err)?;
                    let models = parse_openai_models_json(&val);
                    if models.is_empty() {
                        Err("No local models found on Ollama/vLLM server.".to_string())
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
                Err("No generateContent-capable models returned by Gemini API.".to_string())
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
        return Ok("Built-in Rule Engine is active (no external API key required).".to_string());
    }
    let reply = call_llm(
        config,
        "You are a connectivity test responder.",
        "Reply with exactly: OK",
        false,
    )?;
    let preview: String = reply.trim().chars().take(60).collect();
    Ok(format!("Connected ({}): \"{}\"", config.model, preview))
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
struct AiRoleOutputJson {
    #[serde(default)]
    claims: Vec<AiClaimJson>,
    #[serde(default)]
    outlook_note: String,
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
        let debate_report = debate::run_debate_with_market(
            &sentinel_report.passed_passages,
            simulate_hallucinations,
            market,
        );
        let judge_report = judge::run_judge_with_market(
            &sentinel_report.passed_passages,
            &debate_report,
            market,
            true,
        );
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
        let judge_report = judge::run_judge_with_market(
            &sentinel_report.passed_passages,
            &debate_report,
            market,
            true,
        );
        let portfolio_report = portfolio::run_portfolio(&judge_report, constraints, market);
        return Ok(PipelineResult {
            sentinel: sentinel_report,
            debate: debate_report,
            judge: judge_report,
            portfolio: portfolio_report,
        });
    }

    // 2. Run 3 genuinely independent role-isolated LLM agents in parallel (Bull, Bear, Macro-Quant)
    let evidence_block = format_evidence_block(&sentinel_report.passed_passages);
    let (bull_res, bear_res, macro_res) = std::thread::scope(|s| {
        let h_bull = s.spawn(|| {
            call_independent_agent(
                config,
                AgentRole::Bull,
                "Growth & Earnings Momentum Advocate",
                "Focus strictly on verified growth catalysts, deal wins, margin expansion, and positive technical/fundamental momentum.",
                &evidence_block,
            )
        });
        let h_bear = s.spawn(|| {
            call_independent_agent(
                config,
                AgentRole::Bear,
                "Downside Risk & Valuation Skeptic",
                "Focus strictly on margin compression, outflows, inflation/rate headwinds, drawdown risk, and balance-sheet pressures.",
                &evidence_block,
            )
        });
        let h_macro = s.spawn(|| {
            call_independent_agent(
                config,
                AgentRole::MacroQuant,
                "Macro-Quant Regime Anchor (RBI / NIFTY 50)",
                "Focus strictly on RBI liquidity, CPI inflation, sovereign yields, NIFTY 50 volatility/RSI, and cross-asset regime balance.",
                &evidence_block,
            )
        });
        (
            h_bull.join().unwrap_or_else(|_| Err("Bull thread panicked".to_string())),
            h_bear.join().unwrap_or_else(|_| Err("Bear thread panicked".to_string())),
            h_macro.join().unwrap_or_else(|_| Err("Macro thread panicked".to_string())),
        )
    });

    let bull_out = bull_res?;
    let bear_out = bear_res?;
    let macro_out = macro_res?;

    let mut debate_report = DebateReport {
        bull_claims: convert_claims(AgentRole::Bull, "BULL", bull_out.claims),
        bear_claims: convert_claims(AgentRole::Bear, "BEAR", bear_out.claims),
        macro_claims: convert_claims(AgentRole::MacroQuant, "MACRO", macro_out.claims),
    };

    if simulate_hallucinations {
        let sim = debate::run_debate_with_market(&[], true, None);
        debate_report.bull_claims.extend(sim.bull_claims);
        debate_report.bear_claims.extend(sim.bear_claims);
    }

    // 3. Deterministic Fact-Checker & Judge cross-verifies every independent AI claim against Sentinel passages
    let judge_report = judge::run_judge_with_market(
        &sentinel_report.passed_passages,
        &debate_report,
        market,
        true,
    );
    let mut portfolio_report = portfolio::run_portfolio(&judge_report, constraints, market);

    let combined_notes: Vec<String> = [
        ("Bull", bull_out.outlook_note.trim()),
        ("Bear", bear_out.outlook_note.trim()),
        ("Macro-Quant", macro_out.outlook_note.trim()),
    ]
    .into_iter()
    .filter(|(_, n)| !n.is_empty())
    .map(|(role, n)| format!("• {}: {}", role, n))
    .collect();

    if !combined_notes.is_empty() {
        portfolio_report.beginner_explanation = format!(
            "[3-Agent Independent AI Synthesis ({})]\n{}\n\n[Deterministic Risk & Calibration Audit]\n{}",
            config.model,
            combined_notes.join("\n"),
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

fn call_independent_agent(
    config: &AiApiConfig,
    role: AgentRole,
    title: &str,
    mandate: &str,
    evidence_block: &str,
) -> Result<AiRoleOutputJson, String> {
    let system_prompt = format!(
        "You are the {} agent ({}) on an Indian NSE / NIFTY 50 research desk. {} \
        You MUST cite ONLY exact [doc_id, passage_idx] from the provided Sentinel-cleared evidence, \
        preserve exact numbers/percentages without exaggeration, and respond ONLY with valid JSON.",
        role.label(),
        title,
        mandate
    );
    let user_prompt = format!(
        "Sentinel-verified evidence passages:\n{}\n\
        Produce 1 to 3 concise claims strictly grounded in the passages above, plus a 1-sentence outlook_note.\n\
        Respond ONLY with valid JSON matching:\n\
        {{\n\
          \"claims\": [{{\"summary\": \"...\", \"confidence\": 0.78, \"doc_id\": \"DOC-ID\", \"passage_idx\": 1}}],\n\
          \"outlook_note\": \"1 sentence summarizing your desk view\"\n\
        }}",
        evidence_block
    );

    let raw_text = call_llm(config, &system_prompt, &user_prompt, true)?;
    if let Ok(parsed) = parse_json_payload::<AiRoleOutputJson>(&raw_text) {
        return Ok(parsed);
    }
    // Fallback if a model still replies with legacy multi-key schema
    let legacy: AiDebateJson = parse_json_payload(&raw_text)?;
    let claims = match role {
        AgentRole::Bull => legacy.bull_claims,
        AgentRole::Bear => legacy.bear_claims,
        AgentRole::MacroQuant => legacy.macro_claims,
    };
    Ok(AiRoleOutputJson {
        claims,
        outlook_note: legacy.beginner_summary,
    })
}

fn format_evidence_block(passages: &[SanitizedPassage]) -> String {
    let mut evidence_block = String::new();
    for p in passages {
        evidence_block.push_str(&format!(
            "- doc_id: \"{}\", passage_idx: {}, source: \"{}\", text: \"{}\"\n",
            p.doc_id, p.passage_idx, p.source, p.text
        ));
    }
    evidence_block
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

    serde_json::from_str::<T>(json_slice).map_err(|e| {
        format!(
            "Failed to parse AI JSON response: {} (excerpt: {})",
            e,
            &trimmed.chars().take(120).collect::<String>()
        )
    })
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
        for item in arr {
            if let Some(name) = item["name"].as_str().or_else(|| item["model"].as_str()) {
                raw_ids.push(name.trim().to_string());
            }
        }
    }

    let non_chat_markers = [
        "whisper",
        "tts",
        "dall-e",
        "gpt-image",
        "sora",
        "embedding",
        "moderation",
        "babbage-002",
        "davinci-002",
        "audio-preview",
        "realtime-preview",
        "transcribe",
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
    result.sort_by(|a, b| {
        let rank = |s: &str| -> u8 {
            if s.starts_with("gpt-5.4") {
                0
            } else if s.starts_with("gpt-5") {
                1
            } else if s.starts_with("gpt-4.1") {
                2
            } else {
                3
            }
        };
        rank(a).cmp(&rank(b)).then_with(|| a.cmp(b))
    });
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
                let blocked = ["embedding", "aqa", "imagen", "veo", "lyria", "tts"];
                if !blocked.iter().any(|b| lower.contains(b)) {
                    models.push(clean);
                }
            }
        }
    }
    models.sort_by(|a, b| {
        let rank = |s: &str| -> u8 {
            if s.starts_with("gemini-4") {
                0
            } else if s.starts_with("gemini-3") {
                1
            } else if s.starts_with("gemini-2.5") {
                2
            } else if s.starts_with("gemini-2.0") {
                3
            } else {
                4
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
    models.sort_by(|a, b| {
        let rank = |s: &str| -> u8 {
            if s.contains("-5-5") || s.contains("-5-2") || s.ends_with("-5") {
                0
            } else if s.contains("-4-") {
                1
            } else {
                2
            }
        };
        rank(a).cmp(&rank(b)).then_with(|| a.cmp(b))
    });
    models.dedup();
    models
}

fn send_get_request(req: ureq::Request) -> Result<Value, String> {
    match req.call() {
        Ok(resp) => resp
            .into_json::<Value>()
            .map_err(|e| format!("Failed to decode JSON response: {}", e)),
        Err(ureq::Error::Status(code, resp)) => {
            let text = resp.into_string().unwrap_or_default();
            let short: String = text.chars().take(240).collect();
            Err(format!("HTTP {} error: {}", code, short))
        }
        Err(ureq::Error::Transport(e)) => Err(format!("Network transport error: {}", e)),
    }
}

fn normalize_openai_url(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.ends_with("/chat/completions") {
        trimmed.to_string()
    } else if trimmed.ends_with("/v1") {
        format!("{}/chat/completions", trimmed)
    } else {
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

fn extract_openai_text(resp: &Value) -> Option<String> {
    let content = &resp["choices"][0]["message"]["content"];
    if let Some(s) = content.as_str() {
        return Some(s.to_string());
    }
    if let Some(arr) = content.as_array() {
        let joined: Vec<&str> = arr
            .iter()
            .filter_map(|part| part["text"].as_str())
            .collect();
        if !joined.is_empty() {
            return Some(joined.join("\n"));
        }
    }
    None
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
        return Err("Base URL is empty.".to_string());
    }
    let is_local = base_url.contains("localhost") || base_url.contains("127.0.0.1");
    if api_key.is_empty() && !is_local {
        return Err(
            "API Key is missing. Open [AI & Data Settings] to enter a key or switch to Built-in Rule Engine."
                .to_string(),
        );
    }

    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(config.timeout_secs.max(5)))
        .build();

    match config.provider {
        AiProvider::BuiltInRuleEngine => Err("Built-in Rule Engine mode is selected.".to_string()),
        AiProvider::OpenAICompatible => {
            let endpoint = normalize_openai_url(base_url);
            let model_id = config.model.trim();
            let lower_model = model_id.to_lowercase();
            let omit_temp = lower_model.starts_with("o1")
                || lower_model.starts_with("o3")
                || lower_model.starts_with("o4")
                || lower_model.contains("thinking")
                || lower_model.ends_with("-pro");

            let build_req = || {
                let mut r = agent.post(&endpoint).set("Content-Type", "application/json");
                if !api_key.is_empty() {
                    r = r.set("Authorization", &format!("Bearer {}", api_key));
                }
                r
            };

            let messages = json!([
                {"role": "system", "content": system_prompt},
                {"role": "user", "content": user_prompt}
            ]);

            let primary_body = if omit_temp {
                json!({
                    "model": model_id,
                    "messages": messages,
                })
            } else {
                json!({
                    "model": model_id,
                    "temperature": config.temperature,
                    "messages": messages,
                })
            };

            let resp: Value = match send_json_request(build_req(), primary_body) {
                Ok(v) => v,
                Err(err) if !omit_temp && err.to_lowercase().contains("temperature") => {
                    let fallback_body = json!({
                        "model": model_id,
                        "messages": [
                            {"role": "system", "content": system_prompt},
                            {"role": "user", "content": user_prompt}
                        ],
                    });
                    send_json_request(build_req(), fallback_body)?
                }
                Err(err) => return Err(err),
            };
            extract_openai_text(&resp)
                .ok_or_else(|| format!("Unexpected OpenAI response format: {}", resp))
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
                .ok_or_else(|| format!("Unexpected Gemini response format: {}", resp))
        }
        AiProvider::Anthropic => {
            let endpoint = normalize_anthropic_url(base_url);
            let body = json!({
                "model": config.model.trim(),
                "max_tokens": 2048,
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
            resp["content"]
                .as_array()
                .and_then(|blocks| blocks.iter().find_map(|b| b["text"].as_str()))
                .map(ToString::to_string)
                .ok_or_else(|| format!("Unexpected Anthropic response format: {}", resp))
        }
    }
}

fn send_json_request(req: ureq::Request, body: Value) -> Result<Value, String> {
    match req.send_json(body) {
        Ok(resp) => resp
            .into_json::<Value>()
            .map_err(|e| format!("Failed to decode JSON response: {}", e)),
        Err(ureq::Error::Status(code, resp)) => {
            let text = resp.into_string().unwrap_or_default();
            let short: String = text.chars().take(240).collect();
            Err(format!("HTTP {} error: {}", code, short))
        }
        Err(ureq::Error::Transport(e)) => Err(format!("Network transport error: {}", e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_fenced_json_payload_succeeds() {
        let raw = r#"```json
        {
          "bull_claims": [{"summary": "AI deal momentum expanding", "confidence": 0.82, "doc_id": "NSE-101", "passage_idx": 1}],
          "bear_claims": [],
          "macro_claims": [{"summary": "CPI inflation steady", "confidence": 0.74, "doc_id": "NSE-102", "passage_idx": 1}],
          "beginner_summary": "Verified growth signals currently outweigh near-term risks."
        }
        ```"#;

        let parsed: AiDebateJson = parse_json_payload(raw).expect("valid json");
        assert_eq!(parsed.bull_claims.len(), 1);
        assert_eq!(parsed.bull_claims[0].doc_id.as_deref(), Some("NSE-101"));
        assert_eq!(parsed.macro_claims.len(), 1);
        assert_eq!(
            parsed.beginner_summary,
            "Verified growth signals currently outweigh near-term risks."
        );
    }

    #[test]
    fn provider_defaults_populate_url_and_model() {
        let mut cfg = AiApiConfig::default();
        assert!(!cfg.is_external_enabled());
        cfg.apply_provider_defaults(AiProvider::Gemini);
        assert!(cfg.is_external_enabled());
        assert!(cfg.base_url.contains("generativelanguage.googleapis.com"));
        assert_eq!(cfg.model, "gemini-4-carbon");

        cfg.apply_provider_defaults(AiProvider::OpenAICompatible);
        assert_eq!(cfg.model, "gpt-5.4");

        cfg.apply_provider_defaults(AiProvider::Anthropic);
        assert_eq!(cfg.model, "claude-sonnet-5-5");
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
                        {"text": "{\"bull_claims\": [], \"bear_claims\": [], \"macro_claims\": [], \"beginner_summary\": \"Clean extraction\"}"}
                    ]
                }
            }]
        });
        let extracted = extract_gemini_text(&resp).expect("extract non-thought part");
        let parsed: AiDebateJson = parse_json_payload(&extracted).expect("valid json");
        assert_eq!(parsed.beginner_summary, "Clean extraction");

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
                {"id": "gpt-4.1-mini"},
                {"id": "text-embedding-3-small"},
                {"id": "gpt-5.4"}
            ]
        });
        let oa_models = parse_openai_models_json(&openai_sample);
        assert_eq!(
            oa_models,
            vec!["gpt-5.4".to_string(), "gpt-4.1-mini".to_string()]
        );

        let gemini_sample = json!({
            "models": [
                {"name": "models/gemini-embedding-2", "supportedGenerationMethods": ["embedContent"]},
                {"name": "models/gemini-3.5-flash-lite", "supportedGenerationMethods": ["generateContent"]},
                {"name": "models/gemini-4-carbon", "supportedGenerationMethods": ["generateContent"]}
            ]
        });
        let gem_models = parse_gemini_models_json(&gemini_sample);
        assert_eq!(
            gem_models,
            vec!["gemini-4-carbon".to_string(), "gemini-3.5-flash-lite".to_string()]
        );

        let anthropic_sample = json!({
            "data": [
                {"id": "claude-sonnet-4-6"},
                {"id": "claude-sonnet-5-5"}
            ]
        });
        let claude_models = parse_anthropic_models_json(&anthropic_sample);
        assert_eq!(
            claude_models,
            vec!["claude-sonnet-5-5".to_string(), "claude-sonnet-4-6".to_string()]
        );
    }
}
