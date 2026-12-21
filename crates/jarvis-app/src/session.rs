//! Shared start-up: load config, apply CLI overrides, build the agent.

use anyhow::Result;
use jarvis_core::events::{self, EventRx};
use jarvis_core::{Agent, Config, Lang};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Debug, Clone, Default)]
pub struct Overrides {
    pub provider: Option<String>,
    pub model: Option<String>,
    pub lang: Option<Lang>,
    pub mute: bool,
}

pub struct Session {
    pub rt: Arc<tokio::runtime::Runtime>,
    pub agent: Arc<Mutex<Agent>>,
    pub events: EventRx,
    pub config: Config,
    pub config_path: PathBuf,
}

pub fn load_config(o: &Overrides) -> Result<(Config, PathBuf)> {
    let (mut cfg, path) = Config::load_or_create()?;
    if let Some(p) = &o.provider {
        if !cfg.providers.contains_key(p) {
            anyhow::bail!("unknown provider `{p}`. Available: {}", cfg.providers.keys().cloned().collect::<Vec<_>>().join(", "));
        }
        cfg.active_provider = p.clone();
    }
    if let Some(m) = &o.model {
        let id = cfg.active_provider.clone();
        if let Some(p) = cfg.providers.get_mut(&id) {
            p.model = m.clone();
        }
    }
    if let Some(l) = o.lang {
        cfg.language = l;
    }
    if o.mute {
        cfg.voice.speak_replies = false;
    }
    Ok((cfg, path))
}

pub fn start(o: &Overrides) -> Result<Session> {
    let (config, config_path) = load_config(o)?;
    let rt = Arc::new(tokio::runtime::Builder::new_multi_thread().enable_all().thread_name("jarvis-rt").build()?);
    let (tx, events) = events::channel();
    let agent = rt.block_on(Agent::new(config.clone(), tx))?;
    Ok(Session { rt, agent: Arc::new(Mutex::new(agent)), events, config, config_path })
}
