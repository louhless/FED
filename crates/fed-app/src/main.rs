#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod highlighting;
mod jobs;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("FED — Fast Editor :D")
            .with_inner_size([1320.0, 860.0])
            .with_min_inner_size([760.0, 480.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "FED — Fast Editor :D",
        options,
        Box::new(|cc| Ok(Box::new(app::Fed::new(cc)))),
    )
}
