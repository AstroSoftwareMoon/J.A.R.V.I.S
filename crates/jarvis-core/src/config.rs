//! Configuration: `config.toml` in the platform config directory
//! (Linux `~/.config/jarvis`, macOS `~/Library/Application Support/dev.jarvis.jarvis`,
//! Windows `%APPDATA%\jarvis\jarvis\config`). Override with `JARVIS_CONFIG`.

use crate::i18n::Lang;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    /// Anthropic Messages API (Claude).
    Anthropic,
    /// Any OpenAI-compatible Chat Completions API: OpenAI, Groq, Gemini,
    /// OpenRouter, DeepSeek, Mistral, xAI, LM Studio, vLLM, llama.cpp…
    #[serde(alias = "openai-compatible", alias = "openai_compatible")]
    OpenAi,
    /// Native Ollama API (local models).
    Ollama,
}

impl ProviderKind {
    pub fn label(self) -> &'static str {
        match self {
            ProviderKind::Anthropic => "Anthropic",
            ProviderKind::OpenAi => "OpenAI-compatible",
            ProviderKind::Ollama => "Ollama",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub kind: ProviderKind,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    /// Literal key. Prefer `api_key_env` so secrets stay out of the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_env: Option<String>,
    #[serde(default = "default_max_tokens")]
    pub max_tokens: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    /// Claude reasoning effort: low, medium, high, xhigh or max.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// Ollama `num_ctx`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// Extra HTTP headers (e.g. OpenRouter's `HTTP-Referer`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
}

fn default_max_tokens() -> u32 {
    32_000
}

impl ProviderConfig {
    fn new(kind: ProviderKind, model: &str, base_url: Option<&str>, key_env: Option<&str>, name: &str) -> Self {
        Self {
            kind,
            model: model.to_string(),
            base_url: base_url.map(str::to_string),
            api_key: None,
            api_key_env: key_env.map(str::to_string),
            max_tokens: default_max_tokens(),
            temperature: None,
            effort: (kind == ProviderKind::Anthropic).then(|| "medium".to_string()),
            context_window: None,
            display_name: Some(name.to_string()),
            headers: BTreeMap::new(),
        }
    }

    /// Key from the config file, else from the configured environment variable.
    pub fn resolve_api_key(&self) -> Option<String> {
        if let Some(k) = self.api_key.as_ref().filter(|k| !k.trim().is_empty()) {
            return Some(k.trim().to_string());
        }
        self.api_key_env.as_ref().and_then(|v| std::env::var(v).ok()).filter(|k| !k.trim().is_empty())
    }

