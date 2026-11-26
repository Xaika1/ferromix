use crate::app::{Action, C_LIVE, C_REC, fmt_time};
use crate::input::{HAlign, InputKind, Layer, Position, TitleSpec, VPos};
use crate::media::{self, DeviceEntry};
use crate::preset;
use crate::studio::{Container, Effect, PlaylistEntry, Studio};
use eframe::egui::{self, Color32, Id, RichText, vec2};
use std::sync::atomic::Ordering;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PropTab {
    General,
    Position,
    Color,
    Chroma,
    Layers,
    Title,
    Audio,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum AddTab {
    #[default]
    Video,
    Image,
    Camera,
    Audio,
    Screen,
    Colour,
    Title,
    Clock,
    Countdown,
    Ticker,
    Test,
    Stream,
    MultiView,
}

const TABS: [(AddTab, &str); 13] = [
    (AddTab::Video, "🎬 Видео / аудиофайл"),
    (AddTab::Image, "🖼 Изображение"),
    (AddTab::Camera, "📷 Камера"),
    (AddTab::Audio, "🎤 Аудиоустройство"),
    (AddTab::Screen, "🖥 Захват экрана"),
    (AddTab::Colour, "■ Цвет"),
    (AddTab::Title, "T Титр"),
    (AddTab::Clock, "🕒 Часы"),
    (AddTab::Countdown, "⏱ Таймер"),
    (AddTab::Ticker, "⇆ Бегущая строка"),
    (AddTab::Test, "▦ Тестовый сигнал"),
    (AddTab::Stream, "🌐 Поток / URL"),
    (AddTab::MultiView, "⊞ Мультивью"),
];

pub struct AddDialog {
    pub open: bool,
    pub tab: AddTab,
    last_tab: Option<AddTab>,
    pub path: String,
    url: String,
    name: String,
    colour: [u8; 4],
    title: TitleSpec,
    vdev: Vec<DeviceEntry>,
    adev: Vec<DeviceEntry>,
    dev_sel: usize,
    caps_sel: usize,
    loaded: bool,
    pattern: String,
    tone: bool,
    monitor: u32,
}

impl Default for AddDialog {
    fn default() -> Self {
        Self {
            open: false,
            tab: AddTab::Video,
            last_tab: None,
            path: String::new(),
            url: String::new(),
            name: String::new(),
            colour: [20, 20, 80, 255],
            title: TitleSpec::default(),
            vdev: Vec::new(),
            adev: Vec::new(),
            dev_sel: 0,
            caps_sel: 0,
            loaded: false,
            pattern: "smpte".into(),
            tone: true,
            monitor: 0,
        }
    }
}

#[derive(Default)]
pub struct Windows {
    pub add: AddDialog,
    pub props: Vec<(u32, PropTab)>,
    pub settings: bool,
    pub stream: bool,
    pub record: bool,
    pub playlist: bool,
    pub multicorder: bool,
    pub overlays: bool,
    pub shortcuts: bool,
    pub about: bool,
    pub log: bool,
    pub rename: Option<(u32, String)>,
    pub remove: Option<u32>,
    pub encoders: Vec<String>,
}

impl Windows {
    pub fn open_props(&mut self, id: u32, tab: PropTab) {
        if let Some(p) = self.props.iter_mut().find(|p| p.0 == id) {
            p.1 = tab;
        } else {
            self.props.push((id, tab));
        }
    }
}

pub fn clock_spec() -> TitleSpec {
    TitleSpec {
        text: "{time}".into(),
        font_size: 56.0,
        align: HAlign::Right,
        vpos: VPos::Top,
        bg_color: [0, 0, 0, 150],
        ..Default::default()
    }
}

fn countdown_spec() -> TitleSpec {
    TitleSpec {
        text: "{countdown}".into(),
        font_size: 160.0,
        align: HAlign::Center,
        vpos: VPos::Center,
        bg_enabled: false,
        outline: 4.0,
        ..Default::default()
    }
}

fn ticker_spec() -> TitleSpec {
    TitleSpec {
        text: "Бегущая строка FerroMix — здесь может быть ваш текст".into(),
        font_size: 48.0,
        vpos: VPos::Bottom,
        ticker: true,
        bg_color: [160, 20, 20, 230],
        ..Default::default()
    }
}

pub fn effect_combo(ui: &mut egui::Ui, salt: impl std::hash::Hash + std::fmt::Debug, e: &mut Effect, list: &[Effect]) {
    egui::ComboBox::from_id_salt(salt).selected_text(e.name()).width(110.0).show_ui(ui, |ui| {
        for x in list {
            ui.selectable_value(e, *x, x.name());
        }
    });
}

pub fn title_editor(ui: &mut egui::Ui, salt: &str, spec: &mut TitleSpec) {
    ui.label(RichText::new("Текст. Переменные: {time} {hm} {date} {countdown} {elapsed}").size(12.0).color(Color32::GRAY));
    ui.add(egui::TextEdit::multiline(&mut spec.text).desired_rows(3).desired_width(f32::INFINITY));
    egui::Grid::new(("title-grid", salt)).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        ui.label("Размер шрифта");
        ui.add(egui::DragValue::new(&mut spec.font_size).range(8.0..=400.0).speed(1.0));
        ui.end_row();
        ui.label("Жирный");
        ui.checkbox(&mut spec.bold, "");
        ui.end_row();
        ui.label("Цвет текста");
        ui.color_edit_button_srgba_unmultiplied(&mut spec.color);
        ui.end_row();
        ui.label("Обводка");
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut spec.outline).range(0.0..=20.0).speed(0.2));
            ui.color_edit_button_srgba_unmultiplied(&mut spec.outline_color);
        });
        ui.end_row();
        ui.label("Тень");
        ui.checkbox(&mut spec.shadow, "");
        ui.end_row();
        ui.label("Подложка");
        ui.horizontal(|ui| {
            ui.checkbox(&mut spec.bg_enabled, "");
            ui.color_edit_button_srgba_unmultiplied(&mut spec.bg_color);
        });
        ui.end_row();
        ui.label("Выравнивание");
        egui::ComboBox::from_id_salt(("align", salt)).selected_text(match spec.align {
            HAlign::Left => "Слева",
            HAlign::Center => "По центру",
            HAlign::Right => "Справа",
        })
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut spec.align, HAlign::Left, "Слева");
            ui.selectable_value(&mut spec.align, HAlign::Center, "По центру");
            ui.selectable_value(&mut spec.align, HAlign::Right, "Справа");
        });
        ui.end_row();
        ui.label("Положение");
        egui::ComboBox::from_id_salt(("vpos", salt)).selected_text(match spec.vpos {
            VPos::Top => "Сверху",
            VPos::Center => "По центру",
            VPos::LowerThird => "Нижняя треть",
            VPos::Bottom => "Снизу",
        })
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut spec.vpos, VPos::Top, "Сверху");
            ui.selectable_value(&mut spec.vpos, VPos::Center, "По центру");
            ui.selectable_value(&mut spec.vpos, VPos::LowerThird, "Нижняя треть");
            ui.selectable_value(&mut spec.vpos, VPos::Bottom, "Снизу");
        });
        ui.end_row();
        ui.label("Бегущая строка");
        ui.horizontal(|ui| {
            ui.checkbox(&mut spec.ticker, "");
            ui.add_enabled(spec.ticker, egui::DragValue::new(&mut spec.ticker_speed).range(10.0..=2000.0).suffix(" пикс/с"));
        });
        ui.end_row();
        ui.label("Таймер, секунд");
        ui.add(egui::DragValue::new(&mut spec.countdown_secs).range(0..=86400).speed(1.0));
        ui.end_row();
    });
}

