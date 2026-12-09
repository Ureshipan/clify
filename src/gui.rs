#[path = "ui.rs"]
mod ui;
use super::*;
use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, RichText};
pub(super) fn run() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 760.0])
            .with_min_inner_size([720.0, 500.0]),
        ..Default::default()
    };
    eframe::run_native(
        "CLIFY",
        options,
        Box::new(|cc| Ok(Box::new(App::new_gui(cc)))),
    )
}

impl App {
    fn new_gui(cc: &eframe::CreationContext<'_>) -> Self {
        let mut fonts = FontDefinitions::default();
        fonts.font_data.insert(
            "cyrillic".into(),
            FontData::from_static(include_bytes!("../assets/DejaVuSans.ttf")).into(),
        );
        fonts
            .families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .insert(0, "cyrillic".into());
        fonts
            .families
            .get_mut(&FontFamily::Monospace)
            .unwrap()
            .insert(0, "cyrillic".into());
        cc.egui_ctx.set_fonts(fonts);
        let preferences = cc
            .storage
            .and_then(|s| s.get_string("clify.preferences"))
            .and_then(|s| serde_json::from_str::<Preferences>(&s).ok());
        Self::new(preferences)
    }
    fn accent(&self) -> Color32 {
        [
            Color32::from_rgb(152, 237, 181),
            Color32::from_rgb(121, 193, 255),
            Color32::from_rgb(225, 162, 255),
            Color32::from_rgb(255, 183, 119),
        ][self.palette]
    }
    fn heading(ui: &mut egui::Ui, small: &str, title: &str, subtitle: &str, accent: Color32) {
        ui.label(RichText::new(small).size(11.0).color(accent).monospace());
        ui.add_space(5.0);
        ui.heading(RichText::new(title).size(29.0).strong());
        ui.label(RichText::new(subtitle).color(Color32::from_gray(145)));
        ui.add_space(16.0);
    }
}
impl eframe::App for App {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if let Ok(json) = serde_json::to_string(&self.preferences()) {
            storage.set_string("clify.preferences", json);
        }
    }
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll();
        if let Some(bytes) = self.cover_bytes.take() {
            if let Ok(img) = image::load_from_memory(&bytes) {
                let rgba = img.to_rgba8();
                self.cover = Some(ctx.load_texture(
                    "cover",
                    egui::ColorImage::from_rgba_unmultiplied(
                        [rgba.width() as usize, rgba.height() as usize],
                        rgba.as_raw(),
                    ),
                    Default::default(),
                ));
            }
        }
        ctx.request_repaint_after(Duration::from_millis(160));
        let accent = self.accent();
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = Color32::from_rgb(13, 17, 19);
        visuals.window_fill = Color32::from_rgb(20, 26, 28);
        visuals.override_text_color = Some(Color32::from_rgb(225, 235, 229));
        visuals.selection.bg_fill = accent.linear_multiply(0.32);
        visuals.extreme_bg_color = Color32::from_rgb(18, 24, 25);
        visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(23, 31, 30);
        visuals.widgets.inactive.bg_fill = Color32::from_rgb(23, 31, 30);
        visuals.widgets.inactive.bg_stroke =
            egui::Stroke::new(1.0_f32, Color32::from_rgb(45, 60, 54));
        visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(36, 51, 44);
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(36, 51, 44);
        visuals.widgets.hovered.bg_stroke =
            egui::Stroke::new(1.0_f32, accent.linear_multiply(0.65));
        visuals.widgets.active.weak_bg_fill = accent.linear_multiply(0.27);
        visuals.widgets.active.bg_fill = accent.linear_multiply(0.35);
        visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, accent);
        for widget in [
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
        ] {
            widget.corner_radius = egui::CornerRadius::same(5);
        }
        ctx.set_visuals(visuals);
        ctx.style_mut(|style| {
            style.spacing.item_spacing = egui::vec2(8.0, 7.0);
            style.spacing.button_padding = egui::vec2(10.0, 6.0);
            style.spacing.interact_size.y = 30.0;
        });
        egui::TopBottomPanel::top("header").show(ctx, |ui| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                ui.label(
                    RichText::new("◈  CLIFY")
                        .size(20.0)
                        .strong()
                        .color(accent)
                        .monospace(),
                );
                ui.label(
                    RichText::new("/  YOUR MUSIC, YOUR SIGNAL")
                        .size(10.0)
                        .color(Color32::GRAY)
                        .monospace(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(15.0);
                    ui.label(
                        RichText::new(if self.client.is_some() {
                            "● ONLINE"
                        } else {
                            "○ OFFLINE"
                        })
                        .size(11.0)
                        .color(accent)
                        .monospace(),
                    );
                });
            });
            ui.add_space(8.0);
        });
        egui::TopBottomPanel::bottom("player").show(ctx, |ui| {
            ui.separator();
            ui.add_space(7.0);
            ui.horizontal_wrapped(|ui| {
                ui.add_space(12.0);
                if ui.button("⏮").clicked() {
                    self.step(-1);
                }
                let mpv = self.player.as_ref().is_some_and(|p| p.is_mpv);
                if mpv {
                    if ui.button(if self.paused { "▶" } else { "⏸" }).clicked() {
                        let pause = !self.paused;
                        self.player_command(
                            PlayerAction::Pause(pause),
                            serde_json::json!(["set_property", "pause", pause]),
                        );
                    }
                } else if ui.button("▶ PLAY").clicked() {
                    self.play();
                }
                if ui.button("■").clicked() {
                    self.resume_position = None;
                    self.end_wave();
                    self.prefetcher.clear();
                    self.stop();
                }
                if ui.button("⏭").clicked() {
                    self.step(1);
                }
                if ui
                    .add_enabled(
                        !self.loading_audio && self.queue_index.is_some(),
                        egui::Button::new("🔀"),
                    )
                    .on_hover_text("Перемешать следующие треки")
                    .clicked()
                {
                    if let Some(index) = self.queue_index {
                        queue::shuffle_upcoming(&mut self.queue, index, &mut rand::thread_rng());
                        self.schedule_prefetch();
                    }
                }
                let repeat_label = if self.wave.is_some() {
                    "Волна · повтор выкл"
                } else {
                    self.repeat.label()
                };
                if ui
                    .button(repeat_label)
                    .on_hover_text("Режим повтора действует для обычной очереди")
                    .clicked()
                {
                    self.repeat = self.repeat.next();
                    self.schedule_prefetch();
                }
                ui.add_space(8.0);
                let text = self
                    .queue_index
                    .and_then(|i| self.queue.get(i))
                    .filter(|_| self.player.is_some())
                    .map(|s| format!("{} — {}", s.artist, s.title))
                    .unwrap_or_else(|| "Выберите трек".into());
                ui.label(text);
            });
            if self.player.as_ref().is_some_and(|p| p.is_mpv) {
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    let mut position = self
                        .seek_preview
                        .unwrap_or(self.position)
                        .min(self.duration.max(0.0));
                    let seek = ui.add_enabled(
                        self.duration > 0.0,
                        egui::Slider::new(&mut position, 0.0..=self.duration.max(1.0))
                            .show_value(false)
                            .text(format!(
                                "{}:{:02} / {}:{:02}",
                                self.position as u64 / 60,
                                self.position as u64 % 60,
                                self.duration as u64 / 60,
                                self.duration as u64 % 60
                            )),
                    );
                    if seek.dragged() {
                        self.seek_preview = Some(position);
                    }
                    if seek.drag_stopped() || (seek.changed() && !seek.dragged()) {
                        self.seek_preview = None;
                        self.last_listened_position = None;
                        self.player_command(
                            PlayerAction::Seek,
                            serde_json::json!(["seek", position, "absolute+exact"]),
                        );
                        self.position = position;
                    }
                    ui.label("Громкость");
                    let volume = ui.add(egui::Slider::new(&mut self.volume, 0..=100));
                    if volume.drag_stopped() || (volume.changed() && !volume.dragged()) {
                        self.player_command(
                            PlayerAction::Volume,
                            serde_json::json!(["set_property", "volume", self.volume]),
                        );
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                ui.add(
                    egui::Label::new(RichText::new(&self.status).size(11.0).color(Color32::GRAY))
                        .wrap()
                        .selectable(true),
                );
            });
            ui.add_space(7.0);
        });
        egui::SidePanel::left("navigation")
            .resizable(false)
            .exact_width(185.0)
            .show(ctx, |ui| {
                ui.add_space(28.0);
                ui.label(
                    RichText::new("  НАВИГАЦИЯ")
                        .size(10.0)
                        .color(Color32::GRAY)
                        .monospace(),
                );
                ui.add_space(12.0);
                for (page, label) in [
                    (Page::Library, "  ◫   Медиатека"),
                    (Page::Mix, "  ◉   Микс"),
                    (Page::Playlists, "  ≡   Плейлисты"),
                    (Page::Queue, "  ▷   Очередь"),
                    (Page::Lyrics, "  ♫   Текст песни"),
                    (Page::Settings, "  ⚙   Настройки"),
                ] {
                    if ui.selectable_label(self.page == page, label).clicked() {
                        self.page = page;
                    }
                    ui.add_space(8.0);
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.label(
                        RichText::new("  CLIFY  /  0.1.0")
                            .size(10.0)
                            .color(Color32::DARK_GRAY)
                            .monospace(),
                    );
                    ui.add_space(15.0);
                });
            });
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(22.0);
                ui.horizontal(|ui| {
                    ui.add_space(20.0);
                    ui.vertical(|ui| {
                        if self.client.is_none() {
                            self.login_ui(ui, accent);
                        } else {
                            match self.page {
                                Page::Library => self.library_ui(ui, accent),
                                Page::Mix => self.mix_ui(ui, accent),
                                Page::Playlists => self.playlists_ui(ui, accent),
                                Page::Queue => self.queue_ui(ui, accent),
                                Page::Lyrics => self.lyrics_ui(ui, accent),
                                Page::Settings => self.settings_ui(ui, accent),
                            }
                        }
                    });
                });
            });
        });
    }
}
impl App {
    fn song_list(&mut self, ui: &mut egui::Ui) {
        if let Some(cover) = &self.cover {
            ui.add(egui::Image::new(cover).fit_to_exact_size(egui::vec2(100.0, 100.0)));
            ui.add_space(10.0);
        }
        if self.songs.is_empty() {
            ui.label(RichText::new("Здесь пока нет треков").color(Color32::GRAY));
        }
        for (index, song) in self.songs.clone().into_iter().enumerate() {
            let selected = self.selected.as_ref().map(|s| &s.id) == Some(&song.id);
            let text = format!(
                "{:02}   {}  —  {}     {}:{:02}",
                index + 1,
                song.artist,
                song.title,
                song.duration / 60,
                song.duration % 60
            );
            let response = ui.selectable_label(selected, text);
            if response.clicked() {
                self.select(song.clone());
            }
            if response.double_clicked() {
                self.resume_position = None;
                self.end_wave();
                self.queue = self.songs.clone();
                self.play_index(index);
            }
        }
    }
}