    pub fn needs_key(&self) -> bool {
        match self.kind {
            ProviderKind::Anthropic => true,
            ProviderKind::Ollama => false,
            ProviderKind::OpenAi => self.api_key_env.is_some(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Autonomy {
    /// Ask before sensitive actions (shell, writing files, power…).
    #[default]
    Confirm,
    /// Never ask. Use with care.
    Auto,
    /// Sensitive actions are always refused.
    ReadOnly,
}

impl Autonomy {
    pub const ALL: [Autonomy; 3] = [Autonomy::Confirm, Autonomy::Auto, Autonomy::ReadOnly];
    pub fn short_label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Autonomy::Confirm, Lang::Es) => "Con confirmación",
            (Autonomy::Confirm, Lang::En) => "Confirmations on",
            (Autonomy::Auto, Lang::Es) => "Autónomo",
            (Autonomy::Auto, Lang::En) => "Autonomous",
            (Autonomy::ReadOnly, Lang::Es) => "Solo lectura",
            (Autonomy::ReadOnly, Lang::En) => "Read only",
        }
    }
    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Autonomy::Confirm, Lang::Es) => "Confirmar acciones sensibles",
            (Autonomy::Confirm, Lang::En) => "Confirm sensitive actions",
            (Autonomy::Auto, Lang::Es) => "Autónomo total",
            (Autonomy::Auto, Lang::En) => "Fully autonomous",
            (Autonomy::ReadOnly, Lang::Es) => "Solo lectura",
            (Autonomy::ReadOnly, Lang::En) => "Read only",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TtsEngine {
    /// OS voice: `say` (macOS), SAPI (Windows), espeak-ng / spd-say (Linux).
    #[default]
    System,
    /// OpenAI-compatible `/audio/speech` (e.g. gpt-4o-mini-tts with a butler accent).
    OpenAi,
    /// ElevenLabs multilingual voices.
    ElevenLabs,
    /// Piper — fast, fully local neural TTS.
    Piper,
    None,
}

impl TtsEngine {
    pub const ALL: [TtsEngine; 5] = [TtsEngine::System, TtsEngine::OpenAi, TtsEngine::ElevenLabs, TtsEngine::Piper, TtsEngine::None];
    pub fn label(self) -> &'static str {
        match self {
            TtsEngine::System => "System (OS)",
            TtsEngine::OpenAi => "OpenAI TTS",
            TtsEngine::ElevenLabs => "ElevenLabs",
            TtsEngine::Piper => "Piper (local)",
            TtsEngine::None => "—",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SttEngine {
    /// Any OpenAI-compatible `/audio/transcriptions` endpoint: OpenAI, Groq,
    /// faster-whisper-server, whisper.cpp server, LocalAI…
    #[default]
    OpenAi,
    /// Embedded whisper.cpp (build with `--features local-whisper`).
    Local,
    None,
}

impl SttEngine {
    pub const ALL: [SttEngine; 3] = [SttEngine::OpenAi, SttEngine::Local, SttEngine::None];
    pub fn label(self) -> &'static str {
        match self {
            SttEngine::OpenAi => "Whisper API (OpenAI / Groq / local server)",
            SttEngine::Local => "whisper.cpp (embedded)",
            SttEngine::None => "—",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceConfig {
    /// Speak replies aloud.
    pub speak_replies: bool,
    pub tts_engine: TtsEngine,
    /// 1.0 = normal.
    pub rate: f32,
    pub system_voice_es: Option<String>,
    pub system_voice_en: Option<String>,

    pub openai_tts_base_url: String,
    pub openai_tts_api_key_env: String,
    pub openai_tts_model: String,
    pub openai_tts_voice: String,
    pub openai_tts_instructions: String,

    pub elevenlabs_api_key_env: String,
    pub elevenlabs_voice_id: String,
    pub elevenlabs_model: String,

    pub piper_binary: String,
    pub piper_model_es: Option<String>,
    pub piper_model_en: Option<String>,

    pub stt_engine: SttEngine,
    pub stt_base_url: String,
    pub stt_api_key_env: String,
    pub stt_model: String,
    /// `auto`, `es` or `en`.
    pub stt_language: String,
    /// Path to a ggml whisper model for the embedded engine.
    pub whisper_model_path: Option<String>,

    pub wake_word: String,
    pub wake_aliases: Vec<String>,
    /// RMS threshold for voice activity detection (0.005 – 0.1).
    pub vad_threshold: f64,
    pub silence_ms: u32,
    pub max_record_secs: u32,
    pub input_device: Option<String>,
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            speak_replies: true,
            tts_engine: TtsEngine::System,
            rate: 1.0,
            system_voice_es: None,
            system_voice_en: None,
            openai_tts_base_url: "https://api.openai.com/v1".into(),
            openai_tts_api_key_env: "OPENAI_API_KEY".into(),
            openai_tts_model: "gpt-4o-mini-tts".into(),
            openai_tts_voice: "onyx".into(),
            openai_tts_instructions: "Speak as a calm, refined British AI butler: polished, articulate, subtly witty, \
                                      measured pace. If the text is Spanish, speak natural Castilian Spanish with the same composure."
                .into(),
            elevenlabs_api_key_env: "ELEVENLABS_API_KEY".into(),
            elevenlabs_voice_id: "JBFqnCBsd6RMkjVDRZzb".into(),
            elevenlabs_model: "eleven_multilingual_v2".into(),
            piper_binary: "piper".into(),
            piper_model_es: None,
            piper_model_en: None,
            stt_engine: SttEngine::OpenAi,
            stt_base_url: "https://api.openai.com/v1".into(),
            stt_api_key_env: "OPENAI_API_KEY".into(),
            stt_model: "whisper-1".into(),
            stt_language: "auto".into(),
            whisper_model_path: None,
            wake_word: "jarvis".into(),
            wake_aliases: vec![
                "yarvis".into(),
                "jarvi".into(),
                "jarbis".into(),
                "yarbis".into(),
                "harvis".into(),
                "jervis".into(),
                "charvis".into(),
            ],
            vad_threshold: 0.018,
            silence_ms: 900,
            max_record_secs: 30,
            input_device: None,
        }
    }
}

/// A "protocol": a named macro the user (or the AI) can trigger,
/// e.g. "Modo trabajo" or "Protocolo Buenas Noches".
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Protocol {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Phrases that should trigger it (used as hints for the AI).
    #[serde(default)]
    pub triggers: Vec<String>,
    pub actions: Vec<ProtocolAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ProtocolAction {
    /// Open a URL, file or application.
    Open { target: String },
    /// Run a shell command.
    Shell { command: String },
    /// Say something aloud / show it.
    Say { text: String },
    /// Pause between steps.
    Wait { ms: u64 },
    /// Desktop notification.
    Notify { title: String, body: String },
    /// Hand an instruction back to the AI to carry out with its tools.
    Ask { prompt: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerConfig {
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Trusted servers do not need confirmation for each tool call.
    #[serde(default)]
    pub trusted: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UiConfig {
    pub scale: f32,
    pub boot_animation: bool,
    /// Accent hue for the HUD in degrees (160 = aurora green).
    pub accent_hue: f32,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self { scale: 1.0, boot_animation: true, accent_hue: 160.0 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub language: Lang,
    /// How J.A.R.V.I.S. addresses you ("señor", "sir", "jefe"…).
    pub user_title: Option<String>,
    pub user_name: Option<String>,
    /// Default city for the weather tool.
    pub location: Option<String>,
    pub active_provider: String,
    pub autonomy: Autonomy,
    pub max_tool_iterations: u32,
    pub custom_instructions: String,
    pub providers: BTreeMap<String, ProviderConfig>,
    pub voice: VoiceConfig,
    pub ui: UiConfig,
    pub protocols: Vec<Protocol>,
    pub mcp_servers: Vec<McpServerConfig>,
}

impl Default for Config {
    fn default() -> Self {
        use ProviderKind::*;
        let mut providers = BTreeMap::new();
        for (id, model, name) in [
            ("claude", "claude-opus-5-6", "Claude Opus"),
            ("claude-sonnet", "claude-sonnet-5-6", "Claude Sonnet"),
            ("claude-haiku", "claude-haiku-5-5", "Claude Haiku"),
        ] {
            providers.insert(id.into(), ProviderConfig::new(Anthropic, model, None, Some("ANTHROPIC_API_KEY"), name));
        }
        let mut ollama = ProviderConfig::new(Ollama, "llama3.2", Some("http://localhost:11434"), None, "Ollama (local)");
        ollama.context_window = Some(8192);
        providers.insert("ollama".into(), ollama);
        providers.insert(
            "openai".into(),
            ProviderConfig::new(OpenAi, "gpt-5-mini", Some("https://api.openai.com/v1"), Some("OPENAI_API_KEY"), "OpenAI"),
        );
        providers.insert(
            "gemini".into(),
            ProviderConfig::new(
                OpenAi,
                "gemini-2.5-flash",
                Some("https://generativelanguage.googleapis.com/v1beta/openai"),
                Some("GEMINI_API_KEY"),
                "Google Gemini",
            ),
        );
        providers.insert(
            "groq".into(),
            ProviderConfig::new(OpenAi, "llama-3.3-70b-versatile", Some("https://api.groq.com/openai/v1"), Some("GROQ_API_KEY"), "Groq"),
        );
        providers.insert(
            "openrouter".into(),
            ProviderConfig::new(
                OpenAi,
                "anthropic/claude-sonnet-4.5",
                Some("https://openrouter.ai/api/v1"),
                Some("OPENROUTER_API_KEY"),
                "OpenRouter",
            ),
        );
        providers.insert(
            "deepseek".into(),
            ProviderConfig::new(OpenAi, "deepseek-chat", Some("https://api.deepseek.com/v1"), Some("DEEPSEEK_API_KEY"), "DeepSeek"),
        );
        providers.insert(
            "lmstudio".into(),
            ProviderConfig::new(OpenAi, "local-model", Some("http://localhost:1234/v1"), None, "LM Studio (local)"),
        );

        Self {
            language: Lang::Es,
            user_title: None,
            user_name: None,
            location: None,
            active_provider: "claude".into(),
            autonomy: Autonomy::Confirm,
            max_tool_iterations: 10,
            custom_instructions: String::new(),
            providers,
            voice: VoiceConfig::default(),
            ui: UiConfig::default(),
            protocols: default_protocols(),
            mcp_servers: Vec::new(),
        }
    }
}

fn default_protocols() -> Vec<Protocol> {
    use ProtocolAction::*;
    vec![
        Protocol {
            name: "Diagnóstico completo".into(),
            description: "Full system diagnostic / Diagnóstico completo del sistema".into(),
            triggers: vec!["diagnóstico".into(), "diagnostic".into(), "estado del sistema".into()],
            actions: vec![
                Say { text: "Iniciando diagnóstico completo.".into() },
                Ask {
                    prompt: "Run a full system diagnostic using system_status (with processes) and report CPU, memory, disks, \
                             temperatures and anything unusual, as a concise briefing."
                        .into(),
                },
            ],
        },
        Protocol {
            name: "Modo fiesta".into(),
            description: "Fiesta en casa: música y volumen alto / Party mode: music and volume up".into(),
            triggers: vec!["party mode".into(), "fiesta en casa".into(), "modo fiesta".into()],
            actions: vec![
                Say { text: "Modo fiesta activado.".into() },
                Open { target: "https://open.spotify.com/search/party".into() },
                Wait { ms: 1500 },
                Ask { prompt: "Raise the media volume to 80% with media_control.".into() },
            ],
        },
        Protocol {
            name: "Modo trabajo".into(),
            description: "Work mode: opens mail, calendar and news / Abre correo, calendario y noticias".into(),
            triggers: vec!["modo trabajo".into(), "work mode".into(), "a trabajar".into()],
            actions: vec![
                Open { target: "https://mail.google.com".into() },
                Open { target: "https://calendar.google.com".into() },
                Ask { prompt: "Give me a 3-line briefing: current time, weather at my location and a motivational line.".into() },
            ],
        },
        Protocol {
            name: "Buenas noches".into(),
            description: "Good night: pause media and lock the screen / Pausa la música y bloquea".into(),
            triggers: vec!["buenas noches".into(), "good night".into()],
            actions: vec![
                Say { text: "Buenas noches, señor. Bloqueando el sistema.".into() },
                Ask { prompt: "Pause media playback with media_control, then lock the screen with system_power.".into() },
            ],
        },
    ]
}

/// Platform-specific directories for config and data.
pub fn project_dirs() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from("dev", "jarvis", "jarvis")
}

pub fn config_path() -> PathBuf {
    if let Ok(p) = std::env::var("JARVIS_CONFIG") {
        return PathBuf::from(p);
    }
    project_dirs().map(|d| d.config_dir().join("config.toml")).unwrap_or_else(|| PathBuf::from("jarvis-config.toml"))
}

pub fn data_dir() -> PathBuf {
    if let Ok(p) = std::env::var("JARVIS_DATA_DIR") {
        return PathBuf::from(p);
    }
    project_dirs().map(|d| d.data_dir().to_path_buf()).unwrap_or_else(|| PathBuf::from(".jarvis-data"))
}

const HEADER: &str = "# ==============================================================\n\
#  J.A.R.V.I.S. — configuration / configuración\n\
#  Docs: https://github.com/AstroSoftwareMoon/J.A.R.V.I.S\n\
#  API keys: prefer environment variables (api_key_env).\n\
# ==============================================================\n\n";

impl Config {
    /// Load the config, writing a default one on first run.
    pub fn load_or_create() -> Result<(Config, PathBuf)> {
        let path = config_path();
        let cfg = if path.exists() {
            Self::load_from(&path)?
        } else {
            let cfg = Config::default();
            cfg.save_to(&path)?;
            cfg
        };
        Ok((cfg, path))
    }

    pub fn load_from(path: &Path) -> Result<Config> {
        let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let mut cfg: Config = toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
        if cfg.providers.is_empty() {
            cfg.providers = Config::default().providers;
        }
        Ok(cfg)
    }

    pub fn save(&self) -> Result<PathBuf> {
        let path = config_path();
        self.save_to(&path)?;
        Ok(path)
    }

    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let body = toml::to_string_pretty(self)?;
        std::fs::write(path, format!("{HEADER}{body}"))?;
        // The file may hold API keys: owner-only access.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
        Ok(())
    }

    pub fn title(&self) -> String {
        self.user_title.clone().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| self.language.default_title().to_string())
    }

    pub fn active(&self) -> Option<&ProviderConfig> {
        self.providers.get(&self.active_provider)
    }

    pub fn provider_label(&self, id: &str) -> String {
        self.providers
            .get(id)
            .map(|p| format!("{} · {}", p.display_name.clone().unwrap_or_else(|| id.to_string()), p.model))
            .unwrap_or_else(|| id.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_roundtrips_through_toml() {
        let cfg = Config::default();
        let text = toml::to_string_pretty(&cfg).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.providers.len(), cfg.providers.len());
        assert_eq!(back.protocols.len(), cfg.protocols.len());
        assert_eq!(back.active_provider, "claude");
    }

    #[test]
    fn partial_config_uses_defaults() {
        let cfg: Config = toml::from_str("language = \"en\"\n").unwrap();
        assert_eq!(cfg.language, Lang::En);
        assert!(cfg.providers.contains_key("ollama"));
        assert_eq!(cfg.voice.wake_word, "jarvis");
    }
}