fn position_editor(ui: &mut egui::Ui, pos: &mut Position) {
    egui::Grid::new(ui.next_auto_id()).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        ui.label("Масштаб");
        ui.add(egui::Slider::new(&mut pos.zoom, 0.05..=3.0));
        ui.end_row();
        ui.label("Сдвиг X");
        ui.add(egui::Slider::new(&mut pos.pan_x, -1.0..=1.0));
        ui.end_row();
        ui.label("Сдвиг Y");
        ui.add(egui::Slider::new(&mut pos.pan_y, -1.0..=1.0));
        ui.end_row();
        let names = ["Обрезка слева", "Обрезка сверху", "Обрезка справа", "Обрезка снизу"];
        for (i, n) in names.iter().enumerate() {
            ui.label(*n);
            ui.add(egui::Slider::new(&mut pos.crop[i], 0.0..=0.49));
            ui.end_row();
        }
        ui.label("Растянуть");
        ui.checkbox(&mut pos.stretch, "без сохранения пропорций");
        ui.end_row();
    });
    ui.horizontal_wrapped(|ui| {
        let presets: [(&str, f32, f32, f32); 6] = [
            ("Во весь экран", 1.0, 0.0, 0.0),
            ("PiP ↗", 0.3, 0.31, -0.31),
            ("PiP ↖", 0.3, -0.31, -0.31),
            ("PiP ↘", 0.3, 0.31, 0.31),
            ("PiP ↙", 0.3, -0.31, 0.31),
            ("Половина слева", 0.5, -0.25, 0.0),
        ];
        for (n, z, x, y) in presets {
            if ui.button(n).clicked() {
                *pos = Position { zoom: z, pan_x: x, pan_y: y, ..Default::default() };
            }
        }
        if ui.button("Половина справа").clicked() {
            *pos = Position { zoom: 0.5, pan_x: 0.25, ..Default::default() };
        }
    });
}

