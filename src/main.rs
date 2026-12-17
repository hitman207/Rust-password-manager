#![windows_subsystem = "windows"]

mod app;
mod clipboard;
mod crypto;
mod generator;
mod models;
mod session;
mod storage;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([960.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Vault",
        options,
        Box::new(|_cc| Ok(Box::new(app::VaultApp::new()))),
    )
}
