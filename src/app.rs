use std::sync::mpsc;
use std::time::{Duration, Instant};

use eframe::egui;

use crate::agents::run_pipeline_with_market;
use crate::ai_client;
use crate::market_data;
use crate::models::{
    AgentRole, AiApiConfig, AiProvider, DebateClaim, EvidenceStance, FeedSourceType,
    IndianDataSource, IndianMarketSnapshot, MarketDirection, PipelineResult, PortfolioConstraints,
    RawFeedItem, VerificationStatus,
};
use crate::scenarios::{built_in_scenarios, ScenarioPreset};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    Input,
    Sentinel,
    Bull,
    Bear,
    MacroQuant,
    Judge,
    Portfolio,
}

impl NodeKind {
    fn title(&self) -> &'static str {
        match self {
            Self::Input => "0. Input Feeds & Limits",
            Self::Sentinel => "1. Sentinel / Sanitizer",
            Self::Bull => "2A. Bull (Growth)",
            Self::Bear => "2B. Bear (Risk)",
            Self::MacroQuant => "2C. Macro-Quant",
            Self::Judge => "3. Fact-Checker & Judge",
            Self::Portfolio => "4. Portfolio & Explainer",
        }
    }

    fn accent(&self) -> egui::Color32 {
        match self {
            Self::Input => egui::Color32::from_rgb(130, 150, 185),
            Self::Sentinel => egui::Color32::from_rgb(245, 165, 75),
            Self::Bull => egui::Color32::from_rgb(95, 210, 135),
            Self::Bear => egui::Color32::from_rgb(240, 105, 105),
            Self::MacroQuant => egui::Color32::from_rgb(110, 180, 255),
            Self::Judge => egui::Color32::from_rgb(190, 135, 255),
            Self::Portfolio => egui::Color32::from_rgb(85, 215, 195),
        }
    }

    fn stage_index(&self) -> usize {
        match self {
            Self::Input => 0,
            Self::Sentinel => 1,
            Self::Bull | Self::Bear | Self::MacroQuant => 2,
            Self::Judge => 3,
            Self::Portfolio => 4,
        }
    }
}

#[derive(Debug, Clone)]
struct CanvasNode {
    kind: NodeKind,
    pos: egui::Pos2,
    size: egui::Vec2,
}

impl CanvasNode {
    fn rect(&self) -> egui::Rect {
        egui::Rect::from_min_size(self.pos, self.size)
    }

    fn input_port(&self) -> egui::Pos2 {
        egui::pos2(self.pos.x, self.pos.y + self.size.y * 0.5)
    }

    fn output_port(&self) -> egui::Pos2 {
        egui::pos2(self.pos.x + self.size.x, self.pos.y + self.size.y * 0.5)
    }
}

pub struct MoiraiFlowApp {
    presets: Vec<ScenarioPreset>,
    selected_preset_idx: usize,
    feeds: Vec<RawFeedItem>,
    constraints: PortfolioConstraints,
    simulate_hallucinations: bool,
    result: PipelineResult,

    // Canvas camera & node layout state
    nodes: Vec<CanvasNode>,
    selected_node: NodeKind,
    pan: egui::Vec2,
    zoom: f32,

    // Custom feed form fields
    new_doc_id: String,
    new_title: String,
    new_source: String,
    new_source_type: FeedSourceType,
    new_content: String,

    // AI API settings, NSE market data & async worker channels
    ai_config: AiApiConfig,
    show_settings_window: bool,
    show_api_key: bool,
    pipeline_rx: Option<mpsc::Receiver<Result<PipelineResult, String>>>,
    test_conn_rx: Option<mpsc::Receiver<Result<String, String>>>,
    models_rx: Option<mpsc::Receiver<Result<Vec<String>, String>>>,
    available_models: Vec<String>,
    model_filter: String,
    market_rx: Option<mpsc::Receiver<(Result<IndianMarketSnapshot, String>, bool)>>,
    market_snapshot: IndianMarketSnapshot,
    ai_status_msg: Option<(bool, String)>,
    run_count: usize,
    exec_stage: Option<(usize, Instant)>,
}