fn add_window(w: &mut Windows, ctx: &egui::Context, s: &mut Studio, actions: &mut Vec<Action>) {
    if !w.add.open {
        return;
    }
    let mut open = true;
    let mut done = false;
    let d = &mut w.add;
    if d.last_tab != Some(d.tab) {
        d.title = match d.tab {
            AddTab::Clock => clock_spec(),
            AddTab::Countdown => countdown_spec(),
            AddTab::Ticker => ticker_spec(),
            _ => TitleSpec::default(),
        };
        d.last_tab = Some(d.tab);
    }
    if matches!(d.tab, AddTab::Camera | AddTab::Audio) && !d.loaded {
        d.vdev = media::list_devices("Video/Source");
        d.adev = media::list_devices("Audio/Source");
        d.loaded = true;
        d.dev_sel = 0;
        d.caps_sel = 0;
    }
    egui::Window::new("Добавить вход")
        .open(&mut open)
        .collapsible(false)
        .default_size([720.0, 460.0])
        .show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(180.0);
                    for (t, label) in TABS {
                        ui.selectable_value(&mut d.tab, t, label);
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.set_min_width(460.0);
                    match d.tab {
                        AddTab::Video | AddTab::Image => {
                            ui.label(if d.tab == AddTab::Video { "Файл видео или аудио:" } else { "Файл изображения (PNG с прозрачностью подходит для логотипов):" });
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(&mut d.path).desired_width(360.0));
                                if ui.button("Обзор…").clicked() {
                                    actions.push(Action::BrowseAdd);
                                }
                            });
                        }
                        AddTab::Camera | AddTab::Audio => {
                            let list = if d.tab == AddTab::Camera { &d.vdev } else { &d.adev };
                            if ui.button("⟳ Обновить список устройств").clicked() {
                                d.loaded = false;
                            }
                            if list.is_empty() {
                                ui.label(RichText::new("Устройства не найдены").color(Color32::GRAY));
                            }
                            for (i, dev) in list.iter().enumerate() {
                                if ui.selectable_label(d.dev_sel == i, &dev.name).clicked() {
                                    d.dev_sel = i;
                                    d.caps_sel = 0;
                                }
                            }
                            if d.tab == AddTab::Camera
                                && let Some(dev) = list.get(d.dev_sel) {
                                    ui.separator();
                                    ui.label("Формат:");
                                    let cur = if d.caps_sel == 0 { "Авто".to_string() } else { dev.caps.get(d.caps_sel - 1).cloned().unwrap_or_default() };
                                    egui::ComboBox::from_id_salt("caps").width(440.0).selected_text(cur).show_ui(ui, |ui| {
                                        ui.selectable_value(&mut d.caps_sel, 0, "Авто");
                                        for (i, c) in dev.caps.iter().enumerate() {
                                            ui.selectable_value(&mut d.caps_sel, i + 1, c);
                                        }
                                    });
                                }
                        }
                        AddTab::Screen => {
                            if cfg!(target_os = "linux") {
                                ui.label("После нажатия «OK» система покажет диалог выбора экрана или окна (портал XDG / PipeWire).");
                            } else {
                                ui.horizontal(|ui| {
                                    ui.label("Номер монитора:");
                                    ui.add(egui::DragValue::new(&mut d.monitor).range(0..=8));
                                });
                            }
                        }
                        AddTab::Colour => {
                            ui.horizontal(|ui| {
                                ui.label("Цвет:");
                                ui.color_edit_button_srgba_unmultiplied(&mut d.colour);
                            });
                        }
                        AddTab::Title | AddTab::Clock | AddTab::Countdown | AddTab::Ticker => {
                            egui::ScrollArea::vertical().max_height(330.0).show(ui, |ui| title_editor(ui, "add", &mut d.title));
                        }
                        AddTab::Test => {
                            egui::ComboBox::from_id_salt("pattern").selected_text(d.pattern.clone()).show_ui(ui, |ui| {
                                for p in ["smpte", "smpte100", "bar", "ball", "snow", "checkers-8", "circular", "gradient", "pinwheel", "spokes"] {
                                    ui.selectable_value(&mut d.pattern, p.to_string(), p);
                                }
                            });
                            ui.checkbox(&mut d.tone, "Тестовый тон 1 кГц");
                        }
                        AddTab::Stream => {
                            ui.label("Адрес (rtmp://, rtsp://, srt://, http(s)://, udp://):");
                            ui.add(egui::TextEdit::singleline(&mut d.url).desired_width(440.0));
                        }
                        AddTab::MultiView => {
                            ui.label("Пустой вход-контейнер. Добавьте в него слои других входов во вкладке «Слои» его свойств — получится картинка в картинке, сплит-скрин или сетка.");
                        }
                    }
                    ui.add_space(8.0);
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label("Название:");
                        ui.add(egui::TextEdit::singleline(&mut d.name).hint_text("по умолчанию").desired_width(260.0));
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let ok = egui::Button::new(RichText::new("OK").strong()).min_size(vec2(90.0, 28.0)).fill(C_LIVE);
                        if ui.add(ok).clicked() {
                            done = true;
                        }
                        if ui.add(egui::Button::new("Отмена").min_size(vec2(90.0, 28.0))).clicked() {
                            d.open = false;
                        }
                    });
                });
            });
        });
    if done {
        let kind = match d.tab {
            AddTab::Video => (!d.path.trim().is_empty()).then(|| InputKind::Video { path: d.path.trim().into() }),
            AddTab::Image => (!d.path.trim().is_empty()).then(|| InputKind::Image { path: d.path.trim().into() }),
            AddTab::Camera => d.vdev.get(d.dev_sel).map(|dev| InputKind::Camera {
                device: dev.name.clone(),
                caps: if d.caps_sel == 0 { String::new() } else { dev.caps.get(d.caps_sel - 1).cloned().unwrap_or_default() },
            }),
            AddTab::Audio => d.adev.get(d.dev_sel).map(|dev| InputKind::AudioDevice { device: dev.name.clone() }),
            AddTab::Screen => Some(InputKind::Screen { monitor: d.monitor }),
            AddTab::Colour => Some(InputKind::Colour { color: d.colour }),
            AddTab::Title | AddTab::Clock | AddTab::Countdown | AddTab::Ticker => Some(InputKind::Title(d.title.clone())),
            AddTab::Test => Some(InputKind::TestPattern { pattern: d.pattern.clone(), tone: d.tone }),
            AddTab::Stream => (!d.url.trim().is_empty()).then(|| InputKind::Stream { url: d.url.trim().into() }),
            AddTab::MultiView => Some(InputKind::MultiView),
        };
        match kind {
            Some(k) => {
                let name = (!d.name.trim().is_empty()).then(|| d.name.trim().to_string());
                s.add_input(k, name);
                d.open = false;
                d.name.clear();
                d.path.clear();
            }
            None => s.log("Добавление входа: заполните поля (файл, устройство или адрес)"),
        }
    }
    if !open {
        d.open = false;
    }
}

