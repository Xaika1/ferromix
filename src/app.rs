use crate::compositor::Frame;
use crate::dialogs::{self, PropTab, Windows};
use crate::input::InputKind;
use crate::mixer::{self, SharedViews, Views};
use crate::studio::{Effect, OvState, Shared, Studio};
use crate::{api, audio, media, preset};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Layout, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
    pos2, vec2,
};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

pub const C_LIVE: Color32 = Color32::from_rgb(38, 166, 65);
pub const C_PREV: Color32 = Color32::from_rgb(232, 140, 24);
pub const C_REC: Color32 = Color32::from_rgb(200, 40, 40);
pub const C_PANEL: Color32 = Color32::from_rgb(40, 40, 46);
pub const C_DARK: Color32 = Color32::from_rgb(25, 25, 29);
pub const C_HEAD: Color32 = Color32::from_rgb(60, 60, 68);
pub const C_ACCENT: Color32 = Color32::from_rgb(46, 110, 200);

const CARD_W: f32 = 176.0;

pub enum Action {
    NewProject,
    OpenProject,
    SaveProject,
    SaveProjectAs,
    BrowseAdd,
    PickRecordDir,
    Quit,
}

pub struct App {
    studio: Shared,
    views: SharedViews,
    tex_program: Option<egui::TextureHandle>,
    tex_preview: Option<egui::TextureHandle>,
    seen_seq: u64,
    seen_thumb: u64,
    thumbs: HashMap<u32, egui::TextureHandle>,
    w: Windows,
    meters: HashMap<u32, [f32; 2]>,
    master_meter: [f32; 2],
    stats: (f32, f32, u64),
    sys: Option<sysinfo::System>,
    cpu: f32,
    cpu_at: Instant,
    external: bool,
    external_fs: bool,
    missing: Vec<&'static str>,
}

fn setup_fonts(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    if let Some(bytes) = crate::title::font_bytes(false) {
        defs.font_data.insert("ui".into(), Arc::new(egui::FontData::from_owned(bytes)));
        defs.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "ui".into());
    }
    ctx.set_fonts(defs);
}

fn setup_style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::from_rgb(32, 32, 37);
    v.window_fill = Color32::from_rgb(36, 36, 42);
    v.extreme_bg_color = C_DARK;
    v.selection.bg_fill = C_ACCENT;
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(58, 58, 66);
    v.widgets.inactive.bg_fill = Color32::from_rgb(58, 58, 66);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(74, 74, 84);
    v.widgets.active.weak_bg_fill = Color32::from_rgb(90, 90, 100);
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = vec2(6.0, 5.0);
        s.spacing.button_padding = vec2(7.0, 3.0);
    });
}

fn img(f: &Frame) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied([f.w as usize, f.h as usize], &f.data)
}

fn set_tex(ctx: &egui::Context, slot: &mut Option<egui::TextureHandle>, name: &str, f: &Frame) {
    let im = img(f);
    match slot {
        Some(t) => t.set(im, egui::TextureOptions::LINEAR),
        None => *slot = Some(ctx.load_texture(name, im, egui::TextureOptions::LINEAR)),
    }
}

pub fn fmt_time(s: f64) -> String {
    let t = s.max(0.0) as u64;
    if t >= 3600 {
        format!("{}:{:02}:{:02}", t / 3600, (t / 60) % 60, t % 60)
    } else {
        format!("{:02}:{:02}", t / 60, t % 60)
    }
}

pub fn toggle(ui: &mut egui::Ui, label: impl Into<String>, on: bool, color: Color32, size: Vec2) -> egui::Response {
    let text = RichText::new(label.into()).size(12.0).color(if on { Color32::WHITE } else { Color32::from_gray(215) });
    let mut b = egui::Button::new(text).min_size(size);
    if on {
        b = b.fill(color);
    }
    ui.add(b)
}

fn small(ui: &mut egui::Ui, label: &str, w: f32) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(label).size(11.5)).min_size(vec2(w, 19.0)))
}

fn db(level: f32) -> f32 {
    20.0 * level.max(1e-6).log10()
}

fn meter(ui: &mut egui::Ui, lv: [f32; 2], h: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(14.0, h), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 2.0, C_DARK);
    for (ch, level) in lv.iter().enumerate() {
        let x0 = r.left() + 1.0 + ch as f32 * 6.5;
        let frac = ((db(*level) + 60.0) / 60.0).clamp(0.0, 1.0);
        let segs = [(0.0, 0.8, Color32::from_rgb(40, 190, 70)), (0.8, 0.95, Color32::from_rgb(230, 200, 40)), (0.95, 1.0, Color32::from_rgb(230, 50, 40))];
        for (a, b, c) in segs {
            if frac <= a {
                continue;
            }
            let top = frac.min(b);
            let y1 = r.bottom() - 1.0 - a * (h - 2.0);
            let y0 = r.bottom() - 1.0 - top * (h - 2.0);
            p.rect_filled(Rect::from_min_max(pos2(x0, y0), pos2(x0 + 5.5, y1)), 0.0, c);
        }
    }
}

