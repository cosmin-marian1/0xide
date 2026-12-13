mod app;
mod ascii_viz;
mod theme;

pub use app::{EngineBridge, MockEngineBridge, OxideApp};

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("0xide — Vocal Studio")
            .with_inner_size([1400.0, 860.0])
            .with_min_inner_size([1024.0, 680.0]),
        ..Default::default()
    };

    eframe::run_native(
        "0xide",
        options,
        Box::new(|cc| {
            theme::apply_theme(&cc.egui_ctx);
            Ok(Box::new(OxideApp::new(Box::new(
                MockEngineBridge::default(),
            ))))
        }),
    )
}