fn props_window(ctx: &egui::Context, s: &mut Studio, id: u32, tab: &mut PropTab, open: &mut bool) {
    let Some(num) = s.number_of(id) else {
        *open = false;
        return;
    };
    let others: Vec<(u32, String)> = s
        .inputs
        .iter()
        .filter(|i| i.cfg.id != id)
        .map(|i| (i.cfg.id, i.cfg.name.clone()))
        .collect();
    let name = s.name_of(Some(id));
    let mut reload = false;
    egui::Window::new(format!("Вход {num}: {name}"))
        .id(Id::unique(("props", id)))
        .open(open)
        .default_width(500.0)
        .show(ctx, |ui| {
            let Some(inp) = s.find_mut(id) else { return };
            let is_title = matches!(inp.cfg.kind, InputKind::Title(_));
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(tab, PropTab::General, "Общие");
                ui.selectable_value(tab, PropTab::Position, "Положение");
                ui.selectable_value(tab, PropTab::Color, "Цвет");
                ui.selectable_value(tab, PropTab::Chroma, "Хромакей");
                ui.selectable_value(tab, PropTab::Layers, "Слои");
                if is_title {
                    ui.selectable_value(tab, PropTab::Title, "Титр");
                }
                ui.selectable_value(tab, PropTab::Audio, "Аудио");
            });
            ui.separator();
            let rt = inp.rt.clone();
            let cfg = &mut inp.cfg;
            match tab {
                PropTab::General => {
                    egui::Grid::new(("gen", id)).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                        ui.label("Название");
                        ui.text_edit_singleline(&mut cfg.name);
                        ui.end_row();
                        ui.label("Тип");
                        ui.label(cfg.kind.label());
                        ui.end_row();
                        match &mut cfg.kind {
                            InputKind::Video { path } | InputKind::Image { path } => {
                                ui.label("Файл");
                                ui.horizontal(|ui| {
                                    ui.add(egui::TextEdit::singleline(path).desired_width(300.0));
                                    if ui.button("Применить").clicked() {
                                        reload = true;
                                    }
                                });
                                ui.end_row();
                            }
                            InputKind::Stream { url } => {
                                ui.label("Адрес");
                                ui.horizontal(|ui| {
                                    ui.add(egui::TextEdit::singleline(url).desired_width(300.0));
                                    if ui.button("Применить").clicked() {
                                        reload = true;
                                    }
                                });
                                ui.end_row();
                            }
                            InputKind::Camera { device, caps } => {
                                ui.label("Устройство");
                                ui.label(format!("{device}\n{}", if caps.is_empty() { "Авто" } else { caps.as_str() }));
                                ui.end_row();
                            }
                            InputKind::AudioDevice { device } => {
                                ui.label("Устройство");
                                ui.label(device.as_str());
                                ui.end_row();
                            }
                            InputKind::Colour { color } => {
                                ui.label("Цвет");
                                ui.color_edit_button_srgba_unmultiplied(color);
                                ui.end_row();
                            }
                            _ => {}
                        }
                    });
                    if cfg.kind.is_video_file() {
                        ui.separator();
                        if ui.checkbox(&mut cfg.looping, "Повтор (Loop)").changed() {
                            rt.looping.store(cfg.looping, Ordering::SeqCst);
                        }
                        ui.checkbox(&mut cfg.auto_play, "Автозапуск при выводе в эфир");
                        ui.checkbox(&mut cfg.auto_pause, "Автопауза при уходе из эфира");
                        ui.checkbox(&mut cfg.auto_restart, "Начинать сначала при выводе в эфир");
                        if let Some((p, d)) = rt.position() {
                            ui.label(format!("Позиция: {} / {}", fmt_time(p), fmt_time(d)));
                        }
                    }
                    if let Some(e) = rt.error.lock().clone() {
                        ui.separator();
                        ui.colored_label(C_REC, format!("Ошибка: {e}"));
                    }
                    ui.separator();
                    if ui.button("⟳ Перезапустить источник").clicked() {
                        reload = true;
                    }
                }
                PropTab::Position => position_editor(ui, &mut cfg.pos),
                PropTab::Color => {
                    egui::Grid::new(("col", id)).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                        ui.label("Яркость");
                        ui.add(egui::Slider::new(&mut cfg.color.brightness, -1.0..=1.0));
                        ui.end_row();
                        ui.label("Контраст");
                        ui.add(egui::Slider::new(&mut cfg.color.contrast, 0.0..=2.0));
                        ui.end_row();
                        ui.label("Насыщенность");
                        ui.add(egui::Slider::new(&mut cfg.color.saturation, 0.0..=2.0));
                        ui.end_row();
                        ui.label("Непрозрачность");
                        ui.add(egui::Slider::new(&mut cfg.color.opacity, 0.0..=1.0));
                        ui.end_row();
                    });
                    if ui.button("Сбросить").clicked() {
                        cfg.color = Default::default();
                    }
                }
                PropTab::Chroma => {
                    ui.checkbox(&mut cfg.chroma.enabled, "Включить хромакей");
                    egui::Grid::new(("chroma", id)).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                        ui.label("Цвет ключа");
                        ui.color_edit_button_srgb(&mut cfg.chroma.key);
                        ui.end_row();
                        ui.label("Допуск");
                        ui.add(egui::Slider::new(&mut cfg.chroma.tolerance, 0.0..=0.5));
                        ui.end_row();
                        ui.label("Мягкость края");
                        ui.add(egui::Slider::new(&mut cfg.chroma.softness, 0.0..=0.5));
                        ui.end_row();
                        ui.label("Подавление ореола");
                        ui.add(egui::Slider::new(&mut cfg.chroma.spill, 0.0..=1.0));
                        ui.end_row();
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Зелёный фон").clicked() {
                            cfg.chroma.key = [0, 177, 64];
                        }
                        if ui.button("Синий фон").clicked() {
                            cfg.chroma.key = [0, 71, 187];
                        }
                    });
                }
                PropTab::Layers => {
                    ui.label(RichText::new("Слои рисуются поверх этого входа в указанном порядке.").color(Color32::GRAY));
                    let mut remove = None;
                    for (li, layer) in cfg.layers.iter_mut().enumerate() {
                        ui.push_id(li, |ui| {
                            egui::CollapsingHeader::new(format!("Слой {}", li + 1)).default_open(true).show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.checkbox(&mut layer.enabled, "Вкл.");
                                    let cur = others.iter().find(|o| o.0 == layer.input).map(|o| o.1.clone()).unwrap_or_else(|| "—".into());
                                    egui::ComboBox::from_id_salt("layer-in").selected_text(cur).show_ui(ui, |ui| {
                                        for (oid, on) in &others {
                                            ui.selectable_value(&mut layer.input, *oid, on);
                                        }
                                    });
                                    if ui.button("Удалить").clicked() {
                                        remove = Some(li);
                                    }
                                });
                                position_editor(ui, &mut layer.pos);
                            });
                        });
                    }
                    if let Some(r) = remove {
                        cfg.layers.remove(r);
                    }
                    if ui.add_enabled(!others.is_empty() && cfg.layers.len() < 10, egui::Button::new("＋ Добавить слой")).clicked() {
                        let n = cfg.layers.len() as f32;
                        cfg.layers.push(Layer {
                            input: others[0].0,
                            pos: Position { zoom: 0.3, pan_x: 0.31, pan_y: -0.31 + n * 0.2, ..Default::default() },
                            enabled: true,
                        });
                    }
                }
                PropTab::Title => {
                    if let InputKind::Title(spec) = &mut cfg.kind {
                        title_editor(ui, &format!("p{id}"), spec);
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label("Таймер:");
                            if ui.button("▶ Старт").clicked() {
                                rt.countdown.lock().start();
                            }
                            if ui.button("⏸ Стоп").clicked() {
                                rt.countdown.lock().stop();
                            }
                            if ui.button("↺ Сброс").clicked() {
                                rt.countdown.lock().reset();
                            }
                        });
                    }
                }
                PropTab::Audio => {
                    egui::Grid::new(("aud", id)).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                        ui.label("Громкость");
                        ui.add(egui::Slider::new(&mut cfg.volume, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
                        ui.end_row();
                        ui.label("Баланс");
                        ui.add(egui::Slider::new(&mut cfg.balance, -1.0..=1.0));
                        ui.end_row();
                    });
                    ui.checkbox(&mut cfg.audio_on, "Звук включён (в мастер)");
                    ui.checkbox(&mut cfg.audio_auto, "Звук следует за видео (только когда вход в эфире)");
                    ui.checkbox(&mut cfg.solo, "Соло в наушники");
                    if !rt.has_audio.load(Ordering::SeqCst) {
                        ui.label(RichText::new("У источника пока нет звука").color(Color32::GRAY));
                    }
                }
            }
        });
    if reload {
        s.reload_input(id);
    }
}

