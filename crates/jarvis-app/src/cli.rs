//! Terminal front-end: interactive chat, one-shot questions, hands-free voice
//! mode, diagnostics.

use crate::session::Session;
use anyhow::Result;
use jarvis_core::events::{AgentEvent, EventRx};
use jarvis_core::llm::ImageData;
use jarvis_core::{i18n, tr, util, Agent, Config, Lang};
use jarvis_voice::{extract_command, listen_once, RecordControl, RecordOptions, SentenceBuffer, Speaker, Transcriber};
use owo_colors::OwoColorize;
use std::io::Write;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;

fn cyan(s: &str) -> String {
    s.truecolor(120, 235, 200).to_string()
}

fn dim(s: &str) -> String {
    s.truecolor(110, 130, 150).to_string()
}

fn lang_of(agent: &Arc<Mutex<Agent>>, rt: &tokio::runtime::Runtime) -> Lang {
    rt.block_on(async { agent.lock().await.config().language })
}

/// Output sink shared by chat and voice modes.
struct Output {
    speaker: Option<Speaker>,
    sentences: SentenceBuffer,
    lang: Lang,
    printed_header: bool,
}

impl Output {
    fn speak(&self, text: &str) {
        if let Some(s) = &self.speaker {
            s.say(text, self.lang);
        }
    }

    fn header(&mut self) {
        if !self.printed_header {
            print!("{} ", "J.A.R.V.I.S. ›".truecolor(120, 235, 200).bold());
            self.printed_header = true;
        }
    }
}

/// Drive one agent turn to completion, printing (and speaking) as it streams.
fn run_turn(
    rt: &tokio::runtime::Runtime,
    agent: &Arc<Mutex<Agent>>,
    events: &mut EventRx,
    out: &mut Output,
    text: String,
    images: Vec<ImageData>,
    voice_mode: bool,
) {
    let a = agent.clone();
    let task = rt.spawn(async move {
        let mut agent = a.lock().await;
        agent.voice_mode = voice_mode;
        let _ = agent.send(&text, images).await;
    });
    out.printed_header = false;
    out.sentences = SentenceBuffer::new();
    loop {
        let ev = rt.block_on(async {
            tokio::select! {
                ev = events.recv() => ev,
                _ = tokio::signal::ctrl_c() => None,
            }
        });
        let Some(ev) = ev else {
            task.abort();
            if let Some(s) = &out.speaker {
                s.stop();
            }
            println!("\n{}", dim("[interrumpido / interrupted]"));
            return;
        };
        match ev {
            AgentEvent::TurnStarted => {}
            AgentEvent::TextDelta(t) => {
                let t = if out.printed_header { t } else { t.trim_start().to_string() };
                if t.is_empty() {
                    continue;
                }
                out.header();
                print!("{t}");
                let _ = std::io::stdout().flush();
                for s in out.sentences.push(&t) {
                    out.speak(&s);
                }
            }
            AgentEvent::ToolStarted { name, args } => {
                let a = util::truncate(&args.to_string(), 90);
                println!("\n  {} {} {}", "⚙".truecolor(255, 176, 0), name.truecolor(255, 200, 80), dim(&a));
                out.printed_header = false;
            }
            AgentEvent::ToolFinished { name, ok, summary } => {
                let mark = if ok { "✓".truecolor(60, 255, 170).to_string() } else { "✗".truecolor(255, 80, 80).to_string() };
                println!("  {mark} {} {}", dim(&name), dim(&util::truncate(&summary, 110)));
            }
            AgentEvent::ToolImage { .. } => println!("  {}", dim("[imagen capturada / image captured]")),
            AgentEvent::Announce(t) => {
                println!("\n{} {}", "🔔".yellow(), t.truecolor(255, 210, 120));
                out.speak(&t);
            }
            AgentEvent::Status(s) => println!("  {}", dim(&s)),
            AgentEvent::ConfirmRequest { tool, details, reply } => {
                let lang = out.lang;
                println!("\n{}", format!("⚠  {}", tr(lang, "confirm.title")).truecolor(255, 176, 0).bold());
                println!("{} {}", dim(tr(lang, "confirm.body")), tool.bold());
                for l in details.lines() {
                    println!("    {}", l.truecolor(255, 220, 160));
                }
                let q = if lang == Lang::Es { "¿Autorizar? [s/N] " } else { "Authorize? [y/N] " };
                print!("{}", q.truecolor(255, 176, 0));
                let _ = std::io::stdout().flush();
                let mut ans = String::new();
                let _ = std::io::stdin().read_line(&mut ans);
                let yes = matches!(ans.trim().to_lowercase().as_str(), "s" | "si" | "sí" | "y" | "yes");
                let _ = reply.send(yes);
                out.printed_header = false;
            }
            AgentEvent::TurnFinished { .. } => {
                if let Some(rest) = out.sentences.flush() {
                    out.speak(&rest);
                }
                println!("\n");
                return;
            }
            AgentEvent::Error(e) => {
                println!("\n{} {}\n", "✗".truecolor(255, 80, 80), e.truecolor(255, 120, 120));
                return;
            }
        }
    }
}

