//! Layout and drawing of the interface.

use super::hud::{self, Icon};
use super::settings::SettingsState;
use super::theme::{display, medium, strong, veil, Palette};
use super::{ChatEntry, JarvisApp, Phase, Who};
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, CornerRadius, FontId, Layout, Rect, RichText, Sense, Stroke};
use jarvis_core::{i18n, tr, util, Lang};

const COLUMN: f32 = 760.0;
/// Dark text used on top of the accent colour.
const ON_ACCENT: Color32 = Color32::from_rgb(8, 24, 20);

fn pick(lang: Lang, es: &'static str, en: &'static str) -> &'static str {
    match lang {
        Lang::Es => es,
        Lang::En => en,
    }
}

impl JarvisApp {
    /// Colours, energy and speed of the Aurora core for the current mood.
    fn mood(&self, phase: Phase) -> ([Color32; 3], f32, f32) {
        let p = &self.pal;
        let t = self.start.elapsed().as_secs_f32();
        let rose = Color32::from_rgb(255, 150, 200);
        match phase {
            Phase::Idle => ([p.accent, p.sky, p.lilac], 0.12, 0.55),
            Phase::Listening => ([p.sky, p.lilac, rose], 0.30 + self.voice.level(), 0.9),
            Phase::Transcribing => ([p.sky, p.lilac, rose], 0.5, 1.8),
            Phase::Thinking => ([p.amber, rose, p.lilac], 0.45, 2.0),
            Phase::Acting => ([p.amber, p.accent, p.sky], 0.55, 2.6),
            Phase::Speaking => ([p.accent, p.sky, p.lilac], 0.35 + 0.55 * ((t * 8.0).sin() * (t * 3.7).sin()).abs(), 1.1),
            Phase::Waiting => ([p.amber, Color32::from_rgb(255, 160, 110), rose], 0.3 + 0.15 * (t * 3.0).sin(), 0.4),
            Phase::Error => ([p.red, rose, p.amber], 0.5, 0.4),
        }
    }

    /// Advance the core's animation and paint the backdrop.
    pub(super) fn draw_backdrop(&mut self, ctx: &egui::Context) {
        let (colors, energy, speed) = self.mood(self.phase());
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        self.aurora.step(dt, colors, energy, speed);
        let p = ctx.layer_painter(egui::LayerId::background());
        hud::backdrop(&p, ctx.screen_rect(), &self.aurora.colors, self.start.elapsed().as_secs_f32());
    }