fn settings_window(w: &mut Windows, ctx: &egui::Context, s: &mut Studio, actions: &mut Vec<Action>) {
    let busy = s.outputs_active();
    let mut open = w.settings;
    egui::Window::new("Параметры").open(&mut open).default_width(480.0).show(ctx, |ui| {
        egui::Grid::new("settings").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
            ui.label("Разрешение выхода");
            ui.add_enabled_ui(!busy, |ui| {
                egui::ComboBox::from_id_salt("res").selected_text(format!("{}×{}", s.settings.width, s.settings.height)).show_ui(ui, |ui| {
                    for (rw, rh) in [(854, 480), (1280, 720), (1920, 1080), (2560, 1440), (3840, 2160), (1080, 1920), (720, 1280)] {
                        if ui.selectable_label(s.settings.width == rw && s.settings.height == rh, format!("{rw}×{rh}")).clicked() {
                            s.settings.width = rw;
                            s.settings.height = rh;
                        }
                    }
                });
            });
            ui.end_row();
            ui.label("Кадров в секунду");
            ui.add_enabled_ui(!busy, |ui| {
                egui::ComboBox::from_id_salt("fps").selected_text(format!("{}", s.settings.fps)).show_ui(ui, |ui| {
                    for f in [24, 25, 30, 50, 60] {
                        ui.selectable_value(&mut s.settings.fps, f, format!("{f}"));
                    }
                });
            });
            ui.end_row();
            ui.label("Кодировщик видео");
            egui::ComboBox::from_id_salt("enc").selected_text(s.settings.encoder.clone()).show_ui(ui, |ui| {
                ui.selectable_value(&mut s.settings.encoder, "auto".to_string(), "auto");
                for e in &w.encoders {
                    ui.selectable_value(&mut s.settings.encoder, e.clone(), e);
                }
            });
            ui.end_row();
            ui.label("Битрейт видео");
            ui.add(egui::DragValue::new(&mut s.settings.video_kbps).range(300..=50000).speed(50.0).suffix(" кбит/с"));
            ui.end_row();
            ui.label("Битрейт аудио");
            ui.add(egui::DragValue::new(&mut s.settings.audio_kbps).range(64..=320).speed(8.0).suffix(" кбит/с"));
            ui.end_row();
            ui.label("Папка записей");
            ui.horizontal(|ui| {
                ui.label(RichText::new(&s.settings.record_dir).monospace().size(11.0));
                if ui.button("Выбрать…").clicked() {
                    actions.push(Action::PickRecordDir);
                }
            });
            ui.end_row();
            ui.label("Веб-API / пульт");
            ui.horizontal(|ui| {
                ui.checkbox(&mut s.settings.api_enabled, "");
                ui.add(egui::DragValue::new(&mut s.settings.api_port).range(1024..=65535));
            });
            ui.end_row();
            if cfg!(target_os = "linux") {
                ui.label("Виртуальная камера");
                ui.text_edit_singleline(&mut s.settings.vcam_device);
                ui.end_row();
            }
        });
        if busy {
            ui.colored_label(Color32::from_rgb(230, 160, 60), "Разрешение и FPS меняются только при остановленных записи и трансляции.");
        }
        ui.label(RichText::new("Изменения веб-API вступают в силу после перезапуска программы.").size(11.0).color(Color32::GRAY));
        if ui.button("Сохранить").clicked() {
            preset::save_settings(&s.settings);
        }
    });
    if w.settings && !open {
        preset::save_settings(&s.settings);
    }
    w.settings = open;
}

