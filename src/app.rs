use std::sync::mpsc;
use std::time::{Duration, Instant};

use eframe::egui;

use crate::agents::{run_pipeline_full, run_pipeline_with_market};
use crate::ai_client;
use crate::market_data;
use crate::models::{
    AgentRole, AiApiConfig, AiProvider, DebateClaim, EvidenceStance, FeedSourceType,
    IndianDataSource, IndianMarketSnapshot, MarketDirection, PipelineResult, PortfolioConstraints,
    RawFeedItem, VerificationStatus,
};
use crate::scenarios::{built_in_scenarios, ScenarioPreset};
use crate::theme::{
    apply_theme, get_theme, CanvasTheme, CardStyle, GridStyle, ThemeCategory, WireStyle, THEMES,
    THEME_COUNT,
};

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
    fn stage_badge(&self) -> &'static str {
        match self {
            Self::Input => "STAGE 0",
            Self::Sentinel => "STAGE 1",
            Self::Bull => "STAGE 2A",
            Self::Bear => "STAGE 2B",
            Self::MacroQuant => "STAGE 2C",
            Self::Judge => "STAGE 3",
            Self::Portfolio => "STAGE 4",
        }
    }

    fn title(&self) -> &'static str {
        match self {
            Self::Input => "Input Feeds & Guardrails",
            Self::Sentinel => "Sentinel / Sanitizer",
            Self::Bull => "Bull (Growth Advocate)",
            Self::Bear => "Bear (Risk Skeptic)",
            Self::MacroQuant => "Macro-Quant Anchor",
            Self::Judge => "Fact-Checker & Judge",
            Self::Portfolio => "Portfolio & Explainer",
        }
    }

    fn accent(&self, theme: &CanvasTheme) -> egui::Color32 {
        match self {
            Self::Input => theme.info,
            Self::Sentinel => theme.warning,
            Self::Bull => theme.positive,
            Self::Bear => theme.negative,
            Self::MacroQuant => theme.info,
            Self::Judge => theme.purple,
            Self::Portfolio => theme.teal,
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
    applied_theme_idx: Option<usize>,
    show_theme_gallery: bool,
    gallery_filter: Option<ThemeCategory>,
    show_minimap: bool,
    brand_icon_tex: egui::TextureHandle,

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
    news_rx: Option<mpsc::Receiver<Result<Vec<RawFeedItem>, String>>>,
    market_snapshot: IndianMarketSnapshot,
    ai_status_msg: Option<(bool, String)>,
    run_count: usize,
    exec_stage: Option<(usize, Instant)>,
}

impl MoiraiFlowApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_system_fonts(&cc.egui_ctx);
        let brand_icon_tex = load_brand_icon_texture(&cc.egui_ctx);

        let presets = built_in_scenarios();
        let initial_idx = presets.len().saturating_sub(1); // Default to Live Production Mode
        let initial = &presets[initial_idx];
        let market_snapshot = market_data::default_historical_nse_snapshot();
        let feeds = if initial.items.is_empty() {
            market_data::build_live_nse_feed_items(&market_snapshot)
        } else {
            initial.items.clone()
        };
        let constraints = PortfolioConstraints::default();
        let simulate_hallucinations = initial.default_simulate_hallucinations;
        let result = run_pipeline_with_market(
            &feeds,
            &constraints,
            simulate_hallucinations,
            Some(&market_snapshot),
        );
        let mut ai_config = ai_client::load_settings();
        ai_config.theme_index %= THEME_COUNT;
        apply_theme(&cc.egui_ctx, get_theme(ai_config.theme_index));
        let available_models = ai_client::preset_models_for_provider(ai_config.provider);

        let mut app = Self {
            presets,
            selected_preset_idx: initial_idx,
            feeds,
            constraints,
            simulate_hallucinations,
            result,
            nodes: default_node_layout(),
            selected_node: NodeKind::Judge,
            pan: egui::vec2(28.0, 34.0),
            zoom: 0.96,
            applied_theme_idx: Some(ai_config.theme_index),
            show_theme_gallery: false,
            gallery_filter: None,
            show_minimap: true,
            brand_icon_tex,
            new_doc_id: "NSE-CUSTOM-1".to_string(),
            new_title: String::new(),
            new_source: "Analyst Note".to_string(),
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
            news_rx: None,
            market_snapshot,
            ai_status_msg: None,
            run_count: 0,
            exec_stage: None,
        };

        if app.ai_config.market_source != IndianDataSource::HistoricalSnapshot {
            app.start_market_sync(&cc.egui_ctx, true);
            app.start_news_sync(&cc.egui_ctx);
        }

        app
    }

    fn theme(&self) -> &'static CanvasTheme {
        get_theme(self.ai_config.theme_index)
    }

    fn set_theme(&mut self, ctx: &egui::Context, idx: usize) {
        let clamped = idx % THEME_COUNT;
        self.ai_config.theme_index = clamped;
        self.applied_theme_idx = Some(clamped);
        apply_theme(ctx, get_theme(clamped));
        let _ = ai_client::save_settings(&self.ai_config);
    }

    fn rerun(&mut self) {
        self.rerun_with_ledger(false);
    }

    fn rerun_with_ledger(&mut self, record_ledger: bool) {
        self.result = run_pipeline_full(
            &self.feeds,
            &self.constraints,
            self.simulate_hallucinations,
            Some(&self.market_snapshot),
            record_ledger,
        );
    }

    fn start_news_sync(&mut self, ctx: &egui::Context) {
        if self.news_rx.is_some() {
            return;
        }
        let ctx_clone = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.news_rx = Some(rx);
        std::thread::spawn(move || {
            let res = market_data::fetch_live_indian_news();
            let _ = tx.send(res);
            ctx_clone.request_repaint();
        });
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
            self.rerun_with_ledger(true);
            self.ai_status_msg = Some((
                false,
                format!("Executing Run #{} (Quantitative Rule Engine)...", self.run_count),
            ));
            return;
        }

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
            format!(
                "Run #{}: Calling external AI ({})...",
                self.run_count, config.model
            ),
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
            format!(
                "Querying available models from {}...",
                config.provider.label()
            ),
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
        if let Some(rx) = &self.news_rx {
            if let Ok(res) = rx.try_recv() {
                match res {
                    Ok(news_items) => {
                        let count = news_items.len();
                        self.feeds.retain(|f| {
                            !f.doc_id.starts_with("ET-LIVE-") && !f.doc_id.starts_with("GN-LIVE-")
                        });
                        self.feeds.extend(news_items);
                        self.rerun_with_ledger(true);
                        self.ai_status_msg = Some((
                            false,
                            format!(
                                "Live Sync Complete: {} NSE quotes + {} real-time Indian news articles.",
                                self.market_snapshot.quotes.len(),
                                count
                            ),
                        ));
                    }
                    Err(err) => {
                        self.ai_status_msg = Some((
                            true,
                            format!("Live RSS news sync skipped ({}); using NSE market data feeds.", err),
                        ));
                    }
                }
                self.news_rx = None;
            }
        }
    }

    fn load_preset(&mut self, idx: usize) {
        self.selected_preset_idx = idx;
        let preset = &self.presets[idx];
        if preset.items.is_empty() {
            self.feeds = market_data::build_live_nse_feed_items(&self.market_snapshot);
        } else {
            self.feeds = preset.items.clone();
        }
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
    let std_size = egui::vec2(226.0, 134.0);
    let wide_size = egui::vec2(246.0, 144.0);
    vec![
        CanvasNode {
            kind: NodeKind::Input,
            pos: egui::pos2(24.0, 215.0),
            size: std_size,
        },
        CanvasNode {
            kind: NodeKind::Sentinel,
            pos: egui::pos2(298.0, 210.0),
            size: wide_size,
        },
        CanvasNode {
            kind: NodeKind::Bull,
            pos: egui::pos2(604.0, 38.0),
            size: std_size,
        },
        CanvasNode {
            kind: NodeKind::Bear,
            pos: egui::pos2(604.0, 215.0),
            size: std_size,
        },
        CanvasNode {
            kind: NodeKind::MacroQuant,
            pos: egui::pos2(604.0, 392.0),
            size: std_size,
        },
        CanvasNode {
            kind: NodeKind::Judge,
            pos: egui::pos2(892.0, 210.0),
            size: wide_size,
        },
        CanvasNode {
            kind: NodeKind::Portfolio,
            pos: egui::pos2(1196.0, 210.0),
            size: wide_size,
        },
    ]
}

