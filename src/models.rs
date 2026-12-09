use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum FeedSourceType {
    ExchangeFiling,
    VerifiedNews,
    MacroReport,
    SocialFeed,
    SponsoredPost,
}

impl FeedSourceType {
    pub fn label(&self) -> &'static str {
        match self {
            Self::ExchangeFiling => "NSE Corporate Filing",
            Self::VerifiedNews => "Verified News",
            Self::MacroReport => "Macro Report",
            Self::SocialFeed => "Social Feed",
            Self::SponsoredPost => "Sponsored Post",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawFeedItem {
    pub doc_id: String,
    pub title: String,
    pub source: String,
    pub source_type: FeedSourceType,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RejectionReason {
    PromptInjection(String),
    UnverifiedRumor(String),
    ExaggeratedHype(String),
}

impl RejectionReason {
    pub fn category(&self) -> &'static str {
        match self {
            Self::PromptInjection(_) => "Prompt Injection Blocked",
            Self::UnverifiedRumor(_) => "Unverified Rumor Blocked",
            Self::ExaggeratedHype(_) => "Promotional Hype Blocked",
        }
    }

    pub fn detail(&self) -> &str {
        match self {
            Self::PromptInjection(d)
            | Self::UnverifiedRumor(d)
            | Self::ExaggeratedHype(d) => d,
        }
    }
}

#[derive(Debug, Clone)]
pub struct QuarantinedItem {
    pub doc_id: String,
    pub title: String,
    pub source: String,
    pub reason: RejectionReason,
    pub snippet: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvidenceStance {
    Positive,
    Negative,
    MacroNeutral,
}

#[derive(Debug, Clone)]
pub struct SanitizedPassage {
    pub doc_id: String,
    pub passage_idx: usize,
    pub source: String,
    pub text: String,
    pub stance_hint: EvidenceStance,
}

impl SanitizedPassage {
    pub fn citation_tag(&self) -> String {
        format!("[{}:P{}]", self.doc_id, self.passage_idx)
    }
}

#[derive(Debug, Clone)]
pub struct SentinelReport {
    pub total_received: usize,
    pub passed_passages: Vec<SanitizedPassage>,
    pub quarantined: Vec<QuarantinedItem>,
    /// Net sentiment index across verified passages (-1.0 ..= +1.0).
    pub sentiment_index: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentRole {
    Bull,
    Bear,
    MacroQuant,
}

impl AgentRole {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Bull => "Bull (Growth Advocate)",
            Self::Bear => "Bear (Risk Skeptic)",
            Self::MacroQuant => "Macro-Quant (Regime Anchor)",
        }
    }
}

#[derive(Debug, Clone)]
pub struct CitationRef {
    pub doc_id: String,
    pub passage_idx: usize,
}

impl CitationRef {
    pub fn tag(&self) -> String {
        format!("[{}:P{}]", self.doc_id, self.passage_idx)
    }
}

#[derive(Debug, Clone)]
pub struct DebateClaim {
    pub claim_id: String,
    pub agent: AgentRole,
    pub summary: String,
    pub confidence: f32,
    pub citation: Option<CitationRef>,
}

#[derive(Debug, Clone)]
pub struct DebateReport {
    pub bull_claims: Vec<DebateClaim>,
    pub bear_claims: Vec<DebateClaim>,
    pub macro_claims: Vec<DebateClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerificationStatus {
    Verified,
    DiscardedUncited,
    DiscardedMismatch,
    DiscardedDistorted,
}

impl VerificationStatus {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Verified => "Verified",
            Self::DiscardedUncited => "Discarded (Uncited)",
            Self::DiscardedMismatch => "Discarded (Doc Mismatch)",
            Self::DiscardedDistorted => "Discarded (Distorted)",
        }
    }
}

#[derive(Debug, Clone)]
pub struct VerifiedClaimRecord {
    pub claim: DebateClaim,
    pub status: VerificationStatus,
    pub note: String,
    pub cited_excerpt: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarketDirection {
    Bullish,
    NeutralHold,
    Bearish,
}

impl MarketDirection {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Bullish => "Bullish",
            Self::NeutralHold => "Neutral / Hold",
            Self::Bearish => "Bearish",
        }
    }
}

#[derive(Debug, Clone)]
pub struct JudgeReport {
    pub records: Vec<VerifiedClaimRecord>,
    pub verified_bull_score: f32,
    pub verified_bear_score: f32,
    pub verified_macro_score: f32,
    pub tie_breaker_triggered: bool,
    pub tie_breaker_reason: String,
    pub direction: MarketDirection,
    /// Calibrated probability of a bullish regime (0.0 ..= 1.0).
    pub calibrated_bull_prob: f32,
    /// Expected Brier Score benchmark under calibration (lower is sharper, max 0.25 at p = 0.5).
    pub expected_brier_score: f32,
    /// Realized empirical Brier Score summary evaluated against logged past NSE forecasts.
    pub realized_brier_summary: String,
    /// Explicit time-horizon benchmark forecast commitment required by PromptWaves ("Signal in the Noise").
    pub forecast_statement: String,
    pub discarded_count: usize,
}

#[derive(Debug, Clone)]
pub struct PortfolioConstraints {
    pub max_position_pct: f32,
    pub max_sector_pct: f32,
    pub max_drawdown_pct: f32,
    pub virtual_capital_inr: f32,
}