fn stream_window(w: &mut Windows, ctx: &egui::Context, s: &mut Studio) {
    let mut open = w.stream;
    egui::Window::new("Трансляция").open(&mut open).default_width(560.0).show(ctx, |ui| {
        ui.label(RichText::new("До трёх направлений одновременно. RTMP (YouTube, Twitch, VK и др.) или SRT.").color(Color32::GRAY));
        for i in 0..3 {
            ui.separator();
            ui.push_id(i, |ui| {
                let live = s.outputs.streams[i].clone();
                ui.horizontal(|ui| {
                    ui.checkbox(&mut s.settings.streams[i].enabled, RichText::new(format!("Направление {}", i + 1)).strong());
                    egui::ComboBox::from_id_salt("svc").selected_text("Сервис…").show_ui(ui, |ui| {
                        for (n, u) in [("YouTube", "rtmp://a.rtmp.youtube.com/live2"), ("Twitch", "rtmp://live.twitch.tv/app"), ("Свой сервер", "")] {
                            if ui.selectable_label(false, n).clicked() {
                                s.settings.streams[i].name = n.into();
                                s.settings.streams[i].url = u.into();
                            }
                        }
                    });
                    match &live {
                        Some(o) => {
                            let err = o.error.lock().clone();
                            match err {
                                Some(e) => ui.colored_label(C_REC, format!("Ошибка: {e}")),
                                None => ui.colored_label(C_LIVE, format!("● В эфире {}", fmt_time(o.elapsed().as_secs_f64()))),
                            };
                            if ui.button("Стоп").clicked() {
                                s.stop_stream(i);
                            }
                        }
                        None => {
                            if ui.button("Старт").clicked() {
                                s.start_stream(i);
                            }
                        }
                    }
                });
                egui::Grid::new("sg").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                    let d = &mut s.settings.streams[i];
                    ui.label("Название");
                    ui.text_edit_singleline(&mut d.name);
                    ui.end_row();
                    ui.label("URL");
                    ui.add(egui::TextEdit::singleline(&mut d.url).desired_width(380.0));
                    ui.end_row();
                    ui.label("Ключ потока");
                    ui.add(egui::TextEdit::singleline(&mut d.key).password(true).desired_width(380.0));
                    ui.end_row();
                });
            });
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(format!("Качество: {}×{} {} fps, {} кбит/с, кодировщик {}", s.settings.width, s.settings.height, s.settings.fps, s.settings.video_kbps, s.settings.encoder));
            if ui.button("Изменить…").clicked() {
                w.settings = true;
            }
        });
    });
    if w.stream && !open {
        preset::save_settings(&s.settings);
    }
    w.stream = open;
}

