//! # J.A.R.V.I.S. voice
//!
//! * [`tts::Speaker`] — interruptible, queued speech with OS / Piper / OpenAI / ElevenLabs engines.
//! * [`stt`] — microphone capture with voice-activity detection and Whisper transcription.
//! * [`speech`] — sentence chunking for streaming TTS and wake-word detection.

pub mod speech;
pub mod stt;
pub mod tts;
pub mod wav;

pub use speech::{extract_command, SentenceBuffer};
pub use stt::{listen_once, RecordControl, RecordOptions, Transcriber};
pub use tts::Speaker;
