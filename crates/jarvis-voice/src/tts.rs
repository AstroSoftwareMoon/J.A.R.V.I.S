//! Text-to-speech with several engines and an interruptible playback queue.

use crate::speech::clean_for_speech;
use anyhow::{bail, Context, Result};
use jarvis_core::config::{TtsEngine, VoiceConfig};
use jarvis_core::Lang;
use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

enum Cmd {
    Say { text: String, lang: Lang, gen: u64 },
    Config(Box<VoiceConfig>),
}

#[derive(Default)]
struct Shared {
    speaking: AtomicBool,
    queued: AtomicUsize,
    generation: AtomicU64,
    child: Mutex<Option<Child>>,
    #[cfg(feature = "audio")]
    sink: Mutex<Option<Arc<rodio::Sink>>>,
    last_error: Mutex<Option<String>>,
}

/// Cheap-to-clone handle to the speech worker thread.
#[derive(Clone)]
pub struct Speaker {
    tx: Sender<Cmd>,
    shared: Arc<Shared>,
}

impl Speaker {
    pub fn new(cfg: VoiceConfig) -> Self {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Shared::default());
        let s = shared.clone();
        std::thread::Builder::new().name("jarvis-tts".into()).spawn(move || worker(rx, s, cfg)).expect("spawn tts thread");
        Self { tx, shared }
    }

    /// Queue text to be spoken (markdown is cleaned up first).
    pub fn say(&self, text: &str, lang: Lang) {
        let clean = clean_for_speech(text, lang);
        if clean.trim().is_empty() {
            return;
        }
        self.shared.queued.fetch_add(1, Ordering::SeqCst);
        let gen = self.shared.generation.load(Ordering::SeqCst);
        let _ = self.tx.send(Cmd::Say { text: clean, lang, gen });
    }

    /// Stop immediately and drop everything queued.
    pub fn stop(&self) {
        self.shared.generation.fetch_add(1, Ordering::SeqCst);
        if let Some(mut c) = self.shared.child.lock().unwrap().take() {
            let _ = c.kill();
        }
        #[cfg(feature = "audio")]
        if let Some(s) = self.shared.sink.lock().unwrap().as_ref() {
            s.stop();
        }
    }

    pub fn is_speaking(&self) -> bool {
        self.shared.speaking.load(Ordering::SeqCst) || self.shared.queued.load(Ordering::SeqCst) > 0
    }

    pub fn set_config(&self, cfg: VoiceConfig) {
        let _ = self.tx.send(Cmd::Config(Box::new(cfg)));
    }

    /// Last synthesis error (e.g. missing API key), cleared on read.
    pub fn take_error(&self) -> Option<String> {
        self.shared.last_error.lock().unwrap().take()
    }
}

fn worker(rx: Receiver<Cmd>, shared: Arc<Shared>, mut cfg: VoiceConfig) {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tts runtime");
    let http = jarvis_core::llm::http_client();
    let mut player = Player::default();

    while let Ok(cmd) = rx.recv() {
        match cmd {
            Cmd::Config(c) => cfg = *c,
            Cmd::Say { text, lang, gen } => {
                shared.queued.fetch_sub(1, Ordering::SeqCst);
                if gen != shared.generation.load(Ordering::SeqCst) {
                    continue; // stopped while queued
                }
                shared.speaking.store(true, Ordering::SeqCst);
                let res = (|| -> Result<()> {
                    match cfg.tts_engine {
                        TtsEngine::None => Ok(()),
                        TtsEngine::System => speak_system(&text, lang, &cfg, &shared, gen),
                        TtsEngine::Piper => {
                            let wav = piper(&text, lang, &cfg)?;
                            player.play_wav(wav, &shared, gen)
                        }
                        TtsEngine::OpenAi => {
                            let wav = rt.block_on(openai_tts(&http, &text, &cfg))?;
                            player.play_wav(wav, &shared, gen)
                        }
                        TtsEngine::ElevenLabs => {
                            let pcm = rt.block_on(elevenlabs_tts(&http, &text, &cfg))?;
                            player.play_wav(pcm16_to_wav(&pcm, 22050), &shared, gen)
                        }
                    }
                })();
                if let Err(e) = res {
                    tracing::warn!("tts error: {e:#}");
                    *shared.last_error.lock().unwrap() = Some(format!("{e:#}"));
                    // Fall back to the OS voice so the user still hears something.
                    if cfg.tts_engine != TtsEngine::System && cfg.tts_engine != TtsEngine::None {
                        let _ = speak_system(&text, lang, &cfg, &shared, gen);
                    }
                }
                shared.speaking.store(false, Ordering::SeqCst);
            }
        }
    }
}