impl eframe::App for MoiraiFlowApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.applied_theme_idx != Some(self.ai_config.theme_index) {
            apply_theme(ctx, self.theme());
            self.applied_theme_idx = Some(self.ai_config.theme_index);
        }

        self.poll_async_tasks();
        self.advance_exec_animation(ctx);

        let theme = *self.theme();

        // Tier 1 & Tier 2 Studio Command Header
        egui::TopBottomPanel::top("top_header")
            .frame(
                egui::Frame::none()
                    .fill(theme.header_bg)
                    .stroke(egui::Stroke::new(1.0_f32, theme.card_border)),
            )
            .show(ctx, |ui| {
                // Row 1: Primary Command Bar
                egui::Frame::none()
                    .inner_margin(egui::Margin::symmetric(14.0, 8.0))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            // Brand Badge with Sleek App Emblem
                            egui::Frame::none()
                                .fill(theme.brand_accent.linear_multiply(if theme.is_light() {
                                    0.15
                                } else {
                                    0.22
                                }))
                                .rounding(egui::Rounding::same(7.0))
                                .stroke(egui::Stroke::new(1.0_f32, theme.brand_accent))
                                .inner_margin(egui::Margin::symmetric(8.0, 3.5))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        ui.add(
                                            egui::Image::new((
                                                self.brand_icon_tex.id(),
                                                egui::vec2(18.0, 18.0),
                                            ))
                                            .rounding(4.0),
                                        );
                                        ui.label(
                                            egui::RichText::new("MOIRAIFLOW")
                                                .strong()
                                                .size(13.5)
                                                .color(if theme.is_light() {
                                                    theme.text_primary
                                                } else {
                                                    theme.brand_accent
                                                }),
                                        );
                                    });
                                });

                            ui.separator();

                            let current_name = self.presets[self.selected_preset_idx].name;
                            egui::ComboBox::from_id_salt("scenario_combo")
                                .width(250.0)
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
                                .checkbox(&mut self.simulate_hallucinations, "Adversarial Test")
                                .changed()
                            {
                                self.rerun();
                            }

                            let is_busy = self.pipeline_rx.is_some() || self.exec_stage.is_some();
                            let run_label = if self.pipeline_rx.is_some() {
                                "[Calling AI...]"
                            } else if let Some((st, _)) = self.exec_stage {
                                match st {
                                    0 => "[1/5 Input...]",
                                    1 => "[2/5 Sentinel...]",
                                    2 => "[3/5 Debate...]",
                                    3 => "[4/5 Judge...]",
                                    _ => "[5/5 Portfolio...]",
                                }
                            } else if self.ai_config.is_external_enabled() {
                                "▶ Run AI Pipeline"
                            } else {
                                "▶ Run Pipeline"
                            };
                            let run_btn = egui::Button::new(
                                egui::RichText::new(run_label)
                                    .strong()
                                    .color(theme.cta_text),
                            )
                            .fill(theme.cta_fill);
                            if ui.add_enabled(!is_busy, run_btn).clicked() {
                                self.execute_pipeline(ctx);
                            }

                            ui.separator();

                            let syncing_mkt = self.market_rx.is_some() || self.news_rx.is_some();
                            if ui
                                .add_enabled(
                                    !syncing_mkt,
                                    egui::Button::new(if syncing_mkt {
                                        "Syncing Live..."
                                    } else {
                                        "Sync Live NSE + News"
                                    }),
                                )
                                .on_hover_text("Fetch real-time NSE quotes & Indian financial RSS news")
                                .clicked()
                            {
                                self.start_market_sync(ctx, true);
                                self.start_news_sync(ctx);
                            }
                            if ui.button("+ Inject NSE Feeds").clicked() && !syncing_mkt {
                                self.inject_snapshot_feeds();
                                self.ai_status_msg = Some((
                                    false,
                                    "Injected live NSE market reports (NIFTY 50 & large-caps) into pipeline feeds."
                                        .to_string(),
                                ));
                            }

                            ui.separator();

                            // 20-Design Luxury Canvas Switcher + Quick OLED/Light Toggles + Studio Gallery
                            if ui
                                .small_button("◀")
                                .on_hover_text("Previous Canvas Design")
                                .clicked()
                            {
                                let prev = (self.ai_config.theme_index + THEME_COUNT - 1) % THEME_COUNT;
                                self.set_theme(ctx, prev);
                            }
                            let mut chosen_theme = None;
                            egui::ComboBox::from_id_salt("theme_selector_top")
                                .width(190.0)
                                .selected_text(theme.name)
                                .show_ui(ui, |ui| {
                                    for (i, t) in THEMES.iter().enumerate() {
                                        let label = format!(
                                            "[{}] {}  ({})",
                                            t.category.tag(),
                                            t.name,
                                            t.architecture_badge()
                                        );
                                        if ui
                                            .selectable_label(self.ai_config.theme_index == i, label)
                                            .on_hover_text(t.subtitle)
                                            .clicked()
                                        {
                                            chosen_theme = Some(i);
                                        }
                                    }
                                });
                            if let Some(i) = chosen_theme {
                                self.set_theme(ctx, i);
                            }
                            if ui
                                .small_button("▶")
                                .on_hover_text("Next Canvas Design")
                                .clicked()
                            {
                                let next = (self.ai_config.theme_index + 1) % THEME_COUNT;
                                self.set_theme(ctx, next);
                            }
                            if ui
                                .small_button("OLED")
                                .on_hover_text("Switch to 01. Pure Black OLED Glass")
                                .clicked()
                            {
                                self.set_theme(ctx, 0);
                            }
                            if ui
                                .small_button("Light")
                                .on_hover_text("Switch to 13. Pure Daylight Studio")
                                .clicked()
                            {
                                self.set_theme(ctx, 12);
                            }
                            if ui
                                .button("Designs (20)")
                                .on_hover_text("Open 20 Luxury Canvas Designs Studio Gallery")
                                .clicked()
                            {
                                self.show_theme_gallery = !self.show_theme_gallery;
                            }

                            if ui.button("⚙ Settings").clicked() {
                                self.show_settings_window = !self.show_settings_window;
                            }
                        });
                    });

                // Row 2: Live Indian NSE Market Ticker Tape & KPI Status Strip
                egui::Frame::none()
                    .fill(theme.ticker_strip_bg)
                    .inner_margin(egui::Margin::symmetric(14.0, 5.0))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for q in self.market_snapshot.quotes.iter().take(6) {
                                let short_sym = q.ticker.trim_end_matches(".NS");
                                let display_sym = if short_sym == "^NSEI" {
                                    "NIFTY 50"
                                } else {
                                    short_sym
                                };
                                let chg_c = if q.day_change_pct >= 0.0 {
                                    theme.positive
                                } else {
                                    theme.negative
                                };
                                ui.label(
                                    egui::RichText::new(display_sym)
                                        .small()
                                        .strong()
                                        .color(theme.text_secondary),
                                );
                                ui.label(
                                    egui::RichText::new(format!(
                                        "₹{:.1} ({:+.2}%)",
                                        q.last_price_inr, q.day_change_pct
                                    ))
                                    .small()
                                    .color(chg_c),
                                );
                                ui.add_space(4.0);
                            }

                            ui.separator();
                            let j = &self.result.judge;
                            let dir_c = match j.direction {
                                MarketDirection::Bullish => theme.positive,
                                MarketDirection::NeutralHold => theme.warning,
                                MarketDirection::Bearish => theme.negative,
                            };
                            ui.label(
                                egui::RichText::new(format!(
                                    "Verdict: {} ({:.1}%)",
                                    j.direction.label(),
                                    j.calibrated_bull_prob * 100.0
                                ))
                                .small()
                                .strong()
                                .color(dir_c),
                            );
                            ui.separator();
                            let engine_txt = if self.ai_config.is_external_enabled() {
                                format!("AI: {}", self.ai_config.model)
                            } else {
                                "Engine: Deterministic Rule".to_string()
                            };
                            ui.label(
                                egui::RichText::new(engine_txt)
                                    .small()
                                    .color(theme.brand_accent),
                            );

                            if let Some((is_err, msg)) = &self.ai_status_msg {
                                ui.separator();
                                let c = if *is_err { theme.negative } else { theme.info };
                                ui.label(egui::RichText::new(msg).small().color(c));
                            }
                        });
                    });
            });

        self.render_settings_window(ctx);
        self.render_theme_gallery_window(ctx);

        // Right Studio Inspector Panel
        egui::SidePanel::right("inspector_panel")
            .resizable(true)
            .default_width(420.0)
            .min_width(340.0)
            .frame(
                egui::Frame::none()
                    .fill(theme.panel_bg)
                    .inner_margin(egui::Margin::same(14.0))
                    .stroke(egui::Stroke::new(1.0_f32, theme.card_border)),
            )
            .show(ctx, |ui| {
                let node_accent = self.selected_node.accent(&theme);
                ui.horizontal(|ui| {
                    egui::Frame::none()
                        .fill(node_accent.linear_multiply(if theme.is_light() { 0.16 } else { 0.24 }))
                        .rounding(egui::Rounding::same(5.0))
                        .stroke(egui::Stroke::new(1.0_f32, node_accent))
                        .inner_margin(egui::Margin::symmetric(7.0, 2.0))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(self.selected_node.stage_badge())
                                    .small()
                                    .strong()
                                    .color(if theme.is_light() {
                                        theme.text_primary
                                    } else {
                                        node_accent
                                    }),
                            );
                        });
                    ui.heading(
                        egui::RichText::new(self.selected_node.title())
                            .size(16.5)
                            .strong()
                            .color(theme.text_primary),
                    );
                });
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new("Select any node on the 2D canvas to inspect telemetry and adjust parameters.")
                        .small()
                        .color(theme.text_muted),
                );
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);

                egui::ScrollArea::vertical().show(ui, |ui| match self.selected_node {
                    NodeKind::Input => self.render_input_inspector(ui, &theme),
                    NodeKind::Sentinel => self.render_sentinel_inspector(ui, &theme),
                    NodeKind::Bull => self.render_debate_inspector(
                        ui,
                        &theme,
                        AgentRole::Bull,
                        &self.result.debate.bull_claims,
                    ),
                    NodeKind::Bear => self.render_debate_inspector(
                        ui,
                        &theme,
                        AgentRole::Bear,
                        &self.result.debate.bear_claims,
                    ),
                    NodeKind::MacroQuant => self.render_debate_inspector(
                        ui,
                        &theme,
                        AgentRole::MacroQuant,
                        &self.result.debate.macro_claims,
                    ),
                    NodeKind::Judge => self.render_judge_inspector(ui, &theme),
                    NodeKind::Portfolio => self.render_portfolio_inspector(ui, &theme),
                });
            });

        // Central Interactive 2D Node Canvas
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(theme.canvas_bg))
            .show(ctx, |ui| {
                self.render_canvas(ui, &theme);
            });
    }
}

impl MoiraiFlowApp {
    fn render_theme_gallery_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_theme_gallery;
        if !open {
            return;
        }
        let active_idx = self.ai_config.theme_index;
        let current_theme = *self.theme();
        let mut picked = None;

