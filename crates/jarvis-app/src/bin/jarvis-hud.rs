//! Launches the HUD directly (no console window on Windows).
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    jarvis_app::init_logging();
    let overrides = jarvis_app::session::Overrides::default();
    if let Err(e) = jarvis_app::gui::run(overrides) {
        eprintln!("J.A.R.V.I.S.: {e:#}");
        std::process::exit(1);
    }
}
