use crate::i18n::tr;
use crate::input::*;
use crate::media;
use crate::output::{OutKind, OutSource, Output};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

pub type Shared = Arc<Mutex<Studio>>;

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub enum Effect {
    Cut,
    Fade,
    Merge,
    Wipe,
    Slide,
    Fly,
    CrossZoom,
    Cube,
    Zoom,
    Dip,
}

impl Effect {
    pub const ALL: [Effect; 10] = [
        Effect::Cut,
        Effect::Fade,
        Effect::Merge,
        Effect::Wipe,
        Effect::Slide,
        Effect::Fly,
        Effect::CrossZoom,
        Effect::Cube,
        Effect::Zoom,
        Effect::Dip,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Effect::Cut => "Cut",
            Effect::Fade => "Fade",
            Effect::Merge => "Merge",
            Effect::Wipe => "Wipe",
            Effect::Slide => "Slide",
            Effect::Fly => "Fly",
            Effect::CrossZoom => "Cross Zoom",
            Effect::Cube => "Cube",
            Effect::Zoom => "Zoom",
            Effect::Dip => "Dip",
        }
    }

    pub fn from_name(s: &str) -> Option<Effect> {
        let k = s.to_lowercase().replace([' ', '_'], "");
        Effect::ALL.into_iter().find(|e| e.name().to_lowercase().replace(' ', "") == k)
    }
}

pub const MEDIA_EXTS: [&str; 29] = [
    "mp4", "mkv", "mov", "avi", "webm", "flv", "ts", "m4v", "wmv", "mpg", "mpeg", "mts", "m2ts", "3gp", "mxf", "ogv", "vob",
    "mp3", "wav", "flac", "ogg", "m4a", "aac", "opus", "wma", "aif", "aiff", "ac3", "mka",
];
pub const PICTURE_EXTS: [&str; 6] = ["png", "jpg", "jpeg", "bmp", "gif", "webp"];

