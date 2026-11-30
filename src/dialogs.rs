use crate::i18n::tr;
use crate::app::{Action, C_LIVE, C_REC, fmt_time};
use crate::input::{HAlign, InputKind, InputRuntime, Layer, Position, PresentSpec, TitleSpec, VPos};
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
    Slides,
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
    Presentation,
    PowerPoint,
}

fn tabs() -> [(AddTab, &'static str); 15] {
    [
    (AddTab::Video, tr("🎬 Видео / аудиофайл", "🎬 Video-/Audiodatei")),
    (AddTab::PowerPoint, "📊 PowerPoint"),
    (AddTab::Presentation, tr("📑 Презентация / сайты", "📑 Präsentation / Webseiten")),
    (AddTab::Image, tr("🖼 Изображение", "🖼 Bild")),
    (AddTab::Camera, tr("📷 Камера", "📷 Kamera")),
    (AddTab::Audio, tr("🎤 Аудиоустройство", "🎤 Audiogerät")),
    (AddTab::Screen, tr("🖥 Захват экрана", "🖥 Bildschirmaufnahme")),
    (AddTab::Colour, tr("■ Цвет", "■ Farbe")),
    (AddTab::Title, tr("T Титр", "T Titel")),
    (AddTab::Clock, tr("🕒 Часы", "🕒 Uhr")),
    (AddTab::Countdown, tr("⏱ Таймер", "⏱ Countdown")),
    (AddTab::Ticker, tr("⇆ Бегущая строка", "⇆ Laufschrift")),
    (AddTab::Test, tr("▦ Тестовый сигнал", "▦ Testsignal")),
    (AddTab::Stream, tr("🌐 Поток / URL", "🌐 Stream / URL")),
    (AddTab::MultiView, tr("⊞ Мультивью", "⊞ Multiview")),
]
}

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
    pub pres: PresentSpec,
    pres_url: String,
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
            pres: PresentSpec::default(),
            pres_url: String::new(),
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
    pub pres_url: String,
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
        text: tr("Бегущая строка FerroMix — здесь может быть ваш текст", "FerroMix-Laufschrift — hier könnte Ihr Text stehen").into(),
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
    ui.label(RichText::new(tr("Текст. Переменные: {time} {hm} {date} {countdown} {elapsed}", "Text. Variablen: {time} {hm} {date} {countdown} {elapsed}")).size(12.0).color(Color32::GRAY));
    ui.add(egui::TextEdit::multiline(&mut spec.text).desired_rows(3).desired_width(f32::INFINITY));
    egui::Grid::new(("title-grid", salt)).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        ui.label(tr("Размер шрифта", "Schriftgröße"));
        ui.add(egui::DragValue::new(&mut spec.font_size).range(8.0..=400.0).speed(1.0));
        ui.end_row();
        ui.label(tr("Жирный", "Fett"));
        ui.checkbox(&mut spec.bold, "");
        ui.end_row();
        ui.label(tr("Цвет текста", "Textfarbe"));
        ui.color_edit_button_srgba_unmultiplied(&mut spec.color);
        ui.end_row();
        ui.label(tr("Обводка", "Kontur"));
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut spec.outline).range(0.0..=20.0).speed(0.2));
            ui.color_edit_button_srgba_unmultiplied(&mut spec.outline_color);
        });
        ui.end_row();
        ui.label(tr("Тень", "Schatten"));
        ui.checkbox(&mut spec.shadow, "");
        ui.end_row();
        ui.label(tr("Подложка", "Hintergrund"));
        ui.horizontal(|ui| {
            ui.checkbox(&mut spec.bg_enabled, "");
            ui.color_edit_button_srgba_unmultiplied(&mut spec.bg_color);
        });
        ui.end_row();
        ui.label(tr("Выравнивание", "Ausrichtung"));
        egui::ComboBox::from_id_salt(("align", salt)).selected_text(match spec.align {
            HAlign::Left => tr("Слева", "Links"),
            HAlign::Center => tr("По центру", "Mittig"),
            HAlign::Right => tr("Справа", "Rechts"),
        })
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut spec.align, HAlign::Left, tr("Слева", "Links"));
            ui.selectable_value(&mut spec.align, HAlign::Center, tr("По центру", "Mittig"));
            ui.selectable_value(&mut spec.align, HAlign::Right, tr("Справа", "Rechts"));
        });
        ui.end_row();
        ui.label(tr("Положение", "Position"));
        egui::ComboBox::from_id_salt(("vpos", salt)).selected_text(match spec.vpos {
            VPos::Top => tr("Сверху", "Oben"),
            VPos::Center => tr("По центру", "Mittig"),
            VPos::LowerThird => tr("Нижняя треть", "Unteres Drittel"),
            VPos::Bottom => tr("Снизу", "Unten"),
        })
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut spec.vpos, VPos::Top, tr("Сверху", "Oben"));
            ui.selectable_value(&mut spec.vpos, VPos::Center, tr("По центру", "Mittig"));
            ui.selectable_value(&mut spec.vpos, VPos::LowerThird, tr("Нижняя треть", "Unteres Drittel"));
            ui.selectable_value(&mut spec.vpos, VPos::Bottom, tr("Снизу", "Unten"));
        });
        ui.end_row();
        ui.label(tr("Бегущая строка", "Laufschrift"));
        ui.horizontal(|ui| {
            ui.checkbox(&mut spec.ticker, "");
            ui.add_enabled(spec.ticker, egui::DragValue::new(&mut spec.ticker_speed).range(10.0..=2000.0).suffix(tr(" пикс/с", " px/s")));
        });
        ui.end_row();
        ui.label(tr("Таймер, секунд", "Countdown, Sekunden"));
        ui.add(egui::DragValue::new(&mut spec.countdown_secs).range(0..=86400).speed(1.0));
        ui.end_row();
    });
}

