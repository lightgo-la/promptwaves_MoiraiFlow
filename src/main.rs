mod agents;
mod ai_client;
mod app;
mod market_data;
mod models;
mod scenarios;
mod theme;

use app::MoiraiFlowApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1440.0, 860.0])
            .with_min_inner_size([960.0, 640.0])
            .with_title("MoiraiFlow — Multi-Agent Canvas GUI"),
        ..Default::default()
    };

    eframe::run_native(
        "MoiraiFlow",
        options,
        Box::new(|cc| Ok(Box::new(MoiraiFlowApp::new(cc)))),
    )
}
