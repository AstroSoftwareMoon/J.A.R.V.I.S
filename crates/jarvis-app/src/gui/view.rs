//! Layout and drawing of the HUD.

use super::hud;
use super::settings::SettingsState;
use super::theme::{orbitron, Palette};
use super::{ChatEntry, JarvisApp, Phase, Who};
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, CornerRadius, Layout, Pos2, RichText, Stroke};
use jarvis_core::{tr, util, Lang};
use std::f32::consts::TAU;

const CHAT_MAX_W: f32 = 860.0;

fn glass_fill() -> Color32 {
    Color32::from_rgba_premultiplied(7, 18, 31, 205)
}

impl JarvisApp {
    pub(super) fn draw_backdrop(&self, ctx: &egui::Context) {
        let t = self.start.elapsed().as_secs_f32();
        let screen = ctx.screen_rect();
        let focus = self.reactor_pos.unwrap_or(pos2(screen.center().x, screen.top() + screen.height() * 0.3));
        let p = ctx.layer_painter(egui::LayerId::background());
        hud::backdrop(&p, screen, &self.pal, t, focus);
    }

    pub(super) fn top_bar(&mut self, ctx: &egui::Context) {
        let pal = self.pal;
        let lang = self.lang();
        let t = self.start.elapsed().as_secs_f32();
        egui::TopBottomPanel::top("top").exact_height(66.0).frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(18, 10))).show(
            ctx,
            |ui| {
                let full = ui.max_rect();
                ui.horizontal_centered(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(44.0, 44.0), egui::Sense::hover());
                    hud::reactor(&ui.painter_at(rect.expand(14.0)), rect.center(), 17.0, t, pal.accent, 0.6, 1.0, None);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.add_space(3.0);
                        ui.label(RichText::new("J.A.R.V.I.S.").font(orbitron(21.0)).color(pal.white).extra_letter_spacing(3.0));
                        ui.label(
                            RichText::new("JUST A RATHER VERY INTELLIGENT SYSTEM")
                                .font(orbitron(7.5))
                                .color(pal.text_dim)
                                .extra_letter_spacing(1.6),
                        );
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        if hud::round_button(ui, &pal, "⚙", 36.0, self.settings.is_some(), pal.accent, t)
                            .on_hover_text(tr(lang, "btn.settings"))
                            .clicked()
                        {
                            self.settings = Some(SettingsState::new(&self.config));
                        }
                        if hud::round_button(ui, &pal, "✚", 36.0, false, pal.accent, t).on_hover_text(tr(lang, "btn.clear")).clicked() {
                            self.new_conversation();
                        }
                        let vo = self.config.voice.speak_replies;
                        if hud::round_button(ui, &pal, if vo { "🔊" } else { "🔇" }, 36.0, vo, pal.accent, t)
                            .on_hover_text(tr(lang, "btn.voice_out"))
                            .clicked()
                        {
                            self.config.voice.speak_replies = !vo;
                            if vo {
                                self.speaker.stop();
                            }
                            let _ = self.config.save();
                        }
                        ui.add_space(4.0);
                        if let Some(l) = lang_switch(ui, &pal, lang) {
                            self.set_language(l);
                        }
                        ui.add_space(12.0);
                        let now = chrono::Local::now();
                        ui.label(RichText::new(now.format(":%S").to_string()).font(orbitron(13.0)).color(pal.accent));
                        ui.label(RichText::new(now.format("%H:%M").to_string()).font(orbitron(20.0)).color(pal.white));
                    });
                });

                // Status pill, centred on the window.
                let phase = self.phase();
                let col = self.phase_color(phase);
                let text = self.phase_text(phase);
                let p = ui.painter();
                let galley = p.layout_no_wrap(text, orbitron(11.0), col);
                let w = galley.size().x + 52.0;
                let center = pos2(ctx.screen_rect().center().x, full.center().y);
                let pill = egui::Rect::from_center_size(center, vec2(w, 32.0));
                hud::bloom(p, center, w * 0.7, col.gamma_multiply(0.10));
                p.rect_filled(pill, 16.0, col.gamma_multiply(0.10));
                p.rect_stroke(pill, 16.0, Stroke::new(1.0_f32, col.gamma_multiply(0.7)), egui::StrokeKind::Inside);
                let dot = pos2(pill.left() + 18.0, center.y);
                let pulse = 0.5 + 0.5 * (t * 3.0).sin();
                hud::bloom(p, dot, 12.0, col.gamma_multiply(0.5 + 0.4 * pulse));
                p.circle_filled(dot, 3.5, Color32::WHITE);
                p.galley(pos2(dot.x + 14.0, center.y - galley.size().y / 2.0), galley, col);

                hud::hline_fade(
                    ui.painter(),
                    full.left() - 18.0,
                    full.right() + 18.0,
                    full.bottom() + 9.0,
                    1.0,
                    pal.accent.gamma_multiply(0.55),
                );
            },
        );
    }

    pub(super) fn left_panel(&mut self, ctx: &egui::Context) {
        let pal = self.pal;
        let lang = self.lang();
        egui::SidePanel::left("left")
            .exact_width(300.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(egui::Margin { left: 16, right: 4, top: 14, bottom: 14 }))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                    let now = chrono::Local::now();
                    let snap = self.telemetry.lock().unwrap().clone();
                    hud::card(ui, &pal, "", |ui| {
                        ui.vertical_centered(|ui| {
                            ui.horizontal(|ui| {
                                let w = 190.0;
                                ui.add_space((ui.available_width() - w).max(0.0) / 2.0);
                                ui.label(RichText::new(now.format("%H:%M").to_string()).font(orbitron(46.0)).color(pal.white));
                                ui.vertical(|ui| {
                                    ui.add_space(22.0);
                                    ui.label(RichText::new(now.format("%S").to_string()).font(orbitron(16.0)).color(pal.accent));
                                });
                            });
                            ui.label(
                                RichText::new(localized_date(lang, &now)).font(orbitron(9.5)).color(pal.text_dim).extra_letter_spacing(1.5),
                            );
                            if let Some(s) = &snap {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!(
                                        "{} · {} {}",
                                        s.host,
                                        tr(lang, "tele.uptime").to_lowercase(),
                                        util::human_duration(s.uptime_secs)
                                    ))
                                    .small()
                                    .color(pal.text_dim),
                                );
                            }
                        });
                    });

                    hud::card(ui, &pal, tr(lang, "panel.telemetry"), |ui| {
                        let Some(s) = snap else {
                            ui.label(RichText::new("…").color(pal.text_dim));
                            return;
                        };
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let g = (ui.available_width() / 3.0).min(88.0);
                            ui.add_space((ui.available_width() - g * 3.0).max(0.0) / 2.0);
                            hud::gauge(ui, &pal, g, s.cpu_usage / 100.0, tr(lang, "tele.cpu"), &format!("{:.0}%", s.cpu_usage));
                            hud::gauge(ui, &pal, g, s.mem_fraction(), tr(lang, "tele.ram"), &format!("{:.0}%", s.mem_fraction() * 100.0));
                            let disk = s.main_disk().map(|d| 1.0 - d.available as f32 / d.total.max(1) as f32).unwrap_or(0.0);
                            hud::gauge(ui, &pal, g, disk, tr(lang, "tele.disk"), &format!("{:.0}%", disk * 100.0));
                        });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("CPU").font(orbitron(8.5)).color(pal.text_dim).extra_letter_spacing(1.5));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new("90 s").font(orbitron(8.5)).color(pal.text_dim));
                            });
                        });
                        let hist: Vec<f32> = self.cpu_hist.lock().unwrap().iter().copied().collect();
                        hud::sparkline(ui, &pal, &hist, 54.0, 100.0);
                        ui.add_space(10.0);
                        let cores: Vec<f32> = s.per_core.iter().take(16).copied().collect();
                        let bw = ((ui.available_width() - 2.0 * 18.0 - 3.0 * 6.0) / 2.0).max(40.0);
                        egui::Grid::new("cores").num_columns(4).min_col_width(0.0).spacing([6.0, 5.0]).show(ui, |ui| {
                            for (i, c) in cores.iter().enumerate() {
                                ui.label(RichText::new(format!("{i:02}")).font(orbitron(7.5)).color(pal.text_dim));
                                ui.scope(|ui| {
                                    ui.set_width(bw);
                                    hud::bar(ui, &pal, c / 100.0, 4.0);
                                });
                                if i % 2 == 1 {
                                    ui.end_row();
                                }
                            }
                        });
                        ui.add_space(8.0);
                        let kv = |ui: &mut egui::Ui, k: &str, v: String| {
                            ui.horizontal(|ui| {
                                ui.set_max_width(ui.available_width());
                                ui.label(RichText::new(k).color(pal.text_dim).small());
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(RichText::new(v).color(pal.text).small())
                                });
                            });
                        };
                        kv(
                            ui,
                            tr(lang, "tele.net"),
                            format!("↓ {}/s   ↑ {}/s", util::human_bytes(s.net_rx_per_sec), util::human_bytes(s.net_tx_per_sec)),
                        );
                        kv(ui, tr(lang, "tele.ram"), format!("{} / {}", util::human_bytes(s.mem_used), util::human_bytes(s.mem_total)));
                        if let Some(temp) = s.max_temp_c {
                            kv(ui, tr(lang, "tele.temp"), format!("{temp:.0} °C"));
                        }
                        if s.process_count > 0 {
                            kv(ui, tr(lang, "tele.procs"), s.process_count.to_string());
                        }
                        kv(ui, "OS", util::truncate(&s.os, 26));
                    });

                    hud::card(ui, &pal, tr(lang, "panel.ai_core"), |ui| {
                        let ids: Vec<String> = self.config.providers.keys().cloned().collect();
                        let mut chosen = None;
                        egui::ComboBox::from_id_salt("provider")
                            .width(ui.available_width() - 12.0)
                            .height(420.0)
                            .selected_text(RichText::new(self.provider_label.clone()).color(pal.white))
                            .show_ui(ui, |ui| {
                                for id in ids {
                                    let ok = self
                                        .config
                                        .providers
                                        .get(&id)
                                        .map(|p| p.resolve_api_key().is_some() || !p.needs_key())
                                        .unwrap_or(false);
                                    let label =
                                        RichText::new(format!("{}  {}", if ok { "●" } else { "○" }, self.config.provider_label(&id)))
                                            .color(if ok { pal.text } else { pal.text_dim });
                                    if ui.selectable_label(self.config.active_provider == id, label).clicked() {
                                        chosen = Some(id);
                                    }
                                }
                            });
                        if let Some(id) = chosen {
                            self.switch_provider(id);
                        }
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            chip(ui, &pal, &format!("⚙ {} {}", self.tool_count, tr(lang, "panel.tools").to_lowercase()), pal.accent);
                            chip(ui, &pal, self.config.autonomy.short_label(lang), pal.green);
                        });
                    });
                });
            });
    }

    pub(super) fn right_panel(&mut self, ctx: &egui::Context) {
        let pal = self.pal;
        let lang = self.lang();
        egui::SidePanel::right("right")
            .exact_width(310.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(egui::Margin { left: 4, right: 16, top: 14, bottom: 14 }))
            .show(ctx, |ui| {
                hud::card(ui, &pal, tr(lang, "panel.protocols"), |ui| {
                    let protocols: Vec<(String, String)> =
                        self.config.protocols.iter().map(|p| (p.name.clone(), p.description.clone())).collect();
                    for (name, desc) in protocols {
                        let short = desc.split(" / ").next().unwrap_or(&desc).to_string();
                        let b = egui::Button::new(
                            RichText::new(format!("▶  {}", name.to_uppercase()))
                                .font(orbitron(9.5))
                                .color(pal.accent)
                                .extra_letter_spacing(1.0),
                        )
                        .fill(pal.accent.gamma_multiply(0.06))
                        .stroke(Stroke::new(1.0_f32, pal.accent.gamma_multiply(0.30)))
                        .corner_radius(10)
                        .min_size(vec2(ui.available_width(), 30.0));
                        if ui.add_enabled(!self.busy, b).on_hover_text(short).clicked() {
                            self.run_protocol(name);
                        }
                    }
                });

                hud::card(ui, &pal, tr(lang, "panel.memory"), |ui| {
                    let facts: Vec<(u64, String)> =
                        self.memory.lock().unwrap().facts.iter().rev().take(5).map(|f| (f.id, f.text.clone())).collect();
                    if facts.is_empty() {
                        ui.label(RichText::new(tr(lang, "misc.no_memories")).small().color(pal.text_dim));
                    }
                    let mut forget = None;
                    for (id, text) in facts {
                        ui.horizontal_top(|ui| {
                            ui.label(RichText::new("◆").color(pal.accent).small());
                            let w = ui.available_width() - 26.0;
                            ui.scope(|ui| {
                                ui.set_max_width(w);
                                ui.add(egui::Label::new(RichText::new(util::truncate(&text, 90)).small().color(pal.text)).wrap());
                            });
                            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                                if ui
                                    .add(egui::Button::new(RichText::new("×").color(pal.text_dim)).frame(false))
                                    .on_hover_text(format!("#{id}"))
                                    .clicked()
                                {
                                    forget = Some(id);
                                }
                            });
                        });
                    }
                    if let Some(id) = forget {
                        let _ = self.memory.lock().unwrap().remove(id);
                    }
                });

                hud::card(ui, &pal, tr(lang, "panel.activity"), |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("activity")
                        .auto_shrink([false, false])
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            let n = self.activity.len();
                            for (i, a) in self.activity.iter().enumerate() {
                                let resp = ui
                                    .horizontal_top(|ui| {
                                        ui.add_space(18.0);
                                        ui.vertical(|ui| {
                                            ui.label(RichText::new(&a.time).font(egui::FontId::monospace(10.0)).color(pal.text_dim));
                                            ui.add(
                                                egui::Label::new(RichText::new(format!("{}  {}", a.icon, a.text)).small().color(a.color))
                                                    .wrap(),
                                            );
                                        });
                                    })
                                    .response;
                                let r = resp.rect;
                                let x = r.left() + 6.0;
                                let p = ui.painter();
                                if i + 1 < n {
                                    p.line_segment(
                                        [pos2(x, r.top() + 12.0), pos2(x, r.bottom() + 10.0)],
                                        Stroke::new(1.0_f32, pal.accent.gamma_multiply(0.18)),
                                    );
                                }
                                hud::bloom(p, pos2(x, r.top() + 7.0), 8.0, a.color.gamma_multiply(0.5));
                                p.circle_filled(pos2(x, r.top() + 7.0), 2.8, a.color);
                                ui.add_space(4.0);
                            }
                        });
                });
            });
    }

    pub(super) fn input_bar(&mut self, ctx: &egui::Context) {
        let pal = self.pal;
        let lang = self.lang();
        let t = self.start.elapsed().as_secs_f32();
        egui::TopBottomPanel::bottom("input")
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(egui::Margin { left: 10, right: 10, top: 6, bottom: 16 }))
            .show(ctx, |ui| {
                let avail = ui.available_width();
                let w = avail.min(CHAT_MAX_W + 40.0);
                ui.horizontal(|ui| {
                    ui.add_space((avail - w) / 2.0);
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        if !self.attachments.is_empty() {
                            ui.horizontal(|ui| {
                                chip(ui, &pal, &format!("📎 {} × {}", tr(lang, "misc.attachments"), self.attachments.len()), pal.accent);
                                if ui.add(egui::Button::new(RichText::new("×").color(pal.text_dim)).frame(false)).clicked() {
                                    self.attachments.clear();
                                }
                            });
                            ui.add_space(4.0);
                        }
                        egui::Frame::new()
                            .fill(Color32::from_rgba_premultiplied(7, 19, 33, 235))
                            .stroke(Stroke::new(1.0_f32, pal.accent.gamma_multiply(if self.busy { 0.25 } else { 0.45 })))
                            .corner_radius(28)
                            .inner_margin(egui::Margin { left: 8, right: 8, top: 7, bottom: 7 })
                            .shadow(egui::epaint::Shadow { offset: [0, 0], blur: 32, spread: 0, color: pal.accent.gamma_multiply(0.16) })
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    if hud::round_button(ui, &pal, "🎤", 40.0, self.listening, pal.green, t)
                                        .on_hover_text(tr(lang, "btn.mic"))
                                        .clicked()
                                    {
                                        self.voice.push_to_talk();
                                    }
                                    let hf = self.voice.hands_free;
                                    if hud::round_button(ui, &pal, "👂", 40.0, hf, pal.green, t)
                                        .on_hover_text(tr(lang, "btn.handsfree"))
                                        .clicked()
                                    {
                                        self.voice.set_hands_free(!hf);
                                        self.log(
                                            "👂",
                                            format!("{}: {}", tr(lang, "btn.handsfree"), if hf { "OFF" } else { "ON" }),
                                            pal.green,
                                        );
                                    }
                                    if hud::round_button(ui, &pal, "📷", 40.0, false, pal.accent, t)
                                        .on_hover_text(tr(lang, "btn.screenshot"))
                                        .clicked()
                                    {
                                        self.attach_screenshot();
                                    }
                                    let busy = self.busy || self.speaker.is_speaking();
                                    let send_w = 124.0;
                                    let tw = ui.available_width() - send_w - 10.0;
                                    let edit = egui::TextEdit::singleline(&mut self.input)
                                        .hint_text(RichText::new(tr(lang, "input.hint")).color(pal.text_dim))
                                        .frame(false)
                                        .desired_width(tw)
                                        .min_size(vec2(tw, 40.0))
                                        .vertical_align(Align::Center)
                                        .font(egui::FontId::proportional(18.0))
                                        .margin(egui::Margin::symmetric(8, 8));
                                    let resp = ui.add(edit);
                                    if self.focus_input {
                                        resp.request_focus();
                                        self.focus_input = false;
                                    }
                                    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                    if busy {
                                        let b = egui::Button::new(
                                            RichText::new(format!("■  {}", tr(lang, "btn.stop"))).font(orbitron(11.0)).color(pal.red),
                                        )
                                        .fill(pal.red.gamma_multiply(0.12))
                                        .stroke(Stroke::new(1.0_f32, pal.red.gamma_multiply(0.8)))
                                        .corner_radius(20)
                                        .min_size(vec2(send_w, 40.0));
                                        if ui.add(b).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                            self.stop();
                                        }
                                    } else {
                                        let b = egui::Button::new(
                                            RichText::new(format!("{}  ▶", tr(lang, "btn.send")))
                                                .font(orbitron(11.0))
                                                .color(Color32::from_rgb(2, 14, 22))
                                                .extra_letter_spacing(1.0),
                                        )
                                        .fill(pal.accent)
                                        .corner_radius(20)
                                        .min_size(vec2(send_w, 40.0));
                                        let r = ui.add(b);
                                        hud::bloom(
                                            &ui.painter_at(r.rect.expand(20.0)),
                                            r.rect.center(),
                                            80.0,
                                            pal.accent.gamma_multiply(0.12),
                                        );
                                        if r.clicked() || enter {
                                            let text = std::mem::take(&mut self.input);
                                            self.submit(text);
                                            self.focus_input = true;
                                        }
                                    }
                                });
                            });
                    });
                });
            });
    }

    pub(super) fn central(&mut self, ctx: &egui::Context) {
        let pal = self.pal;
        let lang = self.lang();
        let t = self.start.elapsed().as_secs_f32();
        egui::CentralPanel::default().frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 0))).show(ctx, |ui| {
            let full = ui.max_rect();
            let phase = self.phase();
            let col = self.phase_color(phase);
            let reactor_h = (full.height() * 0.46).clamp(230.0, 420.0);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), reactor_h), egui::Sense::hover());
            let p = ui.painter_at(rect.expand(30.0));
            let c = rect.center() - vec2(0.0, 14.0);
            self.reactor_pos = Some(c);
            let r = (reactor_h * 0.30).min(rect.width() * 0.16);
            let (energy, spin) = match phase {
                Phase::Idle => (0.35 + 0.12 * (t * 1.3).sin().abs(), 0.6),
                Phase::Listening => (0.5 + self.voice.level(), 1.0),
                Phase::Transcribing => (0.7, 2.2),
                Phase::Thinking => (0.8, 2.8),
                Phase::Acting => (0.9, 3.5),
                Phase::Speaking => (0.55 + 0.45 * ((t * 9.0).sin() * (t * 3.7).sin()).abs(), 1.2),
                Phase::Waiting => (0.7 + 0.3 * (t * 5.0).sin().abs(), 0.4),
                Phase::Error => (0.9, 0.3),
            };
            let caption =
                format!("J.A.R.V.I.S.  ◆  {}  ◆  {}  ◆  MARK VII", self.phase_text(phase), self.config.active_provider.to_uppercase());
            hud::reactor(&p, c, r, t, col, energy, spin, Some(&caption));
            match phase {
                Phase::Listening => hud::level_ring(&p, c, r * 1.32, t, self.voice.level().max(0.08), col),
                Phase::Speaking => hud::level_ring(&p, c, r * 1.32, t, energy * 0.6, col),
                _ => {}
            }

            // HUD callouts on both sides of the reactor.
            let snap = self.telemetry.lock().unwrap().clone();
            let left_lines: Vec<(String, String)> = match &snap {
                Some(s) => vec![
                    ("CPU".into(), format!("{:.0}%", s.cpu_usage)),
                    ("MEM".into(), format!("{:.0}%", s.mem_fraction() * 100.0)),
                    ("NET".into(), format!("↓{}", util::human_bytes(s.net_rx_per_sec))),
                ],
                None => vec![],
            };
            let right_lines: Vec<(String, String)> = vec![
                ("AI".into(), self.config.active_provider.to_uppercase()),
                (if lang == Lang::Es { "IDIOMA" } else { "LANG" }.into(), lang.code().to_uppercase()),
                (
                    if lang == Lang::Es { "VOZ" } else { "VOICE" }.into(),
                    if self.config.voice.speak_replies { "ON".into() } else { "OFF".into() },
                ),
            ];
            let span = r * 1.75;
            if rect.width() > r * 5.0 {
                let a_l = TAU * 0.5 + 0.55;
                let from = hud::polar(c, r * 1.32, a_l);
                let elbow = pos2(c.x - span + 30.0, from.y - 26.0);
                let end = pos2(c.x - span - 40.0, elbow.y);
                hud::callout(&p, from, elbow, end, col);
                for (i, (k, v)) in left_lines.iter().enumerate() {
                    let y = elbow.y + 14.0 + i as f32 * 20.0;
                    p.text(pos2(end.x, y), Align2::LEFT_CENTER, k, orbitron(9.0), pal.text_dim);
                    p.text(pos2(elbow.x, y), Align2::RIGHT_CENTER, v, orbitron(12.0), pal.white);
                }
                let a_r = -0.55;
                let from = hud::polar(c, r * 1.32, a_r);
                let elbow = pos2(c.x + span - 30.0, from.y + 26.0);
                let end = pos2(c.x + span + 40.0, elbow.y);
                hud::callout(&p, from, elbow, end, col);
                for (i, (k, v)) in right_lines.iter().enumerate() {
                    let y = elbow.y - 14.0 - (right_lines.len() - 1 - i) as f32 * 20.0;
                    p.text(pos2(elbow.x, y), Align2::LEFT_CENTER, k, orbitron(9.0), pal.text_dim);
                    p.text(pos2(end.x, y), Align2::RIGHT_CENTER, v, orbitron(12.0), pal.white);
                }
            }

            ui.add_space(4.0);
            let avail = ui.available_width();
            let w = avail.min(CHAT_MAX_W);
            let chat_top = ui.cursor().top();
            egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(((avail - w) / 2.0).max(0.0));
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        for e in &self.chat {
                            chat_entry(ui, &pal, lang, e, t);
                            ui.add_space(10.0);
                        }
                        if self.busy && self.chat.last().map(|e| e.who != Who::Jarvis || e.text.is_empty()).unwrap_or(true) {
                            thinking(ui, &pal, t);
                        }
                        ui.add_space(8.0);
                    });
                });
            });
            // Soft fade where the chat scrolls under the reactor.
            let fade = egui::Rect::from_min_max(pos2(full.left(), chat_top), pos2(full.right(), chat_top + 36.0));
            hud::vgradient(ui.painter(), fade, Color32::from_rgba_premultiplied(3, 9, 18, 235), Color32::TRANSPARENT);
        });
    }

    pub(super) fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let pal = self.pal;
        let lang = self.lang();
        let Some(front) = self.confirm.front_mut() else { return };
        let mut decision = None;
        let frame = egui::Frame::new()
            .fill(Color32::from_rgba_premultiplied(8, 16, 26, 250))
            .stroke(Stroke::new(1.0_f32, pal.amber.gamma_multiply(0.6)))
            .corner_radius(18)
            .inner_margin(22)
            .shadow(egui::epaint::Shadow { offset: [0, 10], blur: 60, spread: 6, color: pal.amber.gamma_multiply(0.22) });
        egui::Modal::new(egui::Id::new("confirm")).frame(frame).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
            ui.set_width(520.0);
            ui.vertical_centered(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(60.0, 60.0), egui::Sense::hover());
                hud::bloom(ui.painter(), r.center(), 44.0, pal.amber.gamma_multiply(0.45));
                ui.painter().circle_stroke(r.center(), 24.0, Stroke::new(1.5_f32, pal.amber));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, "⚠", egui::FontId::proportional(24.0), pal.amber);
                ui.add_space(4.0);
                ui.label(RichText::new(tr(lang, "confirm.title")).font(orbitron(14.0)).color(pal.amber).extra_letter_spacing(2.0));
                ui.add_space(4.0);
                ui.label(RichText::new(tr(lang, "confirm.body")).color(pal.text_dim));
            });
            ui.add_space(10.0);
            ui.label(RichText::new(&front.tool).font(orbitron(11.0)).color(pal.accent).extra_letter_spacing(1.0));
            egui::Frame::new()
                .fill(Color32::from_rgba_premultiplied(2, 8, 14, 240))
                .stroke(Stroke::new(1.0_f32, pal.amber.gamma_multiply(0.35)))
                .corner_radius(10)
                .inner_margin(12)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(&front.details).monospace().color(Color32::from_rgb(255, 222, 170))).wrap());
                    });
                });
            ui.add_space(14.0);
            ui.columns(2, |cols| {
                let deny = egui::Button::new(RichText::new(tr(lang, "btn.deny")).font(orbitron(11.0)).color(pal.red))
                    .fill(pal.red.gamma_multiply(0.08))
                    .stroke(Stroke::new(1.0_f32, pal.red.gamma_multiply(0.8)))
                    .corner_radius(20)
                    .min_size(vec2(cols[0].available_width(), 40.0));
                if cols[0].add(deny).clicked() || cols[0].input(|i| i.key_pressed(egui::Key::Escape)) {
                    decision = Some(false);
                }
                let allow =
                    egui::Button::new(RichText::new(tr(lang, "btn.allow")).font(orbitron(11.0)).color(Color32::from_rgb(2, 20, 12)))
                        .fill(pal.green)
                        .corner_radius(20)
                        .min_size(vec2(cols[1].available_width(), 40.0));
                if cols[1].add(allow).clicked() || cols[1].input(|i| i.key_pressed(egui::Key::Enter)) {
                    decision = Some(true);
                }
            });
        });
        if let Some(d) = decision {
            if let Some(mut p) = self.confirm.pop_front() {
                if let Some(r) = p.reply.take() {
                    let _ = r.send(d);
                }
                let (icon, color) = if d { ("✔", pal.green) } else { ("✖", pal.red) };
                self.log(icon, format!("{}: {}", p.tool, tr(lang, if d { "btn.allow" } else { "btn.deny" })), color);
            }
        }
    }

    pub(super) fn boot_overlay(&mut self, ctx: &egui::Context) {
        let t = self.start.elapsed().as_secs_f32();
        let total = 4.0;
        if t > total {
            self.boot_done = true;
            self.greet();
            return;
        }
        let pal = self.pal;
        let lang = self.lang();
        let screen = ctx.screen_rect();
        let fade = if t > total - 0.7 { (total - t) / 0.7 } else { 1.0 };
        egui::Area::new(egui::Id::new("boot")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
            let p = ui.painter();
            p.rect_filled(screen, 0.0, Color32::from_rgb(2, 5, 10).gamma_multiply(fade));
            let c = screen.center() - vec2(0.0, 80.0);
            if fade > 0.05 {
                hud::backdrop(p, screen, &pal, t, c);
            }
            let grow = (t / 1.3).min(1.0);
            let ease = 1.0 - (1.0 - grow).powi(3);
            let col = pal.accent.gamma_multiply(fade);
            let caption = if lang == Lang::Es {
                "INICIALIZANDO  ◆  J.A.R.V.I.S.  ◆  NÚCLEO NEURONAL MARK VII"
            } else {
                "INITIALIZING  ◆  J.A.R.V.I.S.  ◆  MARK VII NEURAL CORE"
            };
            hud::reactor(p, c, 140.0 * ease, t, col, 0.4 + 0.6 * ease, 1.0 + 3.0 * (1.0 - ease), (ease > 0.95).then_some(caption));

            let lines = [
                (0.4, tr(lang, "boot.core").to_string(), format!("v{}", jarvis_core::VERSION)),
                (0.9, tr(lang, "boot.provider").to_string(), self.provider_label.clone()),
                (1.4, tr(lang, "boot.tools").to_string(), self.tool_count.to_string()),
                (1.8, tr(lang, "boot.memory").to_string(), self.memory.lock().unwrap().facts.len().to_string()),
                (2.2, tr(lang, "boot.audio").to_string(), if jarvis_voice::stt::audio_supported() { "OK".into() } else { "N/A".into() }),
                (2.6, tr(lang, "boot.protocols").to_string(), self.config.protocols.len().to_string()),
            ];
            let panel = egui::Rect::from_center_size(pos2(c.x, c.y + 290.0), vec2(560.0, 200.0));
            p.rect_filled(panel, 16.0, glass_fill().gamma_multiply(fade));
            p.rect_stroke(panel, 16.0, Stroke::new(1.0_f32, pal.accent.gamma_multiply(0.25 * fade)), egui::StrokeKind::Inside);
            hud::hline_fade(p, panel.left() + 20.0, panel.right() - 20.0, panel.top(), 1.5, pal.accent.gamma_multiply(0.8 * fade));
            let mut y = panel.top() + 26.0;
            for (at, label, value) in &lines {
                if t > *at {
                    let shown = ((t - at) * 70.0) as usize;
                    let s: String = label.chars().take(shown).collect();
                    p.text(
                        pos2(panel.left() + 24.0, y),
                        Align2::LEFT_CENTER,
                        format!("▸ {s}"),
                        orbitron(11.0),
                        pal.text.gamma_multiply(fade),
                    );
                    if shown >= label.chars().count() {
                        p.text(
                            pos2(panel.right() - 80.0, y),
                            Align2::RIGHT_CENTER,
                            util::truncate(value, 30),
                            egui::FontId::proportional(14.0),
                            pal.accent.gamma_multiply(fade),
                        );
                        p.text(pos2(panel.right() - 22.0, y), Align2::RIGHT_CENTER, "OK", orbitron(10.0), pal.green.gamma_multiply(fade));
                    }
                    y += 25.0;
                }
            }
            // Progress bar.
            let prog = (t / 3.0).min(1.0);
            let bar = egui::Rect::from_min_size(pos2(panel.left() + 24.0, panel.bottom() - 22.0), vec2(panel.width() - 48.0, 4.0));
            p.rect_filled(bar, 2.0, pal.accent.gamma_multiply(0.12 * fade));
            let mut fill = bar;
            fill.set_width(bar.width() * prog);
            p.rect_filled(fill, 2.0, pal.accent.gamma_multiply(fade));
            hud::bloom(p, fill.right_center(), 16.0, pal.accent.gamma_multiply(0.8 * fade));
            if t > 3.0 {
                p.text(
                    pos2(c.x, panel.bottom() + 40.0),
                    Align2::CENTER_CENTER,
                    tr(lang, "boot.ready").to_uppercase(),
                    orbitron(16.0),
                    pal.white.gamma_multiply(fade),
                );
            }
        });
    }
}

