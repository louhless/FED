#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod highlighting;
mod jobs;
mod launch;

const RELEASE_LABEL: &str = "Alpha 1a";

fn main() -> eframe::Result {
    let launch = launch::LaunchOptions::parse(std::env::args_os().skip(1))
        .map_err(|error| eframe::Error::AppCreation(error.into()))?;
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
        Box::new(move |cc| Ok(Box::new(app::Fed::new(cc, launch)))),
    )
}