pub fn kind_for_path(p: &std::path::Path) -> Option<InputKind> {
    let ext = p.extension()?.to_string_lossy().to_lowercase();
    let path = p.to_string_lossy().to_string();
    if MEDIA_EXTS.contains(&ext.as_str()) {
        Some(InputKind::Video { path })
    } else if PICTURE_EXTS.contains(&ext.as_str()) {
        Some(InputKind::Image { path })
    } else if ext != "txt" && crate::present::DOC_EXTS.contains(&ext.as_str()) {
        Some(InputKind::Presentation(PresentSpec { items: vec![path], ..Default::default() }))
    } else {
        None
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct TransitionSlot {
    pub effect: Effect,
    pub duration_ms: u32,
}

pub struct ActiveTransition {
    pub effect: Effect,
    pub from: Option<u32>,
    pub to: u32,
    pub start: Instant,
    pub duration: Duration,
    pub manual: Option<f32>,
}

impl ActiveTransition {
    pub fn progress(&self, now: Instant) -> f32 {
        if let Some(m) = self.manual {
            return m.clamp(0.0, 1.0);
        }
        if self.duration.is_zero() {
            return 1.0;
        }
        (now.saturating_duration_since(self.start).as_secs_f32() / self.duration.as_secs_f32()).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OvState {
    Off,
    In,
    On,
    Out,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct OverlayCfg {
    pub effect: Effect,
    pub duration_ms: u32,
}

pub struct Overlay {
    pub cfg: OverlayCfg,
    pub input: Option<u32>,
    pub state: OvState,
    pub since: Instant,
}

impl Overlay {
    pub fn t(&self, now: Instant) -> f32 {
        if self.cfg.duration_ms == 0 || self.cfg.effect == Effect::Cut {
            return 1.0;
        }
        (now.saturating_duration_since(self.since).as_secs_f32() * 1000.0 / self.cfg.duration_ms as f32).clamp(0.0, 1.0)
    }

    pub fn amount(&self, now: Instant) -> f32 {
        match self.state {
            OvState::Off => 0.0,
            OvState::In => self.t(now),
            OvState::On => 1.0,
            OvState::Out => 1.0 - self.t(now),
        }
    }

    pub fn shows(&self, id: u32) -> bool {
        self.input == Some(id) && matches!(self.state, OvState::In | OvState::On)
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct MasterAudio {
    pub volume: f32,
    pub muted: bool,
    pub phones: bool,
    pub phones_volume: f32,
}

impl Default for MasterAudio {
    fn default() -> Self {
        Self { volume: 1.0, muted: false, phones: false, phones_volume: 0.8 }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, Default)]
pub struct PlaylistEntry {
    pub input: u32,
    pub duration_s: f32,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct PlaylistCfg {
    pub entries: Vec<PlaylistEntry>,
    pub effect: Effect,
    pub duration_ms: u32,
    pub looping: bool,
}

impl Default for PlaylistCfg {
    fn default() -> Self {
        Self { entries: Vec::new(), effect: Effect::Fade, duration_ms: 800, looping: true }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub enum Container {
    Mp4,
    Mkv,
    Flv,
    Ts,
}

impl Container {
    pub fn ext(self) -> &'static str {
        match self {
            Container::Mp4 => "mp4",
            Container::Mkv => "mkv",
            Container::Flv => "flv",
            Container::Ts => "ts",
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, Default)]
pub struct StreamDest {
    pub enabled: bool,
    pub name: String,
    pub url: String,
    pub key: String,
}

impl StreamDest {
    pub fn full_url(&self) -> String {
        if self.key.trim().is_empty() || self.url.starts_with("srt://") {
            self.url.trim().to_string()
        } else {
            format!("{}/{}", self.url.trim().trim_end_matches('/'), self.key.trim())
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Settings {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub encoder: String,
    pub video_kbps: u32,
    pub audio_kbps: u32,
    pub record_dir: String,
    pub container: Container,
    pub streams: Vec<StreamDest>,
    pub api_enabled: bool,
    pub api_port: u16,
    pub vcam_device: String,
    pub last_preset: Option<String>,
    pub language: crate::i18n::Lang,
    pub remote_pin: String,
    pub remote_pin_enabled: bool,
    pub check_updates: bool,
    pub renderer: String,
}

pub fn default_record_dir() -> String {
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_else(|_| ".".into());
    let p = PathBuf::from(&home).join("Videos");
    if p.is_dir() { p.to_string_lossy().into() } else { home }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 720,
            fps: 30,
            encoder: "auto".into(),
            video_kbps: 4500,
            audio_kbps: 160,
            record_dir: default_record_dir(),
            container: Container::Mp4,
            streams: (0..3).map(|_| StreamDest::default()).collect(),
            api_enabled: true,
            api_port: 8088,
            vcam_device: "/dev/video10".into(),
            last_preset: None,
            language: crate::i18n::Lang::default(),
            remote_pin: crate::api::new_pin(),
            remote_pin_enabled: true,
            check_updates: true,
            renderer: "auto".into(),
        }
    }
}

#[derive(Default)]
pub struct Outputs {
    pub record: Option<Arc<Output>>,
    pub streams: Vec<Option<Arc<Output>>>,
    pub vcam: Option<Arc<Output>>,
    pub multicorder: Vec<Arc<Output>>,
    pub mc_inputs: Vec<u32>,
}

impl Outputs {
    pub fn all(&self) -> Vec<Arc<Output>> {
        let mut v: Vec<Arc<Output>> = Vec::new();
        v.extend(self.record.iter().cloned());
        v.extend(self.streams.iter().flatten().cloned());
        v.extend(self.vcam.iter().cloned());
        v.extend(self.multicorder.iter().cloned());
        v
    }

    pub fn streaming(&self) -> bool {
        self.streams.iter().any(|s| s.is_some())
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Preset {
    pub settings: Option<Settings>,
    pub inputs: Vec<InputConfig>,
    pub transitions: Vec<TransitionSlot>,
    pub overlays: Vec<OverlayCfg>,
    pub master: MasterAudio,
    pub playlist: PlaylistCfg,
    pub program: Option<u32>,
    pub preview: Option<u32>,
}

pub struct Input {
    pub cfg: InputConfig,
    pub rt: Arc<InputRuntime>,
}

pub struct Studio {
    pub settings: Settings,
    pub inputs: Vec<Input>,
    pub next_id: u32,
    pub preview: Option<u32>,
    pub program: Option<u32>,
    pub transitions: [TransitionSlot; 4],
    pub active: Option<ActiveTransition>,
    pub tbar: f32,
    pub overlays: [Overlay; 4],
    pub ftb_on: bool,
    pub ftb_since: Instant,
    pub master: MasterAudio,
    pub playlist: PlaylistCfg,
    pub playlist_active: bool,
    pub playlist_index: usize,
    pub playlist_since: Instant,
    pub outputs: Outputs,
    pub preset_path: Option<PathBuf>,
    pub log: Vec<(String, String)>,
    pub snapshot_request: bool,
    pub api_url: Option<String>,
    pub api_port_actual: Option<u16>,
    pub input_errors: Vec<String>,
}

fn default_transitions() -> [TransitionSlot; 4] {
    [
        TransitionSlot { effect: Effect::Fade, duration_ms: 500 },
        TransitionSlot { effect: Effect::Merge, duration_ms: 1000 },
        TransitionSlot { effect: Effect::Wipe, duration_ms: 800 },
        TransitionSlot { effect: Effect::Cube, duration_ms: 1000 },
    ]
}

fn default_overlay() -> Overlay {
    Overlay {
        cfg: OverlayCfg { effect: Effect::Fade, duration_ms: 400 },
        input: None,
        state: OvState::Off,
        since: Instant::now(),
    }
}

impl Studio {
    pub fn new(settings: Settings) -> Self {
        let mut s = settings;
        while s.streams.len() < 3 {
            s.streams.push(StreamDest::default());
        }
        Self {
            settings: s,
            inputs: Vec::new(),
            next_id: 1,
            preview: None,
            program: None,
            transitions: default_transitions(),
            active: None,
            tbar: 0.0,
            overlays: [default_overlay(), default_overlay(), default_overlay(), default_overlay()],
            ftb_on: false,
            ftb_since: Instant::now() - Duration::from_secs(10),
            master: MasterAudio::default(),
            playlist: PlaylistCfg::default(),
            playlist_active: false,
            playlist_index: 0,
            playlist_since: Instant::now(),
            outputs: Outputs { streams: vec![None, None, None], ..Default::default() },
            preset_path: None,
            log: Vec::new(),
            snapshot_request: false,
            api_url: None,
            api_port_actual: None,
            input_errors: Vec::new(),
        }
    }

    pub fn log(&mut self, msg: impl Into<String>) {
        let m = msg.into();
        eprintln!("[ferromix] {m}");
        crate::crashlog::write(&m);
        self.log.push((chrono::Local::now().format("%H:%M:%S").to_string(), m));
        if self.log.len() > 500 {
            self.log.remove(0);
        }
    }

    pub fn find(&self, id: u32) -> Option<&Input> {
        self.inputs.iter().find(|i| i.cfg.id == id)
    }

    pub fn find_mut(&mut self, id: u32) -> Option<&mut Input> {
        self.inputs.iter_mut().find(|i| i.cfg.id == id)
    }

    pub fn number_of(&self, id: u32) -> Option<usize> {
        self.inputs.iter().position(|i| i.cfg.id == id).map(|p| p + 1)
    }

    pub fn name_of(&self, id: Option<u32>) -> String {
        id.and_then(|i| self.find(i)).map(|i| i.cfg.name.clone()).unwrap_or_else(|| "—".into())
    }

    pub fn resolve(&self, key: &str) -> Option<u32> {
        let key = key.trim();
        if let Ok(n) = key.parse::<usize>() {
            return self.inputs.get(n.checked_sub(1)?).map(|i| i.cfg.id);
        }
        if let Some(rest) = key.strip_prefix("id:") {
            let id: u32 = rest.parse().ok()?;
            return self.find(id).map(|i| i.cfg.id);
        }
        self.inputs
            .iter()
            .find(|i| i.cfg.name.eq_ignore_ascii_case(key) || i.cfg.name == key)
            .map(|i| i.cfg.id)
    }

    pub fn default_name(kind: &InputKind) -> String {
        let file = |p: &str| {
            std::path::Path::new(p)
                .file_name()
                .map(|f| f.to_string_lossy().to_string())
                .unwrap_or_else(|| p.to_string())
        };
        match kind {
            InputKind::Video { path } | InputKind::Image { path } => file(path),
            InputKind::Camera { device, .. } | InputKind::AudioDevice { device } => device.clone(),
            InputKind::Screen { .. } => tr("Захват экрана", "Screen capture").into(),
            InputKind::Colour { .. } => tr("Цвет", "Colour").into(),
            InputKind::Title(t) if t.ticker => tr("Бегущая строка", "Ticker").into(),
            InputKind::Title(t) if t.text.contains("{time}") || t.text.contains("{hm}") => tr("Часы", "Clock").into(),
            InputKind::Title(t) if t.text.contains("{countdown}") => tr("Таймер", "Countdown").into(),
            InputKind::Title(_) => tr("Титр", "Title").into(),
            InputKind::TestPattern { .. } => tr("Тестовый сигнал", "Test signal").into(),
            InputKind::Stream { url } => url.clone(),
            InputKind::MultiView => tr("Мультивью", "Multiview").into(),
            InputKind::Presentation(p) => match p.items.first() {
                Some(first) if first.contains("://") => first.split("://").nth(1).unwrap_or(first).split('/').next().unwrap_or(first).to_string(),
                Some(first) => file(first),
                None => tr("Презентация", "Presentation").into(),
            },
        }
    }

    pub fn add_input(&mut self, kind: InputKind, name: Option<String>) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        let mut cfg = InputConfig {
            id,
            name: name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| Self::default_name(&kind)),
            ..Default::default()
        };
        if matches!(kind, InputKind::Video { .. } | InputKind::Stream { .. }) {
            cfg.audio_auto = true;
        }
        cfg.kind = kind;
        self.spawn_input(cfg);
        if self.preview.is_none() {
            self.preview = Some(id);
        }
        id
    }

    pub fn add_paths(&mut self, paths: &[PathBuf]) -> usize {
        let mut files: Vec<PathBuf> = Vec::new();
        for p in paths {
            if p.is_dir() {
                let mut inner: Vec<PathBuf> = std::fs::read_dir(p)
                    .map(|r| r.flatten().map(|e| e.path()).filter(|f| f.is_file()).collect())
                    .unwrap_or_default();
                inner.sort_by_key(|f| f.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default());
                files.extend(inner.into_iter().filter(|f| kind_for_path(f).is_some()));
            } else {
                files.push(p.clone());
            }
        }
        let mut added = 0;
        let mut skipped = Vec::new();
        for f in files {
            match kind_for_path(&f) {
                Some(kind) => {
                    self.add_input(kind, None);
                    added += 1;
                }
                None => skipped.push(f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| f.display().to_string())),
            }
        }
        if !skipped.is_empty() {
            self.log(trf!(
                "Не поддерживается, пропущено: {}",
                "Not supported, skipped: {}",
                skipped.join(", ")
            ));
        }
        added
    }

    pub fn spawn_input(&mut self, cfg: InputConfig) {
        let rt = InputRuntime::new();
        if let Err(e) = media::start_input(&cfg, &rt, self.settings.width, self.settings.height, self.settings.fps) {
            let msg = format!("{}: {e:#}", cfg.name);
            *rt.error.lock() = Some(format!("{e:#}"));
            self.log(msg);
        } else {
            self.log(trf!("Добавлен вход «{}»", "Input “{}” added", cfg.name));
        }
        self.next_id = self.next_id.max(cfg.id + 1);
        self.inputs.push(Input { cfg, rt });
    }

    pub fn duplicate(&mut self, id: u32) {
        if let Some(i) = self.find(id) {
            let mut cfg = i.cfg.clone();
            cfg.id = self.next_id;
            cfg.name = trf!("{} (копия)", "{} (copy)", cfg.name);
            self.next_id += 1;
            self.spawn_input(cfg);
        }
    }

    pub fn reload_input(&mut self, id: u32) {
        let Some(pos) = self.inputs.iter().position(|i| i.cfg.id == id) else { return };
        let cfg = self.inputs[pos].cfg.clone();
        let keep = self.inputs[pos].rt.slides.lock().index;
        self.inputs[pos].rt.close();
        let rt = InputRuntime::new();
        rt.slides.lock().index = keep;
        if let Err(e) = media::start_input(&cfg, &rt, self.settings.width, self.settings.height, self.settings.fps) {
            *rt.error.lock() = Some(format!("{e:#}"));
            self.log(format!("{}: {e:#}", cfg.name));
        }
        self.inputs[pos].rt = rt;
    }

    pub fn remove_input(&mut self, id: u32) {
        let Some(pos) = self.inputs.iter().position(|i| i.cfg.id == id) else { return };
        let inp = self.inputs.remove(pos);
        inp.rt.close();
        if self.preview == Some(id) {
            self.preview = None;
        }
        if self.program == Some(id) {
            self.program = None;
        }
        if self.active.as_ref().is_some_and(|t| t.to == id || t.from == Some(id)) {
            self.active = None;
            self.tbar = 0.0;
        }
        for o in self.overlays.iter_mut() {
            if o.input == Some(id) {
                o.input = None;
                o.state = OvState::Off;
            }
        }
        for i in self.inputs.iter_mut() {
            i.cfg.layers.retain(|l| l.input != id);
        }
        self.playlist.entries.retain(|e| e.input != id);
        self.outputs.mc_inputs.retain(|x| *x != id);
        self.log(trf!("Удалён вход «{}»", "Input “{}” removed", inp.cfg.name));
    }

    pub fn move_input(&mut self, id: u32, delta: i32) {
        let Some(pos) = self.inputs.iter().position(|i| i.cfg.id == id) else { return };
        let np = (pos as i32 + delta).clamp(0, self.inputs.len() as i32 - 1) as usize;
        let it = self.inputs.remove(pos);
        self.inputs.insert(np, it);
    }

    pub fn clear(&mut self) {
        self.playlist_active = false;
        for i in self.inputs.drain(..) {
            i.rt.close();
        }
        self.preview = None;
        self.program = None;
        self.active = None;
        self.tbar = 0.0;
        for o in self.overlays.iter_mut() {
            o.input = None;
            o.state = OvState::Off;
        }
        self.next_id = 1;
        self.outputs.mc_inputs.clear();
    }

    fn is_used(&self, id: u32) -> bool {
        self.program == Some(id)
            || self.active.as_ref().is_some_and(|t| t.to == id || t.from == Some(id))
            || self.overlays.iter().any(|o| o.input == Some(id) && o.state != OvState::Off)
    }

    fn on_enter(&mut self, id: u32) {
        if let Some(i) = self.find(id)
            && i.cfg.kind.is_video_file() && i.cfg.auto_play {
                if i.cfg.auto_restart && !self.is_used(id) {
                    i.rt.restart();
                }
                i.rt.play();
            }
    }

    fn maybe_pause(&mut self, id: u32) {
        if self.is_used(id) {
            return;
        }
        if let Some(i) = self.find(id)
            && i.cfg.kind.is_video_file() && i.cfg.auto_pause {
                i.rt.pause();
            }
    }

    pub fn slide_target(&self) -> Option<u32> {
        let is_pres = |id: &u32| self.find(*id).is_some_and(|i| matches!(i.cfg.kind, InputKind::Presentation(_)));
        self.program.filter(is_pres).or(self.preview.filter(is_pres))
    }

    pub fn set_preview(&mut self, id: u32) {
        if self.find(id).is_some() {
            self.preview = Some(id);
        }
    }

    pub fn preview_step(&mut self, d: i32) {
        if self.inputs.is_empty() {
            return;
        }
        let cur = self.preview.and_then(|p| self.number_of(p)).unwrap_or(1) as i32 - 1;
        let n = self.inputs.len() as i32;
        let next = ((cur + d) % n + n) % n;
        self.preview = Some(self.inputs[next as usize].cfg.id);
    }

    pub fn cut_to(&mut self, id: u32) {
        if self.find(id).is_none() {
            return;
        }
        if let Some(t) = self.active.take() {
            self.program = Some(t.to);
        }
        self.tbar = 0.0;
        let from = self.program;
        self.program = Some(id);
        self.on_enter(id);
        if self.preview == Some(id) || self.preview.is_none() {
            self.preview = from.or(self.preview);
        }
        if let Some(f) = from
            && f != id {
                self.maybe_pause(f);
            }
    }

    pub fn cut(&mut self) {
        if let Some(p) = self.preview {
            self.cut_to(p);
        }
    }

    pub fn transition(&mut self, effect: Effect, ms: u32) {
        let Some(to) = self.preview else { return };
        if self.active.is_some() {
            return;
        }
        if effect == Effect::Cut || ms == 0 {
            self.cut_to(to);
            return;
        }
        self.on_enter(to);
        self.active = Some(ActiveTransition {
            effect,
            from: self.program,
            to,
            start: Instant::now(),
            duration: Duration::from_millis(ms as u64),
            manual: None,
        });
    }

    pub fn transition_slot(&mut self, i: usize) {
        if let Some(s) = self.transitions.get(i).cloned() {
            self.transition(s.effect, s.duration_ms);
        }
    }

    pub fn transition_to(&mut self, id: u32, effect: Effect, ms: u32) {
        if self.find(id).is_none() {
            return;
        }
        self.preview = Some(id);
        self.transition(effect, ms);
    }

    pub fn quick_play(&mut self, id: u32) {
        let s = self.transitions[0].clone();
        let effect = if s.effect == Effect::Cut { Effect::Fade } else { s.effect };
        self.transition_to(id, effect, s.duration_ms.max(1));
    }

    fn finish_transition(&mut self) {
        let Some(t) = self.active.take() else { return };
        self.tbar = 0.0;
        self.program = Some(t.to);
        self.preview = t.from.or(self.preview);
        if let Some(f) = t.from
            && f != t.to {
                self.maybe_pause(f);
            }
    }

    pub fn set_tbar(&mut self, v: f32) {
        let v = v.clamp(0.0, 1.0);
        self.tbar = v;
        match &mut self.active {
            Some(t) if t.manual.is_some() => {
                if v <= 0.0 {
                    self.active = None;
                    return;
                }
                t.manual = Some(v);
            }
            Some(_) => return,
            None => {
                if v <= 0.0 {
                    return;
                }
                let Some(to) = self.preview else { return };
                let effect = match self.transitions[0].effect {
                    Effect::Cut => Effect::Fade,
                    e => e,
                };
                self.on_enter(to);
                self.active = Some(ActiveTransition {
                    effect,
                    from: self.program,
                    to,
                    start: Instant::now(),
                    duration: Duration::ZERO,
                    manual: Some(v),
                });
            }
        }
        if v >= 1.0 {
            self.finish_transition();
        }
    }

    pub fn overlay_in(&mut self, ch: usize, id: u32) {
        if ch >= 4 || self.find(id).is_none() {
            return;
        }
        let old = self.overlays[ch].input;
        if self.overlays[ch].shows(id) {
            return;
        }
        let ov = &mut self.overlays[ch];
        ov.input = Some(id);
        ov.state = if ov.cfg.effect == Effect::Cut { OvState::On } else { OvState::In };
        ov.since = Instant::now();
        self.on_enter(id);
        if let Some(o) = old
            && o != id {
                self.maybe_pause(o);
            }
    }

    pub fn overlay_out(&mut self, ch: usize) {
        if ch >= 4 {
            return;
        }
        let now = Instant::now();
        let ov = &mut self.overlays[ch];
        if !matches!(ov.state, OvState::In | OvState::On) {
            return;
        }
        if ov.cfg.effect == Effect::Cut {
            ov.state = OvState::Off;
            if let Some(id) = ov.input.take() {
                self.maybe_pause(id);
            }
        } else {
            let shown = ov.amount(now);
            ov.state = OvState::Out;
            let d = Duration::from_millis(ov.cfg.duration_ms as u64);
            ov.since = now - d.mul_f32(1.0 - shown);
        }
    }

    pub fn overlay_toggle(&mut self, ch: usize, id: u32) {
        if ch < 4 && self.overlays[ch].shows(id) {
            self.overlay_out(ch);
        } else {
            self.overlay_in(ch, id);
        }
    }

    pub fn overlays_off(&mut self) {
        for ch in 0..4 {
            self.overlay_out(ch);
        }
    }

    pub fn toggle_ftb(&mut self) {
        let now = Instant::now();
        let lvl = self.ftb_level(now);
        self.ftb_on = !self.ftb_on;
        let t = if self.ftb_on { lvl } else { 1.0 - lvl };
        self.ftb_since = now - Duration::from_secs_f32(t);
    }

    pub fn ftb_level(&self, now: Instant) -> f32 {
        let t = now.saturating_duration_since(self.ftb_since).as_secs_f32().clamp(0.0, 1.0);
        if self.ftb_on { t } else { 1.0 - t }
    }

    pub fn visibility(&self, id: u32, now: Instant) -> f32 {
        let mut v: f32 = 0.0;
        match &self.active {
            Some(t) => {
                let p = t.progress(now);
                if t.to == id {
                    v = v.max(p);
                }
                if t.from == Some(id) {
                    v = v.max(1.0 - p);
                }
            }
            None => {
                if self.program == Some(id) {
                    v = 1.0;
                }
            }
        }
        if let Some(p) = self.program.and_then(|p| self.find(p))
            && p.cfg.layers.iter().any(|l| l.enabled && l.input == id) {
                v = v.max(if self.active.is_some() { 0.5 } else { 1.0 });
            }
        for o in &self.overlays {
            if o.input == Some(id) {
                v = v.max(o.amount(now));
            }
        }
        v
    }

    pub fn tick(&mut self, now: Instant) {
        if self.active.as_ref().is_some_and(|t| t.manual.is_none() && t.progress(now) >= 1.0) {
            self.finish_transition();
        }
        let mut to_pause = Vec::new();
        for ov in self.overlays.iter_mut() {
            let done = ov.t(now) >= 1.0;
            match ov.state {
                OvState::In if done => ov.state = OvState::On,
                OvState::Out if done => {
                    ov.state = OvState::Off;
                    if let Some(id) = ov.input.take() {
                        to_pause.push(id);
                    }
                }
                _ => {}
            }
        }
        for id in to_pause {
            self.maybe_pause(id);
        }
        self.playlist_tick(now);
        let mut finished = Vec::new();
        let all = self.outputs.all();
        for o in all {
            if o.finished.load(Ordering::SeqCst)
                && let Some(e) = o.error.lock().clone() {
                    finished.push(trf!("{}: ошибка — {e}", "{}: error — {e}", o.label));
                }
        }
        let gone = |o: &Arc<Output>| o.finished.load(Ordering::SeqCst) && o.error.lock().is_none();
        if self.outputs.record.as_ref().is_some_and(gone) {
            self.outputs.record = None;
        }
        for s in self.outputs.streams.iter_mut() {
            if s.as_ref().is_some_and(gone) {
                *s = None;
            }
        }
        if self.outputs.vcam.as_ref().is_some_and(gone) {
            self.outputs.vcam = None;
        }
        self.outputs.multicorder.retain(|o| !gone(o));
        for i in &self.inputs {
            if let Some(e) = i.rt.error.lock().clone() {
                let msg = format!("{}: {e}", i.cfg.name);
                if !self.input_errors.contains(&msg) {
                    self.input_errors.push(msg.clone());
                    finished.push(msg);
                }
            }
        }
        for f in finished {
            if !self.log.last().is_some_and(|l| l.1 == f) {
                self.log(f);
            }
        }
    }

    pub fn playlist_start(&mut self) {
        if self.playlist.entries.is_empty() {
            return;
        }
        self.playlist_active = true;
        self.playlist_index = 0;
        self.playlist_go(0);
    }

    pub fn playlist_stop(&mut self) {
        self.playlist_active = false;
    }

    pub fn playlist_next(&mut self) {
        if !self.playlist_active || self.playlist.entries.is_empty() {
            return;
        }
        let mut n = self.playlist_index + 1;
        if n >= self.playlist.entries.len() {
            if !self.playlist.looping {
                self.playlist_active = false;
                return;
            }
            n = 0;
        }
        self.playlist_go(n);
    }

    fn playlist_go(&mut self, idx: usize) {
        self.playlist_index = idx;
        self.playlist_since = Instant::now();
        let e = self.playlist.entries[idx].clone();
        if let Some(i) = self.find(e.input)
            && i.cfg.kind.is_video_file() {
                i.rt.restart();
            }
        self.active = None;
        self.transition_to(e.input, self.playlist.effect, self.playlist.duration_ms);
    }

    fn playlist_tick(&mut self, now: Instant) {
        if !self.playlist_active || self.active.is_some() {
            return;
        }
        let Some(e) = self.playlist.entries.get(self.playlist_index).cloned() else {
            self.playlist_active = false;
            return;
        };
        let elapsed = now.saturating_duration_since(self.playlist_since).as_secs_f32();
        let done = if e.duration_s > 0.0 {
            elapsed >= e.duration_s
        } else {
            elapsed > 1.0 && self.find(e.input).is_none_or(|i| i.rt.eos.load(Ordering::SeqCst))
        };
        if done {
            self.playlist_next();
        }
    }

    pub fn record_path(&self, suffix: &str) -> PathBuf {
        let ts = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
        let safe: String =
            suffix.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
        let name = if safe.is_empty() {
            format!("FerroMix_{ts}.{}", self.settings.container.ext())
        } else {
            format!("FerroMix_{ts}_{safe}.{}", self.settings.container.ext())
        };
        PathBuf::from(&self.settings.record_dir).join(name)
    }

    pub fn start_record(&mut self) {
        if self.outputs.record.is_some() {
            return;
        }
        let path = self.record_path("");
        let kind = OutKind::Record { path: path.clone(), container: self.settings.container };
        match Output::start(kind, &self.settings, OutSource::Program, tr("Запись", "Recording").into()) {
            Ok(o) => {
                self.outputs.record = Some(o);
                self.log(trf!("Запись начата: {}", "Recording started: {}", path.display()));
            }
            Err(e) => self.log(trf!("Запись: {e:#}", "Recording: {e:#}")),
        }
    }

    pub fn stop_record(&mut self) {
        if let Some(o) = self.outputs.record.take() {
            o.stop();
            self.log(tr("Запись остановлена", "Recording stopped"));
        }
    }

    pub fn toggle_record(&mut self) {
        if self.outputs.record.is_some() { self.stop_record() } else { self.start_record() }
    }

    pub fn start_stream(&mut self, i: usize) {
        if i >= 3 || self.outputs.streams[i].is_some() {
            return;
        }
        let d = self.settings.streams[i].clone();
        let url = d.full_url();
        if url.is_empty() {
            self.log(trf!("Трансляция {}: не указан адрес", "Stream {}: no address set", i + 1));
            return;
        }
        let label = if d.name.is_empty() { trf!("Трансляция {}", "Stream {}", i + 1) } else { d.name.clone() };
        match Output::start(OutKind::Stream { url }, &self.settings, OutSource::Program, label.clone()) {
            Ok(o) => {
                self.outputs.streams[i] = Some(o);
                self.log(trf!("{label}: запущена", "{label}: started"));
            }
            Err(e) => self.log(format!("{label}: {e:#}")),
        }
    }

    pub fn stop_stream(&mut self, i: usize) {
        if let Some(o) = self.outputs.streams.get_mut(i).and_then(|s| s.take()) {
            o.stop();
            self.log(trf!("{}: остановлена", "{}: stopped", o.label));
        }
    }

    pub fn toggle_streaming(&mut self) {
        if self.outputs.streaming() {
            for i in 0..3 {
                self.stop_stream(i);
            }
        } else {
            let mut any = false;
            for i in 0..3 {
                if self.settings.streams[i].enabled {
                    any = true;
                    self.start_stream(i);
                }
            }
            if !any {
                self.log(tr("Трансляция: включите хотя бы одно направление в настройках трансляции", "Streaming: enable at least one destination in the streaming settings"));
            }
        }
    }

    pub fn toggle_vcam(&mut self) {
        if let Some(o) = self.outputs.vcam.take() {
            o.stop();
            return;
        }
        let kind = OutKind::VirtualCam { device: self.settings.vcam_device.clone() };
        match Output::start(kind, &self.settings, OutSource::Program, tr("Виртуальная камера", "Virtual camera").into()) {
            Ok(o) => self.outputs.vcam = Some(o),
            Err(e) => self.log(trf!("Виртуальная камера: {e:#}", "Virtual camera: {e:#}")),
        }
    }

    pub fn toggle_multicorder(&mut self) {
        if !self.outputs.multicorder.is_empty() {
            for o in self.outputs.multicorder.drain(..) {
                o.stop();
            }
            self.log(tr("MultiCorder остановлен", "MultiCorder stopped"));
            return;
        }
        let ids = self.outputs.mc_inputs.clone();
        for id in ids {
            let Some(name) = self.find(id).map(|i| i.cfg.name.clone()) else { continue };
            let path = self.record_path(&name);
            let kind = OutKind::Record { path, container: self.settings.container };
            match Output::start(kind, &self.settings, OutSource::Input(id), format!("MultiCorder: {name}")) {
                Ok(o) => self.outputs.multicorder.push(o),
                Err(e) => self.log(format!("MultiCorder {name}: {e:#}")),
            }
        }
        if !self.outputs.multicorder.is_empty() {
            self.log(trf!("MultiCorder: запись {} входов", "MultiCorder: recording {} inputs", self.outputs.multicorder.len()));
        }
    }

    pub fn outputs_active(&self) -> bool {
        !self.outputs.all().is_empty()
    }

    pub fn stop_all_outputs_blocking(&mut self) {
        let all = self.outputs.all();
        self.outputs.record = None;
        self.outputs.vcam = None;
        self.outputs.multicorder.clear();
        for s in self.outputs.streams.iter_mut() {
            *s = None;
        }
        for o in &all {
            o.stop();
        }
        for o in &all {
            o.stop_blocking();
        }
    }

    pub fn to_preset(&self) -> Preset {
        Preset {
            settings: Some(Settings { remote_pin: String::new(), ..self.settings.clone() }),
            inputs: self.inputs.iter().map(|i| i.cfg.clone()).collect(),
            transitions: self.transitions.to_vec(),
            overlays: self.overlays.iter().map(|o| o.cfg.clone()).collect(),
            master: self.master.clone(),
            playlist: self.playlist.clone(),
            program: self.program,
            preview: self.preview,
        }
    }

    pub fn apply_preset(&mut self, p: Preset) {
        self.clear();
        if let Some(mut s) = p.settings {
            if !self.outputs_active() {
                self.settings.width = s.width;
                self.settings.height = s.height;
                self.settings.fps = s.fps;
            }
            s.width = self.settings.width;
            s.height = self.settings.height;
            s.fps = self.settings.fps;
            s.last_preset = self.settings.last_preset.clone();
            s.language = self.settings.language;
            s.remote_pin = self.settings.remote_pin.clone();
            s.remote_pin_enabled = self.settings.remote_pin_enabled;
            while s.streams.len() < 3 {
                s.streams.push(StreamDest::default());
            }
            self.settings = s;
        }
        for cfg in p.inputs {
            self.spawn_input(cfg);
        }
        for (i, t) in p.transitions.into_iter().take(4).enumerate() {
            self.transitions[i] = t;
        }
        for (i, c) in p.overlays.into_iter().take(4).enumerate() {
            self.overlays[i].cfg = c;
        }
        self.master = p.master;
        self.playlist = p.playlist;
        self.program = p.program.filter(|id| self.find(*id).is_some());
        self.preview = p.preview.filter(|id| self.find(*id).is_some());
        if let Some(id) = self.program {
            self.on_enter(id);
        }
    }
}