fn screen(ui: &mut egui::Ui, tex: Option<&egui::TextureHandle>, size: Vec2, border: Color32, caption: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, Color32::BLACK);
    if let Some(t) = tex {
        let ts = t.size_vec2();
        let s = (rect.width() / ts.x).min(rect.height() / ts.y);
        let r = Rect::from_center_size(rect.center(), ts * s);
        p.image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }
    p.rect_stroke(rect, 0.0, Stroke::new(2.0, border), StrokeKind::Inside);
    let galley = p.layout_no_wrap(caption.to_string(), FontId::proportional(13.0), Color32::WHITE);
    let bg = Rect::from_min_size(rect.left_top() + vec2(2.0, 2.0), galley.size() + vec2(10.0, 4.0));
    p.rect_filled(bg, 2.0, Color32::from_black_alpha(150));
    p.galley(bg.min + vec2(5.0, 2.0), galley, Color32::WHITE);
    resp
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        setup_style(&cc.egui_ctx);
        let settings = preset::load_settings();
        let api_on = settings.api_enabled;
        let port = settings.api_port;
        let last = settings.last_preset.clone();
        let studio: Shared = Arc::new(Mutex::new(Studio::new(settings)));
        let missing = media::missing_plugins();
        {
            let mut s = studio.lock();
            if !missing.is_empty() {
                s.log(format!("Не найдены плагины GStreamer: {}", missing.join(", ")));
            }
            if let Some(p) = last {
                let path = std::path::PathBuf::from(&p);
                if path.exists() {
                    match preset::load_preset(&path) {
                        Ok(pr) => {
                            s.apply_preset(pr);
                            s.preset_path = Some(path);
                            s.log(format!("Открыт проект {p}"));
                        }
                        Err(e) => s.log(format!("Проект {p}: {e:#}")),
                    }
                }
            }
        }
        let views: SharedViews = Arc::new(Mutex::new(Views::default()));
        mixer::spawn(studio.clone(), views.clone(), cc.egui_ctx.clone());
        audio::spawn(studio.clone(), views.clone());
        if api_on {
            api::spawn(studio.clone(), port);
        }
        let w = Windows { encoders: crate::output::available_encoders(), ..Default::default() };
        Self {
            studio,
            views,
            tex_program: None,
            tex_preview: None,
            seen_seq: 0,
            seen_thumb: 0,
            thumbs: HashMap::new(),
            w,
            meters: HashMap::new(),
            master_meter: [0.0; 2],
            stats: (0.0, 0.0, 0),
            sys: sysinfo::System::new().ok(),
            cpu: 0.0,
            cpu_at: Instant::now() - Duration::from_secs(5),
            external: false,
            external_fs: false,
            missing,
        }
    }

    fn update_textures(&mut self, ctx: &egui::Context) {
        let (fresh, prog, prev, thumbs, ml) = {
            let mut v = self.views.lock();
            let fresh = v.seq != self.seen_seq;
            self.seen_seq = v.seq;
            let th = if v.thumb_seq != self.seen_thumb {
                self.seen_thumb = v.thumb_seq;
                Some(v.thumbs.clone())
            } else {
                None
            };
            self.stats = (v.fps, v.render_ms, v.late);
            let ml = std::mem::take(&mut v.master_levels);
            (fresh, v.program.clone(), v.preview.clone(), th, ml)
        };
        if fresh {
            if let Some(f) = prog {
                set_tex(ctx, &mut self.tex_program, "program", &f);
            }
            match prev {
                Some(f) => set_tex(ctx, &mut self.tex_preview, "preview", &f),
                None => self.tex_preview = None,
            }
        }
        if let Some(th) = thumbs {
            self.thumbs.retain(|id, _| th.contains_key(id));
            for (id, f) in th {
                match self.thumbs.get_mut(&id) {
                    Some(t) => t.set(img(&f), egui::TextureOptions::LINEAR),
                    None => {
                        let t = ctx.load_texture(format!("thumb{id}"), img(&f), egui::TextureOptions::LINEAR);
                        self.thumbs.insert(id, t);
                    }
                }
            }
        }
        for k in 0..2 {
            self.master_meter[k] = ml[k].max(self.master_meter[k] * 0.85);
        }
    }

    fn update_cpu(&mut self) {
        if self.cpu_at.elapsed() >= Duration::from_secs(1) {
            if let Some(sys) = self.sys.as_mut() {
                sys.refresh_cpu_usage();
                self.cpu = sys.global_cpu_usage();
            }
            self.cpu_at = Instant::now();
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context, s: &mut Studio, actions: &mut Vec<Action>) {
        let typing = ctx.egui_wants_keyboard_input();
        let keys = [
            egui::Key::Num1,
            egui::Key::Num2,
            egui::Key::Num3,
            egui::Key::Num4,
            egui::Key::Num5,
            egui::Key::Num6,
            egui::Key::Num7,
            egui::Key::Num8,
            egui::Key::Num9,
        ];
        let fkeys = [egui::Key::F1, egui::Key::F2, egui::Key::F3, egui::Key::F4];
        let (ev, mods) = ctx.input(|i| {
            let mut ev: Vec<egui::Key> = Vec::new();
            for k in keys.iter().chain(fkeys.iter()).chain(
                [egui::Key::Space, egui::Key::Enter, egui::Key::B, egui::Key::S, egui::Key::O, egui::Key::N, egui::Key::R, egui::Key::P]
                    .iter(),
            ) {
                if i.key_pressed(*k) {
                    ev.push(*k);
                }
            }
            (ev, i.modifiers)
        });
        for k in ev {
            if mods.command {
                match k {
                    egui::Key::S => actions.push(Action::SaveProject),
                    egui::Key::O => actions.push(Action::OpenProject),
                    egui::Key::N => actions.push(Action::NewProject),
                    egui::Key::R => s.toggle_record(),
                    _ => {}
                }
                if let Some(n) = keys.iter().position(|x| *x == k)
                    && let Some(id) = s.inputs.get(n).map(|i| i.cfg.id) {
                        s.quick_play(id);
                    }
                continue;
            }
            if typing {
                continue;
            }
            if let Some(n) = keys.iter().position(|x| *x == k) {
                if let Some(id) = s.inputs.get(n).map(|i| i.cfg.id) {
                    if mods.shift { s.cut_to(id) } else { s.set_preview(id) }
                }
                continue;
            }
            if let Some(n) = fkeys.iter().position(|x| *x == k) {
                if let Some(id) = s.preview {
                    s.overlay_toggle(n, id);
                }
                continue;
            }
            match k {
                egui::Key::Space => s.cut(),
                egui::Key::Enter => s.transition_slot(0),
                egui::Key::B => s.toggle_ftb(),
                egui::Key::P => s.snapshot_request = true,
                _ => {}
            }
        }
    }

    fn menu(&mut self, ui: &mut egui::Ui, s: &mut Studio, actions: &mut Vec<Action>) {
        egui::Panel::top("menu").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("Файл", |ui| {
                    if ui.button("Новый проект").clicked() {
                        actions.push(Action::NewProject);
                    }
                    if ui.button("Открыть проект…   Ctrl+O").clicked() {
                        actions.push(Action::OpenProject);
                    }
                    if ui.button("Сохранить   Ctrl+S").clicked() {
                        actions.push(Action::SaveProject);
                    }
                    if ui.button("Сохранить как…").clicked() {
                        actions.push(Action::SaveProjectAs);
                    }
                    ui.separator();
                    if ui.button("Выход").clicked() {
                        actions.push(Action::Quit);
                    }
                });
                ui.menu_button("Входы", |ui| {
                    if ui.button("Добавить вход…").clicked() {
                        self.w.add.open = true;
                    }
                    if ui.button("Добавить титр").clicked() {
                        s.add_input(InputKind::Title(Default::default()), None);
                    }
                    if ui.button("Добавить часы").clicked() {
                        s.add_input(InputKind::Title(dialogs::clock_spec()), None);
                    }
                    if ui.button("Добавить цвет").clicked() {
                        s.add_input(InputKind::Colour { color: [20, 20, 80, 255] }, None);
                    }
                    if ui.button("Тестовый сигнал").clicked() {
                        s.add_input(InputKind::TestPattern { pattern: "smpte".into(), tone: false }, None);
                    }
                });
                ui.menu_button("Вывод", |ui| {
                    if ui.button(if s.outputs.record.is_some() { "Остановить запись" } else { "Начать запись" }).clicked() {
                        s.toggle_record();
                    }
                    if ui.button(if s.outputs.streaming() { "Остановить трансляцию" } else { "Начать трансляцию" }).clicked() {
                        s.toggle_streaming();
                    }
                    if ui.button("Внешний выход (окно)").clicked() {
                        self.external = !self.external;
                    }
                    if ui.button("MultiCorder…").clicked() {
                        self.w.multicorder = true;
                    }
                    if ui.button("Снимок кадра   P").clicked() {
                        s.snapshot_request = true;
                    }
                });
                ui.menu_button("Настройки", |ui| {
                    if ui.button("Параметры…").clicked() {
                        self.w.settings = true;
                    }
                    if ui.button("Трансляция…").clicked() {
                        self.w.stream = true;
                    }
                    if ui.button("Запись…").clicked() {
                        self.w.record = true;
                    }
                    if ui.button("Оверлеи…").clicked() {
                        self.w.overlays = true;
                    }
                });
                ui.menu_button("Справка", |ui| {
                    if ui.button("Горячие клавиши").clicked() {
                        self.w.shortcuts = true;
                    }
                    if ui.button("Журнал событий").clicked() {
                        self.w.log = true;
                    }
                    if ui.button("Веб-контроллер в браузере").clicked() {
                        let url = s.api_url.clone().unwrap_or_else(|| format!("http://localhost:{}/", s.settings.api_port));
                        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                    }
                    if ui.button("О программе").clicked() {
                        self.w.about = true;
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let name = s
                        .preset_path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map(|f| f.to_string_lossy().to_string())
                        .unwrap_or_else(|| "Новый проект".into());
                    ui.label(RichText::new(format!("{}×{} {} fps  •  {name}", s.settings.width, s.settings.height, s.settings.fps)).color(Color32::GRAY));
                    if !self.missing.is_empty() {
                        ui.label(RichText::new(format!("⚠ нет плагинов: {}", self.missing.join(", "))).color(C_PREV))
                            .on_hover_text("Linux: sudo pacman -S gst-plugins-good gst-plugins-bad gst-plugins-ugly gst-libav");
                    }
                });
            });
        });
    }

    fn bottom_bar(&mut self, ui: &mut egui::Ui, s: &mut Studio, _actions: &mut Vec<Action>) {
        egui::Panel::bottom("bar").exact_size(44.0).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                let add = egui::Button::new(RichText::new("＋ Добавить вход").size(14.0).strong()).fill(C_ACCENT).min_size(vec2(150.0, 32.0));
                if ui.add(add).clicked() {
                    self.w.add.open = true;
                }
                ui.separator();
                let bs = vec2(0.0, 30.0);
                let rec = s.outputs.record.clone();
                let label = match &rec {
                    Some(o) => format!("⏺ Запись {}", fmt_time(o.elapsed().as_secs_f64())),
                    None => "⏺ Запись".into(),
                };
                if toggle(ui, label, rec.is_some(), C_REC, bs).clicked() {
                    s.toggle_record();
                }
                if ui.small_button("⚙").on_hover_text("Настройки записи").clicked() {
                    self.w.record = true;
                }
                let streaming = s.outputs.streaming();
                let err = s.outputs.streams.iter().flatten().any(|o| o.error.lock().is_some());
                let sl = if err { "📡 Трансляция ⚠" } else { "📡 Трансляция" };
                if toggle(ui, sl, streaming, C_REC, bs).clicked() {
                    s.toggle_streaming();
                }
                if ui.small_button("⚙").on_hover_text("Настройки трансляции").clicked() {
                    self.w.stream = true;
                }
                if toggle(ui, "MultiCorder", !s.outputs.multicorder.is_empty(), C_REC, bs).clicked() {
                    self.w.multicorder = true;
                }
                if toggle(ui, "🖵 Внешний", self.external, C_LIVE, bs).clicked() {
                    self.external = !self.external;
                }
                if cfg!(target_os = "linux") && toggle(ui, "🎥 Вирт. камера", s.outputs.vcam.is_some(), C_LIVE, bs).clicked() {
                    s.toggle_vcam();
                }
                if toggle(ui, "☰ Плейлист", s.playlist_active, C_LIVE, bs).clicked() {
                    self.w.playlist = true;
                }
                if ui.add(egui::Button::new("📷 Снимок").min_size(bs)).clicked() {
                    s.snapshot_request = true;
                }
                ui.separator();
                for ch in 0..4 {
                    let on = s.overlays[ch].state != OvState::Off;
                    let r = toggle(ui, format!("OV{}", ch + 1), on, C_LIVE, vec2(40.0, 30.0));
                    let tip = match s.overlays[ch].input.filter(|_| on) {
                        Some(id) => format!("Оверлей {}: {} (щелчок — убрать)", ch + 1, s.name_of(Some(id))),
                        None => format!("Оверлей {} пуст", ch + 1),
                    };
                    if r.on_hover_text(tip).clicked() {
                        s.overlay_out(ch);
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (fps, ms, late) = self.stats;
                    let mut t = format!("FPS {fps:.1}  •  рендер {ms:.1} мс  •  CPU {:.0}%", self.cpu);
                    if late > 0 {
                        t.push_str(&format!("  •  пропуски {late}"));
                    }
                    ui.label(RichText::new(t).color(Color32::from_gray(170)).size(12.0));
                    if let Some(last) = s.log.last() {
                        let r = ui.add(egui::Label::new(RichText::new(format!("{}  {}", last.0, last.1)).size(12.0).color(Color32::from_gray(140))).truncate().sense(Sense::click()));
                        if r.on_hover_text("Открыть журнал").clicked() {
                            self.w.log = true;
                        }
                    }
                });
            });
        });
    }

    fn input_card(&mut self, ui: &mut egui::Ui, s: &mut Studio, id: u32, num: usize) {
        let Some(inp) = s.find(id) else { return };
        let name = inp.cfg.name.clone();
        let kind = inp.cfg.kind.clone();
        let looping = inp.cfg.looping;
        let audio_on = inp.cfg.audio_on;
        let rt = inp.rt.clone();
        let is_live = s.program == Some(id);
        let is_prev = s.preview == Some(id);
        let border = if is_live { C_LIVE } else if is_prev { C_PREV } else { Color32::from_rgb(55, 55, 62) };
        egui::Frame::new()
            .fill(C_PANEL)
            .stroke(Stroke::new(2.0, border))
            .inner_margin(4.0)
            .corner_radius(CornerRadius::same(4))
            .show(ui, |ui| ui.vertical(|ui| {
                ui.set_width(CARD_W);
                ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                let (hr, hresp) = ui.allocate_exact_size(vec2(CARD_W, 20.0), Sense::click());
                let head = if is_live { C_LIVE } else if is_prev { C_PREV } else { C_HEAD };
                let p = ui.painter_at(hr);
                p.rect_filled(hr, 2.0, head);
                p.text(hr.left_center() + vec2(5.0, 0.0), Align2::LEFT_CENTER, format!("{num}  {name}"), FontId::proportional(12.5), Color32::WHITE);
                p.text(hr.right_center() - vec2(5.0, 0.0), Align2::RIGHT_CENTER, kind.label(), FontId::proportional(10.0), Color32::from_white_alpha(170));
                if hresp.clicked() {
                    s.quick_play(id);
                }
                let th = vec2(CARD_W, CARD_W * 9.0 / 16.0);
                let (tr, resp) = ui.allocate_exact_size(th, Sense::click());
                let p = ui.painter_at(tr);
                p.rect_filled(tr, 0.0, Color32::BLACK);
                if let Some(t) = self.thumbs.get(&id) {
                    p.image(t.id(), tr, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
                if let Some(e) = rt.error.lock().clone() {
                    p.rect_filled(tr, 0.0, Color32::from_rgba_unmultiplied(120, 0, 0, 150));
                    p.text(tr.center(), Align2::CENTER_CENTER, "Ошибка — см. свойства", FontId::proportional(11.0), Color32::WHITE);
                    let _ = e;
                }
                if kind.is_video_file()
                    && let Some((pos, dur)) = rt.position()
                        && dur > 0.0 {
                            let f = (pos / dur).clamp(0.0, 1.0) as f32;
                            let bar = Rect::from_min_max(pos2(tr.left(), tr.bottom() - 4.0), pos2(tr.left() + tr.width() * f, tr.bottom()));
                            p.rect_filled(bar, 0.0, C_ACCENT);
                            p.text(tr.right_bottom() - vec2(4.0, 6.0), Align2::RIGHT_BOTTOM, format!("-{}", fmt_time(dur - pos)), FontId::proportional(11.0), Color32::WHITE);
                        }
                if resp.clicked() {
                    s.set_preview(id);
                }
                if resp.double_clicked() {
                    s.quick_play(id);
                }
                resp.context_menu(|ui| {
                    if ui.button("Свойства…").clicked() {
                        self.w.open_props(id, PropTab::General);
                        ui.close();
                    }
                    if ui.button("Переименовать…").clicked() {
                        self.w.rename = Some((id, name.clone()));
                        ui.close();
                    }
                    if ui.button("В предпросмотр").clicked() {
                        s.set_preview(id);
                        ui.close();
                    }
                    if ui.button("Cut в выход").clicked() {
                        s.cut_to(id);
                        ui.close();
                    }
                    if ui.button("Дублировать").clicked() {
                        s.duplicate(id);
                        ui.close();
                    }
                    if ui.button("Перезапустить источник").clicked() {
                        s.reload_input(id);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("◀ Сдвинуть влево").clicked() {
                        s.move_input(id, -1);
                        ui.close();
                    }
                    if ui.button("Сдвинуть вправо ▶").clicked() {
                        s.move_input(id, 1);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Удалить").clicked() {
                        self.w.remove = Some(id);
                        ui.close();
                    }
                });
                ui.horizontal(|ui| {
                    if small(ui, "✕", 22.0).on_hover_text("Удалить вход").clicked() {
                        self.w.remove = Some(id);
                    }
                    if small(ui, "Quick Play", 66.0).clicked() {
                        s.quick_play(id);
                    }
                    if small(ui, "Cut", 34.0).clicked() {
                        s.cut_to(id);
                    }
                    if kind.is_video_file()
                        && toggle(ui, "Loop", looping, C_ACCENT, vec2(40.0, 19.0)).clicked()
                            && let Some(i) = s.find_mut(id) {
                                i.cfg.looping = !looping;
                                i.rt.looping.store(!looping, Ordering::SeqCst);
                            }
                });
                ui.horizontal(|ui| {
                    for ch in 0..4 {
                        let on = s.overlays[ch].shows(id);
                        if toggle(ui, format!("{}", ch + 1), on, C_LIVE, vec2(22.0, 19.0)).on_hover_text(format!("Оверлей {}", ch + 1)).clicked() {
                            s.overlay_toggle(ch, id);
                        }
                    }
                    let has_audio = rt.has_audio.load(Ordering::SeqCst) || matches!(kind, InputKind::AudioDevice { .. });
                    if has_audio {
                        let r = toggle(ui, if audio_on { "🔊" } else { "🔇" }, audio_on, C_LIVE, vec2(26.0, 19.0));
                        if r.on_hover_text("Звук вкл./выкл.").clicked()
                            && let Some(i) = s.find_mut(id) {
                                i.cfg.audio_on = !audio_on;
                            }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if small(ui, "⚙", 22.0).on_hover_text("Свойства входа").clicked() {
                            self.w.open_props(id, PropTab::General);
                        }
                    });
                });
            }));
    }

    fn inputs_panel(&mut self, ui: &mut egui::Ui, s: &mut Studio) {
        egui::Panel::bottom("inputs")
            .resizable(true)
            .default_size(262.0)
            .min_size(150.0)
            .frame(egui::Frame::new().fill(Color32::from_rgb(28, 28, 33)).inner_margin(6.0))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        let ids: Vec<u32> = s.inputs.iter().map(|i| i.cfg.id).collect();
                        if ids.is_empty() {
                            ui.label(RichText::new("Входов пока нет. Нажмите «＋ Добавить вход» внизу слева.").color(Color32::GRAY).size(15.0));
                        }
                        for (n, id) in ids.iter().enumerate() {
                            self.input_card(ui, s, *id, n + 1);
                        }
                    });
                });
            });
    }

    fn audio_panel(&mut self, ui: &mut egui::Ui, s: &mut Studio) {
        egui::Panel::right("audio").resizable(true).default_size(300.0).min_size(170.0).show(ui, |ui| {
            ui.add_space(4.0);
            ui.label(RichText::new("АУДИОМИКШЕР").strong().size(13.0).color(Color32::from_gray(200)));
            ui.separator();
            let h = (ui.available_height() - 130.0).clamp(80.0, 320.0);
            egui::ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(70.0);
                        ui.label(RichText::new("MASTER").strong().size(12.0));
                        ui.horizontal(|ui| {
                            meter(ui, self.master_meter, h);
                            ui.spacing_mut().slider_width = h;
                            ui.add(egui::Slider::new(&mut s.master.volume, 0.0..=1.0).vertical().show_value(false));
                        });
                        ui.label(RichText::new(format!("{:.1} дБ", db(s.master.volume * s.master.volume))).size(11.0));
                        if toggle(ui, "M", s.master.muted, C_REC, vec2(30.0, 20.0)).on_hover_text("Заглушить мастер").clicked() {
                            s.master.muted = !s.master.muted;
                        }
                        if toggle(ui, "🎧", s.master.phones, C_LIVE, vec2(30.0, 20.0)).on_hover_text("Мониторинг в наушники").clicked() {
                            s.master.phones = !s.master.phones;
                        }
                        ui.add(egui::Slider::new(&mut s.master.phones_volume, 0.0..=1.0).show_value(false).text("🎧"));
                    });
                    ui.separator();
                    let ids: Vec<u32> = s.inputs.iter().map(|i| i.cfg.id).collect();
                    for id in ids {
                        let Some(i) = s.find_mut(id) else { continue };
                        let has = i.rt.has_audio.load(Ordering::SeqCst) || matches!(i.cfg.kind, InputKind::AudioDevice { .. });
                        if !has {
                            continue;
                        }
                        let new = i.rt.take_levels();
                        let held = self.meters.entry(id).or_insert([0.0; 2]);
                        for k in 0..2 {
                            held[k] = new[k].max(held[k] * 0.85);
                        }
                        let lv = *held;
                        ui.vertical(|ui| {
                            ui.set_width(62.0);
                            let mut name = i.cfg.name.clone();
                            if name.chars().count() > 9 {
                                name = name.chars().take(8).collect::<String>() + "…";
                            }
                            ui.label(RichText::new(name).size(11.5)).on_hover_text(i.cfg.name.clone());
                            ui.horizontal(|ui| {
                                meter(ui, lv, h);
                                ui.spacing_mut().slider_width = h;
                                ui.add(egui::Slider::new(&mut i.cfg.volume, 0.0..=1.0).vertical().show_value(false));
                            });
                            ui.label(RichText::new(format!("{:.1} дБ", db(i.cfg.gain()))).size(11.0));
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                if toggle(ui, "M", !i.cfg.audio_on, C_REC, vec2(19.0, 19.0)).on_hover_text("Заглушить").clicked() {
                                    i.cfg.audio_on = !i.cfg.audio_on;
                                }
                                if toggle(ui, "A", i.cfg.audio_auto, C_ACCENT, vec2(19.0, 19.0)).on_hover_text("Звук следует за видео").clicked() {
                                    i.cfg.audio_auto = !i.cfg.audio_auto;
                                }
                                if toggle(ui, "S", i.cfg.solo, C_PREV, vec2(19.0, 19.0)).on_hover_text("Соло в наушники").clicked() {
                                    i.cfg.solo = !i.cfg.solo;
                                }
                            });
                            ui.add(egui::Slider::new(&mut i.cfg.balance, -1.0..=1.0).show_value(false)).on_hover_text("Баланс L/R");
                        });
                    }
                });
            });
        });
    }

    fn player_controls(&mut self, ui: &mut egui::Ui, s: &mut Studio, id: Option<u32>) {
        let Some(id) = id else {
            ui.label(RichText::new("Нет входа").color(Color32::GRAY));
            return;
        };
        let Some(inp) = s.find(id) else { return };
        let rt = inp.rt.clone();
        let kind = inp.cfg.kind.clone();
        let looping = inp.cfg.looping;
        let name = inp.cfg.name.clone();
        ui.horizontal(|ui| {
            if !kind.is_video_file() {
                ui.label(RichText::new(format!("{} • {}", name, kind.label())).color(Color32::from_gray(180)));
                if let InputKind::Title(spec) = &kind
                    && (spec.text.contains("{countdown}") || spec.text.contains("{elapsed}")) {
                        if ui.small_button("▶ Старт").clicked() {
                            rt.countdown.lock().start();
                        }
                        if ui.small_button("⏸ Стоп").clicked() {
                            rt.countdown.lock().stop();
                        }
                        if ui.small_button("↺ Сброс").clicked() {
                            rt.countdown.lock().reset();
                        }
                    }
                return;
            }
            if ui.button("⏮").on_hover_text("В начало").clicked() {
                rt.restart();
            }
            let playing = rt.playing.load(Ordering::SeqCst);
            if ui.button(if playing { "⏸" } else { "▶" }).on_hover_text("Воспроизведение / пауза").clicked() {
                if playing { rt.pause() } else { rt.play() }
            }
            if let Some((pos, dur)) = rt.position() {
                let mut p = pos;
                ui.spacing_mut().slider_width = (ui.available_width() - 150.0).max(60.0);
                let r = ui.add(egui::Slider::new(&mut p, 0.0..=dur.max(0.01)).show_value(false));
                if r.changed() {
                    rt.seek_secs(p);
                }
                ui.label(RichText::new(format!("{} / {}", fmt_time(pos), fmt_time(dur))).monospace().size(12.0));
            }
            if toggle(ui, "Loop", looping, C_ACCENT, vec2(40.0, 20.0)).clicked()
                && let Some(i) = s.find_mut(id) {
                    i.cfg.looping = !looping;
                    i.rt.looping.store(!looping, Ordering::SeqCst);
                }
        });
    }

    fn quick_row(&mut self, ui: &mut egui::Ui, s: &mut Studio, preview: bool) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
            let ids: Vec<u32> = s.inputs.iter().map(|i| i.cfg.id).collect();
            for (n, id) in ids.iter().enumerate() {
                let on = if preview { s.preview == Some(*id) } else { s.program == Some(*id) };
                let color = if preview { C_PREV } else { C_LIVE };
                let r = toggle(ui, format!("{}", n + 1), on, color, vec2(24.0, 20.0)).on_hover_text(s.name_of(Some(*id)));
                if r.clicked() {
                    if preview { s.set_preview(*id) } else { s.cut_to(*id) }
                }
            }
        });
    }

    fn transition_panel(&mut self, ui: &mut egui::Ui, s: &mut Studio) {
        ui.vertical_centered_justified(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            let big = |t: &str| egui::Button::new(RichText::new(t).strong().size(14.0)).min_size(vec2(0.0, 32.0));
            if ui.add(big("Quick Play")).on_hover_text("Переход предпросмотра в выход (переход 1)").clicked()
                && let Some(p) = s.preview {
                    s.quick_play(p);
                }
            if ui.add(big("Cut")).on_hover_text("Мгновенная смена (Пробел)").clicked() {
                s.cut();
            }
            ui.add_space(4.0);
            for i in 0..4 {
                let slot = s.transitions[i].clone();
                let running = s.active.as_ref().is_some_and(|t| t.effect == slot.effect && t.manual.is_none());
                let mut b = egui::Button::new(RichText::new(slot.effect.name()).strong().size(13.0)).min_size(vec2(0.0, 28.0));
                if running {
                    b = b.fill(C_LIVE);
                }
                if ui.add(b).on_hover_text(format!("Переход {} • {} мс", i + 1, slot.duration_ms)).clicked() {
                    s.transition_slot(i);
                }
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt(("tr", i))
                        .width(78.0)
                        .selected_text(RichText::new(slot.effect.name()).size(11.0))
                        .show_ui(ui, |ui| {
                            for e in Effect::ALL {
                                ui.selectable_value(&mut s.transitions[i].effect, e, e.name());
                            }
                        });
                    ui.add(egui::DragValue::new(&mut s.transitions[i].duration_ms).range(0..=10000).speed(10.0).suffix("мс"));
                });
                ui.add_space(2.0);
            }
            ui.add_space(4.0);
            ui.label(RichText::new("T-bar").size(11.0).color(Color32::GRAY));
            let mut t = s.tbar;
            ui.vertical_centered(|ui| {
                ui.spacing_mut().slider_width = 110.0;
                let r = ui.add(egui::Slider::new(&mut t, 0.0..=1.0).vertical().show_value(false));
                if r.changed() {
                    s.set_tbar(t);
                }
            });
            ui.add_space(4.0);
            let ftb = s.ftb_on;
            if toggle(ui, "FTB", ftb, C_REC, vec2(0.0, 30.0)).on_hover_text("Затемнение в чёрный (B)").clicked() {
                s.toggle_ftb();
            }
        });
    }

    fn central(&mut self, ui: &mut egui::Ui, s: &mut Studio) {
        egui::CentralPanel::default().show(ui, |ui| {
            let avail = ui.available_size();
            let mid = 150.0;
            let col = ((avail.x - mid - 24.0) / 2.0).max(160.0);
            let mut dh = col * 9.0 / 16.0;
            let maxh = (avail.y - 74.0).max(90.0);
            if dh > maxh {
                dh = maxh;
            }
            let ds = vec2(dh * 16.0 / 9.0, dh);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(col);
                    let cap = format!("ПРЕДПРОСМОТР  {}", s.name_of(s.preview));
                    let r = screen(ui, self.tex_preview.as_ref(), ds, C_PREV, &cap);
                    if r.double_clicked() {
                        s.transition_slot(0);
                    }
                    let pv = s.preview;
                    self.player_controls(ui, s, pv);
                    self.quick_row(ui, s, true);
                });
                ui.vertical(|ui| {
                    ui.set_width(mid);
                    self.transition_panel(ui, s);
                });
                ui.vertical(|ui| {
                    ui.set_width(col);
                    let mut cap = format!("ВЫХОД  {}", s.name_of(s.program));
                    if s.ftb_on {
                        cap.push_str("  •  FTB");
                    }
                    let r = screen(ui, self.tex_program.as_ref(), ds, C_LIVE, &cap);
                    if r.double_clicked() {
                        self.external = true;
                    }
                    let pg = s.program;
                    self.player_controls(ui, s, pg);
                    self.quick_row(ui, s, false);
                });
            });
        });
    }

    fn external_window(&mut self, ctx: &egui::Context) {
        if !self.external {
            return;
        }
        let tex = self.tex_program.clone();
        let mut close = false;
        let mut fs = self.external_fs;
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("ferromix-external"),
            egui::ViewportBuilder::default().with_title("FerroMix — внешний выход").with_inner_size([960.0, 540.0]),
            |ui, _class| {
                egui::CentralPanel::default().frame(egui::Frame::new().fill(Color32::BLACK)).show(ui, |ui| {
                    let rect = ui.max_rect();
                    let resp = ui.allocate_rect(rect, Sense::click());
                    if let Some(t) = &tex {
                        let ts = t.size_vec2();
                        let s = (rect.width() / ts.x).min(rect.height() / ts.y);
                        let r = Rect::from_center_size(rect.center(), ts * s);
                        ui.painter().image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    }
                    if resp.double_clicked() || ui.input(|i| i.key_pressed(egui::Key::F11)) {
                        fs = !fs;
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Fullscreen(fs));
                    }
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) && fs {
                        fs = false;
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                    }
                    resp.on_hover_text("Двойной щелчок или F11 — полный экран");
                });
                if ui.input(|i| i.viewport().close_requested()) {
                    close = true;
                }
            },
        );
        self.external_fs = fs;
        if close {
            self.external = false;
            self.external_fs = false;
        }
    }

    fn run(&mut self, a: Action, ctx: &egui::Context) {
        match a {
            Action::NewProject => {
                let mut s = self.studio.lock();
                s.clear();
                s.preset_path = None;
                s.settings.last_preset = None;
                preset::save_settings(&s.settings);
            }
            Action::OpenProject => {
                let Some(path) = rfd::FileDialog::new().add_filter("Проект FerroMix", &["fmx", "json"]).pick_file() else { return };
                match preset::load_preset(&path) {
                    Ok(p) => {
                        let mut s = self.studio.lock();
                        s.apply_preset(p);
                        s.preset_path = Some(path.clone());
                        s.settings.last_preset = Some(path.to_string_lossy().into());
                        preset::save_settings(&s.settings);
                        s.log(format!("Открыт проект {}", path.display()));
                    }
                    Err(e) => self.studio.lock().log(format!("Открытие проекта: {e:#}")),
                }
            }
            Action::SaveProject => {
                let path = self.studio.lock().preset_path.clone();
                match path {
                    Some(p) => self.save_to(&p),
                    None => self.run(Action::SaveProjectAs, ctx),
                }
            }
            Action::SaveProjectAs => {
                let Some(mut path) = rfd::FileDialog::new()
                    .add_filter("Проект FerroMix", &["fmx"])
                    .set_file_name("project.fmx")
                    .save_file()
                else {
                    return;
                };
                if path.extension().is_none() {
                    path.set_extension("fmx");
                }
                self.save_to(&path);
            }
            Action::BrowseAdd => {
                let mut d = rfd::FileDialog::new();
                d = match self.w.add.tab {
                    dialogs::AddTab::Image => d.add_filter("Изображения", &["png", "jpg", "jpeg", "bmp", "gif", "webp"]),
                    _ => d.add_filter("Медиафайлы", &["mp4", "mkv", "mov", "avi", "webm", "flv", "ts", "m4v", "wmv", "mpg", "mp3", "wav", "flac", "ogg", "m4a", "aac", "opus"]),
                };
                if let Some(p) = d.add_filter("Все файлы", &["*"]).pick_file() {
                    self.w.add.path = p.to_string_lossy().into();
                }
            }
            Action::PickRecordDir => {
                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                    let mut s = self.studio.lock();
                    s.settings.record_dir = p.to_string_lossy().into();
                    preset::save_settings(&s.settings);
                }
            }
            Action::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }

    fn save_to(&mut self, path: &std::path::Path) {
        let mut s = self.studio.lock();
        match preset::save_preset(path, &s.to_preset()) {
            Ok(()) => {
                s.preset_path = Some(path.to_path_buf());
                s.settings.last_preset = Some(path.to_string_lossy().into());
                preset::save_settings(&s.settings);
                s.log(format!("Проект сохранён: {}", path.display()));
            }
            Err(e) => s.log(format!("Сохранение: {e:#}")),
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.update_textures(&ctx);
        self.update_cpu();
        let mut actions = Vec::new();
        let studio = self.studio.clone();
        {
            let mut s = studio.lock();
            self.shortcuts(&ctx, &mut s, &mut actions);
            self.menu(ui, &mut s, &mut actions);
            self.bottom_bar(ui, &mut s, &mut actions);
            self.inputs_panel(ui, &mut s);
            self.audio_panel(ui, &mut s);
            self.central(ui, &mut s);
            dialogs::show(&mut self.w, &ctx, &mut s, &mut actions);
        }
        self.external_window(&ctx);
        for a in actions {
            self.run(a, &ctx);
        }
        ctx.request_repaint_after(Duration::from_millis(40));
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let mut s = self.studio.lock();
        preset::save_settings(&s.settings);
        s.stop_all_outputs_blocking();
        for i in &s.inputs {
            i.rt.close();
        }
    }
}
