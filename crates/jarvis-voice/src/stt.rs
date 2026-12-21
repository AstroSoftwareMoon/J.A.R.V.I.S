//! Speech-to-text: microphone capture with voice-activity detection, then
//! Whisper (cloud API, local server, or embedded whisper.cpp).

use anyhow::{bail, Context, Result};
use jarvis_core::config::{SttEngine, VoiceConfig};
use jarvis_core::Lang;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub const TARGET_RATE: u32 = 16_000;

/// Shared flags to steer an ongoing recording from other threads.
#[derive(Default)]
pub struct RecordControl {
    /// Abort and return nothing.
    pub cancel: AtomicBool,
    /// Finish now and return what was captured (push-to-talk release).
    pub finish: AtomicBool,
    /// Current input level (f32 bits, 0..1) for the HUD meter.
    pub level: AtomicU32,
}

impl RecordControl {
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }

    pub fn reset(&self) {
        self.cancel.store(false, Ordering::SeqCst);
        self.finish.store(false, Ordering::SeqCst);
        self.level.store(0f32.to_bits(), Ordering::Relaxed);
    }
}

#[derive(Debug, Clone)]
pub struct RecordOptions {
    pub threshold: f32,
    pub silence_ms: u32,
    pub max_secs: u32,
    pub device: Option<String>,
    /// Give up if nobody starts speaking within this time.
    pub wait_timeout: Option<Duration>,
}

impl RecordOptions {
    pub fn from_config(v: &VoiceConfig, wait_timeout: Option<Duration>) -> Self {
        Self {
            threshold: v.vad_threshold as f32,
            silence_ms: v.silence_ms,
            max_secs: v.max_record_secs,
            device: v.input_device.clone(),
            wait_timeout,
        }
    }
}

#[cfg(feature = "audio")]
pub fn list_input_devices() -> Vec<String> {
    use cpal::traits::{DeviceTrait, HostTrait};
    cpal::default_host().input_devices().map(|it| it.filter_map(|d| d.name().ok()).collect()).unwrap_or_default()
}

#[cfg(not(feature = "audio"))]
pub fn list_input_devices() -> Vec<String> {
    Vec::new()
}

pub fn audio_supported() -> bool {
    cfg!(feature = "audio")
}

/// Block until one utterance has been captured. Returns 16 kHz mono samples,
/// or `None` when cancelled / timed out / nothing but noise.
#[cfg(feature = "audio")]
pub fn record_utterance(opts: &RecordOptions, ctl: &RecordControl) -> Result<Option<Vec<f32>>> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::SampleFormat;
    use std::collections::VecDeque;
    use std::sync::mpsc;

    let host = cpal::default_host();
    let device = opts
        .device
        .as_ref()
        .and_then(|want| host.input_devices().ok()?.find(|d| d.name().map(|n| n.contains(want.as_str())).unwrap_or(false)))
        .or_else(|| host.default_input_device())
        .context("no microphone found")?;
    let supported = device.default_input_config().context("microphone has no usable configuration")?;
    let rate = supported.sample_rate().0;
    let channels = supported.channels() as usize;
    let config: cpal::StreamConfig = supported.config();
    let (tx, rx) = mpsc::channel::<Vec<f32>>();
    let err_fn = |e| tracing::warn!("microphone stream error: {e}");

    fn mono<T: Copy>(data: &[T], channels: usize, conv: impl Fn(T) -> f32) -> Vec<f32> {
        data.chunks(channels.max(1)).map(|f| f.iter().map(|&s| conv(s)).sum::<f32>() / f.len() as f32).collect()
    }

    let stream = match supported.sample_format() {
        SampleFormat::F32 => {
            let tx = tx.clone();
            device.build_input_stream(&config, move |d: &[f32], _| drop(tx.send(mono(d, channels, |s| s))), err_fn, None)?
        }
        SampleFormat::I16 => {
            let tx = tx.clone();
            device.build_input_stream(
                &config,
                move |d: &[i16], _| drop(tx.send(mono(d, channels, |s| s as f32 / 32768.0))),
                err_fn,
                None,
            )?
        }
        SampleFormat::U16 => {
            let tx = tx.clone();
            device.build_input_stream(
                &config,
                move |d: &[u16], _| drop(tx.send(mono(d, channels, |s| (s as f32 - 32768.0) / 32768.0))),
                err_fn,
                None,
            )?
        }
        SampleFormat::I32 => {
            let tx = tx.clone();
            device.build_input_stream(
                &config,
                move |d: &[i32], _| drop(tx.send(mono(d, channels, |s| s as f32 / 2_147_483_648.0))),
                err_fn,
                None,
            )?
        }
        other => bail!("unsupported microphone sample format {other:?}"),
    };
    drop(tx);
    stream.play()?;

    let frame_len = (rate as usize * 30 / 1000).max(1); // 30 ms frames
    let frame_ms = 30u32;
    let mut pending: Vec<f32> = Vec::new();
    let mut preroll: VecDeque<Vec<f32>> = VecDeque::new();
    let mut recorded: Vec<f32> = Vec::new();
    let mut started = false;
    let mut loud_frames = 0u32;
    let mut silent_ms = 0u32;
    let mut calib: Vec<f32> = Vec::new();
    let mut threshold = opts.threshold;
    let begin = std::time::Instant::now();

    loop {
        if ctl.cancel.load(Ordering::SeqCst) {
            return Ok(None);
        }
        if ctl.finish.load(Ordering::SeqCst) {
            break;
        }
        if !started {
            if let Some(t) = opts.wait_timeout {
                if begin.elapsed() > t {
                    return Ok(None);
                }
            }
        }
        let chunk = match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(c) => c,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => bail!("microphone disconnected"),
        };
        pending.extend(chunk);
        while pending.len() >= frame_len {
            let frame: Vec<f32> = pending.drain(..frame_len).collect();
            let rms = (frame.iter().map(|s| s * s).sum::<f32>() / frame.len() as f32).sqrt();
            ctl.level.store((rms * 8.0).min(1.0).to_bits(), Ordering::Relaxed);

            // Calibrate against ambient noise during the first 300 ms.
            if calib.len() < 10 {
                calib.push(rms);
                if calib.len() == 10 {
                    let noise = calib.iter().sum::<f32>() / calib.len() as f32;
                    threshold = opts.threshold.max(noise * 2.5);
                }
            }

            if !started {
                preroll.push_back(frame);
                if preroll.len() > 10 {
                    preroll.pop_front();
                }
                loud_frames = if rms > threshold { loud_frames + 1 } else { 0 };
                if loud_frames >= 3 {
                    started = true;
                    silent_ms = 0;
                    recorded = preroll.drain(..).flatten().collect();
                }
            } else {
                recorded.extend_from_slice(&frame);
                if rms < threshold * 0.7 {
                    silent_ms += frame_ms;
                } else {
                    silent_ms = 0;
                }
                let secs = recorded.len() as f32 / rate as f32;
                if silent_ms >= opts.silence_ms || secs >= opts.max_secs as f32 {
                    drop(stream);
                    return Ok(finish(recorded, rate));
                }
            }
        }
    }
    drop(stream);
    if recorded.is_empty() {
        // Push-to-talk released: use whatever was heard, even if quiet.
        recorded = preroll.into_iter().flatten().collect();
        recorded.extend(pending);
    }
    Ok(finish(recorded, rate))
}