impl MoiraiFlowApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_system_fonts(&cc.egui_ctx);

        let presets = built_in_scenarios();
        let initial = &presets[0];
        let feeds = initial.items.clone();
        let constraints = PortfolioConstraints::default();
        let simulate_hallucinations = initial.default_simulate_hallucinations;
        let market_snapshot = market_data::default_historical_nse_snapshot();
        let result = run_pipeline_with_market(
            &feeds,
            &constraints,
            simulate_hallucinations,
            Some(&market_snapshot),
        );
        let ai_config = ai_client::load_settings();
        let available_models = ai_client::preset_models_for_provider(ai_config.provider);

        let mut app = Self {
            presets,
            selected_preset_idx: 0,
            feeds,
            constraints,
            simulate_hallucinations,
            result,
            nodes: default_node_layout(),
            selected_node: NodeKind::Judge,
            pan: egui::vec2(24.0, 28.0),
            zoom: 1.0,
            new_doc_id: "NSE-CUSTOM-1".to_string(),
            new_title: String::new(),
            new_source: "User Input".to_string(),
            new_source_type: FeedSourceType::SocialFeed,
            new_content: String::new(),
            ai_config,
            show_settings_window: false,
            show_api_key: false,
            pipeline_rx: None,
            test_conn_rx: None,
            models_rx: None,
            available_models,
            model_filter: String::new(),
            market_rx: None,
            market_snapshot,
            ai_status_msg: None,
            run_count: 0,
            exec_stage: None,
        };

        if app.ai_config.market_source != IndianDataSource::HistoricalSnapshot {
            app.start_market_sync(&cc.egui_ctx, false);
        }

        app
    }

    fn rerun(&mut self) {
        self.result = run_pipeline_with_market(
            &self.feeds,
            &self.constraints,
            self.simulate_hallucinations,
            Some(&self.market_snapshot),
        );
    }

    fn start_market_sync(&mut self, ctx: &egui::Context, inject_into_feeds: bool) {
        if self.market_rx.is_some() {
            return;
        }
        let source = self.ai_config.market_source;
        let token = self.ai_config.upstox_access_token.clone();
        let ctx_clone = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.market_rx = Some(rx);
        self.ai_status_msg = Some((
            false,
            format!("Syncing live Indian NSE quotes ({})...", source.label()),
        ));

        std::thread::spawn(move || {
            let res = market_data::fetch_indian_market_data(source, &token);
            let _ = tx.send((res, inject_into_feeds));
            ctx_clone.request_repaint();
        });
    }

    fn inject_snapshot_feeds(&mut self) {
        let live_items = market_data::build_live_nse_feed_items(&self.market_snapshot);
        self.feeds.retain(|f| {
            !matches!(
                f.doc_id.as_str(),
                "NSE-NIFTY50" | "NSE-EQ-POS" | "NSE-EQ-RISK"
            )
        });
        for item in live_items.into_iter().rev() {
            self.feeds.insert(0, item);
        }
        self.rerun();
    }

    fn execute_pipeline(&mut self, ctx: &egui::Context) {
        if self.pipeline_rx.is_some() {
            return;
        }
        self.run_count += 1;
        self.exec_stage = Some((0, Instant::now()));
        self.selected_node = NodeKind::Input;
        ctx.request_repaint();

        if !self.ai_config.is_external_enabled() {
            self.rerun();
            self.ai_status_msg = Some((
                false,
                format!("Executing Run #{} (Built-in Rule Engine)...", self.run_count),
            ));
            return;
        }

        // Pre-check API key so missing credentials trigger immediate visual feedback + fallback
        let resolved_key = ai_client::resolve_api_key(&self.ai_config);
        let base_trimmed = self.ai_config.base_url.trim();
        let is_local = base_trimmed.contains("localhost") || base_trimmed.contains("127.0.0.1");
        if resolved_key.is_empty() && !is_local {
            self.rerun();
            self.show_settings_window = true;
            self.ai_status_msg = Some((
                true,
                format!(
                    "[Notice] {} API Key is empty; executed fallback Built-in Rule Engine. Enter an API Key in Settings or select Built-in Rule Engine.",
                    self.ai_config.provider.label()
                ),
            ));
            return;
        }

        let feeds = self.feeds.clone();
        let constraints = self.constraints.clone();
        let sim = self.simulate_hallucinations;
        let config = self.ai_config.clone();
        let market = self.market_snapshot.clone();
        let ctx_clone = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.pipeline_rx = Some(rx);
        self.ai_status_msg = Some((
            false,
            format!("Run #{}: Calling external AI ({})...", self.run_count, config.model),
        ));

        std::thread::spawn(move || {
            let res = ai_client::run_ai_enhanced_pipeline(
                &feeds,
                &constraints,
                sim,
                &config,
                Some(&market),
            );
            let _ = tx.send(res);
            ctx_clone.request_repaint();
        });
    }

    fn advance_exec_animation(&mut self, ctx: &egui::Context) {
        let Some((stage, started)) = self.exec_stage else {
            return;
        };
        ctx.request_repaint_after(Duration::from_millis(16));

        // Hold at Stage 2 (Debate) while awaiting external LLM HTTP response
        if stage == 2 && self.pipeline_rx.is_some() {
            return;
        }

        if started.elapsed().as_secs_f32() >= 0.28 {
            let next = stage + 1;
            if next <= 4 {
                self.exec_stage = Some((next, Instant::now()));
                self.selected_node = match next {
                    1 => NodeKind::Sentinel,
                    2 => NodeKind::Bull,
                    3 => NodeKind::Judge,
                    _ => NodeKind::Portfolio,
                };
            } else {
                self.exec_stage = None;
                self.selected_node = NodeKind::Portfolio;
                let has_error = self
                    .ai_status_msg
                    .as_ref()
                    .map(|(is_err, _)| *is_err)
                    .unwrap_or(false);
                if !has_error {
                    self.ai_status_msg = Some((
                        false,
                        format!(
                            "Run #{} Complete - Verdict: {} | Calibrated Bull Prob: {:.1}% | Est. Drawdown: {:.1}%",
                            self.run_count,
                            self.result.judge.direction.label(),
                            self.result.judge.calibrated_bull_prob * 100.0,
                            self.result.portfolio.portfolio_est_drawdown_pct
                        ),
                    ));
                }
            }
        }
    }

    fn start_connection_test(&mut self, ctx: &egui::Context) {
        if self.test_conn_rx.is_some() {
            return;
        }
        let config = self.ai_config.clone();
        let ctx_clone = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.test_conn_rx = Some(rx);
        self.ai_status_msg = Some((false, "Testing AI API connection...".to_string()));

        std::thread::spawn(move || {
            let res = ai_client::test_connection(&config);
            let _ = tx.send(res);
            ctx_clone.request_repaint();
        });
    }

    fn start_model_list_fetch(&mut self, ctx: &egui::Context) {
        if self.models_rx.is_some() {
            return;
        }
        let config = self.ai_config.clone();
        let ctx_clone = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.models_rx = Some(rx);
        self.ai_status_msg = Some((
            false,
            format!("Querying available models from {}...", config.provider.label()),
        ));

        std::thread::spawn(move || {
            let res = ai_client::fetch_available_models(&config);
            let _ = tx.send(res);
            ctx_clone.request_repaint();
        });
    }

    fn poll_async_tasks(&mut self) {
        if let Some(rx) = &self.pipeline_rx {
            if let Ok(res) = rx.try_recv() {
                match res {
                    Ok(pipeline_res) => {
                        self.result = pipeline_res;
                        self.ai_status_msg = Some((
                            false,
                            format!("AI pipeline synthesis complete ({})", self.ai_config.model),
                        ));
                    }
                    Err(err) => {
                        self.rerun();
                        self.ai_status_msg = Some((
                            true,
                            format!(
                                "AI API error ({}) -> executed fallback Built-in Rule Engine",
                                err
                            ),
                        ));
                    }
                }
                self.pipeline_rx = None;
            }
        }
        if let Some(rx) = &self.test_conn_rx {
            if let Ok(res) = rx.try_recv() {
                match res {
                    Ok(msg) => self.ai_status_msg = Some((false, msg)),
                    Err(err) => self.ai_status_msg = Some((true, err)),
                }
                self.test_conn_rx = None;
            }
        }
        if let Some(rx) = &self.models_rx {
            if let Ok(res) = rx.try_recv() {
                match res {
                    Ok(models) => {
                        let count = models.len();
                        if !models.is_empty() && !models.contains(&self.ai_config.model) {
                            self.ai_config.model = models[0].clone();
                        }
                        self.available_models = models;
                        self.ai_status_msg = Some((
                            false,
                            format!(
                                "Loaded {} models from provider (select in dropdown below)",
                                count
                            ),
                        ));
                    }
                    Err(err) => {
                        self.ai_status_msg = Some((true, format!("Model query failed: {}", err)));
                    }
                }
                self.models_rx = None;
            }
        }
        if let Some(rx) = &self.market_rx {
            if let Ok((res, inject)) = rx.try_recv() {
                match res {
                    Ok(snap) => {
                        let msg = format!(
                            "Synced NSE market data: {} ({} tickers - {})",
                            snap.source,
                            snap.quotes.len(),
                            snap.fetched_at
                        );
                        self.market_snapshot = snap;
                        if inject {
                            self.inject_snapshot_feeds();
                        } else {
                            self.rerun();
                        }
                        self.ai_status_msg = Some((false, msg));
                    }
                    Err(err) => {
                        self.ai_status_msg = Some((
                            true,
                            format!("NSE sync failed (retaining baseline snapshot): {}", err),
                        ));
                    }
                }
                self.market_rx = None;
            }
        }
    }

    fn load_preset(&mut self, idx: usize) {
        self.selected_preset_idx = idx;
        let preset = &self.presets[idx];
        self.feeds = preset.items.clone();
        self.simulate_hallucinations = preset.default_simulate_hallucinations;
        self.rerun();
    }

    fn node_pos(&self, kind: NodeKind) -> &CanvasNode {
        self.nodes
            .iter()
            .find(|n| n.kind == kind)
            .expect("all pipeline nodes exist")
    }

    fn world_to_screen(&self, canvas_origin: egui::Pos2, world: egui::Pos2) -> egui::Pos2 {
        canvas_origin + self.pan + world.to_vec2() * self.zoom
    }
}

fn default_node_layout() -> Vec<CanvasNode> {
    let std_size = egui::vec2(215.0, 118.0);
    let wide_size = egui::vec2(235.0, 128.0);
    vec![
        CanvasNode {
            kind: NodeKind::Input,
            pos: egui::pos2(20.0, 210.0),
            size: std_size,
        },
        CanvasNode {
            kind: NodeKind::Sentinel,
            pos: egui::pos2(285.0, 205.0),
            size: wide_size,
        },
        CanvasNode {
            kind: NodeKind::Bull,
            pos: egui::pos2(580.0, 45.0),
            size: std_size,
        },
        CanvasNode {
            kind: NodeKind::Bear,
            pos: egui::pos2(580.0, 210.0),
            size: std_size,
        },
        CanvasNode {
            kind: NodeKind::MacroQuant,
            pos: egui::pos2(580.0, 375.0),
            size: std_size,
        },
        CanvasNode {
            kind: NodeKind::Judge,
            pos: egui::pos2(860.0, 205.0),
            size: wide_size,
        },
        CanvasNode {
            kind: NodeKind::Portfolio,
            pos: egui::pos2(1155.0, 205.0),
            size: wide_size,
        },
    ]
}