    pub(super) fn top_bar(&mut self, ctx: &egui::Context) {
        let pal = self.pal;
        let lang = self.lang();
        egui::TopBottomPanel::top("top")
            .exact_height(60.0)
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(20, 10)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
                    self.aurora.paint(&ui.painter_at(rect.expand(14.0)), rect.center(), 12.0, 1.0);
                    ui.add_space(2.0);
                    let wide = ctx.screen_rect().width();
                    if wide >= 760.0 {
                        ui.label(RichText::new("J.A.R.V.I.S.").font(display(14.5)).color(pal.white));
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if hud::icon_button(ui, &pal, Icon::Gear, 36.0, self.settings.is_some(), pal.accent, tr(lang, "btn.settings"))
                            .clicked()
                        {
                            self.settings = Some(SettingsState::new(&self.config));
                        }
                        let tip = pick(lang, "Mostrar u ocultar paneles", "Show or hide panels");
                        if wide >= 900.0 && hud::icon_button(ui, &pal, Icon::Panels, 36.0, self.show_panels, pal.accent, tip).clicked() {
                            self.show_panels = !self.show_panels;
                        }
                        let vo = self.config.voice.speak_replies;
                        let kind = if vo { Icon::Speaker } else { Icon::Muted };
                        if hud::icon_button(ui, &pal, kind, 36.0, vo, pal.accent, tr(lang, "btn.voice_out")).clicked() {
                            self.config.voice.speak_replies = !vo;
                            if vo {
                                self.speaker.stop();
                            }
                            let _ = self.config.save();
                        }
                        if hud::icon_button(ui, &pal, Icon::Plus, 36.0, false, pal.accent, tr(lang, "btn.clear")).clicked() {
                            self.new_conversation();
                        }
                        ui.add_space(8.0);
                        if let Some(l) = lang_switch(ui, &pal, lang) {
                            self.set_language(l);
                        }
                        ui.add_space(8.0);
                        self.provider_menu(ui);
                    });
                });
            });
    }

    fn provider_menu(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal;
        let ids: Vec<String> = self.config.providers.keys().cloned().collect();
        let mut chosen = None;
        egui::ComboBox::from_id_salt("provider")
            .width(210.0)
            .height(420.0)
            .selected_text(RichText::new(util::truncate(&self.provider_label, 34)).color(pal.text))
            .show_ui(ui, |ui| {
                for id in ids {
                    let ready = self.config.providers.get(&id).is_some_and(|p| p.resolve_api_key().is_some() || !p.needs_key());
                    let label = RichText::new(self.config.provider_label(&id)).color(if ready { pal.text } else { pal.text_dim });
                    if ui.selectable_label(self.config.active_provider == id, label).clicked() {
                        chosen = Some(id);
                    }
                }
            });
        if let Some(id) = chosen {
            self.switch_provider(id);
        }
    }

    pub(super) fn left_panel(&mut self, ctx: &egui::Context) {
        let pal = self.pal;
        let lang = self.lang();
        egui::SidePanel::left("left")
            .exact_width(280.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(egui::Margin { left: 20, right: 0, top: 6, bottom: 20 }))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                    let now = chrono::Local::now();
                    hud::card(ui, &pal, "", |ui| {
                        ui.label(RichText::new(now.format("%H:%M").to_string()).font(display(34.0)).color(pal.white));
                        ui.label(RichText::new(localized_date(lang, &now)).color(pal.text_dim));
                    });

                    let snap = self.telemetry.lock().unwrap().clone();
                    hud::card(ui, &pal, tr(lang, "panel.telemetry"), |ui| {
                        let Some(s) = snap else {
                            ui.label(RichText::new("…").color(pal.text_dim));
                            return;
                        };
                        let disk = s.main_disk().map(|d| 1.0 - d.available as f32 / d.total.max(1) as f32).unwrap_or(0.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let g = ui.available_width() / 3.0;
                            hud::gauge(ui, &pal, g, s.cpu_usage / 100.0, tr(lang, "tele.cpu"), pal.accent);
                            hud::gauge(ui, &pal, g, s.mem_fraction(), tr(lang, "tele.ram"), pal.sky);
                            hud::gauge(ui, &pal, g, disk, tr(lang, "tele.disk"), pal.lilac);
                        });
                        ui.add_space(8.0);
                        let hist: Vec<f32> = self.cpu_hist.lock().unwrap().iter().copied().collect();
                        hud::sparkline(ui, pal.accent, &hist, 44.0);
                        ui.add_space(6.0);
                        let row = |ui: &mut egui::Ui, k: &str, v: String| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(k).small().color(pal.text_dim));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(RichText::new(v).font(medium(12.0)).color(pal.text));
                                });
                            });
                        };
                        row(ui, tr(lang, "tele.ram"), format!("{} / {}", util::human_bytes(s.mem_used), util::human_bytes(s.mem_total)));
                        row(ui, pick(lang, "Descarga", "Download"), format!("{}/s", util::human_bytes(s.net_rx_per_sec)));
                        row(ui, pick(lang, "Subida", "Upload"), format!("{}/s", util::human_bytes(s.net_tx_per_sec)));
                        if let Some(temp) = s.max_temp_c {
                            row(ui, tr(lang, "tele.temp"), format!("{temp:.0} °C"));
                        }
                        row(ui, tr(lang, "tele.uptime"), util::human_duration(s.uptime_secs));
                        row(ui, tr(lang, "tele.host"), util::truncate(&s.host, 22));
                    });

                    hud::card(ui, &pal, tr(lang, "panel.memory"), |ui| {
                        let facts: Vec<(u64, String)> =
                            self.memory.lock().unwrap().facts.iter().rev().take(5).map(|f| (f.id, f.text.clone())).collect();
                        if facts.is_empty() {
                            let hint = pick(
                                lang,
                                "Aún no hay recuerdos. Pruebe con «Recuerda que…».",
                                "Nothing here yet. Try \u{201c}Remember that…\u{201d}.",
                            );
                            ui.add(egui::Label::new(RichText::new(hint).small().color(pal.text_dim)).wrap());
                        }
                        for (id, text) in facts {
                            ui.horizontal_top(|ui| {
                                let w = ui.available_width() - 28.0;
                                ui.vertical(|ui| {
                                    ui.set_width(w);
                                    ui.add(egui::Label::new(RichText::new(util::truncate(&text, 90)).size(13.0)).wrap());
                                });
                                if hud::icon_button(ui, &pal, Icon::Close, 20.0, false, pal.red, pick(lang, "Olvidar", "Forget")).clicked()
                                {
                                    let _ = self.memory.lock().unwrap().remove(id);
                                }
                            });
                        }
                    });
                });
            });
    }

    pub(super) fn right_panel(&mut self, ctx: &egui::Context) {
        let pal = self.pal;
        let lang = self.lang();
        egui::SidePanel::right("right")
            .exact_width(280.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(egui::Margin { left: 0, right: 20, top: 6, bottom: 20 }))
            .show(ctx, |ui| {
                hud::card(ui, &pal, tr(lang, "panel.protocols"), |ui| {
                    let protocols: Vec<(String, String)> =
                        self.config.protocols.iter().map(|p| (p.name.clone(), localized(&p.description, lang))).collect();
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for (name, desc) in protocols {
                        if protocol_row(ui, &pal, &name, &desc, !self.busy) {
                            self.run_protocol(name);
                        }
                    }
                });
                hud::card(ui, &pal, tr(lang, "panel.activity"), |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("activity")
                        .auto_shrink([false, false])
                        .max_height(ui.available_height())
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            for a in &self.activity {
                                ui.horizontal_top(|ui| {
                                    let (dot, _) = ui.allocate_exact_size(vec2(8.0, 18.0), Sense::hover());
                                    ui.painter().circle_filled(dot.center(), 3.0, a.color);
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 1.0;
                                        ui.add(
                                            egui::Label::new(RichText::new(util::truncate(&a.text, 110)).size(12.5).color(pal.text)).wrap(),
                                        );
                                        ui.label(RichText::new(&a.time).size(11.0).color(pal.text_dim));
                                    });
                                });
                                ui.add_space(3.0);
                            }
                        });
                });
            });
    }

    pub(super) fn input_bar(&mut self, ctx: &egui::Context) {
        let pal = self.pal;
        let lang = self.lang();
        egui::TopBottomPanel::bottom("input")
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(egui::Margin { left: 20, right: 20, top: 8, bottom: 20 }))
            .show(ctx, |ui| {
                column(ui, |ui| {
                    if !self.attachments.is_empty() {
                        ui.horizontal(|ui| {
                            let n = self.attachments.len();
                            let text = match lang {
                                Lang::Es => format!("{n} {}", if n == 1 { "imagen adjunta" } else { "imágenes adjuntas" }),
                                Lang::En => format!("{n} {} attached", if n == 1 { "image" } else { "images" }),
                            };
                            chip(ui, &text, pal.accent);
                            if hud::icon_button(ui, &pal, Icon::Close, 22.0, false, pal.red, pick(lang, "Quitar", "Remove")).clicked() {
                                self.attachments.clear();
                            }
                        });
                    }
                    let focused = ui.ctx().memory(|m| m.has_focus(egui::Id::new("prompt")));
                    let glow = ui.ctx().animate_bool(egui::Id::new("prompt-glow"), focused);
                    egui::Frame::new()
                        .fill(Color32::from_rgb(20, 27, 36))
                        .stroke(Stroke::new(1.0_f32, hud::mix(veil(0.09), pal.accent.gamma_multiply(0.55), glow)))
                        .corner_radius(28)
                        .inner_margin(egui::Margin { left: 8, right: 8, top: 7, bottom: 7 })
                        .shadow(egui::epaint::Shadow { offset: [0, 10], blur: 34, spread: 0, color: Color32::from_black_alpha(90) })
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                if hud::icon_button(ui, &pal, Icon::Mic, 40.0, self.listening, pal.sky, tr(lang, "btn.mic")).clicked() {
                                    self.voice.push_to_talk();
                                }
                                let hf = self.voice.hands_free;
                                if hud::icon_button(ui, &pal, Icon::Waves, 40.0, hf, pal.accent, tr(lang, "btn.handsfree")).clicked() {
                                    self.voice.set_hands_free(!hf);
                                    let state = if hf { pick(lang, "desactivado", "off") } else { pick(lang, "activado", "on") };
                                    self.log(format!("{} {state}", pick(lang, "Manos libres", "Hands-free")), pal.accent);
                                }
                                if hud::icon_button(ui, &pal, Icon::Camera, 40.0, false, pal.accent, tr(lang, "btn.screenshot")).clicked() {
                                    self.attach_screenshot();
                                }
                                let w = ui.available_width() - 60.0;
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut self.input)
                                        .id(egui::Id::new("prompt"))
                                        .hint_text(RichText::new(tr(lang, "input.hint")).color(pal.text_dim))
                                        .frame(false)
                                        .desired_width(w)
                                        .min_size(vec2(w, 40.0))
                                        .vertical_align(Align::Center)
                                        .font(FontId::proportional(15.5))
                                        .margin(egui::Margin::symmetric(8, 8)),
                                );
                                if self.focus_input {
                                    resp.request_focus();
                                    self.focus_input = false;
                                }
                                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                let running = self.busy || self.speaker.is_speaking();
                                let ready = !self.input.trim().is_empty() || !self.attachments.is_empty();
                                if running {
                                    let stop = round_action(ui, Icon::Stop, veil(0.14), pal.white, tr(lang, "btn.stop"));
                                    if stop || (self.confirm.is_empty() && ui.input(|i| i.key_pressed(egui::Key::Escape))) {
                                        self.stop();
                                    }
                                } else {
                                    let (fill, ink) = if ready { (pal.accent, ON_ACCENT) } else { (veil(0.08), pal.text_dim) };
                                    if round_action(ui, Icon::Send, fill, ink, tr(lang, "btn.send")) || enter {
                                        let text = std::mem::take(&mut self.input);
                                        self.submit(text);
                                        self.focus_input = true;
                                    }
                                }
                            });
                        });
                });
            });
    }

    pub(super) fn central(&mut self, ctx: &egui::Context) {
        let pal = self.pal;
        let lang = self.lang();
        egui::CentralPanel::default().frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(20, 0))).show(ctx, |ui| {
            let full = ui.max_rect();
            // The core is the hero until the conversation starts, then it steps aside.
            let hero = ctx.animate_bool_with_time(egui::Id::new("hero"), self.chat.is_empty(), 0.5);
            let k = hero * hero * (3.0 - 2.0 * hero);
            let height =
                egui::lerp((full.height() * 0.24).clamp(120.0, 190.0)..=(full.height() - 270.0).clamp(110.0, full.height() * 0.58), k);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
            let r = (height * 0.30).min(rect.width() * 0.26);
            let c = rect.center() + vec2(0.0, 4.0 * k - 8.0);
            let form = ((self.start.elapsed().as_secs_f32() - 0.15) / 1.8).clamp(0.0, 1.0);
            // Painted on the backdrop layer so its light spills behind the panels.
            let clip = ctx.layer_painter(egui::LayerId::background());
            self.aurora.paint(&clip, c, r, if self.config.ui.boot_animation { form } else { 1.0 });

            let phase = self.phase();
            if self.chat.is_empty() {
                if hero > 0.6 {
                    self.hero(ui, phase);
                }
                return;
            }
            let color = self.phase_color(phase);
            ui.vertical_centered(|ui| ui.label(RichText::new(self.phase_text(phase)).font(medium(12.5)).color(color)));
            ui.add_space(6.0);

            egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                column(ui, |ui| {
                    ui.add_space(14.0);
                    for e in &self.chat {
                        chat_entry(ui, &pal, lang, e);
                        ui.add_space(16.0);
                    }
                    let waiting = self.chat.last().is_none_or(|e| e.who != Who::Jarvis || (e.text.is_empty() && e.tools.is_empty()));
                    if self.busy && waiting {
                        thinking(ui, &pal, self.start.elapsed().as_secs_f32());
                    }
                    ui.add_space(6.0);
                });
            });
        });
    }

    /// Welcome screen: greeting plus a few things to try.
    fn hero(&mut self, ui: &mut egui::Ui, phase: Phase) {
        let pal = self.pal;
        let lang = self.lang();
        let hour = chrono::Timelike::hour(&chrono::Local::now());
        let greeting = i18n::greeting(lang, hour, &self.config.title());
        let hello = greeting.split(". ").next().unwrap_or(&greeting).to_string();
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(hello).font(strong(30.0)).color(pal.white));
            let sub = if phase == Phase::Idle && !self.voice.hands_free {
                pick(lang, "¿Qué hacemos hoy?", "What are we doing today?").to_string()
            } else {
                self.phase_text(phase)
            };
            let color = if phase == Phase::Idle { pal.text_dim } else { self.phase_color(phase) };
            ui.label(RichText::new(sub).size(16.0).color(color));
        });
        ui.add_space(20.0);
        let ideas = match lang {
            Lang::Es => [
                "¿Cómo está mi equipo ahora mismo?",
                "Busca las noticias de hoy y resúmelas",
                "Recuérdame en 20 minutos que descanse",
                "¿Qué ves en mi pantalla?",
            ],
            Lang::En => [
                "How is my computer doing right now?",
                "Find today's news and summarise it",
                "Remind me to take a break in 20 minutes",
                "What do you see on my screen?",
            ],
        };
        let mut chosen = None;
        column(ui, |ui| {
            let two = ui.available_width() > 640.0;
            let gap = 10.0;
            let w = if two { (ui.available_width() - gap) / 2.0 } else { ui.available_width() };
            for pair in ideas.chunks(if two { 2 } else { 1 }).take(2) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for idea in pair {
                        if suggestion(ui, &pal, idea, w) {
                            chosen = Some(idea.to_string());
                        }
                    }
                });
            }
        });
        if let Some(text) = chosen {
            self.submit(text);
        }
    }

    pub(super) fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let pal = self.pal;
        let lang = self.lang();
        let Some(front) = self.confirm.front() else { return };
        let mut decision = None;
        let frame = egui::Frame::new()
            .fill(Color32::from_rgb(19, 26, 34))
            .stroke(Stroke::new(1.0_f32, veil(0.10)))
            .corner_radius(24)
            .inner_margin(26)
            .shadow(egui::epaint::Shadow { offset: [0, 24], blur: 70, spread: 0, color: Color32::from_black_alpha(170) });
        egui::Modal::new(egui::Id::new("confirm")).frame(frame).backdrop_color(Color32::from_black_alpha(140)).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 22.0, pal.amber.gamma_multiply(0.15));
                hud::icon(ui.painter(), Icon::Shield, r.center(), 24.0, pal.amber);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(pick(lang, "¿Autoriza esta acción?", "Allow this action?")).font(strong(18.0)).color(pal.white));
                    ui.label(RichText::new(tool_label(&front.tool, lang)).color(pal.text_dim));
                });
            });
            ui.add_space(12.0);
            egui::Frame::new().fill(Color32::from_rgb(11, 16, 22)).corner_radius(14).inner_margin(14).show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(&front.details).monospace().color(pal.white)).wrap().selectable(true));
                });
            });
            ui.add_space(16.0);
            // Allowing needs a deliberate click: Enter may still belong to a
            // message the user was typing when the dialog appeared.
            ui.horizontal(|ui| {
                let size = vec2((ui.available_width() - 10.0) / 2.0, 44.0);
                ui.spacing_mut().item_spacing.x = 10.0;
                let deny = egui::Button::new(RichText::new(tr(lang, "btn.deny")).font(strong(14.0)).color(pal.text)).corner_radius(22);
                if ui.add_sized(size, deny).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    decision = Some(false);
                }
                let allow = egui::Button::new(RichText::new(tr(lang, "btn.allow")).font(strong(14.0)).color(ON_ACCENT))
                    .fill(pal.accent)
                    .stroke(Stroke::NONE)
                    .corner_radius(22);
                if ui.add_sized(size, allow).clicked() {
                    decision = Some(true);
                }
            });
        });
        if let (Some(d), Some(mut p)) = (decision, decision.and_then(|_| self.confirm.pop_front())) {
            if let Some(r) = p.reply.take() {
                let _ = r.send(d);
            }
            let word = if d { pick(lang, "autorizado", "allowed") } else { pick(lang, "denegado", "denied") };
            self.log(format!("{}: {word}", tool_label(&p.tool, lang)), if d { pal.green } else { pal.red });
        }
    }
}

