//! `jarvis` — J.A.R.V.I.S. command line entry point.

use anyhow::Result;
use clap::{Parser, Subcommand};
use jarvis_app::{cli, session};
use jarvis_core::{Config, Lang};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "jarvis",
    version,
    about = "J.A.R.V.I.S. — asistente de IA avanzado / advanced AI assistant",
    long_about = "J.A.R.V.I.S. — asistente personal de IA / personal AI assistant.\n\
                  Sin subcomando abre el HUD gráfico. Without a subcommand it opens the graphical HUD."
)]
struct Args {
    /// AI provider id from config (claude, claude-opus, ollama, openai, gemini, groq, …)
    #[arg(short, long, global = true)]
    provider: Option<String>,
    /// Model override for the selected provider
    #[arg(short, long, global = true)]
    model: Option<String>,
    /// Language: es | en
    #[arg(short, long, global = true)]
    lang: Option<String>,
    /// Do not speak replies
    #[arg(long, global = true)]
    mute: bool,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Graphical HUD (default)
    Gui,
    /// Interactive terminal chat / chat en terminal
    Chat,
    /// One-shot question / pregunta directa
    Ask {
        text: Vec<String>,
        /// Attach image files
        #[arg(short, long)]
        image: Vec<PathBuf>,
        /// Attach a screenshot of the screen
        #[arg(short, long)]
        screenshot: bool,
        /// Speak the answer
        #[arg(long)]
        speak: bool,
    },
    /// Hands-free voice mode with wake word "Jarvis" / modo manos libres
    Voice,
    /// Speak a text with the configured voice
    Say { text: Vec<String> },
    /// List models of a provider
    Models { provider: Option<String> },
    /// Check API keys, microphone, voices and integrations
    Doctor,
    /// Configuration file helpers
    Config {
        #[command(subcommand)]
        action: Option<ConfigAction>,
    },
}

#[derive(Subcommand)]
enum ConfigAction {
    /// Print the config file path
    Path,
    /// Print the current configuration
    Show,
    /// Open the config file in the default editor
    Edit,
    /// Overwrite the config with defaults
    Reset,
}

fn main() -> Result<()> {
    jarvis_app::init_logging();
    let args = Args::parse();
    let overrides = session::Overrides {
        provider: args.provider.clone(),
        model: args.model.clone(),
        lang: args.lang.as_deref().and_then(Lang::parse),
        mute: args.mute,
    };

    match args.cmd {
        None | Some(Cmd::Gui) => run_gui(overrides),
        Some(Cmd::Chat) => cli::chat(session::start(&overrides)?),
        Some(Cmd::Ask { text, image, screenshot, speak }) => {
            let s = session::start(&overrides)?;
            let mut images = Vec::new();
            for p in image {
                images.push(jarvis_core::media::load_image_file(&p)?);
            }
            if screenshot {
                images.push(s.rt.block_on(jarvis_core::media::capture_screen())?);
            }
            let mut text = text.join(" ");
            if text.trim().is_empty() {
                use std::io::Read;
                std::io::stdin().read_to_string(&mut text)?;
            }
            cli::ask(s, text, images, speak && !args.mute)
        }
        Some(Cmd::Voice) => cli::voice(session::start(&overrides)?),
        Some(Cmd::Say { text }) => {
            let (cfg, _) = session::load_config(&overrides)?;
            let speaker = jarvis_voice::Speaker::new(cfg.voice.clone());
            speaker.say(&text.join(" "), cfg.language);
            std::thread::sleep(std::time::Duration::from_millis(200));
            while speaker.is_speaking() {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            if let Some(e) = speaker.take_error() {
                eprintln!("{e}");
            }
            Ok(())
        }
        Some(Cmd::Models { provider }) => cli::models(session::start(&overrides)?, provider),
        Some(Cmd::Doctor) => {
            let (cfg, path) = session::load_config(&overrides)?;
            cli::doctor(&cfg, &path)
        }
        Some(Cmd::Config { action }) => {
            let (cfg, path) = Config::load_or_create()?;
            match action.unwrap_or(ConfigAction::Path) {
                ConfigAction::Path => println!("{}", path.display()),
                ConfigAction::Show => println!("{}", std::fs::read_to_string(&path)?),
                ConfigAction::Edit => {
                    let editor = std::env::var("EDITOR").ok();
                    match editor {
                        Some(e) => {
                            std::process::Command::new(e).arg(&path).status()?;
                        }
                        None => open_path(&path)?,
                    }
                }
                ConfigAction::Reset => {
                    let _ = cfg;
                    Config::default().save_to(&path)?;
                    println!("reset: {}", path.display());
                }
            }
            Ok(())
        }
    }
}

fn open_path(p: &std::path::Path) -> Result<()> {
    let prog = if cfg!(windows) {
        "notepad"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(prog).arg(p).status()?;
    Ok(())
}

#[cfg(feature = "gui")]
fn run_gui(o: session::Overrides) -> Result<()> {
    jarvis_app::gui::run(o)
}

#[cfg(not(feature = "gui"))]
fn run_gui(o: session::Overrides) -> Result<()> {
    eprintln!("(built without the `gui` feature — starting terminal chat)");
    cli::chat(session::start(&o)?)
}