fn help(lang: Lang) {
    let lines: &[(&str, &str, &str)] = &[
        ("/help", "esta ayuda", "this help"),
        ("/provider <id>", "cambiar proveedor de IA (claude, ollama, openai, gemini, groq…)", "switch AI provider"),
        ("/model <name>", "cambiar modelo", "switch model"),
        ("/models", "listar modelos del proveedor", "list provider models"),
        ("/lang es|en", "cambiar idioma", "switch language"),
        ("/voice on|off", "activar/desactivar respuesta hablada", "toggle spoken replies"),
        ("/listen", "hablar por micrófono (una frase)", "speak one phrase into the mic"),
        ("/image <ruta>", "adjuntar imagen al siguiente mensaje", "attach an image to the next message"),
        ("/screenshot", "adjuntar captura de pantalla", "attach a screenshot"),
        ("/protocol [nombre]", "listar o ejecutar protocolos", "list or run protocols"),
        ("/memory", "ver memoria a largo plazo", "show long-term memory"),
        ("/tools", "ver herramientas disponibles", "list available tools"),
        ("/clear", "nueva conversación", "new conversation"),
        ("/exit", "salir", "quit"),
    ];
    for (c, es, en) in lines {
        println!("  {:<22} {}", cyan(c), dim(if lang == Lang::Es { es } else { en }));
    }
    println!();
}