// ---------------------------------------------------------------- helpers

/// Protocol descriptions may hold both languages: "English / Español".
fn localized(desc: &str, lang: Lang) -> String {
    match (desc.split_once(" / "), lang) {
        (Some((en, _)), Lang::En) => en.to_string(),
        (Some((_, es)), Lang::Es) => es.to_string(),
        (None, _) => desc.to_string(),
    }
}

/// Human name of a tool. MCP tools read as "server · tool".
pub(super) fn tool_label(name: &str, lang: Lang) -> String {
    let (es, en) = match name {
        "get_datetime" => ("Fecha y hora", "Date and time"),
        "system_status" => ("Estado del equipo", "Computer status"),
        "run_command" => ("Ejecutar un comando", "Run a command"),
        "kill_process" => ("Cerrar un proceso", "Close a process"),
        "system_power" => ("Energía del equipo", "Power"),
        "calculator" => ("Calculadora", "Calculator"),
        "open" => ("Abrir", "Open"),
        "notify" => ("Notificación", "Notification"),
        "clipboard" => ("Portapapeles", "Clipboard"),
        "screenshot" => ("Mirar la pantalla", "Look at the screen"),
        "media_control" => ("Música y volumen", "Music and volume"),
        "set_timer" => ("Temporizador", "Timer"),
        "web_search" => ("Buscar en la web", "Web search"),
        "fetch_url" => ("Leer una página", "Read a page"),
        "weather" => ("El tiempo", "Weather"),
        "read_file" => ("Leer un archivo", "Read a file"),
        "write_file" => ("Escribir un archivo", "Write a file"),
        "list_dir" => ("Ver una carpeta", "List a folder"),
        "remember" => ("Guardar en la memoria", "Save to memory"),
        "recall" => ("Consultar la memoria", "Search memory"),
        "forget" => ("Borrar de la memoria", "Delete from memory"),
        "run_protocol" => ("Protocolo", "Protocol"),
        other => return other.replace("__", " · ").replace('_', " "),
    };
    pick(lang, es, en).to_string()
}