fn lang_switch(ui: &mut egui::Ui, pal: &Palette, lang: Lang) -> Option<Lang> {
    let (rect, _) = ui.allocate_exact_size(vec2(84.0, 30.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 15.0, Color32::from_rgba_premultiplied(9, 24, 40, 220));
    p.rect_stroke(rect, 15.0, Stroke::new(1.0_f32, pal.accent.gamma_multiply(0.35)), egui::StrokeKind::Inside);
    let mut out = None;
    for (i, l) in [Lang::Es, Lang::En].into_iter().enumerate() {
        let half = egui::Rect::from_min_size(pos2(rect.left() + i as f32 * 42.0, rect.top()), vec2(42.0, 30.0));
        let resp = ui.interact(half, ui.id().with(("lang", i)), egui::Sense::click());
        let on = l == lang;
        if on {
            p.rect_filled(half.shrink(3.0), 12.0, pal.accent);
        }
        let color = if on {
            Color32::from_rgb(2, 14, 22)
        } else if resp.hovered() {
            pal.white
        } else {
            pal.text_dim
        };
        p.text(half.center(), Align2::CENTER_CENTER, l.code().to_uppercase(), orbitron(10.0), color);
        if resp.clicked() && !on {
            out = Some(l);
        }
    }
    out
}

fn chip(ui: &mut egui::Ui, _pal: &Palette, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.10))
        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.40)))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(9, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().color(color));
        });
}

