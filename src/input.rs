use crate::i18n::tr;
use crate::compositor::Frame;
use gst::prelude::*;
use gstreamer as gst;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Debug, Default)]
pub enum HAlign {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Debug, Default)]
pub enum VPos {
    Top,
    Center,
    #[default]
    LowerThird,
    Bottom,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct TitleSpec {
    pub text: String,
    pub font_size: f32,
    pub bold: bool,
    pub color: [u8; 4],
    pub outline: f32,
    pub outline_color: [u8; 4],
    pub shadow: bool,
    pub bg_enabled: bool,
    pub bg_color: [u8; 4],
    pub align: HAlign,
    pub vpos: VPos,
    pub ticker: bool,
    pub ticker_speed: f32,
    pub countdown_secs: u32,
}

impl Default for TitleSpec {
    fn default() -> Self {
        Self {
            text: tr("Заголовок", "Überschrift", "Headline").into(),
            font_size: 64.0,
            bold: true,
            color: [255, 255, 255, 255],
            outline: 0.0,
            outline_color: [0, 0, 0, 255],
            shadow: true,
            bg_enabled: true,
            bg_color: [20, 60, 140, 220],
            align: HAlign::Left,
            vpos: VPos::LowerThird,
            ticker: false,
            ticker_speed: 180.0,
            countdown_secs: 300,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct PresentSpec {
    pub items: Vec<String>,
    pub auto_secs: f32,
    pub wrap: bool,
    pub fit_width: bool,
    pub web_screens: u32,
    pub web_refresh: u32,
}

impl Default for PresentSpec {
    fn default() -> Self {
        Self { items: Vec::new(), auto_secs: 0.0, wrap: false, fit_width: false, web_screens: 3, web_refresh: 0 }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub enum InputKind {
    Video { path: String },
    Image { path: String },
    Camera { device: String, caps: String },
    AudioDevice { device: String },
    Screen { monitor: u32 },
    Colour { color: [u8; 4] },
    Title(TitleSpec),
    TestPattern { pattern: String, tone: bool },
    Stream { url: String },
    MultiView,
    Presentation(PresentSpec),
}

impl InputKind {
    pub fn label(&self) -> &'static str {
        match self {
            InputKind::Video { .. } => tr("Видео", "Video", "Video"),
            InputKind::Image { .. } => tr("Изображение", "Bild", "Image"),
            InputKind::Camera { .. } => tr("Камера", "Kamera", "Camera"),
            InputKind::AudioDevice { .. } => tr("Аудио", "Audio", "Audio"),
            InputKind::Screen { .. } => tr("Экран", "Bildschirm", "Screen"),
            InputKind::Colour { .. } => tr("Цвет", "Farbe", "Colour"),
            InputKind::Title(_) => tr("Титр", "Titel", "Title"),
            InputKind::TestPattern { .. } => tr("Тест", "Test", "Test"),
            InputKind::Stream { .. } => tr("Поток", "Stream", "Stream"),
            InputKind::MultiView => tr("Мультивью", "Multiview", "Multiview"),
            InputKind::Presentation(_) => tr("Презентация", "Präsentation", "Presentation"),
        }
    }

    pub fn api_type(&self) -> &'static str {
        match self {
            InputKind::Video { .. } => "Video",
            InputKind::Image { .. } => "Image",
            InputKind::Camera { .. } => "Capture",
            InputKind::AudioDevice { .. } => "Audio",
            InputKind::Screen { .. } => "Desktop",
            InputKind::Colour { .. } => "Colour",
            InputKind::Title(_) => "GT",
            InputKind::TestPattern { .. } => "Test",
            InputKind::Stream { .. } => "Stream",
            InputKind::MultiView => "Virtual",
            InputKind::Presentation(_) => "Presentation",
        }
    }

    pub fn is_video_file(&self) -> bool {
        matches!(self, InputKind::Video { .. })
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Position {
    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    pub crop: [f32; 4],
    pub stretch: bool,
}

impl Default for Position {
    fn default() -> Self {
        Self { zoom: 1.0, pan_x: 0.0, pan_y: 0.0, crop: [0.0; 4], stretch: false }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct ColorFx {
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub opacity: f32,
}

impl Default for ColorFx {
    fn default() -> Self {
        Self { brightness: 0.0, contrast: 1.0, saturation: 1.0, opacity: 1.0 }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct ChromaKey {
    pub enabled: bool,
    pub key: [u8; 3],
    pub tolerance: f32,
    pub softness: f32,
    pub spill: f32,
}

impl Default for ChromaKey {
    fn default() -> Self {
        Self { enabled: false, key: [0, 177, 64], tolerance: 0.12, softness: 0.08, spill: 0.6 }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Layer {
    pub input: u32,
    pub pos: Position,
    pub enabled: bool,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct InputConfig {
    pub id: u32,
    pub name: String,
    pub kind: InputKind,
    pub pos: Position,
    pub color: ColorFx,
    pub chroma: ChromaKey,
    pub layers: Vec<Layer>,
    pub volume: f32,
    pub balance: f32,
    pub audio_on: bool,
    pub audio_auto: bool,
    pub solo: bool,
    pub looping: bool,
    pub auto_play: bool,
    pub auto_pause: bool,
    pub auto_restart: bool,
}

impl Default for InputConfig {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            kind: InputKind::Colour { color: [0, 0, 0, 255] },
            pos: Position::default(),
            color: ColorFx::default(),
            chroma: ChromaKey::default(),
            layers: Vec::new(),
            volume: 1.0,
            balance: 0.0,
            audio_on: true,
            audio_auto: false,
            solo: false,
            looping: false,
            auto_play: true,
            auto_pause: true,
            auto_restart: false,
        }
    }
}

impl InputConfig {
    pub fn gain(&self) -> f32 {
        self.volume * self.volume
    }
}

pub struct AudioRing {
    pub buf: VecDeque<f32>,
    pub primed: bool,
}

#[derive(Default)]
pub struct Countdown {
    pub running: bool,
    pub started: Option<Instant>,
    pub elapsed: Duration,
}

impl Countdown {
    pub fn total_elapsed(&self) -> Duration {
        let run = match (self.running, self.started) {
            (true, Some(s)) => s.elapsed(),
            _ => Duration::ZERO,
        };
        self.elapsed + run
    }

    pub fn start(&mut self) {
        if !self.running {
            self.running = true;
            self.started = Some(Instant::now());
        }
    }

    pub fn stop(&mut self) {
        if self.running {
            self.elapsed = self.total_elapsed();
            self.running = false;
            self.started = None;
        }
    }

    pub fn reset(&mut self) {
        self.running = false;
        self.started = None;
        self.elapsed = Duration::ZERO;
    }
}

pub const AUDIO_RATE: usize = 48_000;
const RING_MAX: usize = AUDIO_RATE * 2 / 2;

pub struct InputRuntime {
    pub frame: Mutex<Option<Frame>>,
    pub audio: Mutex<AudioRing>,
    pub has_audio: AtomicBool,
    pub levels: Mutex<[f32; 2]>,
    pub pipeline: Mutex<Option<gst::Pipeline>>,
    pub error: Mutex<Option<String>>,
    pub eos: AtomicBool,
    pub looping: AtomicBool,
    pub closed: AtomicBool,
    pub playing: AtomicBool,
    pub countdown: Mutex<Countdown>,
    pub slides: Mutex<SlideCtl>,
}

pub struct SlideCtl {
    pub index: usize,
    pub count: usize,
    pub scroll: f32,
    pub scroll_step: f32,
    pub can_scroll: bool,
    pub labels: Vec<String>,
    pub status: String,
    pub auto_secs: f32,
    pub wrap: bool,
    pub since: Instant,
}

impl Default for SlideCtl {
    fn default() -> Self {
        Self {
            index: 0,
            count: 0,
            scroll: 0.0,
            scroll_step: 0.25,
            can_scroll: false,
            labels: Vec::new(),
            status: String::new(),
            auto_secs: 0.0,
            wrap: false,
            since: Instant::now(),
        }
    }
}

impl SlideCtl {
    pub fn goto(&mut self, i: usize) {
        if self.count == 0 {
            return;
        }
        let i = i.min(self.count - 1);
        if i != self.index {
            self.scroll = 0.0;
        }
        self.index = i;
        self.since = Instant::now();
    }

    pub fn next(&mut self) {
        if self.count == 0 {
            return;
        }
        if self.index + 1 < self.count {
            self.goto(self.index + 1);
        } else if self.wrap {
            self.goto(0);
        }
    }

    pub fn prev(&mut self) {
        if self.count == 0 {
            return;
        }
        if self.index > 0 {
            self.goto(self.index - 1);
        } else if self.wrap {
            self.goto(self.count - 1);
        }
    }

    pub fn last(&mut self) {
        if self.count > 0 {
            self.goto(self.count - 1);
        }
    }

    pub fn scroll_by(&mut self, dir: f32) {
        self.scroll = (self.scroll + dir * self.scroll_step).clamp(0.0, 1.0);
        self.since = Instant::now();
    }

    pub fn label(&self) -> String {
        self.labels.get(self.index).cloned().unwrap_or_default()
    }
}

impl InputRuntime {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            frame: Mutex::new(None),
            audio: Mutex::new(AudioRing { buf: VecDeque::new(), primed: false }),
            has_audio: AtomicBool::new(false),
            levels: Mutex::new([0.0; 2]),
            pipeline: Mutex::new(None),
            error: Mutex::new(None),
            eos: AtomicBool::new(false),
            looping: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            playing: AtomicBool::new(false),
            countdown: Mutex::new(Countdown::default()),
            slides: Mutex::new(SlideCtl::default()),
        })
    }

    pub fn push_audio(&self, s: &[f32]) {
        let mut r = self.audio.lock();
        r.buf.extend(s.iter().copied());
        if r.buf.len() > RING_MAX {
            let extra = r.buf.len() - RING_MAX;
            r.buf.drain(..extra);
        }
    }

    pub fn play(&self) {
        if let Some(p) = &*self.pipeline.lock() {
            if self.eos.swap(false, Ordering::SeqCst) {
                let _ = p.seek_simple(gst::SeekFlags::FLUSH | gst::SeekFlags::KEY_UNIT, gst::ClockTime::ZERO);
            }
            let _ = p.set_state(gst::State::Playing);
            self.playing.store(true, Ordering::SeqCst);
        }
    }

    pub fn pause(&self) {
        if let Some(p) = &*self.pipeline.lock() {
            let _ = p.set_state(gst::State::Paused);
            self.playing.store(false, Ordering::SeqCst);
        }
    }

    pub fn seek_secs(&self, secs: f64) {
        if let Some(p) = &*self.pipeline.lock() {
            let t = gst::ClockTime::from_nseconds((secs.max(0.0) * 1e9) as u64);
            let _ = p.seek_simple(gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE, t);
            self.eos.store(false, Ordering::SeqCst);
        }
    }

    pub fn restart(&self) {
        self.seek_secs(0.0);
    }

    pub fn position(&self) -> Option<(f64, f64)> {
        let g = self.pipeline.lock();
        let p = g.as_ref()?;
        let pos = p.query_position::<gst::ClockTime>()?;
        let dur = p.query_duration::<gst::ClockTime>()?;
        Some((pos.nseconds() as f64 / 1e9, dur.nseconds() as f64 / 1e9))
    }

    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        if let Some(p) = self.pipeline.lock().take() {
            let _ = p.set_state(gst::State::Null);
        }
    }

    pub fn take_levels(&self) -> [f32; 2] {
        std::mem::take(&mut *self.levels.lock())
    }
}