/// Run a child process, killing it if `stop()` is called meanwhile.
fn run_interruptible(mut cmd: Command, stdin: Option<&str>, shared: &Shared, gen: u64) -> Result<bool> {
    cmd.stdout(Stdio::null()).stderr(Stdio::piped());
    cmd.stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn()?;
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        let _ = pipe.write_all(text.as_bytes());
    }
    *shared.child.lock().unwrap() = Some(child);
    loop {
        std::thread::sleep(Duration::from_millis(25));
        let mut guard = shared.child.lock().unwrap();
        let Some(c) = guard.as_mut() else { return Ok(false) }; // killed by stop()
        if gen != shared.generation.load(Ordering::SeqCst) {
            let _ = c.kill();
            *guard = None;
            return Ok(false);
        }
        if let Some(status) = c.try_wait()? {
            *guard = None;
            return Ok(status.success());
        }
    }
}

fn speak_system(text: &str, lang: Lang, cfg: &VoiceConfig, shared: &Shared, gen: u64) -> Result<()> {
    let voice = match lang {
        Lang::Es => cfg.system_voice_es.clone(),
        Lang::En => cfg.system_voice_en.clone(),
    };
    if cfg!(target_os = "macos") {
        let rate = ((cfg.rate * 185.0) as i32).to_string();
        // Daniel (en-GB) is about as close to a certain butler as macOS gets.
        let voice = voice.unwrap_or_else(|| match lang {
            Lang::Es => "Jorge".into(),
            Lang::En => "Daniel".into(),
        });
        let mut c = Command::new("say");
        c.args(["-v", &voice, "-r", &rate, "--", text]);
        if !run_interruptible(c, None, shared, gen)? && gen == shared.generation.load(Ordering::SeqCst) {
            let mut c = Command::new("say");
            c.args(["-r", &rate, "--", text]);
            run_interruptible(c, None, shared, gen)?;
        }
        Ok(())
    } else if cfg!(windows) {
        let culture = match lang {
            Lang::Es => "es-ES",
            Lang::En => "en-GB",
        };
        let select = match voice {
            Some(v) => format!("try {{ $s.SelectVoice('{}') }} catch {{}}", v.replace('\'', "''")),
            None => format!(
                "try {{ $s.SelectVoiceByHints([System.Speech.Synthesis.VoiceGender]::Male, [System.Speech.Synthesis.VoiceAge]::Adult, 0, [System.Globalization.CultureInfo]'{culture}') }} catch {{ \
                 $v = $s.GetInstalledVoices() | Where-Object {{ $_.VoiceInfo.Culture.Name -like '{}*' }} | Select-Object -First 1; \
                 if ($v) {{ $s.SelectVoice($v.VoiceInfo.Name) }} }}",
                lang.code()
            ),
        };
        let rate = (((cfg.rate - 1.0) * 10.0).round() as i32).clamp(-10, 10);
        let script = format!(
            "[Console]::InputEncoding=[System.Text.Encoding]::UTF8; Add-Type -AssemblyName System.Speech; \
             $s=New-Object System.Speech.Synthesis.SpeechSynthesizer; {select}; $s.Rate={rate}; \
             $s.Speak([Console]::In.ReadToEnd())"
        );
        let mut c = Command::new("powershell");
        c.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
        run_interruptible(c, Some(text), shared, gen)?;
        Ok(())
    } else {
        let espeak_voice = voice.unwrap_or_else(|| match lang {
            Lang::Es => "es".into(),
            Lang::En => "en-gb".into(),
        });
        let wpm = ((cfg.rate * 165.0) as i32).to_string();
        for prog in ["espeak-ng", "espeak"] {
            if jarvis_core::util::which(prog) {
                let mut c = Command::new(prog);
                c.args(["-v", &espeak_voice, "-s", &wpm, text]);
                run_interruptible(c, None, shared, gen)?;
                return Ok(());
            }
        }
        if jarvis_core::util::which("spd-say") {
            let rate = (((cfg.rate - 1.0) * 100.0) as i32).clamp(-100, 100).to_string();
            let mut c = Command::new("spd-say");
            c.args(["-w", "-l", lang.code(), "-r", &rate, text]);
            run_interruptible(c, None, shared, gen)?;
            return Ok(());
        }
        if jarvis_core::util::which("festival") {
            let mut c = Command::new("festival");
            c.arg("--tts");
            run_interruptible(c, Some(text), shared, gen)?;
            return Ok(());
        }
        bail!("no speech synthesizer found: install espeak-ng (or speech-dispatcher), or use Piper / OpenAI / ElevenLabs")
    }
}

fn piper(text: &str, lang: Lang, cfg: &VoiceConfig) -> Result<Vec<u8>> {
    let model = match lang {
        Lang::Es => cfg.piper_model_es.clone(),
        Lang::En => cfg.piper_model_en.clone(),
    }
    .context("no Piper model configured for this language (voice.piper_model_es / piper_model_en)")?;
    let out = std::env::temp_dir().join(format!("jarvis-piper-{}.wav", std::process::id()));
    let mut child = Command::new(&cfg.piper_binary)
        .args(["--model", &model, "--output_file", &out.to_string_lossy()])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("cannot start `{}`", cfg.piper_binary))?;
    child.stdin.take().unwrap().write_all(text.as_bytes())?;
    if !child.wait()?.success() {
        bail!("piper failed");
    }
    let bytes = std::fs::read(&out)?;
    let _ = std::fs::remove_file(&out);
    Ok(bytes)
}