#[cfg(feature = "audio")]
fn finish(recorded: Vec<f32>, rate: u32) -> Option<Vec<f32>> {
    if (recorded.len() as f32 / rate as f32) < 0.35 {
        return None;
    }
    let mut out = crate::wav::resample(&recorded, rate, TARGET_RATE);
    // Normalise quiet microphones.
    let peak = out.iter().fold(0f32, |m, s| m.max(s.abs()));
    if peak > 0.0 && peak < 0.5 {
        let gain = (0.8 / peak).min(8.0);
        out.iter_mut().for_each(|s| *s *= gain);
    }
    Some(out)
}

#[cfg(not(feature = "audio"))]
pub fn record_utterance(_opts: &RecordOptions, _ctl: &RecordControl) -> Result<Option<Vec<f32>>> {
    bail!("this build has no audio support (rebuild with the `audio` feature)")
}

/// Known Whisper hallucinations on silence/noise.
fn is_hallucination(t: &str) -> bool {
    let l = t.to_lowercase();
    let l = l.trim().trim_matches(|c: char| c.is_ascii_punctuation() || c.is_whitespace());
    l.is_empty()
        || [
            "gracias por ver el video",
            "gracias por ver",
            "subtítulos realizados por la comunidad de amara.org",
            "subtitulado por la comunidad de amara.org",
            "thank you for watching",
            "thanks for watching",
            "you",
            "gracias",
            "música",
            "music",
            "suscríbete",
        ]
        .iter()
        .any(|h| l == *h || (l.len() > 20 && l.contains("amara.org")))
}

pub struct Transcriber {
    http: reqwest::Client,
    cfg: VoiceConfig,
    #[cfg(feature = "local-whisper")]
    local: std::sync::Mutex<Option<Arc<whisper_rs::WhisperContext>>>,
}

impl Transcriber {
    pub fn new(cfg: VoiceConfig) -> Self {
        Self {
            http: jarvis_core::llm::http_client(),
            cfg,
            #[cfg(feature = "local-whisper")]
            local: std::sync::Mutex::new(None),
        }
    }

    pub fn config(&self) -> &VoiceConfig {
        &self.cfg
    }

    /// Transcribe 16 kHz mono audio. Returns an empty string for silence.
    pub async fn transcribe(&self, samples: &[f32], hint: Lang) -> Result<String> {
        let text = match self.cfg.stt_engine {
            SttEngine::None => bail!("speech recognition disabled (voice.stt_engine = \"none\")"),
            SttEngine::OpenAi => self.transcribe_api(samples).await?,
            SttEngine::Local => self.transcribe_local(samples, hint).await?,
        };
        let text = text.trim().to_string();
        Ok(if is_hallucination(&text) { String::new() } else { text })
    }