pub fn present_items(ui: &mut egui::Ui, spec: &mut PresentSpec, url: &mut String, target: Option<u32>, actions: &mut Vec<Action>) {
    ui.label(RichText::new(tr(
        "PDF, PowerPoint/ODP (через LibreOffice), изображения, папки с изображениями и адреса сайтов. Каждая страница или сайт — отдельный слайд.",
        "PDF, PowerPoint/ODP (über LibreOffice), Bilder, Bildordner und Webadressen. Jede Seite bzw. Webseite ist eine eigene Folie.",
    )).size(12.0).color(Color32::GRAY));
    let mut remove = None;
    let mut up = None;
    egui::ScrollArea::vertical().id_salt(("pres-items", target)).max_height(150.0).show(ui, |ui| {
        if spec.items.is_empty() {
            ui.label(RichText::new(tr("Список пуст", "Liste ist leer")).color(Color32::GRAY));
        }
        for (n, it) in spec.items.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(format!("{}.", n + 1));
                let icon = if crate::present::is_url(it) { "🌐" } else if std::path::Path::new(it).is_dir() { "🗀" } else { "📄" };
                ui.label(format!("{icon} {it}"));
                if ui.small_button("▲").clicked() && n > 0 {
                    up = Some(n);
                }
                if ui.small_button("✕").clicked() {
                    remove = Some(n);
                }
            });
        }
    });
    if let Some(n) = up {
        spec.items.swap(n - 1, n);
    }
    if let Some(n) = remove {
        spec.items.remove(n);
    }
    ui.horizontal(|ui| {
        if ui.button(tr("📄 Добавить файлы…", "📄 Dateien hinzufügen…")).clicked() {
            actions.push(Action::PresentFiles(target));
        }
        if ui.button(tr("🗀 Добавить папку…", "🗀 Ordner hinzufügen…")).clicked() {
            actions.push(Action::PresentFolder(target));
        }
    });
    ui.horizontal(|ui| {
        let r = ui.add(egui::TextEdit::singleline(url).hint_text("https://…").desired_width(300.0));
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (ui.button(tr("🌐 Добавить сайт", "🌐 Webseite hinzufügen")).clicked() || enter) && !url.trim().is_empty() {
            spec.items.push(url.trim().to_string());
            url.clear();
        }
    });
}

pub fn present_options(ui: &mut egui::Ui, salt: impl std::hash::Hash + std::fmt::Debug, spec: &mut PresentSpec) {
    egui::Grid::new(("pres-opt", salt)).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        ui.label(tr("Автосмена слайдов", "Automatisch weiter"));
        ui.add(egui::DragValue::new(&mut spec.auto_secs).range(0.0..=3600.0).speed(0.5).suffix(tr(" с (0 — вручную)", " s (0 — manuell)")));
        ui.end_row();
        ui.label(tr("По кругу", "Endlos"));
        ui.checkbox(&mut spec.wrap, tr("после последнего — снова первый", "nach der letzten wieder die erste"));
        ui.end_row();
        ui.label(tr("Страницы документов", "Dokumentseiten"));
        ui.checkbox(&mut spec.fit_width, tr("по ширине, с прокруткой", "auf Breite, mit Scrollen"));
        ui.end_row();
        ui.label(tr("Высота сайта", "Höhe der Webseite"));
        ui.add(egui::DragValue::new(&mut spec.web_screens).range(1..=10).suffix(tr(" экр. (для прокрутки)", " Bildsch. (zum Scrollen)")));
        ui.end_row();
        ui.label(tr("Обновлять сайт", "Webseite aktualisieren"));
        ui.add(egui::DragValue::new(&mut spec.web_refresh).range(0..=3600).suffix(tr(" с (0 — нет)", " s (0 — nie)")));
        ui.end_row();
    });
}

pub fn slide_nav(ui: &mut egui::Ui, rt: &InputRuntime) {
    let (index, count, can_scroll, label, status) = {
        let c = rt.slides.lock();
        (c.index, c.count, c.can_scroll, c.label(), c.status.clone())
    };
    ui.horizontal(|ui| {
        if ui.button("⏮").on_hover_text(tr("Первый слайд", "Erste Folie")).clicked() {
            rt.slides.lock().goto(0);
        }
        if ui.button("◀").on_hover_text(tr("Назад (←, PageUp)", "Zurück (←, Bild↑)")).clicked() {
            rt.slides.lock().prev();
        }
        ui.label(RichText::new(format!("{} / {}", if count == 0 { 0 } else { index + 1 }, count)).monospace().strong());
        if ui.button("▶").on_hover_text(tr("Вперёд (→, PageDown)", "Weiter (→, Bild↓)")).clicked() {
            rt.slides.lock().next();
        }
        if ui.button("⏭").on_hover_text(tr("Последний слайд", "Letzte Folie")).clicked() {
            rt.slides.lock().last();
        }
        if ui.add_enabled(can_scroll, egui::Button::new("⇡")).on_hover_text(tr("Прокрутить вверх (↑)", "Nach oben scrollen (↑)")).clicked() {
            rt.slides.lock().scroll_by(-1.0);
        }
        if ui.add_enabled(can_scroll, egui::Button::new("⇣")).on_hover_text(tr("Прокрутить вниз (↓)", "Nach unten scrollen (↓)")).clicked() {
            rt.slides.lock().scroll_by(1.0);
        }
        ui.add(egui::Label::new(RichText::new(label).color(Color32::from_gray(180))).truncate());
    });
    if !status.is_empty() {
        ui.add(egui::Label::new(RichText::new(status).size(11.0).color(Color32::from_rgb(230, 160, 60))).truncate());
    }
}