        egui::Window::new("Luxury Canvas Design Studio (20 Presets)")
            .id(egui::Id::new("moirai_canvas_design_gallery"))
            .open(&mut open)
            .resizable(true)
            .collapsible(false)
            .default_width(776.0)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new("Category:")
                            .strong()
                            .color(current_theme.text_secondary),
                    );
                    for (filter_opt, label) in [
                        (None, "All Designs (20)"),
                        (Some(ThemeCategory::PureBlack), "OLED Black (3)"),
                        (Some(ThemeCategory::Dark), "Executive & Cyber Dark (9)"),
                        (Some(ThemeCategory::Light), "Studio & Editorial Light (8)"),
                    ] {
                        if ui
                            .selectable_label(self.gallery_filter == filter_opt, label)
                            .clicked()
                        {
                            self.gallery_filter = filter_opt;
                        }
                    }
                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!(
                            "Active: {} ({})",
                            current_theme.name,
                            current_theme.architecture_badge()
                        ))
                        .small()
                        .color(current_theme.brand_accent),
                    );
                });
                ui.separator();

                let visible_themes: Vec<(usize, &'static CanvasTheme)> = THEMES
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| {
                        self.gallery_filter
                            .map(|cat| t.category == cat)
                            .unwrap_or(true)
                    })
                    .collect();

                egui::ScrollArea::vertical().max_height(520.0).show(ui, |ui| {
                    egui::Grid::new("theme_swatch_grid")
                        .num_columns(2)
                        .spacing([14.0, 12.0])
                        .show(ui, |ui| {
                            for (col_idx, (idx, t)) in visible_themes.iter().copied().enumerate() {
                                let is_active = idx == active_idx;
                                let border = if is_active {
                                    egui::Stroke::new(2.4_f32, t.brand_accent)
                                } else {
                                    egui::Stroke::new(1.0_f32, t.card_border)
                                };

                                egui::Frame::none()
                                    .fill(t.panel_bg)
                                    .rounding(egui::Rounding::same(11.0))
                                    .stroke(border)
                                    .inner_margin(egui::Margin::same(11.0))
                                    .show(ui, |ui| {
                                        ui.vertical(|ui| {
                                            ui.set_width(340.0);
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    egui::RichText::new(t.name)
                                                        .strong()
                                                        .size(13.2)
                                                        .color(t.text_primary),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(egui::Align::Center),
                                                    |ui| {
                                                        let btn_txt = if is_active {
                                                            "Active"
                                                        } else {
                                                            "Apply"
                                                        };
                                                        if ui.small_button(btn_txt).clicked() {
                                                            picked = Some(idx);
                                                        }
                                                        ui.label(
                                                            egui::RichText::new(t.category.tag())
                                                                .small()
                                                                .strong()
                                                                .color(t.brand_accent),
                                                        );
                                                    },
                                                );
                                            });

                                            ui.label(
                                                egui::RichText::new(t.subtitle)
                                                    .small()
                                                    .color(t.text_muted),
                                            );
                                            ui.add_space(4.0);

                                            // Live miniature vector canvas preview (grid + 2 styled nodes + wire)
                                            let (preview_rect, resp) = ui.allocate_exact_size(
                                                egui::vec2(336.0, 60.0),
                                                egui::Sense::click(),
                                            );
                                            if resp.clicked() {
                                                picked = Some(idx);
                                            }
                                            draw_gallery_mini_canvas(
                                                ui.painter(),
                                                preview_rect,
                                                t,
                                                resp.hovered() || is_active,
                                            );

                                            ui.add_space(5.0);
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    egui::RichText::new(t.architecture_badge())
                                                        .small()
                                                        .color(t.text_secondary),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(egui::Align::Center),
                                                    |ui| {
                                                        let (sw_rect, sw_resp) = ui.allocate_exact_size(
                                                            egui::vec2(88.0, 12.0),
                                                            egui::Sense::click(),
                                                        );
                                                        if sw_resp.clicked() {
                                                            picked = Some(idx);
                                                        }
                                                        let p = ui.painter();
                                                        let colors = [
                                                            t.brand_accent,
                                                            t.positive,
                                                            t.info,
                                                            t.warning,
                                                            t.negative,
                                                            t.purple,
                                                        ];
                                                        let step = sw_rect.width() / colors.len() as f32;
                                                        for (ci, &c) in colors.iter().enumerate() {
                                                            let center = egui::pos2(
                                                                sw_rect.min.x + (ci as f32 + 0.5) * step,
                                                                sw_rect.center().y,
                                                            );
                                                            p.circle_filled(center, 4.2, c);
                                                        }
                                                    },
                                                );
                                            });
                                        });
                                    });

                                if col_idx % 2 == 1 {
                                    ui.end_row();
                                }
                            }
                        });
                });
            });

        if let Some(i) = picked {
            self.set_theme(ctx, i);
        }
        self.show_theme_gallery = open;
    }

    fn render_settings_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_settings_window;
        if !open {
            return;
        }

        egui::Window::new("⚙ AI & Indian Market Data Settings")
            .open(&mut open)
            .resizable(true)
            .default_width(530.0)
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
                        .color(self.theme().warning),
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
                                        .hint_text("e.g. gemini-4-carbon, gpt-5.4, claude-sonnet-5-5...")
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
                        self.theme().negative
                    } else {
                        self.theme().positive
                    };
                    ui.label(egui::RichText::new(msg).small().color(color));
                }
            });

        self.show_settings_window = open;
    }

    fn render_canvas(&mut self, ui: &mut egui::Ui, theme: &CanvasTheme) {
        let canvas_rect = ui.available_rect_before_wrap();
        let canvas_origin = canvas_rect.min;

        // Background pan + cursor-centered zoom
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
                let new_zoom = (old_zoom * factor).clamp(0.48, 1.65);
                if let Some(pointer) = ui.input(|i| i.pointer.hover_pos()) {
                    let rel = pointer - canvas_origin - self.pan;
                    self.pan -= rel * (new_zoom / old_zoom - 1.0);
                }
                self.zoom = new_zoom;
            }
        }

        let painter = ui.painter_at(canvas_rect);

        // Multi-orb studio ambient lighting + architectural canvas grid
        draw_canvas_ambient_backdrop(&painter, canvas_rect, theme);
        draw_canvas_grid(&painter, canvas_rect, self.pan, self.zoom, theme);

        // Bezier pipeline connections
        self.draw_pipeline_edges(&painter, canvas_origin, theme);

        // Node cards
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
            self.draw_node_card(&painter, node, screen_rect, is_selected, is_hovered, theme);
        }

        if let Some(kind) = clicked_kind {
            self.selected_node = kind;
        }
        if let Some((idx, delta)) = dragged_idx {
            self.nodes[idx].pos += delta;
        }

        // Floating Bottom-Left HUD Bar (Zoom, Fit, Auto-Align, Theme Pill, Minimap Toggle)
        self.draw_canvas_hud(ui, &painter, canvas_rect, theme);

        // Floating Bottom-Right Live Minimap
        if self.show_minimap {
            self.draw_minimap(&painter, canvas_rect, theme);
        }
    }

    fn draw_canvas_hud(
        &mut self,
        ui: &mut egui::Ui,
        painter: &egui::Painter,
        canvas_rect: egui::Rect,
        theme: &CanvasTheme,
    ) {
        let hud_rect = egui::Rect::from_min_size(
            egui::pos2(canvas_rect.min.x + 14.0, canvas_rect.max.y - 46.0),
            egui::vec2(530.0_f32.min((canvas_rect.width() - 220.0).max(380.0)), 34.0),
        );
        painter.rect(
            hud_rect,
            9.0,
            theme.hud_bg,
            egui::Stroke::new(1.1_f32, theme.hud_border),
        );
        // Subtle specular top hairline on floating HUD bar
        painter.line_segment(
            [
                egui::pos2(hud_rect.min.x + 9.0, hud_rect.min.y + 1.0),
                egui::pos2(hud_rect.max.x - 9.0, hud_rect.min.y + 1.0),
            ],
            egui::Stroke::new(1.0_f32, theme.brand_accent.linear_multiply(0.28)),
        );

        let mut theme_change: Option<usize> = None;
        let ctx = ui.ctx().clone();

        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(hud_rect.shrink2(egui::vec2(10.0, 4.0)))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        if child.small_button("-").on_hover_text("Zoom Out").clicked() {
            self.zoom = (self.zoom - 0.1).clamp(0.48, 1.65);
        }
        child.label(
            egui::RichText::new(format!("{:.0}%", self.zoom * 100.0))
                .small()
                .strong()
                .color(theme.text_primary),
        );
        if child.small_button("+").on_hover_text("Zoom In").clicked() {
            self.zoom = (self.zoom + 0.1).clamp(0.48, 1.65);
        }
        if child.small_button("Fit View").clicked() {
            let avail_w = (canvas_rect.width() - 56.0).max(400.0);
            self.zoom = (avail_w / 1470.0).clamp(0.55, 1.15);
            self.pan = egui::vec2(24.0, 34.0);
        }
        if child.small_button("Align").clicked() {
            self.nodes = default_node_layout();
        }
        child.separator();
        if child
            .small_button(if self.show_minimap {
                "Hide Map"
            } else {
                "Show Map"
            })
            .clicked()
        {
            self.show_minimap = !self.show_minimap;
        }
        child.separator();
        if child
            .small_button("◀")
            .on_hover_text("Previous Luxury Canvas Design")
            .clicked()
        {
            theme_change = Some((self.ai_config.theme_index + THEME_COUNT - 1) % THEME_COUNT);
        }
        if child
            .small_button(theme.name)
            .on_hover_text(format!(
                "{} — Click to open 20 Canvas Designs Gallery",
                theme.architecture_badge()
            ))
            .clicked()
        {
            self.show_theme_gallery = !self.show_theme_gallery;
        }
        if child
            .small_button("▶")
            .on_hover_text("Next Luxury Canvas Design")
            .clicked()
        {
            theme_change = Some((self.ai_config.theme_index + 1) % THEME_COUNT);
        }

        if let Some(next_idx) = theme_change {
            self.set_theme(&ctx, next_idx);
        }
    }

    fn draw_minimap(&self, painter: &egui::Painter, canvas_rect: egui::Rect, theme: &CanvasTheme) {
        let map_size = egui::vec2(182.0, 96.0);
        let map_rect = egui::Rect::from_min_size(
            egui::pos2(
                canvas_rect.max.x - map_size.x - 14.0,
                canvas_rect.max.y - map_size.y - 14.0,
            ),
            map_size,
        );
        painter.rect(
            map_rect,
            8.0,
            theme.hud_bg,
            egui::Stroke::new(1.0_f32, theme.hud_border),
        );

        let world_bounds = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1480.0, 580.0));
        let inner = map_rect.shrink(8.0);
        let sx = inner.width() / world_bounds.width();
        let sy = inner.height() / world_bounds.height();
        let scale = sx.min(sy);

        for n in &self.nodes {
            let mini_min = egui::pos2(
                inner.min.x + n.pos.x * scale,
                inner.min.y + n.pos.y * scale + 6.0,
            );
            let mini_rect = egui::Rect::from_min_size(mini_min, n.size * scale);
            let c = n.kind.accent(theme);
            let fill = if self.selected_node == n.kind {
                c
            } else {
                c.linear_multiply(0.45)
            };
            painter.rect_filled(mini_rect, 2.0, fill);
        }

        // Current viewport indicator box
        let vp_world_min = (-self.pan) / self.zoom;
        let vp_world_size = canvas_rect.size() / self.zoom;
        let vp_rect = egui::Rect::from_min_size(
            egui::pos2(
                inner.min.x + vp_world_min.x * scale,
                inner.min.y + vp_world_min.y * scale + 6.0,
            ),
            vp_world_size * scale,
        )
        .intersect(map_rect.shrink(3.0));

        if vp_rect.is_positive() {
            painter.rect_stroke(
                vp_rect,
                2.0,
                egui::Stroke::new(1.0_f32, theme.brand_accent),
            );
        }
    }

    fn draw_pipeline_edges(
        &self,
        painter: &egui::Painter,
        origin: egui::Pos2,
        theme: &CanvasTheme,
    ) {
        let s = &self.result.sentinel;
        let j = &self.result.judge;

        let sentinel_color = if s.quarantined.is_empty() {
            theme.positive
        } else {
            theme.warning
        };

        let judge_color = if j.tie_breaker_triggered {
            theme.warning
        } else if j.discarded_count > 0 {
            theme.purple
        } else {
            theme.positive
        };

        let edges: [(NodeKind, NodeKind, egui::Color32, String, bool); 8] = [
            (
                NodeKind::Input,
                NodeKind::Sentinel,
                theme.info,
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
                theme.positive,
                format!("{} Claims", self.result.debate.bull_claims.len()),
                false,
            ),
            (
                NodeKind::Bear,
                NodeKind::Judge,
                theme.negative,
                format!("{} Claims", self.result.debate.bear_claims.len()),
                false,
            ),
            (
                NodeKind::MacroQuant,
                NodeKind::Judge,
                theme.info,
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
                painter, from_p, to_p, color, &label, self.zoom, dashed, pulse, theme,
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
        let lift = 98.0 * self.zoom;
        let p1 = egui::pos2(p0.x + 85.0 * self.zoom, p0.y - lift);
        let p2 = egui::pos2(p3.x - 85.0 * self.zoom, p3.y - lift);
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
            theme.purple.linear_multiply(0.82),
            "Gate 2: Doc ID & Alignment Cross-Check",
            self.zoom,
            true,
            arc_pulse,
            theme,
        );
    }

    fn draw_node_card(
        &self,
        painter: &egui::Painter,
        node: &CanvasNode,
        rect: egui::Rect,
        selected: bool,
        hovered: bool,
        theme: &CanvasTheme,
    ) {
        let is_executing = self
            .exec_stage
            .map(|(st, _)| st == node.kind.stage_index())
            .unwrap_or(false);

        let accent = node.kind.accent(theme);
        let rounding = match theme.card_style {
            CardStyle::SwissEditorial => 5.5 * self.zoom,
            CardStyle::ChamferedTech => 0.0,
            _ => 12.0 * self.zoom,
        };

        // Multi-layer soft elevation shadow + optional NeonBloom aura
        let shadow_offset = egui::vec2(0.0, 6.0 * self.zoom);
        if theme.card_style == CardStyle::ChamferedTech {
            let cut = 11.5 * self.zoom;
            painter.add(egui::Shape::convex_polygon(
                chamfered_rect_points(rect.translate(shadow_offset).expand(1.5 * self.zoom), cut),
                theme.card_shadow,
                egui::Stroke::NONE,
            ));
        } else {
            painter.rect_filled(
                rect.translate(shadow_offset).expand(2.5 * self.zoom),
                rounding + 2.5 * self.zoom,
                theme.card_shadow,
            );
        }

        if theme.card_style == CardStyle::NeonBloom {
            let halo_c = if selected || is_executing {
                accent.linear_multiply(0.32)
            } else {
                accent.linear_multiply(0.16)
            };
            painter.rect_stroke(
                rect.expand(4.0 * self.zoom),
                rounding + 3.5 * self.zoom,
                egui::Stroke::new(3.2_f32 * self.zoom, halo_c),
            );
            painter.rect_stroke(
                rect.expand(1.8 * self.zoom),
                rounding + 1.5 * self.zoom,
                egui::Stroke::new(1.4_f32 * self.zoom, accent.linear_multiply(0.28)),
            );
        }

        if is_executing {
            painter.rect_stroke(
                rect.expand(5.0 * self.zoom),
                (rounding + 4.0 * self.zoom).max(4.0),
                egui::Stroke::new(2.6_f32, theme.brand_accent),
            );
        }

        let bg = if is_executing || selected {
            theme.card_bg_selected
        } else if hovered {
            theme.card_bg_hover
        } else {
            theme.card_bg
        };
        let border_color = if is_executing {
            theme.brand_accent
        } else if selected {
            accent
        } else if hovered {
            accent.linear_multiply(0.82)
        } else {
            theme.card_border
        };
        let border_width = if is_executing {
            2.6_f32
        } else if selected {
            2.1_f32
        } else {
            1.15_f32
        };

        let header_h = 32.0 * self.zoom;
        let header_rect = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), header_h));
        let header_tint = accent.linear_multiply(if theme.is_light() { 0.13 } else { 0.22 });

        match theme.card_style {
            CardStyle::ChamferedTech => {
                let cut = 11.5 * self.zoom;
                painter.add(egui::Shape::convex_polygon(
                    chamfered_rect_points(rect, cut),
                    bg,
                    egui::Stroke::new(border_width, border_color),
                ));
                painter.add(egui::Shape::convex_polygon(
                    chamfered_top_band_points(header_rect, cut),
                    header_tint,
                    egui::Stroke::NONE,
                ));
                // Precision HUD corner reticle brackets
                draw_corner_brackets(
                    painter,
                    rect.shrink(3.2 * self.zoom),
                    7.5 * self.zoom,
                    egui::Stroke::new(1.15_f32, accent.linear_multiply(0.78)),
                );
            }
            CardStyle::Glassmorphic => {
                painter.rect(
                    rect,
                    rounding,
                    bg,
                    egui::Stroke::new(border_width, border_color),
                );
                painter.rect_filled(
                    header_rect,
                    egui::Rounding {
                        nw: rounding,
                        ne: rounding,
                        sw: 0.0,
                        se: 0.0,
                    },
                    header_tint,
                );
                // Inner 1px specular glass rim reflection along top edge
                let spec_c = if theme.is_light() {
                    egui::Color32::from_white_alpha(190)
                } else {
                    accent.linear_multiply(0.38)
                };
                painter.line_segment(
                    [
                        egui::pos2(rect.min.x + rounding, rect.min.y + 1.0),
                        egui::pos2(rect.max.x - rounding, rect.min.y + 1.0),
                    ],
                    egui::Stroke::new(1.0_f32, spec_c),
                );
            }
            CardStyle::ExecutiveSpine => {
                painter.rect(
                    rect,
                    rounding,
                    bg,
                    egui::Stroke::new(border_width, border_color),
                );
                painter.rect_filled(
                    header_rect,
                    egui::Rounding {
                        nw: rounding,
                        ne: rounding,
                        sw: 0.0,
                        se: 0.0,
                    },
                    header_tint.linear_multiply(0.75),
                );
                // Left vertical luminous spine bar
                let spine_w = (4.6 * self.zoom).max(2.5);
                let spine_rect = egui::Rect::from_min_size(
                    egui::pos2(rect.min.x + 1.0, rect.min.y + 6.0 * self.zoom),
                    egui::vec2(spine_w, rect.height() - 12.0 * self.zoom),
                );
                painter.rect_filled(spine_rect, spine_w * 0.5, accent);
            }
            CardStyle::NeonBloom => {
                painter.rect(
                    rect,
                    rounding,
                    bg,
                    egui::Stroke::new(border_width, border_color),
                );
                painter.rect_filled(
                    header_rect,
                    egui::Rounding {
                        nw: rounding,
                        ne: rounding,
                        sw: 0.0,
                        se: 0.0,
                    },
                    header_tint,
                );
            }
            CardStyle::SwissEditorial => {
                painter.rect(
                    rect,
                    rounding,
                    bg,
                    egui::Stroke::new(border_width, border_color),
                );
                painter.rect_filled(
                    header_rect,
                    egui::Rounding {
                        nw: rounding,
                        ne: rounding,
                        sw: 0.0,
                        se: 0.0,
                    },
                    header_tint.linear_multiply(0.85),
                );
                // Editorial double-rule header underline
                painter.line_segment(
                    [
                        egui::pos2(header_rect.min.x + 8.0 * self.zoom, header_rect.max.y - 2.4 * self.zoom),
                        egui::pos2(header_rect.max.x - 8.0 * self.zoom, header_rect.max.y - 2.4 * self.zoom),
                    ],
                    egui::Stroke::new(1.0_f32, accent.linear_multiply(0.55)),
                );
            }
        }

        let divider_stroke = if theme.card_style == CardStyle::NeonBloom {
            egui::Stroke::new(1.35_f32, accent.linear_multiply(0.75))
        } else {
            egui::Stroke::new(1.0_f32, border_color.linear_multiply(0.55))
        };
        painter.line_segment(
            [
                egui::pos2(header_rect.min.x, header_rect.max.y),
                egui::pos2(header_rect.max.x, header_rect.max.y),
            ],
            divider_stroke,
        );

        let left_pad = if theme.card_style == CardStyle::ExecutiveSpine {
            14.5 * self.zoom
        } else {
            11.5 * self.zoom
        };
        painter.circle_filled(
            egui::pos2(header_rect.min.x + left_pad, header_rect.center().y),
            3.6 * self.zoom,
            accent,
        );
        painter.text(
            egui::pos2(
                header_rect.min.x + left_pad + 8.5 * self.zoom,
                header_rect.center().y,
            ),
            egui::Align2::LEFT_CENTER,
            node.kind.title(),
            egui::FontId::proportional((12.3 * self.zoom).max(8.5)),
            theme.text_primary,
        );

        // Sleek stage micro-pill in top-right of node card header
        if self.zoom >= 0.72 {
            let badge_font = egui::FontId::proportional((8.6 * self.zoom).max(7.0));
            let badge_galley = painter.layout_no_wrap(
                node.kind.stage_badge().to_string(),
                badge_font,
                if theme.is_light() {
                    theme.text_primary
                } else {
                    accent
                },
            );
            let badge_size = badge_galley.size() + egui::vec2(8.0 * self.zoom, 3.0 * self.zoom);
            let badge_rect = egui::Rect::from_center_size(
                egui::pos2(
                    header_rect.max.x - badge_size.x * 0.5 - 8.5 * self.zoom,
                    header_rect.center().y,
                ),
                badge_size,
            );
            if badge_rect.min.x > header_rect.min.x + 135.0 * self.zoom {
                painter.rect(
                    badge_rect,
                    3.5 * self.zoom,
                    theme.pill_bg,
                    egui::Stroke::new(0.9_f32, accent.linear_multiply(0.65)),
                );
                painter.galley(
                    badge_rect.min + egui::vec2(4.0 * self.zoom, 1.5 * self.zoom),
                    badge_galley,
                    theme.text_primary,
                );
            }
        }

        // Styled input/output connector ports matching CardStyle
        let port_r = 5.3 * self.zoom;
        if node.kind != NodeKind::Input {
            let in_p = egui::pos2(rect.min.x, rect.center().y);
            draw_styled_port(painter, in_p, port_r, bg, accent, theme.card_style);
        }
        if node.kind != NodeKind::Portfolio {
            let out_p = egui::pos2(rect.max.x, rect.center().y);
            draw_styled_port(painter, out_p, port_r, bg, accent, theme.card_style);
        }

        // Body summary lines
        let text_x = if theme.card_style == CardStyle::ExecutiveSpine {
            rect.min.x + 15.0 * self.zoom
        } else {
            rect.min.x + 12.0 * self.zoom
        };
        let lines = self.node_summary_lines(node.kind, theme);
        let mut y = header_rect.max.y + 9.0 * self.zoom;
        let line_step = 17.5 * self.zoom;
        for (text, color) in lines {
            painter.text(
                egui::pos2(text_x, y),
                egui::Align2::LEFT_TOP,
                text,
                egui::FontId::proportional((11.2 * self.zoom).max(8.0)),
                color,
            );
            y += line_step;
        }

        // Embedded mini visual metric bar at the bottom of the card
        let bar_rect = egui::Rect::from_min_size(
            egui::pos2(text_x, rect.max.y - 14.0 * self.zoom),
            egui::vec2(rect.max.x - text_x - 12.0 * self.zoom, 5.5 * self.zoom),
        );
        self.draw_node_mini_bar(painter, node.kind, bar_rect, theme);
    }

    fn draw_node_mini_bar(
        &self,
        painter: &egui::Painter,
        kind: NodeKind,
        bar_rect: egui::Rect,
        theme: &CanvasTheme,
    ) {
        let track_c = theme.card_border.linear_multiply(0.55);
        let r = 2.5 * self.zoom;
        painter.rect_filled(bar_rect, r, track_c);

        let (ratio, fill_c) = match kind {
            NodeKind::Input => (
                (self.constraints.max_drawdown_pct / 25.0).clamp(0.08, 1.0),
                theme.info,
            ),
            NodeKind::Sentinel => {
                let s = &self.result.sentinel;
                let tot = (s.passed_passages.len() + s.quarantined.len()).max(1) as f32;
                (
                    (s.passed_passages.len() as f32 / tot).clamp(0.05, 1.0),
                    theme.positive,
                )
            }
            NodeKind::Bull => {
                let cnt = self.result.debate.bull_claims.len();
                (((cnt as f32) / 4.0).clamp(0.12, 1.0), theme.positive)
            }
            NodeKind::Bear => {
                let cnt = self.result.debate.bear_claims.len();
                (((cnt as f32) / 4.0).clamp(0.12, 1.0), theme.negative)
            }
            NodeKind::MacroQuant => {
                let cnt = self.result.debate.macro_claims.len();
                (((cnt as f32) / 3.0).clamp(0.15, 1.0), theme.info)
            }
            NodeKind::Judge => {
                let p = self.result.judge.calibrated_bull_prob.clamp(0.05, 0.95);
                let c = match self.result.judge.direction {
                    MarketDirection::Bullish => theme.positive,
                    MarketDirection::NeutralHold => theme.warning,
                    MarketDirection::Bearish => theme.negative,
                };
                (p, c)
            }
            NodeKind::Portfolio => {
                let util = (self.result.portfolio.portfolio_est_drawdown_pct
                    / self.constraints.max_drawdown_pct.max(1.0))
                .clamp(0.08, 1.0);
                let c = if self.result.portfolio.constraints_satisfied {
                    theme.teal
                } else {
                    theme.warning
                };
                (util, c)
            }
        };

        let fill_rect = egui::Rect::from_min_size(
            bar_rect.min,
            egui::vec2(bar_rect.width() * ratio, bar_rect.height()),
        );
        painter.rect_filled(fill_rect, r, fill_c);
    }

    fn node_summary_lines(
        &self,
        kind: NodeKind,
        theme: &CanvasTheme,
    ) -> Vec<(String, egui::Color32)> {
        let normal = theme.text_secondary;
        let muted = theme.text_muted;
        let green = theme.positive;
        let red = theme.negative;
        let amber = theme.warning;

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
                        format!("Quarantined: {} threats", s.quarantined.len()),
                        if s.quarantined.is_empty() { muted } else { red },
                    ),
                    (
                        format!("Net Sentiment Index: {:+.2}", s.sentiment_index),
                        if s.sentiment_index >= 0.05 {
                            green
                        } else if s.sentiment_index <= -0.05 {
                            red
                        } else {
                            amber
                        },
                    ),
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
                            "3M DD: {:.1}% | Vol: {:.1}% ({})",
                            p.portfolio_est_drawdown_pct,
                            p.portfolio_ann_vol_pct,
                            if p.constraints_satisfied {
                                "OK"
                            } else {
                                "Adjusted"
                            }
                        ),
                        if p.constraints_satisfied { green } else { amber },
                    ),
                    (
                        format!(
                            "Capital ₹{:.0}k | Sharpe {:.2}",
                            p.virtual_capital_inr / 1000.0,
                            p.portfolio_sharpe_est
                        ),
                        normal,
                    ),
                    (
                        format!(
                            "{} Holdings ({})",
                            p.allocations.len(),
                            if p.empirical_series_used {
                                "Empirical Curve"
                            } else {
                                "Weighted"
                            }
                        ),
                        muted,
                    ),
                ]
            }
        }
    }

    // ---------------- Studio Inspector Views ----------------

    fn render_input_inspector(&mut self, ui: &mut egui::Ui, theme: &CanvasTheme) {
        styled_card(ui, theme, |ui| {
            ui.label(
                egui::RichText::new(self.presets[self.selected_preset_idx].description)
                    .small()
                    .color(theme.text_secondary),
            );
        });
        ui.add_space(8.0);

        ui.strong("Live & Historical Indian NSE Market Data (.NS)");
        ui.add_space(3.0);
        styled_card(ui, theme, |ui| {
            ui.label(
                egui::RichText::new(format!(
                    "Provider: {} ({})",
                    self.market_snapshot.source, self.market_snapshot.fetched_at
                ))
                .small()
                .color(theme.text_muted),
            );
            ui.add_space(4.0);
            egui::Grid::new("nse_quote_table")
                .striped(true)
                .num_columns(5)
                .spacing([8.0, 4.0])
                .show(ui, |ui| {
                    ui.label(egui::RichText::new("Ticker").small().strong());
                    ui.label(egui::RichText::new("Price (INR)").small().strong());
                    ui.label(egui::RichText::new("1D / 1M").small().strong());
                    ui.label(egui::RichText::new("3M DD").small().strong());
                    ui.label(egui::RichText::new("RSI-14").small().strong());
                    ui.end_row();

                    for q in &self.market_snapshot.quotes {
                        ui.strong(&q.ticker);
                        ui.label(format!("₹{:.2}", q.last_price_inr));
                        let chg_color = if q.day_change_pct >= 0.0 {
                            theme.positive
                        } else {
                            theme.negative
                        };
                        ui.label(
                            egui::RichText::new(format!(
                                "{:+.2}% / {:+.1}%",
                                q.day_change_pct, q.month_return_pct
                            ))
                            .small()
                            .color(chg_color),
                        );
                        ui.label(
                            egui::RichText::new(format!("{:.1}%", q.max_drawdown_3m_pct))
                                .small()
                                .color(theme.text_muted),
                        );
                        ui.label(
                            egui::RichText::new(format!("{:.0}", q.rsi_14))
                                .small()
                                .color(if q.rsi_14 >= 65.0 {
                                    theme.warning
                                } else if q.rsi_14 <= 38.0 {
                                    theme.negative
                                } else {
                                    theme.info
                                }),
                        );
                        ui.end_row();
                    }
                });
        });
        ui.add_space(8.0);

        ui.strong("Portfolio Risk Guardrails");
        ui.add_space(3.0);
        styled_card(ui, theme, |ui| {
            let mut changed = false;
            changed |= ui
                .add(
                    egui::Slider::new(&mut self.constraints.virtual_capital_inr, 100_000.0..=5_000_000.0)
                        .step_by(50_000.0)
                        .text("Portfolio Capital (₹)"),
                )
                .changed();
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
        ui.strong(format!(
            "Input News & Social Feeds ({} items)",
            self.feeds.len()
        ));
        ui.add_space(3.0);
        let mut remove_idx = None;
        for (i, item) in self.feeds.iter().enumerate() {
            styled_card(ui, theme, |ui| {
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
                        .color(theme.brand_accent),
                );
                ui.label(
                    egui::RichText::new(&item.content)
                        .small()
                        .color(theme.text_secondary),
                );
            });
            ui.add_space(4.0);
        }
        if let Some(idx) = remove_idx {
            self.feeds.remove(idx);
            self.rerun();
        }

        ui.add_space(6.0);
        styled_card(ui, theme, |ui| {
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

    fn render_sentinel_inspector(&self, ui: &mut egui::Ui, theme: &CanvasTheme) {
        let s = &self.result.sentinel;
        ui.columns(3, |cols| {
            kpi_tile(
                &mut cols[0],
                theme,
                "PASSED",
                &format!("{} docs", s.passed_passages.len()),
                theme.positive,
            );
            kpi_tile(
                &mut cols[1],
                theme,
                "QUARANTINED",
                &format!("{} threats", s.quarantined.len()),
                if s.quarantined.is_empty() {
                    theme.text_muted
                } else {
                    theme.negative
                },
            );
            kpi_tile(
                &mut cols[2],
                theme,
                "SENTIMENT INDEX",
                &format!("{:+.2}", s.sentiment_index),
                if s.sentiment_index >= 0.05 {
                    theme.positive
                } else if s.sentiment_index <= -0.05 {
                    theme.negative
                } else {
                    theme.warning
                },
            );
        });
        ui.add_space(8.0);

        ui.label(
            egui::RichText::new(format!("Quarantined Threats ({})", s.quarantined.len()))
                .strong()
                .color(theme.negative),
        );
        ui.add_space(3.0);
        if s.quarantined.is_empty() {
            styled_card(ui, theme, |ui| {
                ui.label("Zero adversarial or unverified items detected.");
            });
        } else {
            for q in &s.quarantined {
                styled_card(ui, theme, |ui| {
                    ui.label(
                        egui::RichText::new(q.reason.category())
                            .strong()
                            .color(theme.negative),
                    );
                    ui.label(
                        egui::RichText::new(format!("[{} | {}] {}", q.doc_id, q.source, q.title))
                            .strong(),
                    );
                    ui.label(egui::RichText::new(q.reason.detail()).small());
                    ui.label(
                        egui::RichText::new(format!("Excerpt: {}", q.snippet))
                            .small()
                            .color(theme.text_muted),
                    );
                });
                ui.add_space(4.0);
            }
        }

        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(format!(
                "Verified & Tagged Passages ({})",
                s.passed_passages.len()
            ))
            .strong()
            .color(theme.positive),
        );
        ui.add_space(3.0);
        for p in &s.passed_passages {
            styled_card(ui, theme, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(p.citation_tag())
                            .strong()
                            .color(theme.info),
                    );
                    ui.label(egui::RichText::new(&p.source).small().color(theme.text_muted));
                    let (stance, sc) = match p.stance_hint {
                        EvidenceStance::Positive => ("Positive", theme.positive),
                        EvidenceStance::Negative => ("Negative", theme.negative),
                        EvidenceStance::MacroNeutral => ("Macro / Neutral", theme.info),
                    };
                    ui.label(egui::RichText::new(format!("[{}]", stance)).small().color(sc));
                });
                ui.label(egui::RichText::new(&p.text).color(theme.text_secondary));
            });
            ui.add_space(4.0);
        }
    }

    fn render_debate_inspector(
        &self,
        ui: &mut egui::Ui,
        theme: &CanvasTheme,
        role: AgentRole,
        claims: &[DebateClaim],
    ) {
        ui.label(
            egui::RichText::new(format!("{} — {} Claim(s)", role.label(), claims.len())).strong(),
        );
        ui.add_space(4.0);
        if claims.is_empty() {
            styled_card(ui, theme, |ui| {
                ui.label("No claims submitted by this agent.");
            });
            return;
        }
        for c in claims {
            styled_card(ui, theme, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(&c.claim_id);
                    ui.label(
                        egui::RichText::new(format!("Confidence {:.0}%", c.confidence * 100.0))
                            .small()
                            .color(theme.text_muted),
                    );
                    match &c.citation {
                        Some(cite) => {
                            ui.label(
                                egui::RichText::new(cite.tag())
                                    .small()
                                    .strong()
                                    .color(theme.info),
                            );
                        }
                        None => {
                            ui.label(
                                egui::RichText::new("[UNCITED!]")
                                    .small()
                                    .strong()
                                    .color(theme.negative),
                            );
                        }
                    }
                });
                ui.add_space(2.0);
                ui.label(egui::RichText::new(&c.summary).color(theme.text_secondary));
            });
            ui.add_space(4.0);
        }
    }

    fn render_judge_inspector(&self, ui: &mut egui::Ui, theme: &CanvasTheme) {
        let j = &self.result.judge;
        let dir_color = match j.direction {
            MarketDirection::Bullish => theme.positive,
            MarketDirection::NeutralHold => theme.warning,
            MarketDirection::Bearish => theme.negative,
        };

        ui.columns(2, |cols| {
            kpi_tile(
                &mut cols[0],
                theme,
                "FINAL VERDICT",
                j.direction.label(),
                dir_color,
            );
            kpi_tile(
                &mut cols[1],
                theme,
                "CALIBRATED BULL PROB",
                &format!("{:.1}% (Brier {:.3})", j.calibrated_bull_prob * 100.0, j.expected_brier_score),
                theme.brand_accent,
            );
        });
        ui.add_space(6.0);

        styled_card(ui, theme, |ui| {
            ui.label(format!(
                "Verified Scores — Bull {:.2}  |  Bear {:.2}  |  Macro-Quant {:.2}",
                j.verified_bull_score, j.verified_bear_score, j.verified_macro_score
            ));
            ui.add_space(2.0);
            ui.label(
                egui::RichText::new(&j.forecast_statement)
                    .small()
                    .strong()
                    .color(theme.brand_accent),
            );
            ui.add_space(2.0);
            ui.label(
                egui::RichText::new(format!("{} | Tie-Breaker: {}", j.realized_brier_summary, j.tie_breaker_reason))
                    .small()
                    .color(if j.tie_breaker_triggered {
                        theme.warning
                    } else {
                        theme.text_muted
                    }),
            );
        });

        ui.add_space(8.0);
        ui.strong(format!(
            "Citation Cross-Verification Audit (Discarded: {})",
            j.discarded_count
        ));
        ui.add_space(3.0);
        for rec in &j.records {
            styled_card(ui, theme, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let status_color = match rec.status {
                        VerificationStatus::Verified => theme.positive,
                        VerificationStatus::DiscardedUncited
                        | VerificationStatus::DiscardedMismatch
                        | VerificationStatus::DiscardedDistorted => theme.negative,
                    };
                    ui.label(
                        egui::RichText::new(rec.status.label())
                            .strong()
                            .color(status_color),
                    );
                    ui.label(format!("[{}]", rec.claim.claim_id));
                    if let Some(c) = &rec.claim.citation {
                        ui.label(egui::RichText::new(c.tag()).strong().color(theme.info));
                    }
                });
                ui.label(
                    egui::RichText::new(&rec.note)
                        .small()
                        .color(theme.text_muted),
                );
                ui.label(egui::RichText::new(&rec.claim.summary).color(theme.text_secondary));
                if let Some(excerpt) = &rec.cited_excerpt {
                    ui.add_space(3.0);
                    ui.label(
                        egui::RichText::new(format!("Source Passage: \"{}\"", excerpt))
                            .small()
                            .color(theme.text_muted),
                    );
                }
            });
            ui.add_space(4.0);
        }
    }

    fn render_portfolio_inspector(&self, ui: &mut egui::Ui, theme: &CanvasTheme) {
        let p = &self.result.portfolio;

        ui.columns(3, |cols| {
            kpi_tile(
                &mut cols[0],
                theme,
                "GUARDRAILS",
                if p.constraints_satisfied {
                    "COMPLIANT"
                } else {
                    "CASH BUFFERED"
                },
                if p.constraints_satisfied {
                    theme.positive
                } else {
                    theme.warning
                },
            );
            kpi_tile(
                &mut cols[1],
                theme,
                if p.empirical_series_used {
                    "EMPIRICAL 3M DD"
                } else {
                    "EST. 3M DD"
                },
                &format!(
                    "{:.1}% / {:.1}%",
                    p.portfolio_est_drawdown_pct, self.constraints.max_drawdown_pct
                ),
                theme.teal,
            );
            kpi_tile(
                &mut cols[2],
                theme,
                "VOL / SHARPE",
                &format!("{:.1}% / {:.2}", p.portfolio_ann_vol_pct, p.portfolio_sharpe_est),
                theme.brand_accent,
            );
        });
        ui.add_space(6.0);

        // 100% Stacked Allocation Visual Bar
        styled_card(ui, theme, |ui| {
            ui.label(
                egui::RichText::new("Portfolio Composition Breakdown (100%)")
                    .small()
                    .strong(),
            );
            let (bar_rect, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), 14.0),
                egui::Sense::hover(),
            );
            let painter = ui.painter();
            painter.rect_filled(bar_rect, 4.0, theme.card_border);
            let palette = [
                theme.info,
                theme.brand_accent,
                theme.warning,
                theme.purple,
                theme.positive,
                theme.teal,
                theme.text_muted,
            ];
            let mut x = bar_rect.min.x;
            for (idx, alloc) in p.allocations.iter().enumerate() {
                let w = (alloc.weight_pct / 100.0).clamp(0.0, 1.0) * bar_rect.width();
                if w > 0.5 {
                    let seg = egui::Rect::from_min_size(
                        egui::pos2(x, bar_rect.min.y),
                        egui::vec2((w - 1.0).max(0.5), bar_rect.height()),
                    );
                    painter.rect_filled(seg, 2.0, palette[idx % palette.len()]);
                    x += w;
                }
            }

            ui.add_space(4.0);
            for note in &p.constraint_notes {
                ui.label(
                    egui::RichText::new(format!("• {}", note))
                        .small()
                        .color(theme.text_muted),
                );
            }
        });

        ui.add_space(8.0);
        ui.strong(format!(
            "Dynamic NSE Portfolio Allocation (Capital: ₹{:.0})",
            p.virtual_capital_inr
        ));
        ui.add_space(3.0);
        for alloc in &p.allocations {
            styled_card(ui, theme, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(format!("{} ({})", alloc.asset_name, alloc.ticker));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "{:.1}% (₹{:.0})",
                                alloc.weight_pct, alloc.allocated_inr
                            ))
                            .strong()
                            .color(theme.brand_accent),
                        );
                    });
                });
                ui.add(
                    egui::ProgressBar::new((alloc.weight_pct / 100.0).clamp(0.0, 1.0))
                        .desired_height(6.0),
                );
                let price_info = match (alloc.last_price_inr, alloc.month_return_pct) {
                    (Some(px), Some(m_ret)) => {
                        format!(
                            "₹{:.2} (~{:.1} sh) · 1M {:+.1}% | ",
                            px, alloc.shares_est, m_ret
                        )
                    }
                    _ => String::new(),
                };
                ui.label(
                    egui::RichText::new(format!(
                        "{}[{}] Sig {:+.2} · 3M DD {:.1}% | {}",
                        price_info,
                        alloc.sector,
                        alloc.signal_score,
                        alloc.est_max_drawdown_pct,
                        alloc.rationale
                    ))
                    .small()
                    .color(theme.text_muted),
                );
            });
            ui.add_space(4.0);
        }

        ui.add_space(8.0);
        ui.strong("Plain-English Explanation for Beginner Investors");
        ui.add_space(3.0);
        styled_card(ui, theme, |ui| {
            ui.label(egui::RichText::new(&p.beginner_explanation).color(theme.text_secondary));
        });

        ui.add_space(8.0);
        egui::Frame::none()
            .fill(theme.warning.linear_multiply(if theme.is_light() { 0.12 } else { 0.14 }))
            .rounding(egui::Rounding::same(8.0))
            .stroke(egui::Stroke::new(1.0_f32, theme.warning))
            .inner_margin(egui::Margin::same(10.0))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(&p.disclaimer)
                        .small()
                        .color(if theme.is_light() {
                            theme.text_primary
                        } else {
                            theme.warning
                        }),
                );
            });
    }
}