/// Centre content in a comfortable reading column.
fn column<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let avail = ui.available_width();
    let w = avail.min(COLUMN);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space((avail - w) / 2.0);
        ui.vertical(|ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing.x = 8.0;
            add(ui)
        })
        .inner
    })
    .inner
}

fn suggestion(ui: &mut egui::Ui, pal: &Palette, text: &str, w: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 50.0), Sense::click());
    let h = ui.ctx().animate_bool(resp.id, resp.hovered() || resp.has_focus());
    let p = ui.painter();
    p.rect_filled(rect, 16.0, veil(0.04 + 0.045 * h));
    p.rect_stroke(rect, 16.0, Stroke::new(1.0_f32, hud::mix(veil(0.07), pal.accent.gamma_multiply(0.5), h)), egui::StrokeKind::Inside);
    let p = p.with_clip_rect(rect.shrink2(vec2(14.0, 0.0)));
    p.text(pos2(rect.left() + 18.0, rect.center().y), Align2::LEFT_CENTER, text, medium(13.5), hud::mix(pal.text, pal.white, h));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn protocol_row(ui: &mut egui::Ui, pal: &Palette, name: &str, desc: &str, enabled: bool) -> bool {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), sense);
    let h = ui.ctx().animate_bool(resp.id, enabled && resp.hovered());
    let row = rect.expand2(vec2(8.0, 0.0));
    let p = ui.painter();
    p.rect_filled(row, 12.0, veil(0.07 * h));
    let c = pos2(rect.left() + 14.0, rect.center().y);
    let dim = if enabled { 1.0 } else { 0.4 };
    p.circle_filled(c, 14.0, pal.accent.gamma_multiply((0.12 + 0.10 * h) * dim));
    hud::icon(p, Icon::Play, c, 15.0, pal.accent.gamma_multiply(dim));
    p.text(pos2(c.x + 25.0, c.y), Align2::LEFT_CENTER, name, medium(13.5), pal.text.gamma_multiply(dim));
    let resp = resp.on_hover_text(desc);
    enabled && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn round_action(ui: &mut egui::Ui, kind: Icon, fill: Color32, ink: Color32, tip: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::click());
    let h = ui.ctx().animate_bool(resp.id, resp.hovered());
    ui.painter().circle_filled(rect.center(), 19.0 + h, fill);
    hud::icon(ui.painter(), kind, rect.center(), 20.0, ink);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked()
}