fn thinking(ui: &mut egui::Ui, pal: &Palette, t: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(120.0, 30.0), egui::Sense::hover());
    let p = ui.painter();
    for i in 0..3 {
        let phase = (t * 4.0 - i as f32 * 0.6).sin() * 0.5 + 0.5;
        let c = pos2(rect.left() + 46.0 + i as f32 * 16.0, rect.center().y);
        hud::bloom(p, c, 10.0 + 6.0 * phase, pal.amber.gamma_multiply(0.3 + 0.5 * phase));
        p.circle_filled(c, 2.5 + 1.5 * phase, Color32::from_rgb(255, 230, 180));
    }
    avatar(p, pos2(rect.left() + 14.0, rect.center().y), 12.0, pal.amber, t);
}

fn avatar(p: &egui::Painter, c: Pos2, r: f32, color: Color32, t: f32) {
    hud::bloom(p, c, r * 2.0, color.gamma_multiply(0.35));
    p.circle_stroke(c, r, Stroke::new(1.2_f32, color));
    hud::arc(p, c, r * 0.72, t * 2.0, t * 2.0 + 2.0, Stroke::new(1.5_f32, color));
    p.circle_filled(c, r * 0.3, Color32::WHITE);
}

pub(super) fn localized_date(lang: Lang, now: &chrono::DateTime<chrono::Local>) -> String {
    use chrono::Datelike;
    let wd = now.weekday().num_days_from_monday() as usize;
    let m = now.month0() as usize;
    match lang {
        Lang::Es => {
            const D: [&str; 7] = ["LUNES", "MARTES", "MIÉRCOLES", "JUEVES", "VIERNES", "SÁBADO", "DOMINGO"];
            const M: [&str; 12] = ["ENE", "FEB", "MAR", "ABR", "MAY", "JUN", "JUL", "AGO", "SEP", "OCT", "NOV", "DIC"];
            format!("{} · {} {} {}", D[wd], now.day(), M[m], now.year())
        }
        Lang::En => now.format("%A · %d %b %Y").to_string().to_uppercase(),
    }
}