fn styled_card(ui: &mut egui::Ui, theme: &CanvasTheme, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none()
        .fill(theme.card_bg)
        .rounding(egui::Rounding::same(8.0))
        .stroke(egui::Stroke::new(1.0_f32, theme.card_border))
        .inner_margin(egui::Margin::same(10.0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add_contents(ui);
        });
}

fn kpi_tile(
    ui: &mut egui::Ui,
    theme: &CanvasTheme,
    caption: &str,
    value: &str,
    accent: egui::Color32,
) {
    egui::Frame::none()
        .fill(theme.card_bg)
        .rounding(egui::Rounding::same(8.0))
        .stroke(egui::Stroke::new(1.0_f32, accent.linear_multiply(0.65)))
        .inner_margin(egui::Margin::symmetric(10.0, 8.0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                egui::RichText::new(caption)
                    .size(10.0)
                    .strong()
                    .color(theme.text_muted),
            );
            ui.add_space(2.0);
            ui.label(egui::RichText::new(value).size(13.5).strong().color(accent));
        });
}

fn draw_canvas_ambient_backdrop(
    painter: &egui::Painter,
    rect: egui::Rect,
    theme: &CanvasTheme,
) {
    let min_dim = rect.width().min(rect.height());
    // Primary soft studio ambient orb
    painter.circle_filled(rect.center(), min_dim * 0.48, theme.canvas_vignette);

    // Secondary offset brand-accent & teal ambient washes for depth
    let wash_alpha = if theme.is_light() { 0.045 } else { 0.065 };
    painter.circle_filled(
        egui::pos2(
            rect.min.x + rect.width() * 0.22,
            rect.min.y + rect.height() * 0.26,
        ),
        min_dim * 0.36,
        theme.brand_accent.linear_multiply(wash_alpha),
    );
    painter.circle_filled(
        egui::pos2(
            rect.min.x + rect.width() * 0.78,
            rect.min.y + rect.height() * 0.72,
        ),
        min_dim * 0.34,
        theme.purple.linear_multiply(wash_alpha * 0.85),
    );
}

