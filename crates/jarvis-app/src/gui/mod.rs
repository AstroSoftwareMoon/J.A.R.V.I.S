//! The J.A.R.V.I.S. HUD — an animated desktop interface built around the Aurora core.

mod hud;
mod icon;
mod settings;
mod theme;
mod view;
mod voice;

use crate::session::{self, Overrides};
use anyhow::Result;
use eframe::egui::{self, Color32};
use jarvis_core::events::{AgentEvent, EventRx};
use jarvis_core::llm::ImageData;
use jarvis_core::memory::MemoryStore;
use jarvis_core::telemetry::{Snapshot, Telemetry};
use jarvis_core::{i18n, tr, util, Agent, Config, Lang};
use jarvis_voice::{SentenceBuffer, Speaker};
use settings::{SettingsAction, SettingsState};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use theme::Palette;
use tokio::sync::oneshot;
use voice::{VoiceController, VoiceEvent};

pub fn run(overrides: Overrides) -> Result<()> {
    let s = session::start(&overrides)?;
    let viewport = egui::ViewportBuilder::default()
        .with_title("J.A.R.V.I.S.")
        .with_app_id("jarvis")
        .with_inner_size([1360.0, 860.0])
        .with_min_inner_size([620.0, 560.0])
        .with_icon(Arc::new(icon::aurora_icon(128)));
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native("J.A.R.V.I.S.", options, Box::new(move |cc| Ok(Box::new(JarvisApp::new(cc, s)))))
        .map_err(|e| anyhow::anyhow!("GUI error: {e}"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Who {
    User,
    Jarvis,
    System,
    Error,
}

struct ToolLine {
    name: String,
    args: String,
    ok: Option<bool>,
    summary: String,
}

struct ChatEntry {
    who: Who,
    text: String,
    time: String,
    images: Vec<(String, Arc<[u8]>)>,
    tools: Vec<ToolLine>,
}

impl ChatEntry {
    fn new(who: Who, text: impl Into<String>) -> Self {
        Self { who, text: text.into(), time: chrono::Local::now().format("%H:%M").to_string(), images: Vec::new(), tools: Vec::new() }
    }
}

struct Activity {
    time: String,
    text: String,
    color: Color32,
}

struct Pending {
    tool: String,
    details: String,
    reply: Option<oneshot::Sender<bool>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    Listening,
    Transcribing,
    Thinking,
    Acting,
    Speaking,
    Waiting,
    Error,
}

struct JarvisApp {
    rt: Arc<tokio::runtime::Runtime>,
    agent: Arc<tokio::sync::Mutex<Agent>>,
    events: EventRx,
    memory: Arc<Mutex<MemoryStore>>,
    config: Config,
    pal: Palette,
    provider_label: String,

    chat: Vec<ChatEntry>,
    input: String,
    attachments: Vec<ImageData>,
    busy: bool,
    task: Option<tokio::task::JoinHandle<()>>,
    acting_tool: Option<String>,
    error_until: Option<Instant>,
    activity: VecDeque<Activity>,
    confirm: VecDeque<Pending>,

    speaker: Speaker,
    sentences: SentenceBuffer,
    voice: VoiceController,
    listening: bool,
    transcribing: bool,
    follow_up_pending: bool,

    telemetry: Arc<Mutex<Option<Snapshot>>>,
    cpu_hist: Arc<Mutex<VecDeque<f32>>>,

    start: Instant,
    boot_done: bool,
    settings: Option<SettingsState>,
    models: HashMap<String, Vec<String>>,
    models_rx: std::sync::mpsc::Receiver<(String, Result<Vec<String>, String>)>,
    models_tx: std::sync::mpsc::Sender<(String, Result<Vec<String>, String>)>,
    img_seq: u64,
    focus_input: bool,
    aurora: hud::Aurora,
    show_panels: bool,
}

impl JarvisApp {
    fn new(cc: &eframe::CreationContext<'_>, s: session::Session) -> Self {
        let pal = Palette::from_hue(s.config.ui.accent_hue);
        theme::install(&cc.egui_ctx, &pal);
        cc.egui_ctx.set_zoom_factor(s.config.ui.scale);
        egui_extras::install_image_loaders(&cc.egui_ctx);

        let (memory, provider_label) = s.rt.block_on(async {
            let a = s.agent.lock().await;
            (a.memory(), a.provider_label())
        });

        let speaker = Speaker::new(s.config.voice.clone());
        let ctx = cc.egui_ctx.clone();
        let voice = VoiceController::new(s.config.voice.clone(), s.config.language, speaker.clone(), move || ctx.request_repaint());

        // Telemetry sampler thread.
        let telemetry = Arc::new(Mutex::new(None));
        let cpu_hist = Arc::new(Mutex::new(VecDeque::with_capacity(90)));
        {
            let telemetry = telemetry.clone();
            let cpu_hist = cpu_hist.clone();
            std::thread::Builder::new()
                .name("jarvis-telemetry".into())
                .spawn(move || {
                    let mut t = Telemetry::new();
                    let mut tick = 0u64;
                    loop {
                        std::thread::sleep(Duration::from_millis(1000));
                        let snap = t.sample(tick.is_multiple_of(5));
                        let mut h = cpu_hist.lock().unwrap();
                        h.push_back(snap.cpu_usage);
                        if h.len() > 90 {
                            h.pop_front();
                        }
                        drop(h);
                        let mut slot = telemetry.lock().unwrap();
                        let keep_procs = slot.as_ref().map(|s: &Snapshot| s.process_count).unwrap_or(0);
                        let mut snap = snap;
                        if snap.process_count == 0 {
                            snap.process_count = keep_procs;
                        }
                        *slot = Some(snap);
                        tick += 1;
                    }
                })
                .ok();
        }

        // Restore the visible part of the last conversation.
        let mut chat = Vec::new();
        let history: Vec<(Who, String)> = s.rt.block_on(async {
            let a = s.agent.lock().await;
            a.history()
                .iter()
                .filter(|m| !m.has_tool_results())
                .map(|m| {
                    let who = if m.role == jarvis_core::llm::Role::User { Who::User } else { Who::Jarvis };
                    (who, m.text())
                })
                .filter(|(_, t)| !t.trim().is_empty() && !t.starts_with("[Protocol"))
                .collect()
        });
        for (who, text) in history.into_iter().rev().take(20).collect::<Vec<_>>().into_iter().rev() {
            let mut e = ChatEntry::new(who, text);
            e.time = "··:··".into();
            chat.push(e);
        }

        let (models_tx, models_rx) = std::sync::mpsc::channel();
        let boot_done = !s.config.ui.boot_animation;
        let mut app = Self {
            rt: s.rt,
            agent: s.agent,
            events: s.events,
            memory,
            pal,
            provider_label,
            chat,
            input: String::new(),
            attachments: Vec::new(),
            busy: false,
            task: None,
            acting_tool: None,
            error_until: None,
            activity: VecDeque::new(),
            confirm: VecDeque::new(),
            speaker,
            sentences: SentenceBuffer::new(),
            voice,
            listening: false,
            transcribing: false,
            follow_up_pending: false,
            telemetry,
            cpu_hist,
            start: Instant::now(),
            boot_done,
            settings: None,
            models: HashMap::new(),
            models_rx,
            models_tx,
            img_seq: 0,
            focus_input: true,
            aurora: hud::Aurora::new([pal.accent, pal.sky, pal.lilac]),
            show_panels: true,
            config: s.config,
        };
        app.log(format!("J.A.R.V.I.S. {}", jarvis_core::VERSION), app.pal.lilac);
        app.log(app.provider_label.clone(), app.pal.accent);
        if boot_done {
            app.greet();
        }
        app
    }

    fn lang(&self) -> Lang {
        self.config.language
    }

    fn log(&mut self, text: impl Into<String>, color: Color32) {
        self.activity.push_front(Activity { time: chrono::Local::now().format("%H:%M:%S").to_string(), text: text.into(), color });
        self.activity.truncate(120);
    }

    fn say(&self, text: &str) {
        if self.config.voice.speak_replies {
            self.speaker.say(text, self.lang());
        }
    }

    fn greet(&mut self) {
        let hour = chrono::Timelike::hour(&chrono::Local::now());
        let g = i18n::greeting(self.lang(), hour, &self.config.title());
        self.say(&g); // shown on the welcome screen
    }

    fn next_img_uri(&mut self) -> String {
        self.img_seq += 1;
        format!("bytes://jarvis-img-{}.jpg", self.img_seq)
    }

    fn phase(&self) -> Phase {
        if !self.confirm.is_empty() {
            return Phase::Waiting;
        }
        if self.error_until.map(|t| Instant::now() < t).unwrap_or(false) {
            return Phase::Error;
        }
        if self.listening {
            return Phase::Listening;
        }
        if self.transcribing {
            return Phase::Transcribing;
        }
        if self.busy {
            return if self.acting_tool.is_some() { Phase::Acting } else { Phase::Thinking };
        }
        if self.speaker.is_speaking() {
            return Phase::Speaking;
        }
        Phase::Idle
    }

    fn phase_color(&self, p: Phase) -> Color32 {
        match p {
            Phase::Idle | Phase::Speaking => self.pal.accent,
            Phase::Listening => self.pal.lilac,
            Phase::Transcribing => self.pal.sky,
            Phase::Thinking | Phase::Acting => self.pal.amber,
            Phase::Waiting => self.pal.amber,
            Phase::Error => self.pal.red,
        }
    }

    fn phase_text(&self, p: Phase) -> String {
        let l = self.lang();
        match p {
            Phase::Idle if self.voice.hands_free => tr(l, "status.waiting_wake").to_string(),
            Phase::Idle => tr(l, "status.online").to_string(),
            Phase::Listening => tr(l, "status.listening").to_string(),
            Phase::Transcribing => tr(l, "status.transcribing").to_string(),
            Phase::Thinking => tr(l, "status.thinking").to_string(),
            Phase::Acting => view::tool_label(self.acting_tool.as_deref().unwrap_or_default(), l),
            Phase::Speaking => tr(l, "status.speaking").to_string(),
            Phase::Waiting => tr(l, "confirm.title").to_string(),
            Phase::Error => tr(l, "status.error").to_string(),
        }
    }

    // ------------------------------------------------------------------ actions

    fn submit(&mut self, text: String) {
        let text = text.trim().to_string();
        if (text.is_empty() && self.attachments.is_empty()) || self.busy {
            return;
        }
        if text == "/clear" {
            self.new_conversation();
            return;
        }
        self.speaker.stop();
        let images = std::mem::take(&mut self.attachments);
        let mut entry = ChatEntry::new(Who::User, text.clone());
        for img in &images {
            let uri = self.next_img_uri();
            entry.images.push((uri, jarvis_core::media::decode(img).into()));
        }
        self.chat.push(entry);
        self.busy = true;
        self.voice.busy.store(true, std::sync::atomic::Ordering::SeqCst);
        let agent = self.agent.clone();
        let voice_mode = self.config.voice.speak_replies;
        self.task = Some(self.rt.spawn(async move {
            let mut a = agent.lock().await;
            a.voice_mode = voice_mode;
            let _ = a.send(&text, images).await;
        }));
    }

    fn run_protocol(&mut self, name: String) {
        if self.busy {
            return;
        }
        self.chat.push(ChatEntry::new(Who::System, format!("▶ {}: {name}", tr(self.lang(), "panel.protocols"))));
        self.busy = true;
        self.voice.busy.store(true, std::sync::atomic::Ordering::SeqCst);
        let agent = self.agent.clone();
        let voice_mode = self.config.voice.speak_replies;
        self.task = Some(self.rt.spawn(async move {
            let mut a = agent.lock().await;
            a.voice_mode = voice_mode;
            if let Err(e) = a.run_protocol(&name).await {
                let _ = a.events().send(AgentEvent::Error(e.to_string()));
            }
        }));
    }

    fn stop(&mut self) {
        if let Some(t) = self.task.take() {
            t.abort();
        }
        self.speaker.stop();
        self.voice.cancel();
        self.confirm.clear();
        if self.busy {
            self.busy = false;
            self.acting_tool = None;
            self.chat.push(ChatEntry::new(Who::System, if self.lang() == Lang::Es { "■ Detenido." } else { "■ Stopped." }));
        }
        self.voice.busy.store(false, std::sync::atomic::Ordering::SeqCst);
    }

    fn new_conversation(&mut self) {
        self.stop();
        self.chat.clear();
        let agent = self.agent.clone();
        self.rt.spawn(async move { agent.lock().await.clear() });
        self.log(tr(self.lang(), "btn.clear"), self.pal.accent);
    }

    fn attach_screenshot(&mut self) {
        match self.rt.block_on(jarvis_core::media::capture_screen()) {
            Ok(img) => {
                self.attachments.push(img);
                self.log(tr(self.lang(), "misc.screenshot_attached"), self.pal.accent);
            }
            Err(e) => self.log(e.to_string(), self.pal.red),
        }
    }

    fn switch_provider(&mut self, id: String) {
        self.config.active_provider = id.clone();
        self.provider_label = self.config.provider_label(&id);
        let agent = self.agent.clone();
        self.rt.spawn(async move {
            let _ = agent.lock().await.set_provider(&id);
        });
        let _ = self.config.save();
        self.log(self.provider_label.clone(), self.pal.accent);
    }

    fn set_language(&mut self, lang: Lang) {
        self.config.language = lang;
        let agent = self.agent.clone();
        self.rt.spawn(async move { agent.lock().await.set_language(lang) });
        self.voice.set_config(self.config.voice.clone(), lang);
        let _ = self.config.save();
    }

    fn apply_settings(&mut self, ctx: &egui::Context, cfg: Config) {
        let lang = cfg.language;
        self.pal = Palette::from_hue(cfg.ui.accent_hue);
        theme::install(ctx, &self.pal);
        ctx.set_zoom_factor(cfg.ui.scale);
        self.speaker.set_config(cfg.voice.clone());
        self.voice.set_config(cfg.voice.clone(), lang);
        self.provider_label = cfg.provider_label(&cfg.active_provider);
        let agent = self.agent.clone();
        let c = cfg.clone();
        self.rt.spawn(async move {
            let _ = agent.lock().await.apply_config(c);
        });
        match cfg.save() {
            Ok(_) => self.log(tr(lang, "set.saved"), self.pal.green),
            Err(e) => self.log(e.to_string(), self.pal.red),
        }
        self.config = cfg;
    }

    // ------------------------------------------------------------------ events

    fn current_jarvis_entry(&mut self) -> &mut ChatEntry {
        if self.chat.last().map(|e| e.who != Who::Jarvis).unwrap_or(true) {
            self.chat.push(ChatEntry::new(Who::Jarvis, ""));
        }
        self.chat.last_mut().unwrap()
    }

    fn handle_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.events.try_recv() {
            match ev {
                AgentEvent::TurnStarted => {
                    self.sentences = SentenceBuffer::new();
                    self.acting_tool = None;
                }
                AgentEvent::TextDelta(t) => {
                    self.current_jarvis_entry().text.push_str(&t);
                    if self.config.voice.speak_replies {
                        for s in self.sentences.push(&t) {
                            self.speaker.say(&s, self.lang());
                        }
                    }
                    self.acting_tool = None;
                }
                AgentEvent::ToolStarted { name, args } => {
                    let a = util::truncate(&args.to_string(), 140);
                    self.current_jarvis_entry().tools.push(ToolLine { name: name.clone(), args: a, ok: None, summary: String::new() });
                    self.acting_tool = Some(name);
                }
                AgentEvent::ToolFinished { name, ok, summary } => {
                    let color = if ok { self.pal.green } else { self.pal.red };
                    // A denial was already logged by the dialog.
                    if summary != "denied" {
                        self.log(view::tool_label(&name, self.lang()), color);
                    }
                    let entry = self.current_jarvis_entry();
                    if let Some(line) = entry.tools.iter_mut().rev().find(|l| l.name == name && l.ok.is_none()) {
                        line.ok = Some(ok);
                        line.summary = summary;
                    } else {
                        entry.tools.push(ToolLine { name, args: String::new(), ok: Some(ok), summary });
                    }
                    self.acting_tool = None;
                }
                AgentEvent::ToolImage { image, .. } => {
                    let uri = self.next_img_uri();
                    let bytes: Arc<[u8]> = jarvis_core::media::decode(&image).into();
                    self.current_jarvis_entry().images.push((uri, bytes));
                }
                AgentEvent::TurnFinished { .. } => {
                    if self.config.voice.speak_replies {
                        if let Some(rest) = self.sentences.flush() {
                            self.speaker.say(&rest, self.lang());
                        }
                    }
                    self.finish_turn();
                    if self.voice.hands_free {
                        self.follow_up_pending = true;
                    }
                }
                AgentEvent::Error(e) => {
                    self.log(util::truncate(&e, 160), self.pal.red);
                    self.chat.push(ChatEntry::new(Who::Error, e));
                    self.error_until = Some(Instant::now() + Duration::from_secs(3));
                    self.say(if self.lang() == Lang::Es {
                        "Lo siento, señor. Ha ocurrido un error."
                    } else {
                        "Apologies, sir. Something went wrong."
                    });
                    self.finish_turn();
                }
                AgentEvent::Announce(t) => {
                    self.log(t.clone(), self.pal.amber);
                    self.chat.push(ChatEntry::new(Who::Jarvis, format!("🔔 {t}")));
                    self.speaker.say(&t, self.lang());
                    ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
                }
                AgentEvent::Status(s) => self.log(s, self.pal.text_dim),
                AgentEvent::ConfirmRequest { tool, details, reply } => {
                    self.log(format!("{}: {}", view::tool_label(&tool, self.lang()), util::truncate(&details, 80)), self.pal.amber);
                    self.say(if self.lang() == Lang::Es {
                        "Necesito su autorización, señor."
                    } else {
                        "I need your authorization, sir."
                    });
                    ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Critical));
                    self.confirm.push_back(Pending { tool, details, reply: Some(reply) });
                }
            }
        }
        // A protocol without AI steps ends without TurnFinished.
        if self.busy && self.task.as_ref().map(|t| t.is_finished()).unwrap_or(false) {
            self.finish_turn();
        }
        if self.follow_up_pending && !self.speaker.is_speaking() && !self.busy {
            self.follow_up_pending = false;
            self.voice.follow_up();
        }

        while let Ok(ev) = self.voice.events.try_recv() {
            match ev {
                VoiceEvent::Listening => {
                    self.listening = true;
                    self.transcribing = false;
                }
                VoiceEvent::Transcribing => {
                    self.listening = false;
                    self.transcribing = true;
                }
                VoiceEvent::Heard(text) => {
                    self.listening = false;
                    self.transcribing = false;
                    self.log(format!("{}: {text}", tr(self.lang(), "misc.heard")), self.pal.green);
                    self.submit(text);
                }
                VoiceEvent::WakeOnly => {
                    self.listening = false;
                    self.transcribing = false;
                    let yes = tr(self.lang(), "misc.yes_sir");
                    self.speaker.say(yes, self.lang());
                    self.log(yes, self.pal.green);
                }
                VoiceEvent::Ignored(t) => {
                    self.listening = false;
                    self.transcribing = false;
                    self.log(util::truncate(&t, 60), self.pal.text_dim);
                }
                VoiceEvent::Idle => {
                    self.listening = false;
                    self.transcribing = false;
                }
                VoiceEvent::Error(e) => {
                    self.listening = false;
                    self.transcribing = false;
                    self.log(util::truncate(&e, 200), self.pal.red);
                    if self.voice.hands_free {
                        self.voice.set_hands_free(false);
                        self.chat.push(ChatEntry::new(Who::Error, e));
                    }
                }
            }
        }
        while let Ok((id, res)) = self.models_rx.try_recv() {
            match res {
                Ok(list) => {
                    self.log(format!("{id}: {} models", list.len()), self.pal.accent);
                    self.models.insert(id, list);
                }
                Err(e) => self.log(format!("{id}: {e}"), self.pal.red),
            }
        }
        if let Some(e) = self.speaker.take_error() {
            self.log(format!("TTS: {}", util::truncate(&e, 160)), self.pal.red);
        }
    }

    fn finish_turn(&mut self) {
        self.busy = false;
        self.acting_tool = None;
        self.task = None;
        self.voice.busy.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

impl eframe::App for JarvisApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_events(ctx);
        self.draw_backdrop(ctx);

        // Drag & drop images.
        let dropped: Vec<egui::DroppedFile> = ctx.input(|i| i.raw.dropped_files.clone());
        for f in dropped {
            let res = match (&f.path, &f.bytes) {
                (Some(p), _) if jarvis_core::media::is_image_path(p) => jarvis_core::media::load_image_file(p),
                (_, Some(b)) => jarvis_core::media::prepare_image(b),
                _ => continue,
            };
            match res {
                Ok(img) => {
                    self.attachments.push(img);
                    self.log(f.name.clone(), self.pal.accent);
                }
                Err(e) => self.log(e.to_string(), self.pal.red),
            }
        }

        self.top_bar(ctx);
        // Panels give way to the conversation on narrow windows.
        let w = ctx.screen_rect().width();
        if self.show_panels && w >= 900.0 {
            self.left_panel(ctx);
        }
        if self.show_panels && w >= 1180.0 {
            self.right_panel(ctx);
        }
        self.input_bar(ctx);
        self.central(ctx);
        self.confirm_dialog(ctx);

        if let Some(st) = self.settings.as_mut() {
            let level = self.voice.level();
            match st.show(ctx, &self.pal, &self.models, level) {
                SettingsAction::None => {}
                SettingsAction::Cancel => self.settings = None,
                SettingsAction::Save => {
                    let cfg = st.draft.clone();
                    self.settings = None;
                    self.apply_settings(ctx, cfg);
                }
                SettingsAction::FetchModels(id) => {
                    // Use the draft config so unsaved keys/URLs are honoured.
                    let draft = st.draft.clone();
                    let tx = self.models_tx.clone();
                    let c = ctx.clone();
                    self.rt.spawn(async move {
                        let res = match draft.providers.get(&id) {
                            Some(pc) => jarvis_core::llm::build_provider(&id, pc, jarvis_core::llm::http_client())
                                .list_models()
                                .await
                                .map_err(|e| e.to_string()),
                            None => Err("unknown provider".into()),
                        };
                        let _ = tx.send((id, res));
                        c.request_repaint();
                    });
                }
            }
        }

        // The core gathers itself during the first moments, then says hello.
        if !self.boot_done && self.start.elapsed().as_secs_f32() > 1.6 {
            self.boot_done = true;
            self.greet();
        }

        // Keyboard shortcuts.
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::M)) {
            self.voice.push_to_talk();
        }

        let fast = self.busy || self.listening || self.speaker.is_speaking() || !self.boot_done;
        // Smooth while something happens, calm when idle, frugal in the background.
        let ms = match (fast, ctx.input(|i| i.focused)) {
            (true, _) => 16,
            (false, true) => 33,
            (false, false) => 200,
        };
        ctx.request_repaint_after(Duration::from_millis(ms));
    }
}