fn chat_entry(ui: &mut egui::Ui, pal: &Palette, lang: Lang, e: &ChatEntry, t: f32) {
    let w = ui.available_width();
    match e.who {
        Who::User => {
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                egui::Frame::new()
                    .fill(Color32::from_rgba_premultiplied(16, 46, 72, 225))
                    .stroke(Stroke::new(1.0_f32, pal.accent.gamma_multiply(0.22)))
                    .corner_radius(CornerRadius { nw: 18, ne: 18, sw: 18, se: 4 })
                    .inner_margin(egui::Margin::symmetric(16, 10))
                    .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(110) })
                    .show(ui, |ui| {
                        let text_w = ui.fonts(|f| f.layout_no_wrap(e.text.clone(), egui::FontId::proportional(17.5), pal.white).size().x);
                        let img_w = if e.images.is_empty() { 0.0 } else { 340.0 };
                        ui.set_width((text_w.max(img_w).max(90.0) + 2.0).min(w * 0.72));
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(format!("{} · {}", tr(lang, "misc.you"), e.time))
                                    .font(orbitron(8.0))
                                    .color(pal.text_dim)
                                    .extra_letter_spacing(1.2),
                            );
                            ui.add(egui::Label::new(RichText::new(&e.text).color(pal.white).size(17.5)).wrap().selectable(true));
                            images(ui, e);
                        });
                    });
            });
        }
        Who::System => {
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(&e.text).small().color(pal.text_dim));
            });
        }
        Who::Jarvis | Who::Error => {
            let color = if e.who == Who::Error { pal.red } else { pal.accent };
            ui.horizontal_top(|ui| {
                let (ar, _) = ui.allocate_exact_size(vec2(30.0, 30.0), egui::Sense::hover());
                avatar(&ui.painter_at(ar.expand(16.0)), ar.center() + vec2(0.0, 6.0), 11.0, color, t);
                let resp = egui::Frame::new()
                    .fill(if e.who == Who::Error {
                        Color32::from_rgba_premultiplied(40, 8, 10, 210)
                    } else {
                        Color32::from_rgba_premultiplied(5, 20, 34, 200)
                    })
                    .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.18)))
                    .corner_radius(CornerRadius { nw: 4, ne: 18, sw: 18, se: 18 })
                    .inner_margin(egui::Margin { left: 18, right: 16, top: 10, bottom: 12 })
                    .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 18, spread: 0, color: Color32::from_black_alpha(110) })
                    .show(ui, |ui| {
                        ui.set_max_width(w * 0.86);
                        ui.vertical(|ui| {
                            let who = if e.who == Who::Error { "ERROR".to_string() } else { tr(lang, "misc.jarvis").to_string() };
                            ui.label(
                                RichText::new(format!("{who} · {}", e.time)).font(orbitron(8.0)).color(color).extra_letter_spacing(1.2),
                            );
                            if !e.tools.is_empty() {
                                ui.add_space(2.0);
                                ui.horizontal_wrapped(|ui| {
                                    for tl in &e.tools {
                                        let (mark, c) = match tl.ok {
                                            None => ("⚙", pal.amber),
                                            Some(true) => ("✔", pal.green),
                                            Some(false) => ("✖", pal.red),
                                        };
                                        let detail = if tl.summary.is_empty() { &tl.args } else { &tl.summary };
                                        egui::Frame::new()
                                            .fill(c.gamma_multiply(0.08))
                                            .stroke(Stroke::new(1.0_f32, c.gamma_multiply(0.35)))
                                            .corner_radius(10)
                                            .inner_margin(egui::Margin::symmetric(9, 3))
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.label(RichText::new(mark).color(c));
                                                    ui.label(RichText::new(&tl.name).font(egui::FontId::monospace(11.5)).color(c));
                                                    ui.label(
                                                        RichText::new(util::truncate(detail, 64))
                                                            .font(egui::FontId::monospace(11.0))
                                                            .color(pal.text_dim),
                                                    );
                                                });
                                            });
                                    }
                                });
                                ui.add_space(4.0);
                            }
                            if !e.text.is_empty() {
                                markdownish(ui, pal, &e.text);
                            }
                            images(ui, e);
                        });
                    });
                // Glowing accent bar on the left edge of the bubble.
                let r = resp.response.rect;
                let bar = egui::Rect::from_min_max(pos2(r.left() + 1.0, r.top() + 12.0), pos2(r.left() + 3.0, r.bottom() - 12.0));
                hud::vgradient(ui.painter(), bar, color, color.gamma_multiply(0.05));
            });
        }
    }
}