fn lang_switch(ui: &mut egui::Ui, pal: &Palette, lang: Lang) -> Option<Lang> {
    let (rect, _) = ui.allocate_exact_size(vec2(76.0, 28.0), Sense::hover());
    ui.painter().rect_filled(rect, 14.0, veil(0.055));
    let on_right = ui.ctx().animate_bool(egui::Id::new("lang-thumb"), lang == Lang::En);
    let thumb = Rect::from_min_size(rect.min + vec2(3.0 + 35.0 * on_right, 3.0), vec2(35.0, 22.0));
    ui.painter().rect_filled(thumb, 11.0, veil(0.13));
    let mut out = None;
    for (i, l) in [Lang::Es, Lang::En].into_iter().enumerate() {
        let half = Rect::from_min_size(pos2(rect.left() + 38.0 * i as f32, rect.top()), vec2(38.0, 28.0));
        let resp = ui.interact(half, ui.id().with(("lang", i)), Sense::click()).on_hover_text(l.name());
        let color = if l == lang { pal.white } else { pal.text_dim };
        ui.painter().text(half.center(), Align2::CENTER_CENTER, l.code().to_uppercase(), strong(11.5), color);
        if resp.clicked() && l != lang {
            out = Some(l);
        }
    }
    out
}

fn chip(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new().fill(color.gamma_multiply(0.13)).corner_radius(11).inner_margin(egui::Margin::symmetric(11, 4)).show(ui, |ui| {
        ui.label(RichText::new(text).font(medium(12.0)).color(color));
    });
}

