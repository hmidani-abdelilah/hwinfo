#[cfg(feature = "gui")]
fn main() -> eframe::Result<()> {
    use hwinfo::core::logging;
    use hwinfo::gui::app::HwApp;
    use std::time::Duration;

    if let Err(e) = logging::init(&std::path::PathBuf::from("hwinfo.log")) {
        eprintln!("warning: could not open log file: {e}");
    }

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1024.0, 680.0])
            .with_title("hwinfo"),
        ..Default::default()
    };
    eframe::run_native(
        "hwinfo",
        options,
        Box::new(|_cc| Ok(Box::new(HwApp::new(Duration::from_millis(1000))))),
    )
}

#[cfg(not(feature = "gui"))]
fn main() {
    eprintln!("hwinfo-gui requires the 'gui' feature (build with --features gui)");
}