fn chamfered_rect_points(r: egui::Rect, cut: f32) -> Vec<egui::Pos2> {
    let c = cut.min(r.width() * 0.25).min(r.height() * 0.25);
    vec![
        egui::pos2(r.min.x + c, r.min.y),
        egui::pos2(r.max.x - c, r.min.y),
        egui::pos2(r.max.x, r.min.y + c),
        egui::pos2(r.max.x, r.max.y - c),
        egui::pos2(r.max.x - c, r.max.y),
        egui::pos2(r.min.x + c, r.max.y),
        egui::pos2(r.min.x, r.max.y - c),
        egui::pos2(r.min.x, r.min.y + c),
    ]
}

fn chamfered_top_band_points(r: egui::Rect, cut: f32) -> Vec<egui::Pos2> {
    let c = cut.min(r.width() * 0.25).min(r.height() * 0.8);
    vec![
        egui::pos2(r.min.x + c, r.min.y),
        egui::pos2(r.max.x - c, r.min.y),
        egui::pos2(r.max.x, r.min.y + c),
        egui::pos2(r.max.x, r.max.y),
        egui::pos2(r.min.x, r.max.y),
        egui::pos2(r.min.x, r.min.y + c),
    ]
}

fn draw_corner_brackets(
    painter: &egui::Painter,
    r: egui::Rect,
    arm: f32,
    stroke: egui::Stroke,
) {
    // Top-left
    painter.line_segment([r.left_top(), egui::pos2(r.min.x + arm, r.min.y)], stroke);
    painter.line_segment([r.left_top(), egui::pos2(r.min.x, r.min.y + arm)], stroke);
    // Top-right
    painter.line_segment([r.right_top(), egui::pos2(r.max.x - arm, r.min.y)], stroke);
    painter.line_segment([r.right_top(), egui::pos2(r.max.x, r.min.y + arm)], stroke);
    // Bottom-left
    painter.line_segment([r.left_bottom(), egui::pos2(r.min.x + arm, r.max.y)], stroke);
    painter.line_segment([r.left_bottom(), egui::pos2(r.min.x, r.max.y - arm)], stroke);
    // Bottom-right
    painter.line_segment([r.right_bottom(), egui::pos2(r.max.x - arm, r.max.y)], stroke);
    painter.line_segment([r.right_bottom(), egui::pos2(r.max.x, r.max.y - arm)], stroke);
}