fn thinking(ui: &mut egui::Ui, pal: &Palette, t: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(60.0, 22.0), Sense::hover());
    for i in 0..3 {
        let k = (t * 4.5 - i as f32 * 0.7).sin() * 0.5 + 0.5;
        let c = pos2(rect.left() + 6.0 + i as f32 * 14.0, rect.center().y - 3.0 * k);
        ui.painter().circle_filled(c, 3.6, hud::mix(pal.text_dim, pal.amber, k));
    }
}

fn localized_date(lang: Lang, now: &chrono::DateTime<chrono::Local>) -> String {
    use chrono::Datelike;
    match lang {
        Lang::Es => {
            const D: [&str; 7] = ["Lunes", "Martes", "Miércoles", "Jueves", "Viernes", "Sábado", "Domingo"];
            const M: [&str; 12] = [
                "enero",
                "febrero",
                "marzo",
                "abril",
                "mayo",
                "junio",
                "julio",
                "agosto",
                "septiembre",
                "octubre",
                "noviembre",
                "diciembre",
            ];
            format!("{}, {} de {}", D[now.weekday().num_days_from_monday() as usize], now.day(), M[now.month0() as usize])
        }
        Lang::En => now.format("%A, %B %-d").to_string(),
    }
}

fn chat_entry(ui: &mut egui::Ui, pal: &Palette, lang: Lang, e: &ChatEntry) {
    let w = ui.available_width();
    match e.who {
        Who::User => {
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                egui::Frame::new()
                    .fill(veil(0.085))
                    .corner_radius(CornerRadius { nw: 20, ne: 20, sw: 20, se: 6 })
                    .inner_margin(egui::Margin::symmetric(18, 11))
                    .show(ui, |ui| {
                        let text_w = ui.fonts(|f| f.layout_no_wrap(e.text.clone(), FontId::proportional(15.0), pal.white).size().x);
                        let img_w = if e.images.is_empty() { 0.0 } else { 340.0 };
                        ui.set_width((text_w.max(img_w) + 2.0).min(w * 0.76));
                        ui.vertical(|ui| {
                            if !e.text.is_empty() {
                                ui.add(egui::Label::new(RichText::new(&e.text).color(pal.white).size(15.0)).wrap().selectable(true));
                            }
                            images(ui, e);
                        });
                    })
                    .response
                    .on_hover_text(&e.time);
            });
        }
        Who::System => {
            ui.vertical_centered(|ui| ui.label(RichText::new(&e.text).small().color(pal.text_dim)));
        }
        Who::Error => {
            egui::Frame::new().fill(pal.red.gamma_multiply(0.10)).corner_radius(16).inner_margin(egui::Margin::symmetric(18, 13)).show(
                ui,
                |ui| {
                    ui.set_width(ui.available_width());
                    let title = pick(lang, "No se pudo completar", "That didn't work");
                    ui.label(RichText::new(title).font(strong(14.0)).color(pal.red));
                    ui.add(egui::Label::new(RichText::new(&e.text).color(pal.text)).wrap().selectable(true));
                },
            );
        }
        Who::Jarvis => {
            ui.vertical(|ui| {
                for tl in &e.tools {
                    tool_line(ui, pal, lang, tl);
                }
                if !e.tools.is_empty() && !e.text.is_empty() {
                    ui.add_space(4.0);
                }
                markdownish(ui, pal, &e.text);
                images(ui, e);
            });
        }
    }
}