fn record_window(w: &mut Windows, ctx: &egui::Context, s: &mut Studio, actions: &mut Vec<Action>) {
    let mut open = w.record;
    egui::Window::new("Запись").open(&mut open).default_width(440.0).show(ctx, |ui| {
        egui::Grid::new("rec").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            ui.label("Папка");
            ui.horizontal(|ui| {
                ui.label(RichText::new(&s.settings.record_dir).monospace().size(11.0));
                if ui.button("Выбрать…").clicked() {
                    actions.push(Action::PickRecordDir);
                }
            });
            ui.end_row();
            ui.label("Формат");
            egui::ComboBox::from_id_salt("cont").selected_text(s.settings.container.ext().to_uppercase()).show_ui(ui, |ui| {
                for c in [Container::Mp4, Container::Mkv, Container::Flv, Container::Ts] {
                    ui.selectable_value(&mut s.settings.container, c, c.ext().to_uppercase());
                }
            });
            ui.end_row();
            ui.label("Битрейт видео");
            ui.add(egui::DragValue::new(&mut s.settings.video_kbps).range(300..=50000).speed(50.0).suffix(" кбит/с"));
            ui.end_row();
        });
        ui.separator();
        let rec = s.outputs.record.clone();
        match rec {
            Some(o) => {
                ui.colored_label(C_REC, format!("● Идёт запись {}", fmt_time(o.elapsed().as_secs_f64())));
                if let Some(e) = o.error.lock().clone() {
                    ui.colored_label(C_REC, e);
                }
                if ui.button("Остановить запись").clicked() {
                    s.stop_record();
                }
            }
            None => {
                if ui.button("Начать запись").clicked() {
                    s.start_record();
                }
            }
        }
    });
    if w.record && !open {
        preset::save_settings(&s.settings);
    }
    w.record = open;
}

fn playlist_window(w: &mut Windows, ctx: &egui::Context, s: &mut Studio) {
    let mut open = w.playlist;
    egui::Window::new("Плейлист").open(&mut open).default_width(480.0).show(ctx, |ui| {
        ui.label(RichText::new("Входы по очереди уходят в эфир. Длительность 0 — до конца видео.").color(Color32::GRAY));
        let names: Vec<(u32, String)> = s.inputs.iter().map(|i| (i.cfg.id, i.cfg.name.clone())).collect();
        let mut remove = None;
        let mut swap = None;
        let active = s.playlist_active;
        let cur = s.playlist_index;
        for (n, e) in s.playlist.entries.iter_mut().enumerate() {
            ui.push_id(n, |ui| {
                ui.horizontal(|ui| {
                    let mark = if active && n == cur { RichText::new("▶").color(C_LIVE) } else { RichText::new(format!("{}", n + 1)) };
                    ui.label(mark);
                    let cn = names.iter().find(|x| x.0 == e.input).map(|x| x.1.clone()).unwrap_or_else(|| "—".into());
                    egui::ComboBox::from_id_salt("pl-in").width(180.0).selected_text(cn).show_ui(ui, |ui| {
                        for (id, nm) in &names {
                            ui.selectable_value(&mut e.input, *id, nm);
                        }
                    });
                    ui.add(egui::DragValue::new(&mut e.duration_s).range(0.0..=36000.0).speed(0.5).suffix(" с"));
                    if ui.small_button("▲").clicked() && n > 0 {
                        swap = Some(n - 1);
                    }
                    if ui.small_button("✕").clicked() {
                        remove = Some(n);
                    }
                });
            });
        }
        if let Some(r) = remove {
            s.playlist.entries.remove(r);
        }
        if let Some(a) = swap {
            s.playlist.entries.swap(a, a + 1);
        }
        ui.horizontal(|ui| {
            if ui.add_enabled(!names.is_empty(), egui::Button::new("＋ Добавить вход предпросмотра")).clicked() {
                let id = s.preview.unwrap_or(names[0].0);
                s.playlist.entries.push(PlaylistEntry { input: id, duration_s: 10.0 });
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Переход");
            effect_combo(ui, "pl-eff", &mut s.playlist.effect, &Effect::ALL);
            ui.add(egui::DragValue::new(&mut s.playlist.duration_ms).range(0..=5000).speed(10.0).suffix(" мс"));
            ui.checkbox(&mut s.playlist.looping, "По кругу");
        });
        ui.horizontal(|ui| {
            if s.playlist_active {
                if ui.button("⏹ Стоп").clicked() {
                    s.playlist_stop();
                }
                if ui.button("⏭ Следующий").clicked() {
                    s.playlist_next();
                }
            } else if ui.add_enabled(!s.playlist.entries.is_empty(), egui::Button::new("▶ Запустить")).clicked() {
                s.playlist_start();
            }
        });
    });
    w.playlist = open;
}

fn multicorder_window(w: &mut Windows, ctx: &egui::Context, s: &mut Studio) {
    let mut open = w.multicorder;
    egui::Window::new("MultiCorder").open(&mut open).default_width(360.0).show(ctx, |ui| {
        ui.label(RichText::new("Отдельная запись каждого выбранного входа (изолированные дорожки).").color(Color32::GRAY));
        let running = !s.outputs.multicorder.is_empty();
        let list: Vec<(u32, String)> = s.inputs.iter().map(|i| (i.cfg.id, i.cfg.name.clone())).collect();
        ui.add_enabled_ui(!running, |ui| {
            for (id, name) in &list {
                let mut on = s.outputs.mc_inputs.contains(id);
                if ui.checkbox(&mut on, name).changed() {
                    if on {
                        s.outputs.mc_inputs.push(*id);
                    } else {
                        s.outputs.mc_inputs.retain(|x| x != id);
                    }
                }
            }
        });
        ui.separator();
        if running {
            let t = s.outputs.multicorder.first().map(|o| o.elapsed().as_secs_f64()).unwrap_or(0.0);
            ui.colored_label(C_REC, format!("● Запись {} входов {}", s.outputs.multicorder.len(), fmt_time(t)));
            if ui.button("Остановить").clicked() {
                s.toggle_multicorder();
            }
        } else if ui.add_enabled(!s.outputs.mc_inputs.is_empty(), egui::Button::new("Начать запись")).clicked() {
            s.toggle_multicorder();
        }
    });
    w.multicorder = open;
}

fn overlays_window(w: &mut Windows, ctx: &egui::Context, s: &mut Studio) {
    let mut open = w.overlays;
    egui::Window::new("Оверлеи").open(&mut open).show(ctx, |ui| {
        let list = [Effect::Cut, Effect::Fade, Effect::Zoom, Effect::Slide];
        for ch in 0..4 {
            ui.horizontal(|ui| {
                ui.label(format!("Оверлей {}", ch + 1));
                effect_combo(ui, ("ov-eff", ch), &mut s.overlays[ch].cfg.effect, &list);
                ui.add(egui::DragValue::new(&mut s.overlays[ch].cfg.duration_ms).range(0..=5000).speed(10.0).suffix(" мс"));
            });
        }
    });
    w.overlays = open;
}

fn help_windows(w: &mut Windows, ctx: &egui::Context, s: &mut Studio) {
    egui::Window::new("Горячие клавиши").open(&mut w.shortcuts).show(ctx, |ui| {
        egui::Grid::new("keys").num_columns(2).striped(true).show(ui, |ui| {
            for (k, d) in [
                ("1 … 9", "Вход в предпросмотр"),
                ("Shift + 1 … 9", "Cut входа сразу в выход"),
                ("Ctrl + 1 … 9", "Quick Play входа"),
                ("Пробел", "Cut (предпросмотр → выход)"),
                ("Enter", "Переход 1"),
                ("F1 … F4", "Оверлей 1…4 с входом предпросмотра"),
                ("B", "Затемнение в чёрный (FTB)"),
                ("P", "Снимок кадра"),
                ("Ctrl + R", "Запись вкл./выкл."),
                ("Ctrl + S / O / N", "Сохранить / открыть / новый проект"),
                ("Двойной щелчок по карточке", "Quick Play"),
                ("Двойной щелчок по выходу", "Внешний выход"),
                ("F11 во внешнем окне", "Полный экран"),
            ] {
                ui.label(RichText::new(k).strong());
                ui.label(d);
                ui.end_row();
            }
        });
    });
    egui::Window::new("О программе").open(&mut w.about).show(ctx, |ui| {
        ui.heading("FerroMix 0.1");
        ui.label("Студия видеомикширования и трансляций на Rust.");
        ui.label("GStreamer — захват, декодирование, кодирование; egui — интерфейс; композитинг кадров — собственный, на CPU (rayon).");
        ui.label(format!("Кодировщики H.264: {}", if w.encoders.is_empty() { "не найдены".into() } else { w.encoders.join(", ") }));
        ui.label(format!("Веб-пульт: {}", s.api_url.clone().unwrap_or_else(|| "выключен".into())));
    });
    let mut log_open = w.log;
    egui::Window::new("Журнал событий").open(&mut log_open).default_size([560.0, 320.0]).show(ctx, |ui| {
        ui.horizontal(|ui| {
            if ui.button("Очистить").clicked() {
                s.log.clear();
            }
            if ui.button("Копировать").clicked() {
                let t: Vec<String> = s.log.iter().map(|l| format!("{} {}", l.0, l.1)).collect();
                ui.ctx().copy_text(t.join("\n"));
            }
        });
        egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
            for (t, m) in &s.log {
                ui.label(RichText::new(format!("{t}  {m}")).monospace().size(12.0));
            }
        });
    });
    w.log = log_open;
}