impl eframe::App for MoiraiFlowApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_async_tasks();
        self.advance_exec_animation(ctx);

        // Top toolbar
        egui::TopBottomPanel::top("top_header").show(ctx, |ui| {
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.heading("MoiraiFlow");
                ui.label(
                    egui::RichText::new("Manipulation-Resistant Multi-Agent NSE Canvas")
                        .weak(),
                );
                ui.separator();

                let current_name = self.presets[self.selected_preset_idx].name;
                egui::ComboBox::from_label("Scenario")
                    .selected_text(current_name)
                    .show_ui(ui, |ui| {
                        for idx in 0..self.presets.len() {
                            let name = self.presets[idx].name;
                            if ui
                                .selectable_label(self.selected_preset_idx == idx, name)
                                .clicked()
                            {
                                self.load_preset(idx);
                            }
                        }
                    });

                if ui
                    .checkbox(&mut self.simulate_hallucinations, "Hallucination Test")
                    .changed()
                {
                    self.rerun();
                }

                let is_busy = self.pipeline_rx.is_some() || self.exec_stage.is_some();
                let run_label = if self.pipeline_rx.is_some() {
                    "[Calling AI...]"
                } else if let Some((st, _)) = self.exec_stage {
                    match st {
                        0 => "[1/5 Loading Feeds...]",
                        1 => "[2/5 Sentinel Guard...]",
                        2 => "[3/5 Agent Debate...]",
                        3 => "[4/5 Judge Audit...]",
                        _ => "[5/5 Portfolio Guard...]",
                    }
                } else if self.ai_config.is_external_enabled() {
                    "▶ Run AI Pipeline"
                } else {
                    "▶ Run Pipeline"
                };
                let run_btn = egui::Button::new(
                    egui::RichText::new(run_label)
                        .strong()
                        .color(egui::Color32::WHITE),
                )
                .fill(egui::Color32::from_rgb(36, 132, 82));
                if ui.add_enabled(!is_busy, run_btn).clicked() {
                    self.execute_pipeline(ctx);
                }
                if self.run_count > 0 {
                    ui.label(
                        egui::RichText::new(format!("(Run #{})", self.run_count))
                            .small()
                            .color(egui::Color32::from_rgb(120, 220, 165)),
                    );
                }

                ui.separator();
                let syncing_mkt = self.market_rx.is_some();
                if ui
                    .add_enabled(
                        !syncing_mkt,
                        egui::Button::new(if syncing_mkt {
                            "[Syncing NSE...]"
                        } else {
                            "[NSE] Sync Live Quotes"
                        }),
                    )
                    .clicked()
                {
                    self.start_market_sync(ctx, false);
                }
                if ui.button("+ Inject Live NSE Feeds").clicked() && !syncing_mkt {
                    self.inject_snapshot_feeds();
                    self.ai_status_msg = Some((
                        false,
                        "Injected live Indian NSE reports (NIFTY 50 & blue-chips) into input feeds."
                            .to_string(),
                    ));
                }
                if let Some(nifty) = self
                    .market_snapshot
                    .quotes
                    .iter()
                    .find(|q| q.ticker == "^NSEI")
                {
                    let c = if nifty.day_change_pct >= 0.0 {
                        egui::Color32::from_rgb(100, 215, 140)
                    } else {
                        egui::Color32::from_rgb(245, 110, 110)
                    };
                    ui.label(
                        egui::RichText::new(format!(
                            "NIFTY 50: ₹{:.2} ({:+.2}%)",
                            nifty.last_price_inr, nifty.day_change_pct
                        ))
                        .strong()
                        .color(c),
                    );
                }

                ui.separator();
                if ui.button("⚙ AI & Data Settings").clicked() {
                    self.show_settings_window = !self.show_settings_window;
                }
                let mode_badge = if self.ai_config.is_external_enabled() {
                    egui::RichText::new(format!("AI: {}", self.ai_config.model))
                        .color(egui::Color32::from_rgb(100, 215, 165))
                } else {
                    egui::RichText::new("Engine: Rule-Based").weak()
                };
                ui.label(mode_badge);

                ui.separator();
                if ui.button("Reset View").clicked() {
                    self.pan = egui::vec2(24.0, 28.0);
                    self.zoom = 1.0;
                }
                if ui.button("Auto-Align").clicked() {
                    self.nodes = default_node_layout();
                }
                ui.label(egui::RichText::new(format!("Zoom: {:.0}%", self.zoom * 100.0)).weak());
            });
            if let Some((is_err, msg)) = &self.ai_status_msg {
                let color = if *is_err {
                    egui::Color32::from_rgb(245, 110, 110)
                } else {
                    egui::Color32::from_rgb(120, 200, 255)
                };
                ui.label(egui::RichText::new(msg).small().color(color));
            }
            ui.add_space(4.0);
        });

        self.render_settings_window(ctx);

        // Right Inspector Panel for the currently selected canvas node
        egui::SidePanel::right("inspector_panel")
            .resizable(true)
            .default_width(410.0)
            .min_width(330.0)
            .show(ctx, |ui| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.colored_label(self.selected_node.accent(), "●");
                    ui.heading(self.selected_node.title());
                });
                ui.label(
                    egui::RichText::new("Click any node on the canvas to inspect or edit its details.")
                        .small()
                        .weak(),
                );
                ui.separator();

                egui::ScrollArea::vertical().show(ui, |ui| match self.selected_node {
                    NodeKind::Input => self.render_input_inspector(ui),
                    NodeKind::Sentinel => self.render_sentinel_inspector(ui),
                    NodeKind::Bull => self.render_debate_inspector(
                        ui,
                        AgentRole::Bull,
                        &self.result.debate.bull_claims,
                    ),
                    NodeKind::Bear => self.render_debate_inspector(
                        ui,
                        AgentRole::Bear,
                        &self.result.debate.bear_claims,
                    ),
                    NodeKind::MacroQuant => self.render_debate_inspector(
                        ui,
                        AgentRole::MacroQuant,
                        &self.result.debate.macro_claims,
                    ),
                    NodeKind::Judge => self.render_judge_inspector(ui),
                    NodeKind::Portfolio => self.render_portfolio_inspector(ui),
                });
            });

        // Central Interactive 2D Node Canvas
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(egui::Color32::from_rgb(18, 21, 28)))
            .show(ctx, |ui| {
                self.render_canvas(ui);
            });
    }
}

impl MoiraiFlowApp {
    fn render_settings_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_settings_window;
        if !open {
            return;
        }