async fn openai_tts(http: &reqwest::Client, text: &str, cfg: &VoiceConfig) -> Result<Vec<u8>> {
    let key = std::env::var(&cfg.openai_tts_api_key_env).ok().filter(|k| !k.is_empty());
    let mut body = serde_json::json!({
        "model": cfg.openai_tts_model,
        "voice": cfg.openai_tts_voice,
        "input": text,
        "response_format": "wav",
    });
    if !cfg.openai_tts_instructions.is_empty() && cfg.openai_tts_model.contains("gpt") {
        body["instructions"] = cfg.openai_tts_instructions.clone().into();
    }
    if (cfg.rate - 1.0).abs() > 0.01 && !cfg.openai_tts_model.contains("gpt") {
        body["speed"] = cfg.rate.clamp(0.25, 4.0).into();
    }
    let mut rb = http.post(format!("{}/audio/speech", cfg.openai_tts_base_url.trim_end_matches('/'))).json(&body);
    if let Some(k) = key {
        rb = rb.bearer_auth(k);
    }
    let resp = rb.timeout(Duration::from_secs(60)).send().await?;
    if !resp.status().is_success() {
        bail!("OpenAI TTS: HTTP {} {}", resp.status(), resp.text().await.unwrap_or_default());
    }
    Ok(resp.bytes().await?.to_vec())
}

async fn elevenlabs_tts(http: &reqwest::Client, text: &str, cfg: &VoiceConfig) -> Result<Vec<u8>> {
    let key = std::env::var(&cfg.elevenlabs_api_key_env)
        .ok()
        .filter(|k| !k.is_empty())
        .with_context(|| format!("ElevenLabs key missing (env {})", cfg.elevenlabs_api_key_env))?;
    let resp = http
        .post(format!("https://api.elevenlabs.io/v1/text-to-speech/{}?output_format=pcm_22050", cfg.elevenlabs_voice_id))
        .header("xi-api-key", key)
        .json(&serde_json::json!({"text": text, "model_id": cfg.elevenlabs_model}))
        .timeout(Duration::from_secs(60))
        .send()
        .await?;
    if !resp.status().is_success() {
        bail!("ElevenLabs: HTTP {} {}", resp.status(), resp.text().await.unwrap_or_default());
    }
    Ok(resp.bytes().await?.to_vec())
}

fn pcm16_to_wav(pcm: &[u8], rate: u32) -> Vec<u8> {
    let samples: Vec<i16> = pcm.as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c)).collect();
    crate::wav::encode_i16(&samples, rate)
}

/// Plays WAV bytes; keeps the output stream open between utterances.
#[derive(Default)]
struct Player {
    #[cfg(feature = "audio")]
    output: Option<(rodio::OutputStream, rodio::OutputStreamHandle)>,
}

impl Player {
    #[cfg(feature = "audio")]
    fn play_wav(&mut self, wav: Vec<u8>, shared: &Shared, gen: u64) -> Result<()> {
        if self.output.is_none() {
            self.output = Some(rodio::OutputStream::try_default().context("no audio output device")?);
        }
        let (_, handle) = self.output.as_ref().unwrap();
        let sink = Arc::new(rodio::Sink::try_new(handle)?);
        sink.append(rodio::Decoder::new(std::io::Cursor::new(wav)).context("decoding audio")?);
        *shared.sink.lock().unwrap() = Some(sink.clone());
        while !sink.empty() {
            if gen != shared.generation.load(Ordering::SeqCst) {
                sink.stop();
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        *shared.sink.lock().unwrap() = None;
        Ok(())
    }

    /// Without the `audio` feature, hand the WAV to the OS player.
    #[cfg(not(feature = "audio"))]
    fn play_wav(&mut self, wav: Vec<u8>, shared: &Shared, gen: u64) -> Result<()> {
        let path = std::env::temp_dir().join(format!("jarvis-tts-{}.wav", std::process::id()));
        std::fs::write(&path, wav)?;
        let p = path.to_string_lossy().to_string();
        let cmd = if cfg!(target_os = "macos") {
            let mut c = Command::new("afplay");
            c.arg(&p);
            c
        } else if cfg!(windows) {
            let mut c = Command::new("powershell");
            c.args(["-NoProfile", "-Command", &format!("(New-Object Media.SoundPlayer '{p}').PlaySync()")]);
            c
        } else {
            let mut c = Command::new(if jarvis_core::util::which("paplay") { "paplay" } else { "aplay" });
            c.arg(&p);
            c
        };
        run_interruptible(cmd, None, shared, gen)?;
        let _ = std::fs::remove_file(&path);
        Ok(())
    }
}