fn small_dialogs(w: &mut Windows, ctx: &egui::Context, s: &mut Studio) {
    if let Some((id, mut name)) = w.rename.take() {
        let mut keep = true;
        egui::Window::new("Переименовать вход").collapsible(false).resizable(false).show(ctx, |ui| {
            let r = ui.text_edit_singleline(&mut name);
            r.request_focus();
            ui.horizontal(|ui| {
                if ui.button("OK").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    if let Some(i) = s.find_mut(id) {
                        i.cfg.name = name.clone();
                    }
                    keep = false;
                }
                if ui.button("Отмена").clicked() {
                    keep = false;
                }
            });
        });
        if keep {
            w.rename = Some((id, name));
        }
    }
    if let Some(id) = w.remove {
        let name = s.name_of(Some(id));
        let mut keep = true;
        egui::Window::new("Удалить вход?").collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(format!("Удалить «{name}»?"));
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new("Удалить").fill(C_REC)).clicked() {
                    s.remove_input(id);
                    keep = false;
                }
                if ui.button("Отмена").clicked() {
                    keep = false;
                }
            });
        });
        if !keep {
            w.remove = None;
        }
    }
}

pub fn show(w: &mut Windows, ctx: &egui::Context, s: &mut Studio, actions: &mut Vec<Action>) {
    add_window(w, ctx, s, actions);
    let mut props = std::mem::take(&mut w.props);
    props.retain_mut(|(id, tab)| {
        let mut open = true;
        props_window(ctx, s, *id, tab, &mut open);
        open
    });
    w.props = props;
    if w.settings {
        settings_window(w, ctx, s, actions);
    }
    if w.stream {
        stream_window(w, ctx, s);
    }
    if w.record {
        record_window(w, ctx, s, actions);
    }
    if w.playlist {
        playlist_window(w, ctx, s);
    }
    if w.multicorder {
        multicorder_window(w, ctx, s);
    }
    if w.overlays {
        overlays_window(w, ctx, s);
    }
    help_windows(w, ctx, s);
    small_dialogs(w, ctx, s);
}
