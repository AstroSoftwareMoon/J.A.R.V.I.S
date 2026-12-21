//! Background voice controller for the HUD: push-to-talk, hands-free wake
//! word, and follow-up questions without repeating the wake word.

use jarvis_core::config::VoiceConfig;
use jarvis_core::Lang;
use jarvis_voice::{extract_command, RecordControl, RecordOptions, Speaker, Transcriber};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

pub enum VoiceCmd {
    PushToTalk,
    HandsFree(bool),
    /// Listen once more without wake word (after J.A.R.V.I.S. answered).
    FollowUp,
    Config(Box<VoiceConfig>, Lang),
}

#[derive(Debug)]
pub enum VoiceEvent {
    Listening,
    Transcribing,
    Heard(String),
    /// Only the wake word was said.
    WakeOnly,
    Ignored(String),
    Idle,
    Error(String),
}

pub struct VoiceController {
    tx: Sender<VoiceCmd>,
    pub events: Receiver<VoiceEvent>,
    pub ctl: Arc<RecordControl>,
    /// Set by the UI while the agent is thinking, so we do not listen then.
    pub busy: Arc<AtomicBool>,
    pub hands_free: bool,
    pub recording: Arc<AtomicBool>,
}

impl VoiceController {
    pub fn new(cfg: VoiceConfig, lang: Lang, speaker: Speaker, repaint: impl Fn() + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        let (etx, events) = mpsc::channel();
        let ctl = Arc::new(RecordControl::default());
        let busy = Arc::new(AtomicBool::new(false));
        let recording = Arc::new(AtomicBool::new(false));
        let worker = Worker {
            rx,
            etx,
            ctl: ctl.clone(),
            busy: busy.clone(),
            recording: recording.clone(),
            speaker,
            cfg,
            lang,
            repaint: Box::new(repaint),
        };
        std::thread::Builder::new().name("jarvis-voice".into()).spawn(move || worker.run()).expect("voice thread");
        Self { tx, events, ctl, busy, hands_free: false, recording }
    }

    pub fn push_to_talk(&self) {
        if self.recording.load(Ordering::SeqCst) {
            // Second click: stop and transcribe now.
            self.ctl.finish.store(true, Ordering::SeqCst);
        } else {
            let _ = self.tx.send(VoiceCmd::PushToTalk);
        }
    }

    pub fn set_hands_free(&mut self, on: bool) {
        self.hands_free = on;
        if !on {
            self.ctl.cancel.store(true, Ordering::SeqCst);
        }
        let _ = self.tx.send(VoiceCmd::HandsFree(on));
    }

    pub fn follow_up(&self) {
        let _ = self.tx.send(VoiceCmd::FollowUp);
    }

    pub fn cancel(&self) {
        self.ctl.cancel.store(true, Ordering::SeqCst);
    }

    pub fn set_config(&self, cfg: VoiceConfig, lang: Lang) {
        let _ = self.tx.send(VoiceCmd::Config(Box::new(cfg), lang));
    }

    pub fn level(&self) -> f32 {
        self.ctl.level()
    }
}

struct Worker {
    rx: Receiver<VoiceCmd>,
    etx: Sender<VoiceEvent>,
    ctl: Arc<RecordControl>,
    busy: Arc<AtomicBool>,
    recording: Arc<AtomicBool>,
    speaker: Speaker,
    cfg: VoiceConfig,
    lang: Lang,
    repaint: Box<dyn Fn() + Send>,
}

enum Mode {
    /// Wake word required.
    Wake,
    /// Anything said is a command.
    Direct,
}

impl Worker {
    fn emit(&self, e: VoiceEvent) {
        let _ = self.etx.send(e);
        (self.repaint)();
    }

    fn wait_quiet(&self) {
        std::thread::sleep(Duration::from_millis(120));
        while self.speaker.is_speaking() || self.busy.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(80));
        }
    }

    fn run(mut self) {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("voice runtime");
        let mut transcriber = Transcriber::new(self.cfg.clone());
        let mut hands_free = false;
        loop {
            let cmd = if hands_free {
                match self.rx.try_recv() {
                    Ok(c) => Some(c),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => return,
                }
            } else {
                match self.rx.recv() {
                    Ok(c) => Some(c),
                    Err(_) => return,
                }
            };
            match cmd {
                Some(VoiceCmd::Config(c, l)) => {
                    self.cfg = *c;
                    self.lang = l;
                    transcriber = Transcriber::new(self.cfg.clone());
                    continue;
                }
                Some(VoiceCmd::HandsFree(on)) => {
                    hands_free = on;
                    if !on {
                        self.emit(VoiceEvent::Idle);
                    }
                    continue;
                }
                Some(VoiceCmd::PushToTalk) => {
                    self.speaker.stop();
                    self.listen(&rt, &transcriber, Mode::Direct, Some(Duration::from_secs(8)));
                    continue;
                }
                Some(VoiceCmd::FollowUp) => {
                    if hands_free {
                        self.wait_quiet();
                        self.listen(&rt, &transcriber, Mode::Direct, Some(Duration::from_secs(6)));
                    }
                    continue;
                }
                None => {}
            }
            // Hands-free idle listening.
            if self.speaker.is_speaking() || self.busy.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            self.listen(&rt, &transcriber, Mode::Wake, Some(Duration::from_millis(2500)));
        }
    }

    fn listen(&self, rt: &tokio::runtime::Runtime, transcriber: &Transcriber, mode: Mode, wait: Option<Duration>) {
        self.ctl.reset();
        self.recording.store(true, Ordering::SeqCst);
        self.emit(VoiceEvent::Listening);
        let opts = RecordOptions::from_config(&self.cfg, wait);
        let ctl = self.ctl.clone();
        let res = rt.block_on(async {
            let c = ctl.clone();
            let audio = tokio::task::spawn_blocking(move || jarvis_voice::stt::record_utterance(&opts, &c)).await;
            match audio {
                Ok(Ok(Some(samples))) => {
                    self.recording.store(false, Ordering::SeqCst);
                    self.emit(VoiceEvent::Transcribing);
                    transcriber.transcribe(&samples, self.lang).await.map(Some)
                }
                Ok(Ok(None)) => Ok(None),
                Ok(Err(e)) => Err(e),
                Err(e) => Err(anyhow::anyhow!(e)),
            }
        });
        self.recording.store(false, Ordering::SeqCst);
        match res {
            Ok(Some(text)) if !text.is_empty() => match mode {
                Mode::Direct => self.emit(VoiceEvent::Heard(text)),
                Mode::Wake => match extract_command(&text, &self.cfg.wake_word, &self.cfg.wake_aliases) {
                    Some(cmd) if cmd.is_empty() => {
                        self.emit(VoiceEvent::WakeOnly);
                        // Give the UI time to answer "Yes, sir?" then take the command.
                        std::thread::sleep(Duration::from_millis(300));
                        self.wait_quiet();
                        self.listen(rt, transcriber, Mode::Direct, Some(Duration::from_secs(7)));
                    }
                    Some(cmd) => self.emit(VoiceEvent::Heard(cmd)),
                    None => self.emit(VoiceEvent::Ignored(text)),
                },
            },
            Ok(_) => self.emit(VoiceEvent::Idle),
            Err(e) => {
                self.emit(VoiceEvent::Error(format!("{e:#}")));
                std::thread::sleep(Duration::from_secs(2));
            }
        }
    }
}
