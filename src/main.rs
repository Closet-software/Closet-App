//! Closet is a small website editor built with egui.

mod app;
mod misc;
mod settings;
mod ui;
use app::MyApp;
use eframe::egui;
use ui::theme;

/// The name shown in the window title and the About window.
pub const APP_NAME: &str = "Closet";

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([760.0, 480.0])
            .with_decorations(cfg!(target_os = "macos")), //keep macos icons
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(MyApp::new(cc)))
        }),
    )
}
