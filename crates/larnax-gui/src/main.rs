//! Larnax: the desktop app.

// No console window behind the app in release builds on Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod pane;
mod rain;
mod servers;
mod settings;
mod sound;
mod theme;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Larnax")
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([820.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Larnax",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