    async fn transcribe_api(&self, samples: &[f32]) -> Result<String> {
        let wav = crate::wav::encode_f32(samples, TARGET_RATE);
        let part = reqwest::multipart::Part::bytes(wav).file_name("audio.wav").mime_str("audio/wav")?;
        let mut form = reqwest::multipart::Form::new()
            .part("file", part)
            .text("model", self.cfg.stt_model.clone())
            .text("response_format", "json")
            .text("temperature", "0")
            .text("prompt", "Jarvis, J.A.R.V.I.S.");
        if self.cfg.stt_language != "auto" && !self.cfg.stt_language.is_empty() {
            form = form.text("language", self.cfg.stt_language.clone());
        }
        let mut rb = self
            .http
            .post(format!("{}/audio/transcriptions", self.cfg.stt_base_url.trim_end_matches('/')))
            .multipart(form)
            .timeout(Duration::from_secs(60));
        let key = std::env::var(&self.cfg.stt_api_key_env).ok().filter(|k| !k.is_empty());
        let remote = !self.cfg.stt_base_url.contains("localhost") && !self.cfg.stt_base_url.contains("127.0.0.1");
        match key {
            Some(k) => rb = rb.bearer_auth(k),
            None if remote => bail!(
                "speech recognition needs an API key: set {} (or point voice.stt_base_url to a local Whisper server, \
                 or build with --features local-whisper)",
                self.cfg.stt_api_key_env
            ),
            None => {}
        }
        let resp = rb.send().await.context("connecting to the Whisper endpoint")?;
        if !resp.status().is_success() {
            bail!("Whisper: HTTP {} {}", resp.status(), resp.text().await.unwrap_or_default());
        }
        let v: serde_json::Value = resp.json().await?;
        Ok(v["text"].as_str().unwrap_or("").to_string())
    }

    #[cfg(feature = "local-whisper")]
    async fn transcribe_local(&self, samples: &[f32], hint: Lang) -> Result<String> {
        use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};
        let ctx = {
            let mut guard = self.local.lock().unwrap();
            if guard.is_none() {
                let path = self
                    .cfg
                    .whisper_model_path
                    .clone()
                    .context("set voice.whisper_model_path to a ggml model, e.g. ggml-base.bin or ggml-large-v3-turbo.bin")?;
                let ctx = WhisperContext::new_with_params(&path, WhisperContextParameters::default())
                    .map_err(|e| anyhow::anyhow!("loading whisper model: {e:?}"))?;
                *guard = Some(Arc::new(ctx));
            }
            guard.clone().unwrap()
        };
        let lang = if self.cfg.stt_language == "auto" { "auto".to_string() } else { self.cfg.stt_language.clone() };
        let _ = hint;
        let samples = samples.to_vec();
        tokio::task::spawn_blocking(move || -> Result<String> {
            let mut state = ctx.create_state().map_err(|e| anyhow::anyhow!("{e:?}"))?;
            let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
            params.set_language(Some(&lang));
            params.set_print_progress(false);
            params.set_print_realtime(false);
            params.set_print_special(false);
            params.set_print_timestamps(false);
            params.set_initial_prompt("Jarvis, J.A.R.V.I.S.");
            params.set_n_threads(std::thread::available_parallelism().map(|n| n.get() as i32).unwrap_or(4).min(8));
            state.full(params, &samples).map_err(|e| anyhow::anyhow!("{e:?}"))?;
            let n = state.full_n_segments().map_err(|e| anyhow::anyhow!("{e:?}"))?;
            let mut text = String::new();
            for i in 0..n {
                text.push_str(&state.full_get_segment_text(i).map_err(|e| anyhow::anyhow!("{e:?}"))?);
            }
            Ok(text)
        })
        .await?
    }

    #[cfg(not(feature = "local-whisper"))]
    async fn transcribe_local(&self, _samples: &[f32], _hint: Lang) -> Result<String> {
        bail!("embedded whisper not compiled in: rebuild with `cargo build --release --features local-whisper`")
    }
}

/// Record one utterance and transcribe it.
pub async fn listen_once(transcriber: &Transcriber, ctl: Arc<RecordControl>, opts: RecordOptions, hint: Lang) -> Result<Option<String>> {
    let c = ctl.clone();
    let audio = tokio::task::spawn_blocking(move || record_utterance(&opts, &c)).await??;
    ctl.level.store(0f32.to_bits(), Ordering::Relaxed);
    let Some(samples) = audio else { return Ok(None) };
    let text = transcriber.transcribe(&samples, hint).await?;
    Ok((!text.is_empty()).then_some(text))
}

#[cfg(test)]
mod tests {
    #[test]
    fn filters_whisper_hallucinations() {
        assert!(super::is_hallucination(" Gracias por ver el video."));
        assert!(super::is_hallucination("..."));
        assert!(!super::is_hallucination("Jarvis, ¿qué hora es?"));
    }
}