fn position_editor(ui: &mut egui::Ui, pos: &mut Position) {
    egui::Grid::new(ui.next_auto_id()).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        ui.label(tr("Масштаб", "Zoom"));
        ui.add(egui::Slider::new(&mut pos.zoom, 0.05..=3.0));
        ui.end_row();
        ui.label(tr("Сдвиг X", "Versatz X"));
        ui.add(egui::Slider::new(&mut pos.pan_x, -1.0..=1.0));
        ui.end_row();
        ui.label(tr("Сдвиг Y", "Versatz Y"));
        ui.add(egui::Slider::new(&mut pos.pan_y, -1.0..=1.0));
        ui.end_row();
        let names = [tr("Обрезка слева", "Beschnitt links"), tr("Обрезка сверху", "Beschnitt oben"), tr("Обрезка справа", "Beschnitt rechts"), tr("Обрезка снизу", "Beschnitt unten")];
        for (i, n) in names.iter().enumerate() {
            ui.label(*n);
            ui.add(egui::Slider::new(&mut pos.crop[i], 0.0..=0.49));
            ui.end_row();
        }
        ui.label(tr("Растянуть", "Strecken"));
        ui.checkbox(&mut pos.stretch, tr("без сохранения пропорций", "ohne Seitenverhältnis"));
        ui.end_row();
    });
    ui.horizontal_wrapped(|ui| {
        let presets: [(&str, f32, f32, f32); 6] = [
            (tr("Во весь экран", "Vollbild"), 1.0, 0.0, 0.0),
            ("PiP ↗", 0.3, 0.31, -0.31),
            ("PiP ↖", 0.3, -0.31, -0.31),
            ("PiP ↘", 0.3, 0.31, 0.31),
            ("PiP ↙", 0.3, -0.31, 0.31),
            (tr("Половина слева", "Linke Hälfte"), 0.5, -0.25, 0.0),
        ];
        for (n, z, x, y) in presets {
            if ui.button(n).clicked() {
                *pos = Position { zoom: z, pan_x: x, pan_y: y, ..Default::default() };
            }
        }
        if ui.button(tr("Половина справа", "Rechte Hälfte")).clicked() {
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
    egui::Window::new(tr("Добавить вход", "Eingang hinzufügen"))
        .open(&mut open)
        .collapsible(false)
        .default_size([720.0, 460.0])
        .show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(180.0);
                    for (t, label) in tabs() {
                        ui.selectable_value(&mut d.tab, t, label);
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.set_min_width(460.0);
                    match d.tab {
                        AddTab::Video | AddTab::Image => {
                            ui.label(if d.tab == AddTab::Video { tr("Файл видео или аудио:", "Video- oder Audiodatei:") } else { tr("Файл изображения (PNG с прозрачностью подходит для логотипов):", "Bilddatei (PNG mit Transparenz eignet sich für Logos):") });
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(&mut d.path).desired_width(360.0));
                                if ui.button(tr("Обзор…", "Durchsuchen…")).clicked() {
                                    actions.push(Action::BrowseAdd);
                                }
                            });
                        }
                        AddTab::Camera | AddTab::Audio => {
                            let list = if d.tab == AddTab::Camera { &d.vdev } else { &d.adev };
                            if ui.button(tr("⟳ Обновить список устройств", "⟳ Geräteliste aktualisieren")).clicked() {
                                d.loaded = false;
                            }
                            if list.is_empty() {
                                ui.label(RichText::new(tr("Устройства не найдены", "Keine Geräte gefunden")).color(Color32::GRAY));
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
                                    ui.label(tr("Формат:", "Format:"));
                                    let cur = if d.caps_sel == 0 { tr("Авто", "Auto").to_string() } else { dev.caps.get(d.caps_sel - 1).cloned().unwrap_or_default() };
                                    egui::ComboBox::from_id_salt("caps").width(440.0).selected_text(cur).show_ui(ui, |ui| {
                                        ui.selectable_value(&mut d.caps_sel, 0, tr("Авто", "Auto"));
                                        for (i, c) in dev.caps.iter().enumerate() {
                                            ui.selectable_value(&mut d.caps_sel, i + 1, c);
                                        }
                                    });
                                }
                        }
                        AddTab::Screen => {
                            if cfg!(target_os = "linux") {
                                ui.label(tr("После нажатия «OK» система покажет диалог выбора экрана или окна (портал XDG / PipeWire).", "Nach „OK“ zeigt das System einen Dialog zur Auswahl von Bildschirm oder Fenster (XDG-Portal / PipeWire)."));
                            } else {
                                ui.horizontal(|ui| {
                                    ui.label(tr("Номер монитора:", "Monitornummer:"));
                                    ui.add(egui::DragValue::new(&mut d.monitor).range(0..=8));
                                });
                            }
                        }
                        AddTab::Colour => {
                            ui.horizontal(|ui| {
                                ui.label(tr("Цвет:", "Farbe:"));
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
                            ui.checkbox(&mut d.tone, tr("Тестовый тон 1 кГц", "Testton 1 kHz"));
                        }
                        AddTab::Stream => {
                            ui.label(tr("Адрес (rtmp://, rtsp://, srt://, http(s)://, udp://):", "Adresse (rtmp://, rtsp://, srt://, http(s)://, udp://):"));
                            ui.add(egui::TextEdit::singleline(&mut d.url).desired_width(440.0));
                        }
                        AddTab::PowerPoint => {
                            ui.label(tr("Файл PowerPoint (.pptx, .ppt, .ppsx, .pps) или OpenDocument (.odp):", "PowerPoint-Datei (.pptx, .ppt, .ppsx, .pps) oder OpenDocument (.odp):"));
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(&mut d.path).desired_width(360.0));
                                if ui.button(tr("Обзор…", "Durchsuchen…")).clicked() {
                                    actions.push(Action::PickPowerPoint);
                                }
                            });
                            let (text, color) = match crate::present::ppt_engine() {
                                crate::present::PptEngine::PowerPoint => (
                                    tr("✔ Найден Microsoft PowerPoint — слайды выгружаются им, как в оригинале.", "✔ Microsoft PowerPoint gefunden — Folien werden originalgetreu damit exportiert."),
                                    C_LIVE,
                                ),
                                crate::present::PptEngine::LibreOffice => (
                                    tr("✔ Слайды будут выгружены через LibreOffice (Microsoft PowerPoint не найден).", "✔ Folien werden über LibreOffice exportiert (Microsoft PowerPoint nicht gefunden)."),
                                    C_LIVE,
                                ),
                                crate::present::PptEngine::None => (
                                    tr("⚠ Не найден ни Microsoft PowerPoint, ни LibreOffice. Установите один из них или сохраните презентацию как PDF.", "⚠ Weder Microsoft PowerPoint noch LibreOffice gefunden. Installieren Sie eines davon oder speichern Sie die Präsentation als PDF."),
                                    C_REC,
                                ),
                            };
                            ui.colored_label(color, text);
                            ui.label(RichText::new(tr(
                                "Анимации и эффекты внутри слайдов не воспроизводятся — показывается итоговый вид каждого слайда. Скрытые слайды пропускаются.",
                                "Animationen innerhalb der Folien werden nicht abgespielt — gezeigt wird jeweils der Endzustand der Folie. Ausgeblendete Folien werden übersprungen.",
                            )).size(12.0).color(Color32::GRAY));
                            ui.separator();
                            present_options(ui, "add-ppt", &mut d.pres);
                        }
                        AddTab::Presentation => {
                            present_items(ui, &mut d.pres, &mut d.pres_url, None, actions);
                            ui.separator();
                            present_options(ui, "add", &mut d.pres);
                        }
                        AddTab::MultiView => {
                            ui.label(tr("Пустой вход-контейнер. Добавьте в него слои других входов во вкладке «Слои» его свойств — получится картинка в картинке, сплит-скрин или сетка.", "Leerer Container-Eingang. Fügen Sie im Reiter „Ebenen“ seiner Eigenschaften andere Eingänge als Ebenen hinzu — so entstehen Bild-im-Bild, Split-Screen oder ein Raster."));
                        }
                    }
                    ui.add_space(8.0);
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(tr("Название:", "Name:"));
                        ui.add(egui::TextEdit::singleline(&mut d.name).hint_text(tr("по умолчанию", "Standard")).desired_width(260.0));
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let ok = egui::Button::new(RichText::new("OK").strong()).min_size(vec2(90.0, 28.0)).fill(C_LIVE);
                        if ui.add(ok).clicked() {
                            done = true;
                        }
                        if ui.add(egui::Button::new(tr("Отмена", "Abbrechen")).min_size(vec2(90.0, 28.0))).clicked() {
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
            AddTab::Presentation => (!d.pres.items.is_empty()).then(|| InputKind::Presentation(d.pres.clone())),
            AddTab::PowerPoint => (!d.path.trim().is_empty())
                .then(|| InputKind::Presentation(PresentSpec { items: vec![d.path.trim().to_string()], ..d.pres.clone() })),
        };
        match kind {
            Some(k) => {
                let name = (!d.name.trim().is_empty()).then(|| d.name.trim().to_string());
                s.add_input(k, name);
                d.open = false;
                d.name.clear();
                d.path.clear();
                d.pres.items.clear();
            }
            None => s.log(tr("Добавление входа: заполните поля (файл, устройство или адрес)", "Eingang hinzufügen: bitte Felder ausfüllen (Datei, Gerät oder Adresse)")),
        }
    }
    if !open {
        d.open = false;
    }
}

