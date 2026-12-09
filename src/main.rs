#![cfg_attr(all(target_os = "windows", not(test)), windows_subsystem = "windows")]

mod agents;
mod ai_client;
mod app;
mod market_data;
mod models;
#[cfg(test)]
mod qc_qa_tests;
mod scenarios;
mod theme;

use std::sync::Arc;

use app::MoiraiFlowApp;
use eframe::egui;

fn load_app_icon() -> Arc<egui::IconData> {
    const ICON_RGBA: &[u8] = include_bytes!("../assets/window_icon_128.rgba");
    Arc::new(egui::IconData {
        rgba: ICON_RGBA.to_vec(),
        width: 128,
        height: 128,
    })
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1440.0, 860.0])
            .with_min_inner_size([960.0, 640.0])
            .with_title("MoiraiFlow — Multi-Agent Canvas Studio")
            .with_icon(load_app_icon()),
        ..Default::default()
    };

    eframe::run_native(
        "MoiraiFlow",
        options,
        Box::new(|cc| Ok(Box::new(MoiraiFlowApp::new(cc)))),
    )
}