fn draw_styled_port(
    painter: &egui::Painter,
    center: egui::Pos2,
    r: f32,
    bg: egui::Color32,
    accent: egui::Color32,
    style: CardStyle,
) {
    match style {
        CardStyle::ChamferedTech => {
            let pts = vec![
                egui::pos2(center.x, center.y - r * 1.15),
                egui::pos2(center.x + r * 1.15, center.y),
                egui::pos2(center.x, center.y + r * 1.15),
                egui::pos2(center.x - r * 1.15, center.y),
            ];
            painter.add(egui::Shape::convex_polygon(
                pts,
                bg,
                egui::Stroke::new(1.7_f32, accent),
            ));
            painter.circle_filled(center, r * 0.38, accent);
        }
        CardStyle::SwissEditorial => {
            let box_r = egui::Rect::from_center_size(center, egui::vec2(r * 1.85, r * 1.85));
            painter.rect(box_r, 2.2, bg, egui::Stroke::new(1.6_f32, accent));
            painter.rect_filled(box_r.shrink(r * 0.45), 1.0, accent);
        }
        CardStyle::NeonBloom => {
            painter.circle_filled(center, r * 1.5, accent.linear_multiply(0.24));
            painter.circle_filled(center, r, bg);
            painter.circle_stroke(center, r, egui::Stroke::new(1.9_f32, accent));
            painter.circle_filled(center, r * 0.48, accent);
        }
        _ => {
            painter.circle_filled(center, r, bg);
            painter.circle_stroke(center, r, egui::Stroke::new(1.8_f32, accent));
            painter.circle_filled(center, r * 0.45, accent);
        }
    }
}

