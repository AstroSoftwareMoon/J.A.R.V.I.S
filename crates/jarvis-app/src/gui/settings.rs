//! Settings window.

use super::theme::{orbitron, Palette};
use eframe::egui::{self, RichText};
use jarvis_core::config::{Autonomy, ProviderConfig, ProviderKind, SttEngine, TtsEngine};
use jarvis_core::{tr, Config, Lang};
use std::collections::HashMap;

#[derive(PartialEq, Clone, Copy)]
pub enum Tab {
    General,
    Providers,
    Voice,
}

pub struct SettingsState {
    pub draft: Config,
    pub tab: Tab,
    pub new_provider_name: String,
    pub new_provider_kind: ProviderKind,
    pub input_devices: Vec<String>,
}

pub enum SettingsAction {
    None,
    Save,
    Cancel,
    FetchModels(String),
}

impl SettingsState {
    pub fn new(cfg: &Config) -> Self {
        Self {
            draft: cfg.clone(),
            tab: Tab::General,
            new_provider_name: String::new(),
            new_provider_kind: ProviderKind::OpenAi,
            input_devices: jarvis_voice::stt::list_input_devices(),
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, pal: &Palette, models: &HashMap<String, Vec<String>>, mic_level: f32) -> SettingsAction {
        let lang = self.draft.language;
        let mut action = SettingsAction::None;
        let mut open = true;
        egui::Window::new(RichText::new(tr(lang, "btn.settings").to_uppercase()).font(orbitron(15.0)).color(pal.accent))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([640.0, 600.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (tab, key) in [(Tab::General, "set.general"), (Tab::Providers, "set.providers"), (Tab::Voice, "set.voice")] {
                        ui.selectable_value(&mut self.tab, tab, RichText::new(tr(lang, key)).font(orbitron(12.0)));
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical().max_height(ui.available_height() - 60.0).auto_shrink([false, false]).show(ui, |ui| match self
                    .tab
                {
                    Tab::General => self.general(ui, lang),
                    Tab::Providers => {
                        if let Some(id) = self.providers(ui, lang, models) {
                            action = SettingsAction::FetchModels(id);
                        }
                    }
                    Tab::Voice => self.voice(ui, lang, pal, mic_level),
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{}: {}", tr(lang, "set.config_file"), jarvis_core::config::config_path().display()))
                            .small()
                            .weak(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(RichText::new(tr(lang, "btn.save")).strong().color(pal.accent)).clicked() {
                            action = SettingsAction::Save;
                        }
                        if ui.button(tr(lang, "btn.cancel")).clicked() {
                            action = SettingsAction::Cancel;
                        }
                    });
                });
            });
        if !open {
            action = SettingsAction::Cancel;
        }
        action
    }

    fn general(&mut self, ui: &mut egui::Ui, lang: Lang) {
        let d = &mut self.draft;
        egui::Grid::new("general").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
            ui.label(tr(lang, "set.language"));
            ui.horizontal(|ui| {
                ui.radio_value(&mut d.language, Lang::Es, "Español");
                ui.radio_value(&mut d.language, Lang::En, "English");
            });
            ui.end_row();

            ui.label(tr(lang, "set.title"));
            let mut title = d.user_title.clone().unwrap_or_default();
            if ui.add(egui::TextEdit::singleline(&mut title).hint_text(d.language.default_title())).changed() {
                d.user_title = (!title.trim().is_empty()).then_some(title);
            }
            ui.end_row();

            ui.label(tr(lang, "set.name"));
            let mut name = d.user_name.clone().unwrap_or_default();
            if ui.text_edit_singleline(&mut name).changed() {
                d.user_name = (!name.trim().is_empty()).then_some(name);
            }
            ui.end_row();

            ui.label(tr(lang, "set.location"));
            let mut loc = d.location.clone().unwrap_or_default();
            if ui.add(egui::TextEdit::singleline(&mut loc).hint_text("Madrid, Malibu…")).changed() {
                d.location = (!loc.trim().is_empty()).then_some(loc);
            }
            ui.end_row();

            ui.label(tr(lang, "set.autonomy"));
            egui::ComboBox::from_id_salt("autonomy").selected_text(d.autonomy.label(lang)).show_ui(ui, |ui| {
                for a in Autonomy::ALL {
                    ui.selectable_value(&mut d.autonomy, a, a.label(lang));
                }
            });
            ui.end_row();

            ui.label("UI scale");
            ui.add(egui::Slider::new(&mut d.ui.scale, 0.7..=1.8).step_by(0.05));
            ui.end_row();

            ui.label("HUD hue");
            ui.add(egui::Slider::new(&mut d.ui.accent_hue, 0.0..=360.0).suffix("°"));
            ui.end_row();

            ui.label("Boot animation");
            ui.checkbox(&mut d.ui.boot_animation, "");
            ui.end_row();

            ui.label("Max tool steps");
            ui.add(egui::DragValue::new(&mut d.max_tool_iterations).range(1..=40));
            ui.end_row();
        });
        ui.add_space(8.0);
        ui.label(tr(lang, "set.instructions"));
        ui.add(egui::TextEdit::multiline(&mut d.custom_instructions).desired_rows(4).desired_width(f32::INFINITY).hint_text(
            if lang == Lang::Es {
                "Ej.: Soy desarrollador Rust. Sé aún más sarcástico."
            } else {
                "E.g.: I'm a Rust developer. Be extra sarcastic."
            },
        ));
    }

    fn providers(&mut self, ui: &mut egui::Ui, lang: Lang, models: &HashMap<String, Vec<String>>) -> Option<String> {
        let mut fetch = None;
        let ids: Vec<String> = self.draft.providers.keys().cloned().collect();
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr(lang, "set.active")).strong());
            let current = self.draft.provider_label(&self.draft.active_provider);
            egui::ComboBox::from_id_salt("active").width(320.0).selected_text(current).show_ui(ui, |ui| {
                for id in &ids {
                    let label = self.draft.provider_label(id);
                    ui.selectable_value(&mut self.draft.active_provider, id.clone(), label);
                }
            });
        });
        ui.add_space(6.0);
        let mut remove = None;
        for id in &ids {
            let Some(p) = self.draft.providers.get_mut(id) else { continue };
            let has_key = p.resolve_api_key().is_some() || !p.needs_key();
            let header = format!("{} {}  —  {} · {}", if has_key { "●" } else { "○" }, id, p.kind.label(), p.model);
            egui::CollapsingHeader::new(header).id_salt(id).show(ui, |ui| {
                egui::Grid::new(format!("prov-{id}")).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui.label("Name");
                    let mut name = p.display_name.clone().unwrap_or_default();
                    if ui.text_edit_singleline(&mut name).changed() {
                        p.display_name = Some(name);
                    }
                    ui.end_row();

                    ui.label(tr(lang, "set.model"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut p.model).desired_width(220.0));
                        if ui.small_button(tr(lang, "btn.fetch_models")).clicked() {
                            fetch = Some(id.clone());
                        }
                    });
                    ui.end_row();
                    if let Some(list) = models.get(id).filter(|l| !l.is_empty()) {
                        ui.label("");
                        egui::ComboBox::from_id_salt(format!("models-{id}")).width(300.0).selected_text(p.model.clone()).show_ui(
                            ui,
                            |ui| {
                                for m in list {
                                    ui.selectable_value(&mut p.model, m.clone(), m);
                                }
                            },
                        );
                        ui.end_row();
                    }

                    ui.label(tr(lang, "set.base_url"));
                    let mut url = p.base_url.clone().unwrap_or_default();
                    if ui.add(egui::TextEdit::singleline(&mut url).desired_width(320.0).hint_text("(default)")).changed() {
                        p.base_url = (!url.trim().is_empty()).then_some(url);
                    }
                    ui.end_row();

                    if p.kind != ProviderKind::Ollama || p.api_key.is_some() {
                        ui.label(tr(lang, "set.api_key"));
                        let mut key = p.api_key.clone().unwrap_or_default();
                        if ui.add(egui::TextEdit::singleline(&mut key).password(true).desired_width(320.0)).changed() {
                            p.api_key = (!key.trim().is_empty()).then_some(key);
                        }
                        ui.end_row();

                        ui.label(tr(lang, "set.api_key_env"));
                        let mut env = p.api_key_env.clone().unwrap_or_default();
                        if ui.text_edit_singleline(&mut env).changed() {
                            p.api_key_env = (!env.trim().is_empty()).then_some(env);
                        }
                        ui.end_row();
                    }

                    ui.label("Max tokens");
                    ui.add(egui::DragValue::new(&mut p.max_tokens).range(256..=128_000).speed(64));
                    ui.end_row();

                    if p.kind == ProviderKind::Ollama {
                        ui.label("Context (num_ctx)");
                        let mut ctxw = p.context_window.unwrap_or(8192);
                        if ui.add(egui::DragValue::new(&mut ctxw).range(2048..=262_144).speed(256)).changed() {
                            p.context_window = Some(ctxw);
                        }
                        ui.end_row();
                    }
                });
                if ui.small_button("🗑").on_hover_text("Remove").clicked() {
                    remove = Some(id.clone());
                }
            });
        }
        if let Some(id) = remove {
            if self.draft.providers.len() > 1 {
                self.draft.providers.remove(&id);
                if self.draft.active_provider == id {
                    self.draft.active_provider = self.draft.providers.keys().next().cloned().unwrap_or_default();
                }
            }
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("+");
            ui.add(egui::TextEdit::singleline(&mut self.new_provider_name).hint_text("id (e.g. mistral)").desired_width(140.0));
            egui::ComboBox::from_id_salt("newkind").selected_text(self.new_provider_kind.label()).show_ui(ui, |ui| {
                for k in [ProviderKind::Anthropic, ProviderKind::OpenAi, ProviderKind::Ollama] {
                    ui.selectable_value(&mut self.new_provider_kind, k, k.label());
                }
            });
            if ui.button("Add").clicked() && !self.new_provider_name.trim().is_empty() {
                let id = self.new_provider_name.trim().to_lowercase().replace(' ', "-");
                self.draft.providers.insert(
                    id.clone(),
                    ProviderConfig {
                        kind: self.new_provider_kind,
                        model: String::new(),
                        base_url: None,
                        api_key: None,
                        api_key_env: None,
                        max_tokens: 4096,
                        temperature: None,
                        context_window: None,
                        display_name: Some(id),
                        headers: Default::default(),
                    },
                );
                self.new_provider_name.clear();
            }
        });
        fetch
    }

    fn voice(&mut self, ui: &mut egui::Ui, lang: Lang, pal: &Palette, mic_level: f32) {
        let v = &mut self.draft.voice;
        ui.checkbox(&mut v.speak_replies, tr(lang, "btn.voice_out"));
        ui.add_space(4.0);
        egui::Grid::new("tts").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.label(RichText::new(tr(lang, "set.tts")).strong());
            egui::ComboBox::from_id_salt("tts").selected_text(v.tts_engine.label()).show_ui(ui, |ui| {
                for e in TtsEngine::ALL {
                    ui.selectable_value(&mut v.tts_engine, e, e.label());
                }
            });
            ui.end_row();
            ui.label(tr(lang, "set.rate"));
            ui.add(egui::Slider::new(&mut v.rate, 0.6..=1.6).step_by(0.05));
            ui.end_row();
            match v.tts_engine {
                TtsEngine::System => {
                    for (label, field) in [("Voice ES", &mut v.system_voice_es), ("Voice EN", &mut v.system_voice_en)] {
                        ui.label(label);
                        let mut s = field.clone().unwrap_or_default();
                        if ui.add(egui::TextEdit::singleline(&mut s).hint_text("(auto)")).changed() {
                            *field = (!s.trim().is_empty()).then_some(s);
                        }
                        ui.end_row();
                    }
                }
                TtsEngine::OpenAi => {
                    ui.label("Base URL");
                    ui.text_edit_singleline(&mut v.openai_tts_base_url);
                    ui.end_row();
                    ui.label("Model");
                    ui.text_edit_singleline(&mut v.openai_tts_model);
                    ui.end_row();
                    ui.label("Voice");
                    egui::ComboBox::from_id_salt("oaivoice").selected_text(v.openai_tts_voice.clone()).show_ui(ui, |ui| {
                        for name in ["onyx", "echo", "fable", "ash", "ballad", "sage", "verse", "alloy", "coral", "nova", "shimmer"] {
                            ui.selectable_value(&mut v.openai_tts_voice, name.to_string(), name);
                        }
                    });
                    ui.end_row();
                    ui.label("Key env");
                    ui.text_edit_singleline(&mut v.openai_tts_api_key_env);
                    ui.end_row();
                    ui.label("Style");
                    ui.add(egui::TextEdit::multiline(&mut v.openai_tts_instructions).desired_rows(3));
                    ui.end_row();
                }
                TtsEngine::ElevenLabs => {
                    ui.label("Voice ID");
                    ui.text_edit_singleline(&mut v.elevenlabs_voice_id);
                    ui.end_row();
                    ui.label("Model");
                    ui.text_edit_singleline(&mut v.elevenlabs_model);
                    ui.end_row();
                    ui.label("Key env");
                    ui.text_edit_singleline(&mut v.elevenlabs_api_key_env);
                    ui.end_row();
                }
                TtsEngine::Piper => {
                    ui.label("piper binary");
                    ui.text_edit_singleline(&mut v.piper_binary);
                    ui.end_row();
                    for (label, field) in [("Model ES (.onnx)", &mut v.piper_model_es), ("Model EN (.onnx)", &mut v.piper_model_en)] {
                        ui.label(label);
                        let mut s = field.clone().unwrap_or_default();
                        if ui.text_edit_singleline(&mut s).changed() {
                            *field = (!s.trim().is_empty()).then_some(s);
                        }
                        ui.end_row();
                    }
                }
                TtsEngine::None => {}
            }
        });
        ui.separator();
        egui::Grid::new("stt").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.label(RichText::new(tr(lang, "set.stt")).strong());
            egui::ComboBox::from_id_salt("stt").selected_text(v.stt_engine.label()).show_ui(ui, |ui| {
                for e in SttEngine::ALL {
                    ui.selectable_value(&mut v.stt_engine, e, e.label());
                }
            });
            ui.end_row();
            match v.stt_engine {
                SttEngine::OpenAi => {
                    ui.label("Base URL");
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut v.stt_base_url).desired_width(260.0));
                        if ui.small_button("OpenAI").clicked() {
                            v.stt_base_url = "https://api.openai.com/v1".into();
                            v.stt_model = "whisper-1".into();
                            v.stt_api_key_env = "OPENAI_API_KEY".into();
                        }
                        if ui.small_button("Groq").clicked() {
                            v.stt_base_url = "https://api.groq.com/openai/v1".into();
                            v.stt_model = "whisper-large-v3-turbo".into();
                            v.stt_api_key_env = "GROQ_API_KEY".into();
                        }
                    });
                    ui.end_row();
                    ui.label("Model");
                    ui.text_edit_singleline(&mut v.stt_model);
                    ui.end_row();
                    ui.label("Key env");
                    ui.text_edit_singleline(&mut v.stt_api_key_env);
                    ui.end_row();
                }
                SttEngine::Local => {
                    ui.label("ggml model path");
                    let mut s = v.whisper_model_path.clone().unwrap_or_default();
                    if ui.text_edit_singleline(&mut s).changed() {
                        v.whisper_model_path = (!s.trim().is_empty()).then_some(s);
                    }
                    ui.end_row();
                }
                SttEngine::None => {}
            }
            ui.label("Language");
            egui::ComboBox::from_id_salt("sttlang").selected_text(v.stt_language.clone()).show_ui(ui, |ui| {
                for l in ["auto", "es", "en"] {
                    ui.selectable_value(&mut v.stt_language, l.to_string(), l);
                }
            });
            ui.end_row();
            ui.label(tr(lang, "set.wake"));
            ui.text_edit_singleline(&mut v.wake_word);
            ui.end_row();
            ui.label("Microphone");
            let current = v.input_device.clone().unwrap_or_else(|| "(default)".into());
            egui::ComboBox::from_id_salt("mic").width(300.0).selected_text(current).show_ui(ui, |ui| {
                ui.selectable_value(&mut v.input_device, None, "(default)");
                for d in &self.input_devices {
                    ui.selectable_value(&mut v.input_device, Some(d.clone()), d);
                }
            });
            ui.end_row();
            ui.label(tr(lang, "set.vad"));
            ui.vertical(|ui| {
                ui.add(egui::Slider::new(&mut v.vad_threshold, 0.003..=0.12).logarithmic(true));
                let (rect, _) = ui.allocate_exact_size(egui::vec2(260.0, 6.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 1.0, pal.a(pal.accent, 0.12));
                let mut lvl = rect;
                lvl.set_width(rect.width() * (mic_level / 8.0 * 8.0).clamp(0.0, 1.0));
                ui.painter().rect_filled(lvl, 1.0, pal.green);
                let tx = rect.left() + rect.width() * (v.vad_threshold as f32 * 8.0).clamp(0.0, 1.0);
                ui.painter().line_segment(
                    [egui::pos2(tx, rect.top() - 3.0), egui::pos2(tx, rect.bottom() + 3.0)],
                    egui::Stroke::new(2.0_f32, pal.amber),
                );
            });
            ui.end_row();
            ui.label("Silence (ms)");
            ui.add(egui::DragValue::new(&mut v.silence_ms).range(300..=3000).speed(20));
            ui.end_row();
        });
    }
}