fn images(ui: &mut egui::Ui, e: &ChatEntry) {
    if e.images.is_empty() {
        return;
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for (uri, bytes) in &e.images {
            ui.add(
                egui::Image::from_bytes(uri.clone(), egui::load::Bytes::Shared(bytes.clone()))
                    .max_width(340.0)
                    .max_height(220.0)
                    .corner_radius(10),
            );
        }
    });
}

/// Minimal markdown: code fences, headings, bullets, bold markers stripped.
fn markdownish(ui: &mut egui::Ui, pal: &Palette, text: &str) {
    let mut in_code = false;
    let mut code = String::new();
    let mut para = String::new();
    let body = |s: &str| RichText::new(s.replace("**", "")).color(pal.text).size(17.5);
    let flush_para = |ui: &mut egui::Ui, para: &mut String| {
        if !para.trim().is_empty() {
            ui.add(egui::Label::new(body(para.trim())).wrap().selectable(true));
        }
        para.clear();
    };
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            if in_code {
                egui::Frame::new()
                    .fill(Color32::from_rgba_premultiplied(1, 8, 14, 240))
                    .stroke(Stroke::new(1.0_f32, pal.accent.gamma_multiply(0.2)))
                    .inner_margin(10)
                    .corner_radius(10)
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(RichText::new(code.trim_end()).monospace().color(Color32::from_rgb(160, 255, 220)))
                                .selectable(true),
                        );
                    });
                code.clear();
            } else {
                flush_para(ui, &mut para);
            }
            in_code = !in_code;
            continue;
        }
        if in_code {
            code.push_str(line);
            code.push('\n');
            continue;
        }
        let trimmed = line.trim_start();
        if let Some(h) = trimmed.strip_prefix('#') {
            flush_para(ui, &mut para);
            ui.label(RichText::new(h.trim_start_matches('#').trim().replace("**", "")).font(orbitron(13.0)).color(pal.accent));
        } else if let Some(item) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            flush_para(ui, &mut para);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("▸").color(pal.accent));
                ui.add(egui::Label::new(body(item)).wrap().selectable(true));
            });
        } else if trimmed.is_empty() {
            flush_para(ui, &mut para);
            ui.add_space(4.0);
        } else {
            para.push_str(line);
            para.push('\n');
        }
    }
    if in_code && !code.is_empty() {
        ui.add(egui::Label::new(RichText::new(code.trim_end()).monospace()).selectable(true));
    }
    flush_para(ui, &mut para);
}