fn draw_gallery_mini_canvas(
    painter: &egui::Painter,
    rect: egui::Rect,
    t: &CanvasTheme,
    highlighted: bool,
) {
    let outer_clip = painter.clip_rect().intersect(rect);
    if !outer_clip.is_positive() {
        return;
    }

    painter.rect(
        rect,
        7.0,
        t.canvas_bg,
        egui::Stroke::new(
            if highlighted { 1.3_f32 } else { 1.0_f32 },
            if highlighted {
                t.brand_accent.linear_multiply(0.8)
            } else {
                t.card_border.linear_multiply(0.7)
            },
        ),
    );
    let inner = rect.shrink(3.0);
    let inner_clip = painter.clip_rect().intersect(inner);
    if !inner_clip.is_positive() {
        return;
    }
    let clip = painter.with_clip_rect(inner_clip);
    clip.circle_filled(inner.center(), inner.height() * 0.7, t.canvas_vignette);

    // Mini grid texture sample
    match t.grid_style {
        GridStyle::Dots => {
            let mut x = inner.min.x + 8.0;
            while x < inner.max.x {
                let mut y = inner.min.y + 8.0;
                while y < inner.max.y {
                    clip.circle_filled(egui::pos2(x, y), 1.0, t.grid_major);
                    y += 12.0;
                }
                x += 14.0;
            }
        }
        GridStyle::Lines => {
            let mut x = inner.min.x + 14.0;
            while x < inner.max.x {
                clip.line_segment(
                    [egui::pos2(x, inner.min.y), egui::pos2(x, inner.max.y)],
                    egui::Stroke::new(0.8_f32, t.grid_minor),
                );
                x += 18.0;
            }
            let mut y = inner.min.y + 13.0;
            while y < inner.max.y {
                clip.line_segment(
                    [egui::pos2(inner.min.x, y), egui::pos2(inner.max.x, y)],
                    egui::Stroke::new(0.8_f32, t.grid_minor),
                );
                y += 16.0;
            }
        }
        GridStyle::Crosshairs => {
            let mut x = inner.min.x + 16.0;
            while x < inner.max.x {
                let mut y = inner.min.y + 15.0;
                while y < inner.max.y {
                    let st = egui::Stroke::new(0.9_f32, t.grid_major);
                    clip.line_segment([egui::pos2(x - 2.5, y), egui::pos2(x + 2.5, y)], st);
                    clip.line_segment([egui::pos2(x, y - 2.5), egui::pos2(x, y + 2.5)], st);
                    y += 22.0;
                }
                x += 26.0;
            }
        }
        GridStyle::HexMatrix => {
            let r = 10.0_f32;
            let dx = 1.5 * r;
            let dy = 1.732 * r;
            let mut col = 0;
            let mut x = inner.min.x + 8.0;
            while x < inner.max.x + r {
                let y_off = if col % 2 == 1 { dy * 0.5 } else { 0.0 };
                let mut y = inner.min.y + y_off;
                while y < inner.max.y + r {
                    draw_hex_outline(&clip, egui::pos2(x, y), r, egui::Stroke::new(0.8_f32, t.grid_major));
                    y += dy;
                }
                x += dx;
                col += 1;
            }
        }
        GridStyle::Isometric => {
            let st = egui::Stroke::new(0.8_f32, t.grid_minor);
            let mut k = -60.0;
            while k < inner.width() + 60.0 {
                clip.line_segment(
                    [
                        egui::pos2(inner.min.x + k, inner.min.y),
                        egui::pos2(inner.min.x + k + 75.0, inner.max.y),
                    ],
                    st,
                );
                clip.line_segment(
                    [
                        egui::pos2(inner.min.x + k + 75.0, inner.min.y),
                        egui::pos2(inner.min.x + k, inner.max.y),
                    ],
                    st,
                );
                k += 24.0;
            }
        }
        GridStyle::RadarRings => {
            let c = inner.center();
            for rad in [14.0, 28.0, 44.0, 62.0] {
                clip.circle_stroke(c, rad, egui::Stroke::new(0.85_f32, t.grid_major));
            }
            clip.line_segment(
                [egui::pos2(inner.min.x, c.y), egui::pos2(inner.max.x, c.y)],
                egui::Stroke::new(0.7_f32, t.grid_minor),
            );
        }
        GridStyle::CircuitBoard => {
            let st = egui::Stroke::new(0.9_f32, t.grid_major);
            let mut x = inner.min.x + 14.0;
            while x < inner.max.x - 14.0 {
                clip.line_segment([egui::pos2(x, inner.min.y + 10.0), egui::pos2(x + 8.0, inner.min.y + 18.0)], st);
                clip.circle_stroke(egui::pos2(x + 8.0, inner.min.y + 18.0), 1.8, st);
                x += 28.0;
            }
        }
        GridStyle::EditorialClean => {
            draw_corner_brackets(&clip, inner.shrink(4.0), 7.0, egui::Stroke::new(1.0_f32, t.grid_major));
        }
    }

    // Two miniature node cards + wire preview showing CardStyle and WireStyle
    let n1 = egui::Rect::from_min_size(
        egui::pos2(inner.min.x + 16.0, inner.center().y - 16.0),
        egui::vec2(88.0, 32.0),
    );
    let n2 = egui::Rect::from_min_size(
        egui::pos2(inner.max.x - 104.0, inner.center().y - 16.0),
        egui::vec2(88.0, 32.0),
    );
    let p_from = egui::pos2(n1.max.x, n1.center().y);
    let p_to = egui::pos2(n2.min.x, n2.center().y);

    match t.wire_style {
        WireStyle::MetroChamfer => {
            let mid_x = (p_from.x + p_to.x) * 0.5;
            let pts = vec![
                p_from,
                egui::pos2(mid_x - 7.0, p_from.y),
                egui::pos2(mid_x + 7.0, p_to.y),
                p_to,
            ];
            clip.add(egui::Shape::line(pts, egui::Stroke::new(1.7_f32, t.brand_accent)));
            clip.circle_filled(egui::pos2(mid_x, p_from.y), 2.3, t.brand_accent);
        }
        WireStyle::TwinStrand => {
            for dy in [-2.0_f32, 2.0_f32] {
                clip.line_segment(
                    [
                        egui::pos2(p_from.x, p_from.y + dy),
                        egui::pos2(p_to.x, p_to.y + dy),
                    ],
                    egui::Stroke::new(1.25_f32, t.brand_accent),
                );
            }
        }
        WireStyle::BezierGlow => {
            clip.line_segment(
                [p_from, p_to],
                egui::Stroke::new(3.8_f32, t.brand_accent.linear_multiply(0.2)),
            );
            clip.line_segment([p_from, p_to], egui::Stroke::new(1.7_f32, t.brand_accent));
        }
    }

    for (nr, acc) in [(n1, t.brand_accent), (n2, t.purple)] {
        match t.card_style {
            CardStyle::ChamferedTech => {
                clip.add(egui::Shape::convex_polygon(
                    chamfered_rect_points(nr, 5.0),
                    t.card_bg,
                    egui::Stroke::new(1.2_f32, acc),
                ));
            }
            CardStyle::NeonBloom => {
                clip.rect_stroke(
                    nr.expand(2.0),
                    6.0,
                    egui::Stroke::new(2.0_f32, acc.linear_multiply(0.32)),
                );
                clip.rect(nr, 5.0, t.card_bg, egui::Stroke::new(1.2_f32, acc));
            }
            CardStyle::ExecutiveSpine => {
                clip.rect(nr, 5.0, t.card_bg, egui::Stroke::new(1.1_f32, t.card_border));
                let sp = egui::Rect::from_min_size(
                    egui::pos2(nr.min.x + 1.0, nr.min.y + 3.0),
                    egui::vec2(3.0, nr.height() - 6.0),
                );
                clip.rect_filled(sp, 1.5, acc);
            }
            CardStyle::SwissEditorial => {
                clip.rect(nr, 2.5, t.card_bg, egui::Stroke::new(1.1_f32, acc));
            }
            CardStyle::Glassmorphic => {
                clip.rect(nr, 5.5, t.card_bg, egui::Stroke::new(1.15_f32, acc));
            }
        }
        let hdr = egui::Rect::from_min_size(nr.min + egui::vec2(6.0, 5.0), egui::vec2(nr.width() - 12.0, 5.0));
        clip.rect_filled(hdr, 2.0, acc.linear_multiply(0.45));
        let line1 = egui::Rect::from_min_size(nr.min + egui::vec2(6.0, 15.0), egui::vec2(nr.width() * 0.65, 3.5));
        clip.rect_filled(line1, 1.5, t.text_muted.linear_multiply(0.55));
        let bar = egui::Rect::from_min_size(nr.min + egui::vec2(6.0, 23.0), egui::vec2(nr.width() * 0.48, 3.5));
        clip.rect_filled(bar, 1.5, t.positive);
    }
}

fn draw_hex_outline(painter: &egui::Painter, center: egui::Pos2, r: f32, stroke: egui::Stroke) {
    let mut pts = Vec::with_capacity(7);
    for i in 0..=6 {
        let angle = (i % 6) as f32 * std::f32::consts::FRAC_PI_3;
        pts.push(egui::pos2(
            center.x + r * angle.cos(),
            center.y + r * angle.sin(),
        ));
    }
    painter.add(egui::Shape::line(pts, stroke));
}