pub fn chat(session: Session) -> Result<()> {
    let Session { rt, agent, mut events, config, config_path } = session;
    let lang = config.language;
    let label = rt.block_on(async { agent.lock().await.provider_label() });
    crate::banner::print(&format!("v{} · {} · {}", jarvis_core::VERSION, label, config_path.display()));
    let speaker = config.voice.speak_replies.then(|| Speaker::new(config.voice.clone()));
    let mut out = Output { speaker, sentences: SentenceBuffer::new(), lang, printed_header: false };

    let hour = chrono::Timelike::hour(&chrono::Local::now());
    let greet = i18n::greeting(lang, hour, &config.title());
    println!("{} {}\n", "J.A.R.V.I.S. ›".truecolor(120, 235, 200).bold(), greet);
    out.speak(&greet);
    println!("{}\n", dim(if lang == Lang::Es { "Escriba /help para ver los comandos." } else { "Type /help for commands." }));

    let mut rl = rustyline::DefaultEditor::new()?;
    let hist = jarvis_core::config::data_dir().join("cli_history.txt");
    let _ = rl.load_history(&hist);
    let mut pending_images: Vec<ImageData> = Vec::new();
    let transcriber = Transcriber::new(config.voice.clone());
    let ctl = Arc::new(RecordControl::default());

    loop {
        // Show reminders that fired while idle.
        while let Ok(ev) = events.try_recv() {
            if let AgentEvent::Announce(t) = ev {
                println!("{} {}", "🔔".yellow(), t.truecolor(255, 210, 120));
                out.speak(&t);
            }
        }
        let prompt = format!("{} ", "›".truecolor(120, 235, 200).bold());
        let line = match rl.readline(&prompt) {
            Ok(l) => l,
            Err(rustyline::error::ReadlineError::Interrupted) => {
                if let Some(s) = &out.speaker {
                    s.stop();
                }
                continue;
            }
            Err(_) => break,
        };
        let line = line.trim().to_string();
        if line.is_empty() {
            continue;
        }
        let _ = rl.add_history_entry(&line);
        out.lang = lang_of(&agent, &rt);
        let lang = out.lang;

        if let Some(cmd) = line.strip_prefix('/') {
            let (name, arg) = cmd.split_once(' ').map(|(a, b)| (a, b.trim())).unwrap_or((cmd, ""));
            match name {
                "exit" | "quit" | "salir" => break,
                "help" | "ayuda" => help(lang),
                "clear" => {
                    rt.block_on(async { agent.lock().await.clear() });
                    println!("{}\n", dim("✓ conversación reiniciada / conversation cleared"));
                }
                "provider" => match rt.block_on(async { agent.lock().await.set_provider(arg) }) {
                    Ok(()) => println!("{} {}\n", cyan("✓"), rt.block_on(async { agent.lock().await.provider_label() })),
                    Err(e) => println!("{} {e}\n", "✗".red()),
                },
                "model" => match rt.block_on(async { agent.lock().await.set_model(arg) }) {
                    Ok(()) => println!("{} {}\n", cyan("✓"), rt.block_on(async { agent.lock().await.provider_label() })),
                    Err(e) => println!("{} {e}\n", "✗".red()),
                },
                "models" => {
                    let res = rt.block_on(async {
                        let a = agent.lock().await;
                        let id = a.provider_id();
                        a.list_models(&id).await
                    });
                    match res {
                        Ok(m) => println!("{}\n", m.join("\n")),
                        Err(e) => println!("{} {e}\n", "✗".red()),
                    }
                }
                "lang" | "idioma" => match Lang::parse(arg) {
                    Some(l) => {
                        rt.block_on(async { agent.lock().await.set_language(l) });
                        out.lang = l;
                        println!("{} {}\n", cyan("✓"), l.name());
                    }
                    None => println!("es | en\n"),
                },
                "voice" | "voz" => {
                    let on = matches!(arg, "on" | "si" | "sí" | "yes" | "1");
                    out.speaker = on.then(|| Speaker::new(config.voice.clone()));
                    println!("{} voice {}\n", cyan("✓"), if on { "on" } else { "off" });
                }
                "image" | "imagen" => match jarvis_core::media::load_image_file(&util::expand_tilde(arg)) {
                    Ok(img) => {
                        pending_images.push(img);
                        println!("{} {}\n", cyan("📎"), tr(lang, "misc.attachments"));
                    }
                    Err(e) => println!("{} {e}\n", "✗".red()),
                },
                "screenshot" | "captura" => match rt.block_on(jarvis_core::media::capture_screen()) {
                    Ok(img) => {
                        pending_images.push(img);
                        println!("{} {}\n", cyan("📷"), tr(lang, "misc.screenshot_attached"));
                    }
                    Err(e) => println!("{} {e}\n", "✗".red()),
                },
                "memory" | "memoria" => {
                    let mem = rt.block_on(async { agent.lock().await.memory() });
                    let m = mem.lock().unwrap();
                    if m.facts.is_empty() {
                        println!("{}\n", dim(tr(lang, "misc.no_memories")));
                    }
                    for f in &m.facts {
                        println!("  {} {}", cyan(&format!("#{}", f.id)), f.text);
                    }
                    println!();
                }
                "tools" => {
                    let names = rt.block_on(async { agent.lock().await.tool_names() });
                    println!("{}\n", names.join(", "));
                }
                "protocol" | "protocolo" => {
                    let cfg = rt.block_on(async { agent.lock().await.config() });
                    if arg.is_empty() {
                        for p in &cfg.protocols {
                            println!("  {} {}", cyan(&p.name), dim(&p.description));
                        }
                        println!();
                    } else {
                        // The AI runs it with the `run_protocol` tool and handles follow-ups.
                        let voice_mode = out.speaker.is_some();
                        run_turn(&rt, &agent, &mut events, &mut out, format!("Run the protocol \"{arg}\" now."), Vec::new(), voice_mode);
                    }
                }
                "listen" | "escuchar" => {
                    println!("{}", cyan(&format!("🎙  {}…", tr(lang, "status.listening"))));
                    ctl.reset();
                    let opts = RecordOptions::from_config(&config.voice, Some(Duration::from_secs(8)));
                    match rt.block_on(listen_once(&transcriber, ctl.clone(), opts, lang)) {
                        Ok(Some(text)) => {
                            println!("{} {}", dim(&format!("{}:", tr(lang, "misc.heard"))), text);
                            let imgs = std::mem::take(&mut pending_images);
                            run_turn(&rt, &agent, &mut events, &mut out, text, imgs, true);
                        }
                        Ok(None) => println!("{}\n", dim("(silencio / silence)")),
                        Err(e) => println!("{} {e}\n", "✗".red()),
                    }
                }
                _ => println!("{}\n", dim("? /help")),
            }
            continue;
        }

        let imgs = std::mem::take(&mut pending_images);
        if let Some(s) = &out.speaker {
            s.stop();
        }
        let voice_mode = out.speaker.is_some();
        run_turn(&rt, &agent, &mut events, &mut out, line, imgs, voice_mode);
    }
    let _ = std::fs::create_dir_all(jarvis_core::config::data_dir());
    let _ = rl.save_history(&hist);
    let bye = if out.lang == Lang::Es { "Hasta luego, señor." } else { "Goodbye, sir." };
    println!("{}", cyan(bye));
    if let Some(s) = &out.speaker {
        s.say(bye, out.lang);
        for _ in 0..60 {
            if !s.is_speaking() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    Ok(())
}

/// One-shot question (`jarvis ask "..."`). Prints the answer and exits.
pub fn ask(session: Session, text: String, images: Vec<ImageData>, speak: bool) -> Result<()> {
    let Session { rt, agent, mut events, config, .. } = session;
    let speaker = speak.then(|| Speaker::new(config.voice.clone()));
    let mut out = Output { speaker, sentences: SentenceBuffer::new(), lang: config.language, printed_header: true };
    run_turn(&rt, &agent, &mut events, &mut out, text, images, speak);
    if let Some(s) = &out.speaker {
        while s.is_speaking() {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    Ok(())
}

fn wait_silence(speaker: &Option<Speaker>) {
    if let Some(s) = speaker {
        std::thread::sleep(Duration::from_millis(150));
        while s.is_speaking() {
            std::thread::sleep(Duration::from_millis(80));
        }
        std::thread::sleep(Duration::from_millis(250)); // let the room echo die out
    }
}

/// Hands-free mode: say "Jarvis, …" and it answers aloud.
pub fn voice(session: Session) -> Result<()> {
    let Session { rt, agent, mut events, config, .. } = session;
    let lang = config.language;
    crate::banner::print("Modo manos libres · Hands-free mode");
    if !jarvis_voice::stt::audio_supported() {
        anyhow::bail!("this build has no audio support");
    }
    let speaker = Some(Speaker::new(config.voice.clone()));
    let mut out = Output { speaker, sentences: SentenceBuffer::new(), lang, printed_header: false };
    let transcriber = Transcriber::new(config.voice.clone());
    let ctl = Arc::new(RecordControl::default());
    let wake = config.voice.wake_word.clone();
    let aliases = config.voice.wake_aliases.clone();

    let hour = chrono::Timelike::hour(&chrono::Local::now());
    let greet = i18n::greeting(lang, hour, &config.title());
    println!("{} {}", cyan("J.A.R.V.I.S. ›"), greet);
    out.speak(&greet);
    let mut follow_up = false;

    loop {
        wait_silence(&out.speaker);
        while let Ok(ev) = events.try_recv() {
            if let AgentEvent::Announce(t) = ev {
                println!("{} {}", "🔔".yellow(), t);
                out.speak(&t);
            }
        }
        if follow_up {
            println!("{}", dim("🎙  (seguimiento sin palabra clave / follow-up, no wake word needed)"));
        } else {
            println!("{}", cyan(&format!("🎙  {} — \"{}\"", tr(lang, "status.waiting_wake"), wake)));
        }
        ctl.reset();
        let timeout = follow_up.then(|| Duration::from_secs(6));
        let opts = RecordOptions::from_config(&config.voice, timeout);
        let heard = match rt.block_on(listen_once(&transcriber, ctl.clone(), opts, lang)) {
            Ok(h) => h,
            Err(e) => {
                println!("{} {e}", "✗".red());
                std::thread::sleep(Duration::from_secs(2));
                follow_up = false;
                continue;
            }
        };
        let Some(text) = heard else {
            follow_up = false;
            continue;
        };
        let command = if follow_up {
            Some(extract_command(&text, &wake, &aliases).unwrap_or(text.clone()))
        } else {
            extract_command(&text, &wake, &aliases)
        };
        follow_up = false;
        let command = match command {
            None => {
                println!("{}", dim(&format!("   (ignorado / ignored: {text})")));
                continue;
            }
            Some(c) if c.is_empty() => {
                let yes = tr(lang, "misc.yes_sir");
                println!("{} {yes}", cyan("J.A.R.V.I.S. ›"));
                out.speak(yes);
                wait_silence(&out.speaker);
                ctl.reset();
                let opts = RecordOptions::from_config(&config.voice, Some(Duration::from_secs(7)));
                match rt.block_on(listen_once(&transcriber, ctl.clone(), opts, lang)) {
                    Ok(Some(t)) => t,
                    _ => continue,
                }
            }
            Some(c) => c,
        };
        println!("{} {}", "USTED ›".truecolor(160, 160, 160), command);
        let lower = command.to_lowercase();
        if ["apágate", "apagate", "desconéctate", "shut down jarvis", "goodbye jarvis", "adiós"].iter().any(|w| lower.contains(w)) {
            let bye = if lang == Lang::Es { "Desconectando. Hasta pronto, señor." } else { "Powering down. Until next time, sir." };
            println!("{} {bye}", cyan("J.A.R.V.I.S. ›"));
            out.speak(bye);
            wait_silence(&out.speaker);
            return Ok(());
        }
        run_turn(&rt, &agent, &mut events, &mut out, command, Vec::new(), true);
        follow_up = true;
    }
}

pub fn models(session: Session, provider: Option<String>) -> Result<()> {
    let Session { rt, agent, .. } = session;
    let list = rt.block_on(async {
        let a = agent.lock().await;
        let id = provider.unwrap_or_else(|| a.provider_id());
        a.list_models(&id).await
    })?;
    for m in list {
        println!("{m}");
    }
    Ok(())
}

/// `jarvis doctor`: check providers, audio and OS integrations.
pub fn doctor(config: &Config, path: &std::path::Path) -> Result<()> {
    let ok = |s: &str| println!("  {} {s}", "✓".truecolor(60, 255, 170));
    let bad = |s: &str| println!("  {} {s}", "✗".truecolor(255, 80, 80));
    let warn = |s: &str| println!("  {} {s}", "•".truecolor(255, 176, 0));
    crate::banner::print("Diagnóstico de sistemas · Systems check");

    println!("{}", cyan("CONFIG"));
    ok(&format!("{}", path.display()));
    ok(&format!("data: {}", jarvis_core::config::data_dir().display()));
    println!("\n{}", cyan("AI PROVIDERS"));
    let rt = tokio::runtime::Runtime::new()?;
    let http = jarvis_core::llm::http_client();
    for (id, p) in &config.providers {
        let active = if *id == config.active_provider { " ◀ active" } else { "" };
        let label = format!("{id:<12} {:<18} {}{active}", p.kind.label(), p.model);
        match p.kind {
            jarvis_core::config::ProviderKind::Ollama => {
                let url = format!("{}/api/tags", p.base_url.clone().unwrap_or_else(|| "http://localhost:11434".into()));
                let reachable = rt.block_on(async { http.get(&url).timeout(Duration::from_secs(2)).send().await.is_ok() });
                if reachable {
                    ok(&format!("{label} (server reachable)"))
                } else {
                    warn(&format!("{label} (server not running: `ollama serve`)"))
                }
            }
            _ if !p.needs_key() => warn(&format!("{label} (local, no key needed)")),
            _ => match p.resolve_api_key() {
                Some(_) => ok(&format!("{label} (key found)")),
                None => bad(&format!("{label} (missing {})", p.api_key_env.as_deref().unwrap_or("api_key"))),
            },
        }
    }

    println!("\n{}", cyan("VOICE"));
    let devices = jarvis_voice::stt::list_input_devices();
    if devices.is_empty() {
        bad("no microphone detected");
    } else {
        ok(&format!("microphones: {}", devices.join(", ")));
    }
    use jarvis_core::config::{SttEngine, TtsEngine};
    match config.voice.stt_engine {
        SttEngine::OpenAi => {
            let local = config.voice.stt_base_url.contains("localhost") || config.voice.stt_base_url.contains("127.0.0.1");
            if local || std::env::var(&config.voice.stt_api_key_env).is_ok() {
                ok(&format!("speech recognition: {} ({})", config.voice.stt_base_url, config.voice.stt_model))
            } else {
                bad(&format!("speech recognition needs {} (or a local Whisper server)", config.voice.stt_api_key_env))
            }
        }
        SttEngine::Local => {
            if cfg!(feature = "local-whisper") {
                ok("speech recognition: embedded whisper.cpp")
            } else {
                bad("stt_engine = local but this build lacks --features local-whisper")
            }
        }
        SttEngine::None => warn("speech recognition disabled"),
    }
    let tts = match config.voice.tts_engine {
        TtsEngine::System => {
            if cfg!(target_os = "macos") || cfg!(windows) {
                Some(true)
            } else {
                Some(["espeak-ng", "espeak", "spd-say", "festival"].iter().any(|p| util::which(p)))
            }
        }
        TtsEngine::OpenAi => Some(std::env::var(&config.voice.openai_tts_api_key_env).is_ok()),
        TtsEngine::ElevenLabs => Some(std::env::var(&config.voice.elevenlabs_api_key_env).is_ok()),
        TtsEngine::Piper => Some(util::which(&config.voice.piper_binary)),
        TtsEngine::None => None,
    };
    match tts {
        Some(true) => ok(&format!("speech synthesis: {}", config.voice.tts_engine.label())),
        Some(false) => bad(&format!("speech synthesis: {} not available", config.voice.tts_engine.label())),
        None => warn("speech synthesis disabled"),
    }

    if cfg!(target_os = "linux") {
        println!("\n{}", cyan("DESKTOP INTEGRATION (Linux)"));
        for (bin, what) in [
            ("notify-send", "notifications"),
            ("playerctl", "media control"),
            ("pactl", "volume"),
            ("grim", "screenshots (Wayland)"),
            ("gnome-screenshot", "screenshots"),
            ("scrot", "screenshots (X11)"),
            ("espeak-ng", "system voice"),
            ("xdg-open", "open files/URLs"),
        ] {
            if util::which(bin) {
                ok(&format!("{bin:<18} {what}"))
            } else {
                warn(&format!("{bin:<18} {what} (not installed)"))
            }
        }
    }
    println!("\n{}", cyan("MCP SERVERS"));
    if config.mcp_servers.is_empty() {
        warn("none configured");
    }
    for s in &config.mcp_servers {
        if util::which(&s.command) {
            ok(&format!("{} ({})", s.name, s.command))
        } else {
            bad(&format!("{} — `{}` not found", s.name, s.command))
        }
    }
    println!();
    Ok(())
}