/// One quiet row per action: state, tool name and a short result.
fn tool_line(ui: &mut egui::Ui, pal: &Palette, lang: Lang, tl: &super::ToolLine) {
    let (kind, color) = match tl.ok {
        None => (Icon::Bolt, pal.amber),
        Some(true) => (Icon::Check, pal.green),
        Some(false) => (Icon::Close, pal.red),
    };
    // Structured results are for the model; people get the answer below.
    let raw = |s: &str| s.starts_with('{') || s.starts_with('[');
    let detail = [&tl.summary, &tl.args].into_iter().find(|s| !s.is_empty() && !raw(s)).map_or("", |s| s.as_str());
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 12.0, veil(0.035));
    hud::icon(p, kind, pos2(rect.left() + 19.0, rect.center().y), 16.0, color);
    let name = tool_label(&tl.name, lang);
    let r = p.text(pos2(rect.left() + 36.0, rect.center().y), Align2::LEFT_CENTER, name, medium(13.0), pal.text);
    let clip = Rect::from_min_max(pos2(r.right() + 12.0, rect.top()), rect.max - vec2(14.0, 0.0));
    p.with_clip_rect(clip).text(
        pos2(clip.left(), rect.center().y),
        Align2::LEFT_CENTER,
        util::truncate(detail, 160),
        FontId::proportional(12.5),
        pal.text_dim,
    );
    if !detail.is_empty() {
        resp.on_hover_text(util::truncate(detail, 600));
    }
}