fn props_window(ctx: &egui::Context, s: &mut Studio, id: u32, tab: &mut PropTab, open: &mut bool, url: &mut String, actions: &mut Vec<Action>) {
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
    egui::Window::new(trf!("Вход {num}: {name}", "Eingang {num}: {name}"))
        .id(Id::unique(("props", id)))
        .open(open)
        .default_width(500.0)
        .show(ctx, |ui| {
            let Some(inp) = s.find_mut(id) else { return };
            let is_title = matches!(inp.cfg.kind, InputKind::Title(_));
            let is_pres = matches!(inp.cfg.kind, InputKind::Presentation(_));
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(tab, PropTab::General, tr("Общие", "Allgemein"));
                ui.selectable_value(tab, PropTab::Position, tr("Положение", "Position"));
                ui.selectable_value(tab, PropTab::Color, tr("Цвет", "Farbe"));
                ui.selectable_value(tab, PropTab::Chroma, tr("Хромакей", "Chroma-Key"));
                ui.selectable_value(tab, PropTab::Layers, tr("Слои", "Ebenen"));
                if is_pres {
                    ui.selectable_value(tab, PropTab::Slides, tr("Презентация", "Präsentation"));
                }
                if is_title {
                    ui.selectable_value(tab, PropTab::Title, tr("Титр", "Titel"));
                }
                ui.selectable_value(tab, PropTab::Audio, tr("Аудио", "Audio"));
            });
            ui.separator();
            let rt = inp.rt.clone();
            let cfg = &mut inp.cfg;
            match tab {
                PropTab::General => {
                    egui::Grid::new(("gen", id)).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                        ui.label(tr("Название", "Name"));
                        ui.text_edit_singleline(&mut cfg.name);
                        ui.end_row();
                        ui.label(tr("Тип", "Typ"));
                        ui.label(cfg.kind.label());
                        ui.end_row();
                        match &mut cfg.kind {
                            InputKind::Video { path } | InputKind::Image { path } => {
                                ui.label(tr("Файл", "Datei"));
                                ui.horizontal(|ui| {
                                    ui.add(egui::TextEdit::singleline(path).desired_width(300.0));
                                    if ui.button(tr("Применить", "Übernehmen")).clicked() {
                                        reload = true;
                                    }
                                });
                                ui.end_row();
                            }
                            InputKind::Stream { url } => {
                                ui.label(tr("Адрес", "Adresse"));
                                ui.horizontal(|ui| {
                                    ui.add(egui::TextEdit::singleline(url).desired_width(300.0));
                                    if ui.button(tr("Применить", "Übernehmen")).clicked() {
                                        reload = true;
                                    }
                                });
                                ui.end_row();
                            }
                            InputKind::Camera { device, caps } => {
                                ui.label(tr("Устройство", "Gerät"));
                                ui.label(format!("{device}\n{}", if caps.is_empty() { tr("Авто", "Auto") } else { caps.as_str() }));
                                ui.end_row();
                            }
                            InputKind::AudioDevice { device } => {
                                ui.label(tr("Устройство", "Gerät"));
                                ui.label(device.as_str());
                                ui.end_row();
                            }
                            InputKind::Colour { color } => {
                                ui.label(tr("Цвет", "Farbe"));
                                ui.color_edit_button_srgba_unmultiplied(color);
                                ui.end_row();
                            }
                            _ => {}
                        }
                    });
                    if cfg.kind.is_video_file() {
                        ui.separator();
                        if ui.checkbox(&mut cfg.looping, tr("Повтор (Loop)", "Wiederholen (Loop)")).changed() {
                            rt.looping.store(cfg.looping, Ordering::SeqCst);
                        }
                        ui.checkbox(&mut cfg.auto_play, tr("Автозапуск при выводе в эфир", "Automatisch abspielen, wenn auf Sendung"));
                        ui.checkbox(&mut cfg.auto_pause, tr("Автопауза при уходе из эфира", "Automatisch pausieren, wenn nicht mehr auf Sendung"));
                        ui.checkbox(&mut cfg.auto_restart, tr("Начинать сначала при выводе в эфир", "Von vorn beginnen, wenn auf Sendung"));
                        if let Some((p, d)) = rt.position() {
                            ui.label(trf!("Позиция: {} / {}", "Position: {} / {}", fmt_time(p), fmt_time(d)));
                        }
                    }
                    if let Some(e) = rt.error.lock().clone() {
                        ui.separator();
                        ui.colored_label(C_REC, trf!("Ошибка: {e}", "Fehler: {e}"));
                    }
                    ui.separator();
                    if ui.button(tr("⟳ Перезапустить источник", "⟳ Quelle neu starten")).clicked() {
                        reload = true;
                    }
                }
                PropTab::Position => position_editor(ui, &mut cfg.pos),
                PropTab::Color => {
                    egui::Grid::new(("col", id)).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                        ui.label(tr("Яркость", "Helligkeit"));
                        ui.add(egui::Slider::new(&mut cfg.color.brightness, -1.0..=1.0));
                        ui.end_row();
                        ui.label(tr("Контраст", "Kontrast"));
                        ui.add(egui::Slider::new(&mut cfg.color.contrast, 0.0..=2.0));
                        ui.end_row();
                        ui.label(tr("Насыщенность", "Sättigung"));
                        ui.add(egui::Slider::new(&mut cfg.color.saturation, 0.0..=2.0));
                        ui.end_row();
                        ui.label(tr("Непрозрачность", "Deckkraft"));
                        ui.add(egui::Slider::new(&mut cfg.color.opacity, 0.0..=1.0));
                        ui.end_row();
                    });
                    if ui.button(tr("Сбросить", "Zurücksetzen")).clicked() {
                        cfg.color = Default::default();
                    }
                }
                PropTab::Chroma => {
                    ui.checkbox(&mut cfg.chroma.enabled, tr("Включить хромакей", "Chroma-Key aktivieren"));
                    egui::Grid::new(("chroma", id)).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                        ui.label(tr("Цвет ключа", "Key-Farbe"));
                        ui.color_edit_button_srgb(&mut cfg.chroma.key);
                        ui.end_row();
                        ui.label(tr("Допуск", "Toleranz"));
                        ui.add(egui::Slider::new(&mut cfg.chroma.tolerance, 0.0..=0.5));
                        ui.end_row();
                        ui.label(tr("Мягкость края", "Kantenweichheit"));
                        ui.add(egui::Slider::new(&mut cfg.chroma.softness, 0.0..=0.5));
                        ui.end_row();
                        ui.label(tr("Подавление ореола", "Farbsaum-Unterdrückung"));
                        ui.add(egui::Slider::new(&mut cfg.chroma.spill, 0.0..=1.0));
                        ui.end_row();
                    });
                    ui.horizontal(|ui| {
                        if ui.button(tr("Зелёный фон", "Grüner Hintergrund")).clicked() {
                            cfg.chroma.key = [0, 177, 64];
                        }
                        if ui.button(tr("Синий фон", "Blauer Hintergrund")).clicked() {
                            cfg.chroma.key = [0, 71, 187];
                        }
                    });
                }
                PropTab::Layers => {
                    ui.label(RichText::new(tr("Слои рисуются поверх этого входа в указанном порядке.", "Ebenen werden in dieser Reihenfolge über diesen Eingang gezeichnet.")).color(Color32::GRAY));
                    let mut remove = None;
                    for (li, layer) in cfg.layers.iter_mut().enumerate() {
                        ui.push_id(li, |ui| {
                            egui::CollapsingHeader::new(trf!("Слой {}", "Ebene {}", li + 1)).default_open(true).show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.checkbox(&mut layer.enabled, tr("Вкл.", "An"));
                                    let cur = others.iter().find(|o| o.0 == layer.input).map(|o| o.1.clone()).unwrap_or_else(|| "—".into());
                                    egui::ComboBox::from_id_salt("layer-in").selected_text(cur).show_ui(ui, |ui| {
                                        for (oid, on) in &others {
                                            ui.selectable_value(&mut layer.input, *oid, on);
                                        }
                                    });
                                    if ui.button(tr("Удалить", "Löschen")).clicked() {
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
                    if ui.add_enabled(!others.is_empty() && cfg.layers.len() < 10, egui::Button::new(tr("＋ Добавить слой", "＋ Ebene hinzufügen"))).clicked() {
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
                            ui.label(tr("Таймер:", "Countdown:"));
                            if ui.button(tr("▶ Старт", "▶ Start")).clicked() {
                                rt.countdown.lock().start();
                            }
                            if ui.button(tr("⏸ Стоп", "⏸ Stopp")).clicked() {
                                rt.countdown.lock().stop();
                            }
                            if ui.button(tr("↺ Сброс", "↺ Zurücksetzen")).clicked() {
                                rt.countdown.lock().reset();
                            }
                        });
                    }
                }
                PropTab::Slides => {
                    if let InputKind::Presentation(spec) = &mut cfg.kind {
                        slide_nav(ui, &rt);
                        ui.separator();
                        let labels = rt.slides.lock().labels.clone();
                        let cur = rt.slides.lock().index;
                        egui::ScrollArea::vertical().id_salt(("slides", id)).max_height(140.0).show(ui, |ui| {
                            for (n, l) in labels.iter().enumerate() {
                                if ui.selectable_label(n == cur, format!("{}. {l}", n + 1)).clicked() {
                                    rt.slides.lock().goto(n);
                                }
                            }
                        });
                        ui.separator();
                        present_items(ui, spec, url, Some(id), actions);
                        ui.separator();
                        present_options(ui, id, spec);
                        {
                            let mut c = rt.slides.lock();
                            c.auto_secs = spec.auto_secs;
                            c.wrap = spec.wrap;
                        }
                        if ui.button(tr("Применить список и параметры", "Liste und Optionen übernehmen")).clicked() {
                            reload = true;
                        }
                    }
                }
                PropTab::Audio => {
                    egui::Grid::new(("aud", id)).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                        ui.label(tr("Громкость", "Lautstärke"));
                        ui.add(egui::Slider::new(&mut cfg.volume, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
                        ui.end_row();
                        ui.label(tr("Баланс", "Balance"));
                        ui.add(egui::Slider::new(&mut cfg.balance, -1.0..=1.0));
                        ui.end_row();
                    });
                    ui.checkbox(&mut cfg.audio_on, tr("Звук включён (в мастер)", "Ton an (in den Master)"));
                    ui.checkbox(&mut cfg.audio_auto, tr("Звук следует за видео (только когда вход в эфире)", "Ton folgt dem Bild (nur wenn der Eingang auf Sendung ist)"));
                    ui.checkbox(&mut cfg.solo, tr("Соло в наушники", "Solo auf Kopfhörer"));
                    if !rt.has_audio.load(Ordering::SeqCst) {
                        ui.label(RichText::new(tr("У источника пока нет звука", "Die Quelle hat noch keinen Ton")).color(Color32::GRAY));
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
    egui::Window::new(tr("Параметры", "Optionen")).open(&mut open).default_width(480.0).show(ctx, |ui| {
        egui::Grid::new("settings").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
            ui.label(tr("Разрешение выхода", "Ausgabeauflösung"));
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
            ui.label(tr("Кадров в секунду", "Bilder pro Sekunde"));
            ui.add_enabled_ui(!busy, |ui| {
                egui::ComboBox::from_id_salt("fps").selected_text(format!("{}", s.settings.fps)).show_ui(ui, |ui| {
                    for f in [24, 25, 30, 50, 60] {
                        ui.selectable_value(&mut s.settings.fps, f, format!("{f}"));
                    }
                });
            });
            ui.end_row();
            ui.label(tr("Кодировщик видео", "Video-Encoder"));
            egui::ComboBox::from_id_salt("enc").selected_text(s.settings.encoder.clone()).show_ui(ui, |ui| {
                ui.selectable_value(&mut s.settings.encoder, "auto".to_string(), "auto");
                for e in &w.encoders {
                    ui.selectable_value(&mut s.settings.encoder, e.clone(), e);
                }
            });
            ui.end_row();
            ui.label(tr("Битрейт видео", "Video-Bitrate"));
            ui.add(egui::DragValue::new(&mut s.settings.video_kbps).range(300..=50000).speed(50.0).suffix(tr(" кбит/с", " kbit/s")));
            ui.end_row();
            ui.label(tr("Битрейт аудио", "Audio-Bitrate"));
            ui.add(egui::DragValue::new(&mut s.settings.audio_kbps).range(64..=320).speed(8.0).suffix(tr(" кбит/с", " kbit/s")));
            ui.end_row();
            ui.label(tr("Папка записей", "Aufnahmeordner"));
            ui.horizontal(|ui| {
                ui.label(RichText::new(&s.settings.record_dir).monospace().size(11.0));
                if ui.button(tr("Выбрать…", "Auswählen…")).clicked() {
                    actions.push(Action::PickRecordDir);
                }
            });
            ui.end_row();
            ui.label(tr("Веб-API / пульт", "Web-API / Fernsteuerung"));
            ui.horizontal(|ui| {
                ui.checkbox(&mut s.settings.api_enabled, "");
                ui.add(egui::DragValue::new(&mut s.settings.api_port).range(1024..=65535));
            });
            ui.end_row();
            if cfg!(target_os = "linux") {
                ui.label(tr("Виртуальная камера", "Virtuelle Kamera"));
                ui.text_edit_singleline(&mut s.settings.vcam_device);
                ui.end_row();
            }
            ui.label("Sprache / Язык");
            let mut lang = s.settings.language;
            egui::ComboBox::from_id_salt("lang").selected_text(lang.native_name()).show_ui(ui, |ui| {
                for l in crate::i18n::Lang::ALL {
                    ui.selectable_value(&mut lang, l, l.native_name());
                }
            });
            if lang != s.settings.language {
                crate::app::set_language(ctx, s, lang);
            }
            ui.end_row();
        });
        if busy {
            ui.colored_label(Color32::from_rgb(230, 160, 60), tr("Разрешение и FPS меняются только при остановленных записи и трансляции.", "Auflösung und FPS lassen sich nur ändern, wenn Aufnahme und Streaming gestoppt sind."));
        }
        ui.label(RichText::new(tr("Изменения веб-API вступают в силу после перезапуска программы.", "Änderungen an der Web-API werden nach einem Neustart wirksam.")).size(11.0).color(Color32::GRAY));
        if ui.button(tr("Сохранить", "Speichern")).clicked() {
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
    egui::Window::new(tr("Трансляция", "Streaming")).open(&mut open).default_width(560.0).show(ctx, |ui| {
        ui.label(RichText::new(tr("До трёх направлений одновременно. RTMP (YouTube, Twitch, VK и др.) или SRT.", "Bis zu drei Ziele gleichzeitig. RTMP (YouTube, Twitch usw.) oder SRT.")).color(Color32::GRAY));
        for i in 0..3 {
            ui.separator();
            ui.push_id(i, |ui| {
                let live = s.outputs.streams[i].clone();
                ui.horizontal(|ui| {
                    ui.checkbox(&mut s.settings.streams[i].enabled, RichText::new(trf!("Направление {}", "Ziel {}", i + 1)).strong());
                    egui::ComboBox::from_id_salt("svc").selected_text(tr("Сервис…", "Dienst…")).show_ui(ui, |ui| {
                        for (n, u) in [("YouTube", "rtmp://a.rtmp.youtube.com/live2"), ("Twitch", "rtmp://live.twitch.tv/app"), (tr("Свой сервер", "Eigener Server"), "")] {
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
                                Some(e) => ui.colored_label(C_REC, trf!("Ошибка: {e}", "Fehler: {e}")),
                                None => ui.colored_label(C_LIVE, trf!("● В эфире {}", "● Auf Sendung {}", fmt_time(o.elapsed().as_secs_f64()))),
                            };
                            if ui.button(tr("Стоп", "Stopp")).clicked() {
                                s.stop_stream(i);
                            }
                        }
                        None => {
                            if ui.button(tr("Старт", "Start")).clicked() {
                                s.start_stream(i);
                            }
                        }
                    }
                });
                egui::Grid::new("sg").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                    let d = &mut s.settings.streams[i];
                    ui.label(tr("Название", "Name"));
                    ui.text_edit_singleline(&mut d.name);
                    ui.end_row();
                    ui.label("URL");
                    ui.add(egui::TextEdit::singleline(&mut d.url).desired_width(380.0));
                    ui.end_row();
                    ui.label(tr("Ключ потока", "Stream-Schlüssel"));
                    ui.add(egui::TextEdit::singleline(&mut d.key).password(true).desired_width(380.0));
                    ui.end_row();
                });
            });
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(trf!("Качество: {}×{} {} fps, {} кбит/с, кодировщик {}", "Qualität: {}×{} {} fps, {} kbit/s, Encoder {}", s.settings.width, s.settings.height, s.settings.fps, s.settings.video_kbps, s.settings.encoder));
            if ui.button(tr("Изменить…", "Ändern…")).clicked() {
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
    egui::Window::new(tr("Запись", "Aufnahme")).open(&mut open).default_width(440.0).show(ctx, |ui| {
        egui::Grid::new("rec").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            ui.label(tr("Папка", "Ordner"));
            ui.horizontal(|ui| {
                ui.label(RichText::new(&s.settings.record_dir).monospace().size(11.0));
                if ui.button(tr("Выбрать…", "Auswählen…")).clicked() {
                    actions.push(Action::PickRecordDir);
                }
            });
            ui.end_row();
            ui.label(tr("Формат", "Format"));
            egui::ComboBox::from_id_salt("cont").selected_text(s.settings.container.ext().to_uppercase()).show_ui(ui, |ui| {
                for c in [Container::Mp4, Container::Mkv, Container::Flv, Container::Ts] {
                    ui.selectable_value(&mut s.settings.container, c, c.ext().to_uppercase());
                }
            });
            ui.end_row();
            ui.label(tr("Битрейт видео", "Video-Bitrate"));
            ui.add(egui::DragValue::new(&mut s.settings.video_kbps).range(300..=50000).speed(50.0).suffix(tr(" кбит/с", " kbit/s")));
            ui.end_row();
        });
        ui.separator();
        let rec = s.outputs.record.clone();
        match rec {
            Some(o) => {
                ui.colored_label(C_REC, trf!("● Идёт запись {}", "● Aufnahme läuft {}", fmt_time(o.elapsed().as_secs_f64())));
                if let Some(e) = o.error.lock().clone() {
                    ui.colored_label(C_REC, e);
                }
                if ui.button(tr("Остановить запись", "Aufnahme stoppen")).clicked() {
                    s.stop_record();
                }
            }
            None => {
                if ui.button(tr("Начать запись", "Aufnahme starten")).clicked() {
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
    egui::Window::new(tr("Плейлист", "Playlist")).open(&mut open).default_width(480.0).show(ctx, |ui| {
        ui.label(RichText::new(tr("Входы по очереди уходят в эфир. Длительность 0 — до конца видео.", "Die Eingänge gehen nacheinander auf Sendung. Dauer 0 — bis zum Ende des Videos.")).color(Color32::GRAY));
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
                    ui.add(egui::DragValue::new(&mut e.duration_s).range(0.0..=36000.0).speed(0.5).suffix(tr(" с", " s")));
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
            if ui.add_enabled(!names.is_empty(), egui::Button::new(tr("＋ Добавить вход предпросмотра", "＋ Vorschau-Eingang hinzufügen"))).clicked() {
                let id = s.preview.unwrap_or(names[0].0);
                s.playlist.entries.push(PlaylistEntry { input: id, duration_s: 10.0 });
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(tr("Переход", "Übergang"));
            effect_combo(ui, "pl-eff", &mut s.playlist.effect, &Effect::ALL);
            ui.add(egui::DragValue::new(&mut s.playlist.duration_ms).range(0..=5000).speed(10.0).suffix(tr(" мс", " ms")));
            ui.checkbox(&mut s.playlist.looping, tr("По кругу", "Endlos"));
        });
        ui.horizontal(|ui| {
            if s.playlist_active {
                if ui.button(tr("⏹ Стоп", "⏹ Stopp")).clicked() {
                    s.playlist_stop();
                }
                if ui.button(tr("⏭ Следующий", "⏭ Nächster")).clicked() {
                    s.playlist_next();
                }
            } else if ui.add_enabled(!s.playlist.entries.is_empty(), egui::Button::new(tr("▶ Запустить", "▶ Starten"))).clicked() {
                s.playlist_start();
            }
        });
    });
    w.playlist = open;
}

fn multicorder_window(w: &mut Windows, ctx: &egui::Context, s: &mut Studio) {
    let mut open = w.multicorder;
    egui::Window::new("MultiCorder").open(&mut open).default_width(360.0).show(ctx, |ui| {
        ui.label(RichText::new(tr("Отдельная запись каждого выбранного входа (изолированные дорожки).", "Separate Aufnahme jedes ausgewählten Eingangs (isolierte Spuren).")).color(Color32::GRAY));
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
            ui.colored_label(C_REC, trf!("● Запись {} входов {}", "● Aufnahme von {} Eingängen {}", s.outputs.multicorder.len(), fmt_time(t)));
            if ui.button(tr("Остановить", "Stoppen")).clicked() {
                s.toggle_multicorder();
            }
        } else if ui.add_enabled(!s.outputs.mc_inputs.is_empty(), egui::Button::new(tr("Начать запись", "Aufnahme starten"))).clicked() {
            s.toggle_multicorder();
        }
    });
    w.multicorder = open;
}

fn overlays_window(w: &mut Windows, ctx: &egui::Context, s: &mut Studio) {
    let mut open = w.overlays;
    egui::Window::new(tr("Оверлеи", "Overlays")).open(&mut open).show(ctx, |ui| {
        let list = [Effect::Cut, Effect::Fade, Effect::Zoom, Effect::Slide];
        for ch in 0..4 {
            ui.horizontal(|ui| {
                ui.label(trf!("Оверлей {}", "Overlay {}", ch + 1));
                effect_combo(ui, ("ov-eff", ch), &mut s.overlays[ch].cfg.effect, &list);
                ui.add(egui::DragValue::new(&mut s.overlays[ch].cfg.duration_ms).range(0..=5000).speed(10.0).suffix(tr(" мс", " ms")));
            });
        }
    });
    w.overlays = open;
}

fn help_windows(w: &mut Windows, ctx: &egui::Context, s: &mut Studio) {
    egui::Window::new(tr("Горячие клавиши", "Tastenkürzel")).open(&mut w.shortcuts).show(ctx, |ui| {
        egui::Grid::new("keys").num_columns(2).striped(true).show(ui, |ui| {
            for (k, d) in [
                ("1 … 9", tr("Вход в предпросмотр", "Eingang in die Vorschau")),
                ("Shift + 1 … 9", tr("Cut входа сразу в выход", "Eingang direkt ins Programm schneiden")),
                ("Ctrl + 1 … 9", tr("Quick Play входа", "Quick Play des Eingangs")),
                (tr("Пробел", "Leertaste"), tr("Cut (предпросмотр → выход)", "Cut (Vorschau → Programm)")),
                ("→ / PageDown", tr("Следующий слайд презентации", "Nächste Folie der Präsentation")),
                ("← / PageUp", tr("Предыдущий слайд презентации", "Vorherige Folie der Präsentation")),
                ("↑ / ↓", tr("Прокрутка страницы или сайта", "Seite oder Webseite scrollen")),
                ("Enter", tr("Переход 1", "Übergang 1")),
                ("F1 … F4", tr("Оверлей 1…4 с входом предпросмотра", "Overlay 1…4 mit dem Vorschau-Eingang")),
                ("B", tr("Затемнение в чёрный (FTB)", "Abblende auf Schwarz (FTB)")),
                ("P", tr("Снимок кадра", "Standbild speichern")),
                ("Ctrl + R", tr("Запись вкл./выкл.", "Aufnahme an/aus")),
                ("Ctrl + S / O / N", tr("Сохранить / открыть / новый проект", "Projekt speichern / öffnen / neu")),
                (tr("Двойной щелчок по карточке", "Doppelklick auf eine Karte"), "Quick Play"),
                (tr("Двойной щелчок по выходу", "Doppelklick auf das Programm"), tr("Внешний выход", "Externer Ausgang")),
                (tr("F11 во внешнем окне", "F11 im externen Fenster"), tr("Полный экран", "Vollbild")),
            ] {
                ui.label(RichText::new(k).strong());
                ui.label(d);
                ui.end_row();
            }
        });
    });
    egui::Window::new(tr("О программе", "Über FerroMix")).open(&mut w.about).show(ctx, |ui| {
        ui.heading(concat!("FerroMix ", env!("CARGO_PKG_VERSION")));
        ui.label(tr("Студия видеомикширования и трансляций на Rust.", "Studio für Videomischung und Streaming, geschrieben in Rust."));
        ui.label(tr("GStreamer — захват, декодирование, кодирование; egui — интерфейс; композитинг кадров — собственный, на CPU (rayon).", "GStreamer — Aufnahme, Dekodierung, Kodierung; egui — Oberfläche; Bildkomposition — eigene Implementierung auf der CPU (rayon)."));
        ui.label(trf!("Кодировщики H.264: {}", "H.264-Encoder: {}", if w.encoders.is_empty() { tr("не найдены", "nicht gefunden").into() } else { w.encoders.join(", ") }));
        ui.label(trf!("Веб-пульт: {}", "Web-Controller: {}", s.api_url.clone().unwrap_or_else(|| tr("выключен", "ausgeschaltet").into())));
    });
    let mut log_open = w.log;
    egui::Window::new(tr("Журнал событий", "Ereignisprotokoll")).open(&mut log_open).default_size([560.0, 320.0]).show(ctx, |ui| {
        ui.horizontal(|ui| {
            if ui.button(tr("Очистить", "Leeren")).clicked() {
                s.log.clear();
            }
            if ui.button(tr("Копировать", "Kopieren")).clicked() {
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
        egui::Window::new(tr("Переименовать вход", "Eingang umbenennen")).collapsible(false).resizable(false).show(ctx, |ui| {
            let r = ui.text_edit_singleline(&mut name);
            r.request_focus();
            ui.horizontal(|ui| {
                if ui.button("OK").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    if let Some(i) = s.find_mut(id) {
                        i.cfg.name = name.clone();
                    }
                    keep = false;
                }
                if ui.button(tr("Отмена", "Abbrechen")).clicked() {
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
        egui::Window::new(tr("Удалить вход?", "Eingang löschen?")).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(trf!("Удалить «{name}»?", "„{name}“ löschen?"));
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(tr("Удалить", "Löschen")).fill(C_REC)).clicked() {
                    s.remove_input(id);
                    keep = false;
                }
                if ui.button(tr("Отмена", "Abbrechen")).clicked() {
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
        props_window(ctx, s, *id, tab, &mut open, &mut w.pres_url, actions);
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