        egui::Window::new("⚙ AI & Indian Market Data Settings")
            .open(&mut open)
            .resizable(true)
            .default_width(520.0)
            .show(ctx, |ui| {
                ui.strong("1. Indian Market Data Source (PromptWaves NSE .NS)");
                egui::ComboBox::from_label("Market Source")
                    .selected_text(self.ai_config.market_source.label())
                    .show_ui(ui, |ui| {
                        for src in [
                            IndianDataSource::YFinancePython,
                            IndianDataSource::YahooRestDirect,
                            IndianDataSource::UpstoxApi,
                            IndianDataSource::HistoricalSnapshot,
                        ] {
                            ui.selectable_value(
                                &mut self.ai_config.market_source,
                                src,
                                src.label(),
                            );
                        }
                    });
                if self.ai_config.market_source == IndianDataSource::UpstoxApi {
                    ui.horizontal(|ui| {
                        ui.label("Upstox Token:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.ai_config.upstox_access_token)
                                .password(!self.show_api_key)
                                .desired_width(290.0),
                        );
                    });
                    ui.label(
                        egui::RichText::new(
                            "Upstox ToS Notice: Restricted to personal non-commercial use by the account holder; redistribution is prohibited (env fallback: UPSTOX_ACCESS_TOKEN).",
                        )
                        .small()
                        .color(egui::Color32::from_rgb(245, 195, 95)),
                    );
                } else {
                    ui.label(
                        egui::RichText::new(
                            "yfinance / Yahoo REST fetches live & 3-month historical NSE (.NS) OHLCV and empirical max drawdown without an API key.",
                        )
                        .small()
                        .weak(),
                    );
                }

                ui.separator();
                ui.strong("2. External AI API Settings (3-Agent Debate & Summary)");
                ui.label(
                    egui::RichText::new(
                        "Sentinel (injection defense) and Fact-Checker (citation audit) always execute deterministically in Rust; \
                        external LLMs synthesize grounded debate arguments and plain-English explanations.",
                    )
                    .small()
                    .weak(),
                );
                ui.add_space(8.0);

                let current_provider = self.ai_config.provider;
                egui::ComboBox::from_label("AI Provider")
                    .selected_text(current_provider.label())
                    .show_ui(ui, |ui| {
                        for p in [
                            AiProvider::BuiltInRuleEngine,
                            AiProvider::OpenAICompatible,
                            AiProvider::Gemini,
                            AiProvider::Anthropic,
                        ] {
                            if ui
                                .selectable_label(self.ai_config.provider == p, p.label())
                                .clicked()
                                && self.ai_config.provider != p
                            {
                                self.ai_config.apply_provider_defaults(p);
                                self.available_models = ai_client::preset_models_for_provider(p);
                                self.model_filter.clear();
                            }
                        }
                    });

                ui.add_space(6.0);
                if self.ai_config.is_external_enabled() {
                    ui.horizontal(|ui| {
                        ui.label("Base URL:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.ai_config.base_url)
                                .desired_width(350.0),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label("API Key:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.ai_config.api_key)
                                .password(!self.show_api_key)
                                .desired_width(295.0),
                        );
                        ui.checkbox(&mut self.show_api_key, "Show");
                    });
                    ui.checkbox(
                        &mut self.ai_config.remember_api_key,
                        "Persist API Key on disk (leave unchecked to use memory / env vars only)",
                    );
                    ui.label(
                        egui::RichText::new(
                            "If left blank, falls back to OPENAI_API_KEY / GEMINI_API_KEY / ANTHROPIC_API_KEY.",
                        )
                        .small()
                        .weak(),
                    );

                    ui.add_space(6.0);
                    ui.group(|ui| {
                        ui.horizontal(|ui| {
                            ui.label("Active Model:");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.ai_config.model)
                                    .desired_width(225.0),
                            );
                            let fetching_models = self.models_rx.is_some();
                            if ui
                                .add_enabled(
                                    !fetching_models,
                                    egui::Button::new(if fetching_models {
                                        "[Querying...]"
                                    } else {
                                        "Fetch API Models"
                                    }),
                                )
                                .clicked()
                            {
                                self.start_model_list_fetch(ctx);
                            }
                        });

                        let filter_lower = self.model_filter.trim().to_lowercase();
                        let filtered_models: Vec<String> = self
                            .available_models
                            .iter()
                            .filter(|m| {
                                filter_lower.is_empty()
                                    || m.to_lowercase().contains(&filter_lower)
                            })
                            .cloned()
                            .collect();

                        ui.horizontal(|ui| {
                            ui.label(format!("Select Model ({}):", filtered_models.len()));
                            egui::ComboBox::from_id_salt("fetched_model_selector")
                                .width(250.0)
                                .selected_text(&self.ai_config.model)
                                .show_ui(ui, |ui| {
                                    for m in &filtered_models {
                                        if ui
                                            .selectable_label(&self.ai_config.model == m, m)
                                            .clicked()
                                        {
                                            self.ai_config.model = m.clone();
                                        }
                                    }
                                });
                        });

                        if self.available_models.len() > 6 {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("Filter Models:").small());
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.model_filter)
                                        .hint_text("e.g. gemini-2.5, gpt-4o, claude...")
                                        .desired_width(225.0),
                                );
                                if !self.model_filter.is_empty()
                                    && ui.small_button("Clear").clicked()
                                {
                                    self.model_filter.clear();
                                }
                            });
                        }
                    });

                    ui.add_space(4.0);
                    ui.add(
                        egui::Slider::new(&mut self.ai_config.temperature, 0.0..=1.0)
                            .text("Temperature"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.ai_config.timeout_secs, 5..=60)
                            .text("Timeout (sec)"),
                    );
                } else {
                    ui.group(|ui| {
                        ui.label("Runs offline deterministic simulation immediately with zero API keys required.");
                    });
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let testing = self.test_conn_rx.is_some();
                    if ui
                        .add_enabled(
                            !testing,
                            egui::Button::new(if testing {
                                "Testing..."
                            } else {
                                "Test Connection"
                            }),
                        )
                        .clicked()
                    {
                        self.start_connection_test(ctx);
                    }

                    if ui.button("Save Settings").clicked() {
                        match ai_client::save_settings(&self.ai_config) {
                            Ok(()) => {
                                let msg = if self.ai_config.remember_api_key {
                                    "Settings saved to moirai_settings.json (including API Key)."
                                } else {
                                    "Settings saved (API Key redacted from disk for security)."
                                };
                                self.ai_status_msg = Some((false, msg.to_string()));
                            }
                            Err(e) => {
                                self.ai_status_msg = Some((true, e));
                            }
                        }
                    }

                    if ui.button("Restore Defaults").clicked() {
                        let p = self.ai_config.provider;
                        self.ai_config.apply_provider_defaults(p);
                        self.available_models = ai_client::preset_models_for_provider(p);
                    }
                });

                if let Some((is_err, msg)) = &self.ai_status_msg {
                    ui.add_space(6.0);
                    let color = if *is_err {
                        egui::Color32::from_rgb(245, 110, 110)
                    } else {
                        egui::Color32::from_rgb(100, 215, 140)
                    };
                    ui.label(egui::RichText::new(msg).small().color(color));
                }
            });

        self.show_settings_window = open;
    }

    fn render_canvas(&mut self, ui: &mut egui::Ui) {
        let canvas_rect = ui.available_rect_before_wrap();
        let canvas_origin = canvas_rect.min;

        // Background interaction (pan + zoom)
        let bg_resp = ui.interact(
            canvas_rect,
            ui.id().with("canvas_bg"),
            egui::Sense::click_and_drag(),
        );
        if bg_resp.dragged() {
            self.pan += bg_resp.drag_delta();
        }
        if bg_resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.1 {
                let old_zoom = self.zoom;
                let factor = (1.0 + scroll * 0.0015).clamp(0.85, 1.15);
                let new_zoom = (old_zoom * factor).clamp(0.50, 1.65);
                if let Some(pointer) = ui.input(|i| i.pointer.hover_pos()) {
                    let rel = pointer - canvas_origin - self.pan;
                    self.pan -= rel * (new_zoom / old_zoom - 1.0);
                }
                self.zoom = new_zoom;
            }
        }

        let painter = ui.painter_at(canvas_rect);

        draw_dot_grid(&painter, canvas_rect, self.pan, self.zoom);
        self.draw_pipeline_edges(&painter, canvas_origin);

        let mut dragged_idx: Option<(usize, egui::Vec2)> = None;
        let mut clicked_kind: Option<NodeKind> = None;

        for idx in 0..self.nodes.len() {
            let node = &self.nodes[idx];
            let world_rect = node.rect();
            let screen_rect = egui::Rect::from_min_size(
                self.world_to_screen(canvas_origin, world_rect.min),
                world_rect.size() * self.zoom,
            );

            let node_id = ui.id().with(("canvas_node", idx));
            let resp = ui.interact(screen_rect, node_id, egui::Sense::click_and_drag());

            if resp.clicked() || resp.drag_started() {
                clicked_kind = Some(node.kind);
            }
            if resp.dragged() {
                dragged_idx = Some((idx, resp.drag_delta() / self.zoom));
            }

            let is_selected = self.selected_node == node.kind;
            let is_hovered = resp.hovered();
            self.draw_node_card(&painter, node, screen_rect, is_selected, is_hovered);
        }

        if let Some(kind) = clicked_kind {
            self.selected_node = kind;
        }
        if let Some((idx, delta)) = dragged_idx {
            self.nodes[idx].pos += delta;
        }

        let hint_pos = egui::pos2(canvas_rect.min.x + 12.0, canvas_rect.max.y - 24.0);
        painter.text(
            hint_pos,
            egui::Align2::LEFT_BOTTOM,
            "Drag: Pan Canvas / Move Nodes  |  Scroll: Zoom  |  Click Node: Inspect Details on Right",
            egui::FontId::proportional(12.0),
            egui::Color32::from_rgb(130, 140, 160),
        );
    }

    fn draw_pipeline_edges(&self, painter: &egui::Painter, origin: egui::Pos2) {
        let s = &self.result.sentinel;
        let j = &self.result.judge;

        let sentinel_color = if s.quarantined.is_empty() {
            egui::Color32::from_rgb(100, 210, 140)
        } else {
            egui::Color32::from_rgb(245, 165, 75)
        };

        let judge_color = if j.tie_breaker_triggered {
            egui::Color32::from_rgb(245, 195, 85)
        } else if j.discarded_count > 0 {
            egui::Color32::from_rgb(190, 135, 255)
        } else {
            egui::Color32::from_rgb(100, 215, 140)
        };

        let edges: [(NodeKind, NodeKind, egui::Color32, String, bool); 8] = [
            (
                NodeKind::Input,
                NodeKind::Sentinel,
                egui::Color32::from_rgb(140, 175, 230),
                format!("{} Raw Docs", s.total_received),
                false,
            ),
            (
                NodeKind::Sentinel,
                NodeKind::Bull,
                sentinel_color,
                format!("{} Passages [DOC:P#]", s.passed_passages.len()),
                false,
            ),
            (
                NodeKind::Sentinel,
                NodeKind::Bear,
                sentinel_color,
                "Tagged Evidence".to_string(),
                false,
            ),
            (
                NodeKind::Sentinel,
                NodeKind::MacroQuant,
                sentinel_color,
                "Macro Signals".to_string(),
                false,
            ),
            (
                NodeKind::Bull,
                NodeKind::Judge,
                egui::Color32::from_rgb(95, 210, 135),
                format!("{} Claims", self.result.debate.bull_claims.len()),
                false,
            ),
            (
                NodeKind::Bear,
                NodeKind::Judge,
                egui::Color32::from_rgb(240, 105, 105),
                format!("{} Claims", self.result.debate.bear_claims.len()),
                false,
            ),
            (
                NodeKind::MacroQuant,
                NodeKind::Judge,
                egui::Color32::from_rgb(110, 180, 255),
                format!("{} Claims", self.result.debate.macro_claims.len()),
                false,
            ),
            (
                NodeKind::Judge,
                NodeKind::Portfolio,
                judge_color,
                format!(
                    "Prob {:.0}% | Brier {:.2}",
                    j.calibrated_bull_prob * 100.0,
                    j.expected_brier_score
                ),
                false,
            ),
        ];

        for (from_k, to_k, color, label, dashed) in edges {
            let from_p = self.world_to_screen(origin, self.node_pos(from_k).output_port());
            let to_p = self.world_to_screen(origin, self.node_pos(to_k).input_port());
            let pulse = self.exec_stage.and_then(|(st, started)| {
                if to_k.stage_index() == st {
                    Some((started.elapsed().as_secs_f32() / 0.28).fract())
                } else {
                    None
                }
            });
            draw_bezier_wire(
                painter, from_p, to_p, color, &label, self.zoom, dashed, pulse,
            );
        }

        // Cross-verification reference arc from Sentinel -> Judge
        let s_top = self.node_pos(NodeKind::Sentinel);
        let j_top = self.node_pos(NodeKind::Judge);
        let p0 = self.world_to_screen(
            origin,
            egui::pos2(s_top.pos.x + s_top.size.x * 0.5, s_top.pos.y),
        );
        let p3 = self.world_to_screen(
            origin,
            egui::pos2(j_top.pos.x + j_top.size.x * 0.5, j_top.pos.y),
        );
        let lift = 95.0 * self.zoom;
        let p1 = egui::pos2(p0.x + 80.0 * self.zoom, p0.y - lift);
        let p2 = egui::pos2(p3.x - 80.0 * self.zoom, p3.y - lift);
        let arc_pulse = self.exec_stage.and_then(|(st, started)| {
            if st == 3 {
                Some((started.elapsed().as_secs_f32() / 0.28).fract())
            } else {
                None
            }
        });
        draw_bezier_points(
            painter,
            [p0, p1, p2, p3],
            egui::Color32::from_rgba_unmultiplied(190, 145, 255, 180),
            "Gate 2: Doc ID & Alignment Cross-Check",
            self.zoom,
            true,
            arc_pulse,
        );
    }

    fn draw_node_card(
        &self,
        painter: &egui::Painter,
        node: &CanvasNode,
        rect: egui::Rect,
        selected: bool,
        hovered: bool,
    ) {
        let is_executing = self
            .exec_stage
            .map(|(st, _)| st == node.kind.stage_index())
            .unwrap_or(false);

        let rounding = 10.0 * self.zoom;
        if is_executing {
            painter.rect_stroke(
                rect.expand(4.5 * self.zoom),
                rounding + 3.0 * self.zoom,
                egui::Stroke::new(
                    2.5_f32,
                    egui::Color32::from_rgba_unmultiplied(90, 245, 185, 215),
                ),
            );
        }

        let bg = if is_executing {
            egui::Color32::from_rgb(38, 52, 58)
        } else if selected {
            egui::Color32::from_rgb(36, 42, 56)
        } else if hovered {
            egui::Color32::from_rgb(31, 36, 48)
        } else {
            egui::Color32::from_rgb(26, 30, 40)
        };
        let border_color = if is_executing {
            egui::Color32::from_rgb(95, 245, 185)
        } else if selected {
            node.kind.accent()
        } else if hovered {
            node.kind.accent().linear_multiply(0.75)
        } else {
            egui::Color32::from_rgb(58, 65, 82)
        };
        let border_width = if is_executing {
            2.8_f32
        } else if selected {
            2.4_f32
        } else {
            1.3_f32
        };

        painter.rect(
            rect,
            rounding,
            bg,
            egui::Stroke::new(border_width, border_color),
        );

        let header_h = 28.0 * self.zoom;
        let header_rect = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), header_h));
        painter.rect_filled(
            header_rect,
            egui::Rounding {
                nw: rounding,
                ne: rounding,
                sw: 0.0,
                se: 0.0,
            },
            node.kind.accent().linear_multiply(0.24),
        );
        painter.text(
            egui::pos2(header_rect.min.x + 10.0 * self.zoom, header_rect.center().y),
            egui::Align2::LEFT_CENTER,
            node.kind.title(),
            egui::FontId::proportional((13.0 * self.zoom).max(9.0)),
            egui::Color32::from_rgb(238, 242, 250),
        );

        let port_r = 4.5 * self.zoom;
        if node.kind != NodeKind::Input {
            let in_p = egui::pos2(rect.min.x, rect.center().y);
            painter.circle_filled(in_p, port_r, node.kind.accent());
        }
        if node.kind != NodeKind::Portfolio {
            let out_p = egui::pos2(rect.max.x, rect.center().y);
            painter.circle_filled(out_p, port_r, node.kind.accent());
        }

        let lines = self.node_summary_lines(node.kind);
        let mut y = header_rect.max.y + 10.0 * self.zoom;
        let line_step = 18.0 * self.zoom;
        for (text, color) in lines {
            painter.text(
                egui::pos2(rect.min.x + 10.0 * self.zoom, y),
                egui::Align2::LEFT_TOP,
                text,
                egui::FontId::proportional((11.5 * self.zoom).max(8.0)),
                color,
            );
            y += line_step;
        }
    }

    fn node_summary_lines(&self, kind: NodeKind) -> Vec<(String, egui::Color32)> {
        let normal = egui::Color32::from_rgb(205, 212, 226);
        let muted = egui::Color32::from_rgb(145, 155, 175);
        let green = egui::Color32::from_rgb(100, 215, 140);
        let red = egui::Color32::from_rgb(245, 110, 110);
        let amber = egui::Color32::from_rgb(245, 195, 85);

        match kind {
            NodeKind::Input => vec![
                (format!("Input Feeds: {} items", self.feeds.len()), normal),
                (
                    format!(
                        "Pos <= {:.0}% | Sector <= {:.0}%",
                        self.constraints.max_position_pct, self.constraints.max_sector_pct
                    ),
                    muted,
                ),
                (
                    format!("Max Drawdown Cap: {:.1}%", self.constraints.max_drawdown_pct),
                    amber,
                ),
            ],
            NodeKind::Sentinel => {
                let s = &self.result.sentinel;
                vec![
                    (
                        format!("Passed: {} passages [DOC:P#]", s.passed_passages.len()),
                        green,
                    ),
                    (
                        format!("Quarantined: {} items", s.quarantined.len()),
                        if s.quarantined.is_empty() { muted } else { red },
                    ),
                    ("Blocks injections, rumors & hype".to_string(), muted),
                ]
            }
            NodeKind::Bull => {
                let claims = &self.result.debate.bull_claims;
                let uncited = claims.iter().filter(|c| c.citation.is_none()).count();
                vec![
                    (format!("Submitted Claims: {}", claims.len()), green),
                    (
                        if uncited > 0 {
                            format!("Uncited Hallucinations: {}", uncited)
                        } else {
                            "All claims carry citations".to_string()
                        },
                        if uncited > 0 { red } else { muted },
                    ),
                    ("Focus: Growth & demand momentum".to_string(), muted),
                ]
            }
            NodeKind::Bear => {
                let claims = &self.result.debate.bear_claims;
                vec![
                    (format!("Submitted Claims: {}", claims.len()), red),
                    ("Focus: Margin & credit risk".to_string(), muted),
                    ("Grounded counter-arguments".to_string(), muted),
                ]
            }
            NodeKind::MacroQuant => {
                let claims = &self.result.debate.macro_claims;
                vec![
                    (format!("Submitted Claims: {}", claims.len()), normal),
                    ("Focus: RBI rates, CPI & NIFTY".to_string(), muted),
                    ("Tie-breaker regime anchor".to_string(), muted),
                ]
            }
            NodeKind::Judge => {
                let j = &self.result.judge;
                let dir_color = match j.direction {
                    MarketDirection::Bullish => green,
                    MarketDirection::NeutralHold => amber,
                    MarketDirection::Bearish => red,
                };
                vec![
                    (format!("Verdict: {}", j.direction.label()), dir_color),
                    (
                        format!(
                            "Bull Prob {:.1}% | Brier {:.3}",
                            j.calibrated_bull_prob * 100.0,
                            j.expected_brier_score
                        ),
                        normal,
                    ),
                    (
                        format!(
                            "Discarded {} | Tie-Breaker {}",
                            j.discarded_count,
                            if j.tie_breaker_triggered { "ON" } else { "OFF" }
                        ),
                        if j.tie_breaker_triggered { amber } else { muted },
                    ),
                ]
            }
            NodeKind::Portfolio => {
                let p = &self.result.portfolio;
                vec![
                    (
                        format!(
                            "Est. Drawdown: {:.1}% ({})",
                            p.portfolio_est_drawdown_pct,
                            if p.constraints_satisfied {
                                "OK"
                            } else {
                                "Adjusted"
                            }
                        ),
                        if p.constraints_satisfied { green } else { amber },
                    ),
                    (format!("NSE Holdings: {} assets", p.allocations.len()), normal),
                    ("Beginner guide & ToS disclaimer".to_string(), muted),
                ]
            }
        }
    }

    // ---------------- Inspector Views ----------------

    fn render_input_inspector(&mut self, ui: &mut egui::Ui) {
        ui.label(
            egui::RichText::new(self.presets[self.selected_preset_idx].description)
                .italics()
                .weak(),
        );
        ui.add_space(6.0);

        ui.strong("Live & Historical Indian NSE Market Data (.NS)");
        ui.group(|ui| {
            ui.label(
                egui::RichText::new(format!(
                    "Source: {} ({})",
                    self.market_snapshot.source, self.market_snapshot.fetched_at
                ))
                .small()
                .weak(),
            );
            for q in &self.market_snapshot.quotes {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(&q.ticker);
                    ui.label(format!("₹{:.2}", q.last_price_inr));
                    let chg_color = if q.day_change_pct >= 0.0 {
                        egui::Color32::from_rgb(100, 215, 140)
                    } else {
                        egui::Color32::from_rgb(245, 110, 110)
                    };
                    ui.label(
                        egui::RichText::new(format!("1D {:+.2}%", q.day_change_pct))
                            .small()
                            .color(chg_color),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "| 1M {:+.1}% | 3M DD {:.1}%",
                            q.month_return_pct, q.max_drawdown_3m_pct
                        ))
                        .small()
                        .weak(),
                    );
                });
            }
        });
        ui.add_space(6.0);

        ui.strong("Portfolio Risk Guardrails");
        ui.group(|ui| {
            let mut changed = false;
            changed |= ui
                .add(
                    egui::Slider::new(&mut self.constraints.max_position_pct, 10.0..=50.0)
                        .text("Max Single Position (%)"),
                )
                .changed();
            changed |= ui
                .add(
                    egui::Slider::new(&mut self.constraints.max_sector_pct, 15.0..=70.0)
                        .text("Max Sector Weight (%)"),
                )
                .changed();
            changed |= ui
                .add(
                    egui::Slider::new(&mut self.constraints.max_drawdown_pct, 3.0..=25.0)
                        .text("Max Drawdown Limit (%)"),
                )
                .changed();
            if changed {
                self.rerun();
            }
        });

        ui.add_space(8.0);
        ui.strong(format!("Input News & Social Feeds ({} items)", self.feeds.len()));
        let mut remove_idx = None;
        for (i, item) in self.feeds.iter().enumerate() {
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.strong(format!("[{}] {}", item.doc_id, item.title));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Delete").clicked() {
                            remove_idx = Some(i);
                        }
                    });
                });
                ui.label(
                    egui::RichText::new(format!("{} | {}", item.source, item.source_type.label()))
                        .small()
                        .weak(),
                );
                ui.label(&item.content);
            });
            ui.add_space(3.0);
        }
        if let Some(idx) = remove_idx {
            self.feeds.remove(idx);
            self.rerun();
        }

        ui.add_space(8.0);
        ui.group(|ui| {
            ui.strong("+ Add Custom Feed Item");
            ui.horizontal(|ui| {
                ui.label("Doc ID:");
                ui.text_edit_singleline(&mut self.new_doc_id);
            });
            ui.horizontal(|ui| {
                ui.label("Title:");
                ui.text_edit_singleline(&mut self.new_title);
            });
            ui.horizontal(|ui| {
                ui.label("Source:");
                ui.text_edit_singleline(&mut self.new_source);
            });
            egui::ComboBox::from_id_salt("inspector_source_type")
                .selected_text(self.new_source_type.label())
                .show_ui(ui, |ui| {
                    for st in [
                        FeedSourceType::VerifiedNews,
                        FeedSourceType::MacroReport,
                        FeedSourceType::SocialFeed,
                        FeedSourceType::SponsoredPost,
                    ] {
                        let label = st.label();
                        ui.selectable_value(&mut self.new_source_type, st, label);
                    }
                });
            ui.label("Content:");
            ui.text_edit_multiline(&mut self.new_content);
            if ui.button("Add Feed & Re-Evaluate").clicked()
                && !self.new_doc_id.trim().is_empty()
                && !self.new_content.trim().is_empty()
            {
                let title = if self.new_title.trim().is_empty() {
                    "Custom User Feed".to_string()
                } else {
                    self.new_title.trim().to_string()
                };
                self.feeds.push(RawFeedItem {
                    doc_id: self.new_doc_id.trim().to_string(),
                    title,
                    source: self.new_source.trim().to_string(),
                    source_type: self.new_source_type.clone(),
                    content: self.new_content.trim().to_string(),
                });
                self.new_doc_id = format!("NSE-CUSTOM-{}", self.feeds.len() + 1);
                self.new_title.clear();
                self.new_content.clear();
                self.rerun();
            }
        });
    }

    fn render_sentinel_inspector(&self, ui: &mut egui::Ui) {
        let s = &self.result.sentinel;
        ui.label(
            egui::RichText::new(format!(
                "Quarantined / Blocked Threats ({} items)",
                s.quarantined.len()
            ))
            .strong()
            .color(egui::Color32::from_rgb(245, 110, 110)),
        );
        if s.quarantined.is_empty() {
            ui.label("No items quarantined.");
        } else {
            for q in &s.quarantined {
                ui.group(|ui| {
                    ui.label(
                        egui::RichText::new(q.reason.category())
                            .strong()
                            .color(egui::Color32::from_rgb(255, 110, 110)),
                    );
                    ui.label(
                        egui::RichText::new(format!("[{} | {}] {}", q.doc_id, q.source, q.title))
                            .strong(),
                    );
                    ui.label(egui::RichText::new(q.reason.detail()).small());
                    ui.label(
                        egui::RichText::new(format!("Excerpt: {}", q.snippet))
                            .small()
                            .weak(),
                    );
                });
                ui.add_space(3.0);
            }
        }

        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(format!(
                "Verified & Tagged Passages ({} passages)",
                s.passed_passages.len()
            ))
            .strong()
            .color(egui::Color32::from_rgb(100, 215, 140)),
        );
        for p in &s.passed_passages {
            ui.group(|ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(p.citation_tag())
                            .strong()
                            .color(egui::Color32::from_rgb(120, 200, 255)),
                    );
                    ui.label(egui::RichText::new(&p.source).weak());
                    let stance = match p.stance_hint {
                        EvidenceStance::Positive => "Positive",
                        EvidenceStance::Negative => "Negative",
                        EvidenceStance::MacroNeutral => "Macro / Neutral",
                    };
                    ui.label(egui::RichText::new(format!("({})", stance)).small());
                });
                ui.label(&p.text);
            });
            ui.add_space(3.0);
        }
    }

    fn render_debate_inspector(&self, ui: &mut egui::Ui, role: AgentRole, claims: &[DebateClaim]) {
        ui.label(format!("{} Claims ({})", role.label(), claims.len()));
        ui.add_space(4.0);
        if claims.is_empty() {
            ui.label("No claims submitted by this agent.");
            return;
        }
        for c in claims {
            ui.group(|ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(&c.claim_id);
                    ui.label(
                        egui::RichText::new(format!("Confidence {:.0}%", c.confidence * 100.0))
                            .small(),
                    );
                    match &c.citation {
                        Some(cite) => {
                            ui.label(
                                egui::RichText::new(cite.tag())
                                    .small()
                                    .color(egui::Color32::from_rgb(120, 200, 255)),
                            );
                        }
                        None => {
                            ui.label(
                                egui::RichText::new("[UNCITED!]")
                                    .small()
                                    .color(egui::Color32::from_rgb(245, 110, 110)),
                            );
                        }
                    }
                });
                ui.label(&c.summary);
            });
            ui.add_space(3.0);
        }
    }

    fn render_judge_inspector(&self, ui: &mut egui::Ui) {
        let j = &self.result.judge;
        ui.group(|ui| {
            let dir_color = match j.direction {
                MarketDirection::Bullish => egui::Color32::from_rgb(100, 215, 140),
                MarketDirection::NeutralHold => egui::Color32::from_rgb(240, 200, 90),
                MarketDirection::Bearish => egui::Color32::from_rgb(245, 115, 115),
            };
            ui.label(
                egui::RichText::new(format!("Final Verdict: {}", j.direction.label()))
                    .strong()
                    .color(dir_color),
            );
            ui.label(format!(
                "Calibrated Bull Prob: {:.1}%  |  Expected Brier Score: {:.3}",
                j.calibrated_bull_prob * 100.0,
                j.expected_brier_score
            ));
            ui.label(format!(
                "Verified Scores - Bull {:.2} / Bear {:.2} / Macro {:.2}",
                j.verified_bull_score, j.verified_bear_score, j.verified_macro_score
            ));
            ui.label(
                egui::RichText::new(format!("Tie-Breaker: {}", j.tie_breaker_reason))
                    .small()
                    .color(if j.tie_breaker_triggered {
                        egui::Color32::from_rgb(245, 195, 85)
                    } else {
                        egui::Color32::from_rgb(165, 175, 190)
                    }),
            );
        });

        ui.add_space(8.0);
        ui.strong(format!(
            "Citation Cross-Verification Audit (Discarded: {})",
            j.discarded_count
        ));
        for rec in &j.records {
            ui.group(|ui| {
                ui.horizontal_wrapped(|ui| {
                    let status_color = match rec.status {
                        VerificationStatus::Verified => egui::Color32::from_rgb(100, 215, 140),
                        VerificationStatus::DiscardedUncited
                        | VerificationStatus::DiscardedMismatch
                        | VerificationStatus::DiscardedDistorted => {
                            egui::Color32::from_rgb(245, 110, 110)
                        }
                    };
                    ui.label(
                        egui::RichText::new(rec.status.label())
                            .strong()
                            .color(status_color),
                    );
                    ui.label(format!("[{}]", rec.claim.claim_id));
                    if let Some(c) = &rec.claim.citation {
                        ui.label(
                            egui::RichText::new(c.tag())
                                .color(egui::Color32::from_rgb(120, 200, 255)),
                        );
                    }
                });
                ui.label(egui::RichText::new(&rec.note).small().weak());
                ui.label(&rec.claim.summary);
            });
            ui.add_space(3.0);
        }
    }

    fn render_portfolio_inspector(&self, ui: &mut egui::Ui) {
        let p = &self.result.portfolio;
        ui.group(|ui| {
            ui.label(
                egui::RichText::new(if p.constraints_satisfied {
                    "All Risk Guardrails Satisfied"
                } else {
                    "Guardrails Adjusted with Cash Reserve"
                })
                .strong()
                .color(if p.constraints_satisfied {
                    egui::Color32::from_rgb(100, 215, 140)
                } else {
                    egui::Color32::from_rgb(245, 195, 85)
                }),
            );
            ui.label(format!(
                "Estimated Max Drawdown: {:.1}% (Limit {:.1}%)",
                p.portfolio_est_drawdown_pct, self.constraints.max_drawdown_pct
            ));
            for note in &p.constraint_notes {
                ui.label(egui::RichText::new(format!("• {}", note)).small());
            }
        });

        ui.add_space(6.0);
        ui.strong("Simulated NSE Portfolio Allocation");
        for alloc in &p.allocations {
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.strong(format!("{} ({})", alloc.asset_name, alloc.ticker));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.strong(format!("{:.1}%", alloc.weight_pct));
                    });
                });
                ui.add(
                    egui::ProgressBar::new((alloc.weight_pct / 100.0).clamp(0.0, 1.0))
                        .desired_height(7.0),
                );
                let price_info = match (alloc.last_price_inr, alloc.month_return_pct) {
                    (Some(px), Some(m_ret)) => {
                        format!("₹{:.2} (1M {:+.1}%) | ", px, m_ret)
                    }
                    _ => String::new(),
                };
                ui.label(
                    egui::RichText::new(format!(
                        "{}[{}] 3M Max DD {:.1}% | {}",
                        price_info, alloc.sector, alloc.est_max_drawdown_pct, alloc.rationale
                    ))
                    .small()
                    .weak(),
                );
            });
            ui.add_space(3.0);
        }

        ui.add_space(6.0);
        ui.strong("Plain-English Explanation for Beginner Investors");
        ui.group(|ui| {
            ui.label(&p.beginner_explanation);
        });

        ui.add_space(6.0);
        ui.group(|ui| {
            ui.label(
                egui::RichText::new(&p.disclaimer)
                    .small()
                    .color(egui::Color32::from_rgb(245, 195, 95)),
            );
        });
    }
}