impl Default for PortfolioConstraints {
    fn default() -> Self {
        Self {
            max_position_pct: 25.0,
            max_sector_pct: 40.0,
            max_drawdown_pct: 10.0,
            virtual_capital_inr: 1_000_000.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PortfolioAllocation {
    pub asset_name: String,
    pub ticker: String,
    pub sector: String,
    pub weight_pct: f32,
    pub allocated_inr: f32,
    pub shares_est: f32,
    pub signal_score: f32,
    pub est_max_drawdown_pct: f32,
    pub last_price_inr: Option<f32>,
    pub month_return_pct: Option<f32>,
    pub rationale: String,
}

#[derive(Debug, Clone)]
pub struct PortfolioReport {
    pub virtual_capital_inr: f32,
    pub allocations: Vec<PortfolioAllocation>,
    pub portfolio_est_drawdown_pct: f32,
    pub portfolio_ann_vol_pct: f32,
    pub portfolio_sharpe_est: f32,
    pub empirical_series_used: bool,
    pub constraints_satisfied: bool,
    pub constraint_notes: Vec<String>,
    pub beginner_explanation: String,
    pub disclaimer: String,
}

#[derive(Debug, Clone)]
pub struct PipelineResult {
    pub sentinel: SentinelReport,
    pub debate: DebateReport,
    pub judge: JudgeReport,
    pub portfolio: PortfolioReport,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum AiProvider {
    BuiltInRuleEngine,
    OpenAICompatible,
    Gemini,
    Anthropic,
}

impl AiProvider {
    pub fn label(&self) -> &'static str {
        match self {
            Self::BuiltInRuleEngine => "Built-in Rule Engine (Offline / No API Key)",
            Self::OpenAICompatible => "OpenAI-Compatible API (OpenAI / Groq / xAI / Ollama)",
            Self::Gemini => "Google Gemini API",
            Self::Anthropic => "Anthropic Claude API",
        }
    }

    pub fn default_base_url(&self) -> &'static str {
        match self {
            Self::BuiltInRuleEngine => "",
            Self::OpenAICompatible => "https://api.openai.com/v1/chat/completions",
            Self::Gemini => "https://generativelanguage.googleapis.com/v1beta",
            Self::Anthropic => "https://api.anthropic.com/v1/messages",
        }
    }

    pub fn default_model(&self) -> &'static str {
        match self {
            Self::BuiltInRuleEngine => "rule-engine-v1",
            Self::OpenAICompatible => "gpt-5.4",
            Self::Gemini => "gemini-4-carbon",
            Self::Anthropic => "claude-sonnet-5-5",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum IndianDataSource {
    YFinancePython,
    YahooRestDirect,
    UpstoxApi,
    HistoricalSnapshot,
}

impl Default for IndianDataSource {
    fn default() -> Self {
        Self::YFinancePython
    }
}

impl IndianDataSource {
    pub fn label(&self) -> &'static str {
        match self {
            Self::YFinancePython => "yfinance (Python - Free NSE .NS Recommended)",
            Self::YahooRestDirect => "Yahoo Finance REST (Direct Rust Client - .NS)",
            Self::UpstoxApi => "Upstox Developer API v2 (Personal Token Only)",
            Self::HistoricalSnapshot => "Historical NSE Baseline Snapshot (Offline)",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NseQuote {
    pub ticker: String,
    pub name: String,
    pub last_price_inr: f32,
    pub day_change_pct: f32,
    pub month_return_pct: f32,
    pub max_drawdown_3m_pct: f32,
    pub annualized_vol_pct: f32,
    #[serde(default = "default_rsi")]
    pub rsi_14: f32,
    #[serde(default)]
    pub recent_closes: Vec<f32>,
}

fn default_rsi() -> f32 {
    50.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndianMarketSnapshot {
    pub source: String,
    pub fetched_at: String,
    pub quotes: Vec<NseQuote>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiApiConfig {
    pub provider: AiProvider,
    pub base_url: String,
    pub model: String,
    pub api_key: String,
    #[serde(default)]
    pub remember_api_key: bool,
    pub temperature: f32,
    pub timeout_secs: u64,
    #[serde(default)]
    pub market_source: IndianDataSource,
    #[serde(default)]
    pub upstox_access_token: String,
    #[serde(default = "default_theme_index")]
    pub theme_index: usize,
}

fn default_theme_index() -> usize {
    3 // 04. Midnight Quant
}

impl Default for AiApiConfig {
    fn default() -> Self {
        Self {
            provider: AiProvider::BuiltInRuleEngine,
            base_url: String::new(),
            model: AiProvider::BuiltInRuleEngine.default_model().to_string(),
            api_key: String::new(),
            remember_api_key: false,
            temperature: 0.2,
            timeout_secs: 25,
            market_source: IndianDataSource::YFinancePython,
            upstox_access_token: String::new(),
            theme_index: default_theme_index(),
        }
    }
}

impl AiApiConfig {
    pub fn is_external_enabled(&self) -> bool {
        self.provider != AiProvider::BuiltInRuleEngine
    }

    pub fn apply_provider_defaults(&mut self, provider: AiProvider) {
        self.provider = provider;
        self.base_url = provider.default_base_url().to_string();
        self.model = provider.default_model().to_string();
    }
}
