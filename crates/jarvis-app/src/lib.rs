//! J.A.R.V.I.S. application: HUD (egui), terminal chat and hands-free voice.

pub mod banner;
pub mod cli;
#[cfg(feature = "gui")]
pub mod gui;
pub mod session;

pub fn init_logging() {
    let filter = tracing_subscriber::EnvFilter::try_from_env("JARVIS_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn,jarvis=info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).with_target(false).try_init();
}