fn images(ui: &mut egui::Ui, e: &ChatEntry) {
    if e.images.is_empty() {
        return;
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for (uri, bytes) in &e.images {
            let img = egui::Image::from_bytes(uri.clone(), egui::load::Bytes::Shared(bytes.clone()));
            ui.add(img.max_width(340.0).max_height(220.0).corner_radius(12));
        }
    });
}

/// Inline **bold** and `code` as a single wrapped text layout.
fn inline(ui: &mut egui::Ui, pal: &Palette, text: &str) {
    let mut job = egui::text::LayoutJob::default();
    let fmt = |font: FontId, color: Color32| egui::TextFormat { font_id: font, color, line_height: Some(23.0), ..Default::default() };
    for (i, part) in text.split("**").enumerate() {
        let bold = i % 2 == 1;
        for (j, piece) in part.split('`').enumerate() {
            let f = if j % 2 == 1 {
                fmt(FontId::monospace(13.5), pal.accent)
            } else if bold {
                fmt(strong(15.0), pal.white)
            } else {
                fmt(FontId::proportional(15.0), pal.text)
            };
            job.append(piece, 0.0, f);
        }
    }
    ui.add(egui::Label::new(job).wrap().selectable(true));
}

/// Small markdown subset: code fences, headings, bullets, bold, inline code.
fn markdownish(ui: &mut egui::Ui, pal: &Palette, text: &str) {
    let mut code: Option<String> = None;
    let mut para = String::new();
    let flush = |ui: &mut egui::Ui, para: &mut String| {
        if !para.trim().is_empty() {
            inline(ui, pal, para.trim());
        }
        para.clear();
    };
    let block = |ui: &mut egui::Ui, code: &str| {
        egui::Frame::new().fill(Color32::from_rgb(12, 17, 24)).inner_margin(14).corner_radius(14).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(code.trim_end()).monospace().color(pal.text)).wrap().selectable(true));
        });
    };
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            flush(ui, &mut para);
            code = match code.take() {
                Some(c) => {
                    block(ui, &c);
                    None
                }
                None => Some(String::new()),
            };
        } else if let Some(c) = code.as_mut() {
            c.push_str(line);
            c.push('\n');
        } else if trimmed.starts_with('#') {
            flush(ui, &mut para);
            let h = trimmed.trim_start_matches('#').trim().replace("**", "");
            ui.label(RichText::new(h).font(strong(17.0)).color(pal.white));
        } else if let Some(item) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            flush(ui, &mut para);
            ui.horizontal_top(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(14.0, 23.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 2.4, pal.accent);
                ui.vertical(|ui| inline(ui, pal, item));
            });
        } else if trimmed.is_empty() {
            flush(ui, &mut para);
        } else {
            para.push_str(line);
            para.push('\n');
        }
    }
    if let Some(c) = code {
        block(ui, &c);
    }
    flush(ui, &mut para);
}