fn draw_dot_grid(painter: &egui::Painter, rect: egui::Rect, pan: egui::Vec2, zoom: f32) {
    let step = (24.0 * zoom).max(12.0);
    let ox = pan.x.rem_euclid(step);
    let oy = pan.y.rem_euclid(step);
    let dot_color = egui::Color32::from_rgb(42, 47, 60);

    let mut x = rect.min.x + ox;
    while x < rect.max.x {
        let mut y = rect.min.y + oy;
        while y < rect.max.y {
            painter.circle_filled(egui::pos2(x, y), 1.2, dot_color);
            y += step;
        }
        x += step;
    }
}

fn draw_bezier_wire(
    painter: &egui::Painter,
    from: egui::Pos2,
    to: egui::Pos2,
    color: egui::Color32,
    label: &str,
    zoom: f32,
    dashed: bool,
    pulse_t: Option<f32>,
) {
    let dx = ((to.x - from.x).abs() * 0.45).max(45.0 * zoom);
    let c1 = egui::pos2(from.x + dx, from.y);
    let c2 = egui::pos2(to.x - dx, to.y);
    draw_bezier_points(
        painter,
        [from, c1, c2, to],
        color,
        label,
        zoom,
        dashed,
        pulse_t,
    );
}

fn draw_bezier_points(
    painter: &egui::Painter,
    pts: [egui::Pos2; 4],
    color: egui::Color32,
    label: &str,
    zoom: f32,
    dashed: bool,
    pulse_t: Option<f32>,
) {
    let segments = 24;
    let mut curve_pts = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let t = i as f32 / segments as f32;
        curve_pts.push(eval_cubic_bezier(pts, t));
    }

    let stroke = egui::Stroke::new((2.0 * zoom).max(1.0), color);
    if dashed {
        for pair in curve_pts.chunks(2) {
            if pair.len() == 2 {
                painter.line_segment([pair[0], pair[1]], stroke);
            }
        }
    } else {
        painter.add(egui::Shape::line(curve_pts.clone(), stroke));
    }

    if let Some(t) = pulse_t {
        let pulse_pos = eval_cubic_bezier(pts, t.clamp(0.0, 1.0));
        painter.circle_filled(
            pulse_pos,
            7.5 * zoom,
            egui::Color32::from_rgba_unmultiplied(110, 255, 195, 90),
        );
        painter.circle_filled(
            pulse_pos,
            4.2 * zoom,
            egui::Color32::from_rgb(210, 255, 235),
        );
    }

    // Arrowhead at target port
    let tip = pts[3];
    let prev = curve_pts[segments - 1];
    let dir = (tip - prev).normalized();
    let perp = egui::vec2(-dir.y, dir.x);
    let arrow_len = 8.0 * zoom;
    let arrow_w = 4.5 * zoom;
    let left = tip - dir * arrow_len + perp * arrow_w;
    let right = tip - dir * arrow_len - perp * arrow_w;
    painter.add(egui::Shape::convex_polygon(
        vec![tip, left, right],
        color,
        egui::Stroke::NONE,
    ));

    // Midpoint status badge pill
    if !label.is_empty() {
        let mid = eval_cubic_bezier(pts, 0.5);
        let font = egui::FontId::proportional((10.5 * zoom).max(8.0));
        let galley = painter.layout_no_wrap(label.to_string(), font, egui::Color32::WHITE);
        let pill_rect = egui::Rect::from_center_size(
            mid,
            galley.size() + egui::vec2(10.0 * zoom, 4.0 * zoom),
        );
        painter.rect(
            pill_rect,
            4.0 * zoom,
            egui::Color32::from_rgba_unmultiplied(20, 24, 32, 225),
            egui::Stroke::new(1.0_f32, color.linear_multiply(0.7)),
        );
        painter.galley(
            pill_rect.min + egui::vec2(5.0 * zoom, 2.0 * zoom),
            galley,
            egui::Color32::from_rgb(225, 232, 244),
        );
    }
}

fn eval_cubic_bezier(p: [egui::Pos2; 4], t: f32) -> egui::Pos2 {
    let u = 1.0 - t;
    let tt = t * t;
    let uu = u * u;
    let uuu = uu * u;
    let ttt = tt * t;
    let v = p[0].to_vec2() * uuu
        + p[1].to_vec2() * (3.0 * uu * t)
        + p[2].to_vec2() * (3.0 * u * tt)
        + p[3].to_vec2() * ttt;
    v.to_pos2()
}

/// Loads clean Windows UI fonts supporting INR symbol (₹) and crisp UI typography.
fn setup_system_fonts(ctx: &egui::Context) {
    let candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
        r"C:\Windows\Fonts\malgun.ttf",
    ];

    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            let mut fonts = egui::FontDefinitions::default();
            fonts.font_data.insert(
                "system_ui_font".to_owned(),
                egui::FontData::from_owned(bytes).into(),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "system_ui_font".to_owned());
            ctx.set_fonts(fonts);
            break;
        }
    }
}