fn draw_canvas_grid(
    painter: &egui::Painter,
    rect: egui::Rect,
    pan: egui::Vec2,
    zoom: f32,
    theme: &CanvasTheme,
) {
    let step = (24.0 * zoom).max(12.0);
    let major_every = 5_i32;

    let start_ix = ((-pan.x) / step).floor() as i32;
    let start_iy = ((-pan.y) / step).floor() as i32;
    let cols = (rect.width() / step).ceil() as i32 + 2;
    let rows = (rect.height() / step).ceil() as i32 + 2;

    match theme.grid_style {
        GridStyle::Dots => {
            for dx in 0..cols {
                let ix = start_ix + dx;
                let x = rect.min.x + pan.x + (ix as f32) * step;
                if x < rect.min.x || x > rect.max.x {
                    continue;
                }
                for dy in 0..rows {
                    let iy = start_iy + dy;
                    let y = rect.min.y + pan.y + (iy as f32) * step;
                    if y < rect.min.y || y > rect.max.y {
                        continue;
                    }
                    let is_major =
                        ix.rem_euclid(major_every) == 0 && iy.rem_euclid(major_every) == 0;
                    if is_major {
                        painter.circle_stroke(
                            egui::pos2(x, y),
                            3.1,
                            egui::Stroke::new(0.85_f32, theme.grid_major),
                        );
                        painter.circle_filled(egui::pos2(x, y), 1.45, theme.brand_accent.linear_multiply(0.55));
                    } else {
                        painter.circle_filled(egui::pos2(x, y), 1.05, theme.grid_minor);
                    }
                }
            }
        }
        GridStyle::Lines => {
            for dx in 0..cols {
                let ix = start_ix + dx;
                let x = rect.min.x + pan.x + (ix as f32) * step;
                if x >= rect.min.x && x <= rect.max.x {
                    let c = if ix.rem_euclid(major_every) == 0 {
                        theme.grid_major
                    } else {
                        theme.grid_minor
                    };
                    painter.line_segment(
                        [egui::pos2(x, rect.min.y), egui::pos2(x, rect.max.y)],
                        egui::Stroke::new(1.0_f32, c),
                    );
                }
            }
            for dy in 0..rows {
                let iy = start_iy + dy;
                let y = rect.min.y + pan.y + (iy as f32) * step;
                if y >= rect.min.y && y <= rect.max.y {
                    let c = if iy.rem_euclid(major_every) == 0 {
                        theme.grid_major
                    } else {
                        theme.grid_minor
                    };
                    painter.line_segment(
                        [egui::pos2(rect.min.x, y), egui::pos2(rect.max.x, y)],
                        egui::Stroke::new(1.0_f32, c),
                    );
                }
            }
        }
        GridStyle::Crosshairs => {
            for dx in 0..cols {
                let ix = start_ix + dx;
                let x = rect.min.x + pan.x + (ix as f32) * step;
                if x < rect.min.x || x > rect.max.x {
                    continue;
                }
                for dy in 0..rows {
                    let iy = start_iy + dy;
                    let y = rect.min.y + pan.y + (iy as f32) * step;
                    if y < rect.min.y || y > rect.max.y {
                        continue;
                    }
                    let is_major =
                        ix.rem_euclid(major_every) == 0 && iy.rem_euclid(major_every) == 0;
                    if is_major {
                        let arm = 4.2;
                        let st = egui::Stroke::new(1.15_f32, theme.grid_major);
                        painter.line_segment([egui::pos2(x - arm, y), egui::pos2(x + arm, y)], st);
                        painter.line_segment([egui::pos2(x, y - arm), egui::pos2(x, y + arm)], st);
                    } else {
                        painter.circle_filled(egui::pos2(x, y), 0.9, theme.grid_minor);
                    }
                }
            }
        }
        GridStyle::HexMatrix => {
            let hex_r = (30.0 * zoom).max(16.0);
            let dx_step = 1.5 * hex_r;
            let dy_step = 1.732_050_8 * hex_r;
            let c_start = ((-pan.x) / dx_step).floor() as i32 - 1;
            let r_start = ((-pan.y) / dy_step).floor() as i32 - 1;
            let c_cnt = (rect.width() / dx_step).ceil() as i32 + 3;
            let r_cnt = (rect.height() / dy_step).ceil() as i32 + 3;
            let st = egui::Stroke::new(0.95_f32, theme.grid_minor);
            let major_st = egui::Stroke::new(1.05_f32, theme.grid_major);

            for dc in 0..c_cnt {
                let ic = c_start + dc;
                let x = rect.min.x + pan.x + (ic as f32) * dx_step;
                let y_shift = if ic.rem_euclid(2) == 1 {
                    dy_step * 0.5
                } else {
                    0.0
                };
                for dr in 0..r_cnt {
                    let ir = r_start + dr;
                    let y = rect.min.y + pan.y + (ir as f32) * dy_step + y_shift;
                    let is_accent = ic.rem_euclid(4) == 0 && ir.rem_euclid(4) == 0;
                    draw_hex_outline(
                        painter,
                        egui::pos2(x, y),
                        hex_r,
                        if is_accent { major_st } else { st },
                    );
                }
            }
        }
        GridStyle::Isometric => {
            let iso_step = (42.0 * zoom).max(22.0);
            let h = rect.height();
            let shear = h * 0.577_35;
            let span = rect.width() + shear * 2.0;
            let k_start = (((-pan.x - shear) / iso_step).floor() as i32) - 2;
            let k_cnt = (span / iso_step).ceil() as i32 + 4;

            for dk in 0..k_cnt {
                let ik = k_start + dk;
                let x0 = rect.min.x + (pan.x.rem_euclid(iso_step)) + (ik as f32) * iso_step;
                let st = if ik.rem_euclid(4) == 0 {
                    egui::Stroke::new(1.05_f32, theme.grid_major)
                } else {
                    egui::Stroke::new(0.85_f32, theme.grid_minor)
                };
                painter.line_segment(
                    [egui::pos2(x0, rect.min.y), egui::pos2(x0 + shear, rect.max.y)],
                    st,
                );
                painter.line_segment(
                    [egui::pos2(x0 + shear, rect.min.y), egui::pos2(x0, rect.max.y)],
                    st,
                );
            }
        }
        GridStyle::RadarRings => {
            let world_center = egui::pos2(
                rect.min.x + pan.x + 730.0 * zoom,
                rect.min.y + pan.y + 275.0 * zoom,
            );
            let ring_step = (95.0 * zoom).max(45.0);
            for i in 1..=14 {
                let rad = i as f32 * ring_step;
                let st = if i % 3 == 0 {
                    egui::Stroke::new(1.15_f32, theme.grid_major)
                } else {
                    egui::Stroke::new(0.85_f32, theme.grid_minor)
                };
                painter.circle_stroke(world_center, rad, st);
            }
            for deg in [0.0_f32, 30.0, 60.0, 90.0, 120.0, 150.0] {
                let a = deg.to_radians();
                let dir = egui::vec2(a.cos(), a.sin()) * 2200.0;
                painter.line_segment(
                    [world_center - dir, world_center + dir],
                    egui::Stroke::new(0.85_f32, theme.grid_minor),
                );
            }
        }
        GridStyle::CircuitBoard => {
            let pcb_step = (48.0 * zoom).max(24.0);
            let sx = ((-pan.x) / pcb_step).floor() as i32;
            let sy = ((-pan.y) / pcb_step).floor() as i32;
            let cx = (rect.width() / pcb_step).ceil() as i32 + 2;
            let cy = (rect.height() / pcb_step).ceil() as i32 + 2;
            let trace_st = egui::Stroke::new(1.0_f32, theme.grid_minor);
            let pad_st = egui::Stroke::new(1.1_f32, theme.grid_major);

            for dx in 0..cx {
                let ix = sx + dx;
                let x = rect.min.x + pan.x + (ix as f32) * pcb_step;
                for dy in 0..cy {
                    let iy = sy + dy;
                    let y = rect.min.y + pan.y + (iy as f32) * pcb_step;
                    let p = egui::pos2(x, y);
                    if (ix + iy).rem_euclid(3) == 0 {
                        let jog = 11.0 * zoom;
                        let p2 = egui::pos2(x + jog, y + jog);
                        let p3 = egui::pos2(x + jog * 2.1, y + jog);
                        painter.line_segment([p, p2], trace_st);
                        painter.line_segment([p2, p3], trace_st);
                        painter.circle_stroke(p, 2.2, pad_st);
                        painter.circle_filled(p3, 1.5, theme.grid_major);
                    } else {
                        painter.circle_filled(p, 0.95, theme.grid_minor);
                    }
                }
            }
        }
        GridStyle::EditorialClean => {
            // Subtle spacious architectural crop ticks + outer editorial frame corners
            let wide_step = (60.0 * zoom).max(30.0);
            let sx = ((-pan.x) / wide_step).floor() as i32;
            let sy = ((-pan.y) / wide_step).floor() as i32;
            let cx = (rect.width() / wide_step).ceil() as i32 + 2;
            let cy = (rect.height() / wide_step).ceil() as i32 + 2;
            let st = egui::Stroke::new(0.95_f32, theme.grid_minor);

            for dx in 0..cx {
                let ix = sx + dx;
                let x = rect.min.x + pan.x + (ix as f32) * wide_step;
                for dy in 0..cy {
                    let iy = sy + dy;
                    let y = rect.min.y + pan.y + (iy as f32) * wide_step;
                    painter.line_segment([egui::pos2(x - 2.2, y), egui::pos2(x + 2.2, y)], st);
                    painter.line_segment([egui::pos2(x, y - 2.2), egui::pos2(x, y + 2.2)], st);
                }
            }
            draw_corner_brackets(
                painter,
                rect.shrink(14.0),
                18.0,
                egui::Stroke::new(1.3_f32, theme.grid_major),
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_bezier_wire(
    painter: &egui::Painter,
    from: egui::Pos2,
    to: egui::Pos2,
    color: egui::Color32,
    label: &str,
    zoom: f32,
    dashed: bool,
    pulse_t: Option<f32>,
    theme: &CanvasTheme,
) {
    if !dashed && theme.wire_style == WireStyle::MetroChamfer {
        draw_metro_chamfer_wire(painter, from, to, color, label, zoom, pulse_t, theme);
        return;
    }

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
        theme,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_metro_chamfer_wire(
    painter: &egui::Painter,
    from: egui::Pos2,
    to: egui::Pos2,
    color: egui::Color32,
    label: &str,
    zoom: f32,
    pulse_t: Option<f32>,
    theme: &CanvasTheme,
) {
    let mid_x = (from.x + to.x) * 0.5;
    let dy = to.y - from.y;
    let chamfer = (dy.abs() * 0.35).min(((to.x - from.x).abs() * 0.25).max(8.0 * zoom));
    let sign_x = if to.x >= from.x { 1.0 } else { -1.0 };

    let p1 = egui::pos2(mid_x - chamfer * sign_x, from.y);
    let p2 = egui::pos2(mid_x + chamfer * sign_x, to.y);
    let pts = vec![from, p1, p2, to];

    let glow = egui::Stroke::new((4.8 * zoom).max(2.0), color.linear_multiply(0.16));
    painter.add(egui::Shape::line(pts.clone(), glow));
    painter.add(egui::Shape::line(
        pts.clone(),
        egui::Stroke::new((2.1 * zoom).max(1.1), color),
    ));

    // Metro junction solder nodes at bend points
    if dy.abs() > 4.0 {
        painter.circle_filled(p1, 2.4 * zoom, color);
        painter.circle_filled(p2, 2.4 * zoom, color);
    }

    if let Some(t) = pulse_t {
        let pulse_pos = sample_polyline(&pts, t.clamp(0.0, 1.0));
        painter.circle_filled(
            pulse_pos,
            8.0 * zoom,
            theme.brand_accent.linear_multiply(0.35),
        );
        painter.circle_filled(pulse_pos, 4.2 * zoom, theme.brand_accent);
    }

    draw_wire_arrowhead_and_pill(painter, p2, to, sample_polyline(&pts, 0.5), color, label, zoom, theme);
}

fn sample_polyline(pts: &[egui::Pos2], t: f32) -> egui::Pos2 {
    if pts.len() < 2 {
        return pts.first().copied().unwrap_or(egui::Pos2::ZERO);
    }
    let lengths: Vec<f32> = pts.windows(2).map(|w| w[0].distance(w[1])).collect();
    let total: f32 = lengths.iter().sum();
    if total <= f32::EPSILON {
        return pts[0];
    }
    let mut target = total * t;
    for (w, &seg_len) in pts.windows(2).zip(&lengths) {
        if target <= seg_len {
            let local_t = if seg_len > 0.0 { target / seg_len } else { 0.0 };
            return w[0].lerp(w[1], local_t);
        }
        target -= seg_len;
    }
    *pts.last().unwrap()
}

#[allow(clippy::too_many_arguments)]
fn draw_wire_arrowhead_and_pill(
    painter: &egui::Painter,
    prev: egui::Pos2,
    tip: egui::Pos2,
    mid: egui::Pos2,
    color: egui::Color32,
    label: &str,
    zoom: f32,
    theme: &CanvasTheme,
) {
    let delta = tip - prev;
    let dir = if delta.length_sq() > 0.001 {
        delta.normalized()
    } else {
        egui::vec2(1.0, 0.0)
    };
    let perp = egui::vec2(-dir.y, dir.x);
    let arrow_len = 8.4 * zoom;
    let arrow_w = 4.7 * zoom;
    let left = tip - dir * arrow_len + perp * arrow_w;
    let right = tip - dir * arrow_len - perp * arrow_w;
    painter.add(egui::Shape::convex_polygon(
        vec![tip, left, right],
        color,
        egui::Stroke::NONE,
    ));

    if !label.is_empty() {
        let font = egui::FontId::proportional((10.5 * zoom).max(8.0));
        let galley = painter.layout_no_wrap(label.to_string(), font, theme.text_primary);
        let pill_rect = egui::Rect::from_center_size(
            mid,
            galley.size() + egui::vec2(11.5 * zoom, 4.8 * zoom),
        );
        painter.rect(
            pill_rect,
            4.8 * zoom,
            theme.pill_bg,
            egui::Stroke::new(1.0_f32, color.linear_multiply(0.74)),
        );
        painter.galley(
            pill_rect.min + egui::vec2(5.7 * zoom, 2.3 * zoom),
            galley,
            theme.text_primary,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_bezier_points(
    painter: &egui::Painter,
    pts: [egui::Pos2; 4],
    color: egui::Color32,
    label: &str,
    zoom: f32,
    dashed: bool,
    pulse_t: Option<f32>,
    theme: &CanvasTheme,
) {
    let segments = 28;
    let mut curve_pts = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let t = i as f32 / segments as f32;
        curve_pts.push(eval_cubic_bezier(pts, t));
    }

    if !dashed && theme.wire_style == WireStyle::TwinStrand {
        let glow_stroke = egui::Stroke::new((6.0 * zoom).max(2.5), color.linear_multiply(0.14));
        painter.add(egui::Shape::line(curve_pts.clone(), glow_stroke));

        let offset = (2.1 * zoom).max(1.2);
        let mut strand_a = Vec::with_capacity(curve_pts.len());
        let mut strand_b = Vec::with_capacity(curve_pts.len());
        for i in 0..curve_pts.len() {
            let p_prev = curve_pts[i.saturating_sub(1)];
            let p_next = curve_pts[(i + 1).min(curve_pts.len() - 1)];
            let tang = (p_next - p_prev).normalized();
            let norm = egui::vec2(-tang.y, tang.x) * offset;
            strand_a.push(curve_pts[i] + norm);
            strand_b.push(curve_pts[i] - norm);
        }
        let strand_stroke = egui::Stroke::new((1.45 * zoom).max(0.9), color);
        painter.add(egui::Shape::line(strand_a, strand_stroke));
        painter.add(egui::Shape::line(
            strand_b,
            egui::Stroke::new((1.25 * zoom).max(0.85), color.linear_multiply(0.75)),
        ));
    } else {
        // Subtle soft glow under active solid wires
        if !dashed {
            let glow_stroke =
                egui::Stroke::new((5.2 * zoom).max(2.0), color.linear_multiply(0.17));
            painter.add(egui::Shape::line(curve_pts.clone(), glow_stroke));
        }

        let stroke = egui::Stroke::new((2.1 * zoom).max(1.0), color);
        if dashed {
            for pair in curve_pts.chunks(2) {
                if pair.len() == 2 {
                    painter.line_segment([pair[0], pair[1]], stroke);
                }
            }
        } else {
            painter.add(egui::Shape::line(curve_pts.clone(), stroke));
        }
    }

    if let Some(t) = pulse_t {
        let pulse_pos = eval_cubic_bezier(pts, t.clamp(0.0, 1.0));
        painter.circle_filled(
            pulse_pos,
            8.2 * zoom,
            theme.brand_accent.linear_multiply(0.36),
        );
        painter.circle_filled(pulse_pos, 4.3 * zoom, theme.brand_accent);
    }

    draw_wire_arrowhead_and_pill(
        painter,
        curve_pts[segments - 1],
        pts[3],
        eval_cubic_bezier(pts, 0.5),
        color,
        label,
        zoom,
        theme,
    );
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

fn load_brand_icon_texture(ctx: &egui::Context) -> egui::TextureHandle {
    const ICON_RGBA: &[u8] = include_bytes!("../assets/window_icon_128.rgba");
    let image = egui::ColorImage::from_rgba_unmultiplied([128, 128], ICON_RGBA);
    ctx.load_texture("moirai_brand_icon", image, egui::TextureOptions::LINEAR)
}

/// Loads clean Windows UI fonts supporting INR symbol (₹), crisp Western typography, and Korean glyphs.
fn setup_system_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut loaded_any = false;

    for (key, path, insert_front) in [
        ("system_ui_font", r"C:\Windows\Fonts\segoeui.ttf", true),
        ("korean_ui_font", r"C:\Windows\Fonts\malgun.ttf", false),
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(key.to_owned(), egui::FontData::from_owned(bytes).into());
            let fam = fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default();
            if insert_front {
                fam.insert(0, key.to_owned());
            } else {
                fam.push(key.to_owned());
            }
            loaded_any = true;
        }
    }

    if loaded_any {
        ctx.set_fonts(fonts);
    }
}
