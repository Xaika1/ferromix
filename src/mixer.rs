use crate::compositor::{Canvas, ChromaFx, Fx, Frame, RectF, draw, fill};
use crate::input::{InputConfig, InputKind, InputRuntime, Position, VPos};
use crate::output::{OutSource, Output};
use crate::studio::{Effect, Shared, Studio};
use crate::title;
use eframe::egui;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Views {
    pub program: Option<Frame>,
    pub preview: Option<Frame>,
    pub seq: u64,
    pub thumbs: HashMap<u32, Frame>,
    pub thumb_seq: u64,
    pub fps: f32,
    pub render_ms: f32,
    pub late: u64,
    pub master_levels: [f32; 2],
}

pub type SharedViews = Arc<Mutex<Views>>;

pub const THUMB_W: u32 = 256;
pub const THUMB_H: u32 = 144;

struct TrState {
    effect: Effect,
    p: f32,
    from: Option<u32>,
    to: u32,
}

pub struct Scene {
    inputs: HashMap<u32, (InputConfig, Arc<InputRuntime>)>,
    order: Vec<u32>,
    program: Option<u32>,
    preview: Option<u32>,
    tr: Option<TrState>,
    overlays: Vec<(u32, f32, Effect)>,
    ftb: f32,
    outputs: Vec<Arc<Output>>,
    out_h: u32,
    t: f32,
}

fn capture(s: &Studio, now: Instant, t: f32) -> Scene {
    let mut inputs = HashMap::new();
    let mut order = Vec::new();
    for i in &s.inputs {
        inputs.insert(i.cfg.id, (i.cfg.clone(), i.rt.clone()));
        order.push(i.cfg.id);
    }
    let tr = s.active.as_ref().map(|a| TrState { effect: a.effect, p: a.progress(now), from: a.from, to: a.to });
    let overlays = s
        .overlays
        .iter()
        .filter_map(|o| {
            let a = o.amount(now);
            o.input.filter(|_| a > 0.0).map(|id| (id, a, o.cfg.effect))
        })
        .collect();
    Scene {
        inputs,
        order,
        program: s.program,
        preview: s.preview,
        tr,
        overlays,
        ftb: s.ftb_level(now),
        outputs: s.outputs.all(),
        out_h: s.settings.height,
        t,
    }
}

#[derive(Default)]
struct TitleCache {
    map: HashMap<u32, (String, Frame)>,
}

impl TitleCache {
    fn update(&mut self, sc: &Scene, w: u32, h: u32) {
        self.map.retain(|id, _| sc.inputs.contains_key(id));
        for (id, (cfg, rt)) in &sc.inputs {
            let InputKind::Title(spec) = &cfg.kind else { continue };
            let text = title::expand(&spec.text, rt, spec);
            let key = format!("{w}x{h}|{}|{text}", serde_json::to_string(spec).unwrap_or_default());
            if self.map.get(id).is_some_and(|(k, _)| *k == key) {
                continue;
            }
            let frame = if spec.ticker {
                match title::render_strip(spec, &text, h) {
                    Some(f) => f,
                    None => continue,
                }
            } else {
                title::render_block(spec, &text, w, h)
            };
            self.map.insert(*id, (key, frame));
        }
    }
}

fn make_fx(cfg: &InputConfig, opacity: f32) -> Fx {
    let chroma = cfg.chroma.enabled.then(|| ChromaFx {
        key: [cfg.chroma.key[0] as f32 / 255.0, cfg.chroma.key[1] as f32 / 255.0, cfg.chroma.key[2] as f32 / 255.0],
        tolerance: cfg.chroma.tolerance,
        softness: cfg.chroma.softness,
        spill: cfg.chroma.spill,
    });
    Fx {
        opacity: opacity * cfg.color.opacity,
        brightness: cfg.color.brightness,
        contrast: cfg.color.contrast,
        saturation: cfg.color.saturation,
        chroma,
    }
}

pub fn place(pos: &Position, sw: f32, sh: f32, cw: f32, ch: f32) -> RectF {
    let ew = sw * (1.0 - pos.crop[0] - pos.crop[2]).max(0.01);
    let eh = sh * (1.0 - pos.crop[1] - pos.crop[3]).max(0.01);
    let (bw, bh) = if pos.stretch {
        (cw, ch)
    } else {
        let s = (cw / ew).min(ch / eh);
        (ew * s, eh * s)
    };
    let w = bw * pos.zoom;
    let h = bh * pos.zoom;
    RectF::new((cw - w) / 2.0 + pos.pan_x * cw, (ch - h) / 2.0 + pos.pan_y * ch, w, h)
}

#[derive(Clone, Copy)]
struct Tf {
    scale: f32,
    dx: f32,
    dy: f32,
}

const NO_TF: Tf = Tf { scale: 1.0, dx: 0.0, dy: 0.0 };

fn render_input(
    sc: &Scene,
    titles: &TitleCache,
    id: u32,
    cv: &mut Canvas,
    opacity: f32,
    depth: u8,
    pos_override: Option<&Position>,
    tf: Tf,
) {
    if depth > 3 {
        return;
    }
    let Some((cfg, rt)) = sc.inputs.get(&id) else { return };
    let fx = make_fx(cfg, opacity);
    let pos = pos_override.unwrap_or(&cfg.pos);
    let (cw, ch) = (cv.w as f32, cv.h as f32);
    let apply = |r: RectF| r.scaled(tf.scale).offset(tf.dx * cw, tf.dy * ch);
    match &cfg.kind {
        InputKind::Colour { color } => {
            let mut p = pos.clone();
            p.stretch = true;
            let r = place(&p, cw, ch, cw, ch);
            draw(cv, &Frame::solid(1, 1, *color), apply(r), [0.0; 4], &fx);
        }
        InputKind::Title(spec) if spec.ticker => {
            if let Some((_, strip)) = titles.map.get(&id) {
                let k = ch / sc.out_h.max(1) as f32;
                let w = strip.w as f32 * k;
                let h = strip.h as f32 * k;
                let y = match spec.vpos {
                    VPos::Top => ch * 0.04,
                    VPos::Center => (ch - h) / 2.0,
                    VPos::LowerThird => ch * 0.8 - h / 2.0,
                    VPos::Bottom => ch - h - ch * 0.03,
                };
                if spec.bg_enabled {
                    fill(cv, apply(RectF::new(0.0, y, cw, h)), [
                        spec.bg_color[0],
                        spec.bg_color[1],
                        spec.bg_color[2],
                        ((spec.bg_color[3] as f32) * fx.opacity) as u8,
                    ]);
                }
                let travel = cw + w;
                let x = cw - (sc.t * spec.ticker_speed * k).rem_euclid(travel);
                draw(cv, strip, apply(RectF::new(x, y, w, h)), [0.0; 4], &fx);
            }
        }
        _ => {
            let frame = match &cfg.kind {
                InputKind::Title(_) => titles.map.get(&id).map(|(_, f)| f.clone()),
                InputKind::MultiView => None,
                _ => rt.frame.lock().clone(),
            };
            if let Some(f) = frame {
                let r = place(pos, f.w as f32, f.h as f32, cw, ch);
                draw(cv, &f, apply(r), pos.crop, &fx);
            }
        }
    }
    for layer in cfg.layers.iter().filter(|l| l.enabled && l.input != id) {
        render_input(sc, titles, layer.input, cv, opacity, depth + 1, Some(&layer.pos), tf);
    }
}

fn smooth(p: f32) -> f32 {
    p * p * (3.0 - 2.0 * p)
}

fn apply_transition(cv: &mut Canvas, a: &Frame, b: &Frame, effect: Effect, p: f32) {
    let full = RectF::full(cv.w, cv.h);
    let (w, h) = (cv.w as f32, cv.h as f32);
    let n = [0.0; 4];
    let one = Fx::default();
    let e = smooth(p);
    match effect {
        Effect::Cut => draw(cv, b, full, n, &one),
        Effect::Fade => {
            draw(cv, a, full, n, &one);
            draw(cv, b, full, n, &Fx::opacity(p));
        }
        Effect::Merge => {
            draw(cv, a, full.scaled(1.0 + 0.15 * e), n, &one);
            draw(cv, b, full.scaled(1.15 - 0.15 * e), n, &Fx::opacity(e));
        }
        Effect::Wipe => {
            draw(cv, a, full, n, &one);
            draw(cv, b, RectF::new(0.0, 0.0, w * e, h), [0.0, 0.0, 1.0 - e, 0.0], &one);
        }
        Effect::Slide => {
            draw(cv, a, full.offset(-w * e, 0.0), n, &one);
            draw(cv, b, full.offset(w * (1.0 - e), 0.0), n, &one);
        }
        Effect::Fly => {
            draw(cv, a, full, n, &one);
            let r = full.scaled(e.max(0.01)).offset(w * 0.5 * (1.0 - e), h * 0.5 * (1.0 - e));
            draw(cv, b, r, n, &Fx::opacity((p * 1.5).min(1.0)));
        }
        Effect::CrossZoom => {
            draw(cv, a, full.scaled(1.0 + 2.0 * e), n, &Fx::opacity(1.0 - e));
            draw(cv, b, full.scaled(3.0 - 2.0 * e), n, &Fx::opacity(e));
        }
        Effect::Cube => {
            let fa = Fx { brightness: -0.6 * e, ..Default::default() };
            let fb = Fx { brightness: -0.6 * (1.0 - e), ..Default::default() };
            let shrink = 1.0 - 0.12 * (1.0 - (2.0 * e - 1.0).abs());
            let ha = h * shrink;
            draw(cv, a, RectF::new(0.0, (h - ha) / 2.0, w * (1.0 - e), ha), n, &fa);
            draw(cv, b, RectF::new(w * (1.0 - e), (h - ha) / 2.0, w * e, ha), n, &fb);
        }
        Effect::Zoom => {
            draw(cv, a, full, n, &one);
            draw(cv, b, full.scaled(e.max(0.01)), n, &one);
        }
        Effect::Dip => {
            if p < 0.5 {
                draw(cv, a, full, n, &Fx::opacity(1.0 - p * 2.0));
            } else {
                draw(cv, b, full, n, &Fx::opacity(p * 2.0 - 1.0));
            }
        }
    }
}

fn render_scene_input(sc: &Scene, titles: &TitleCache, id: u32, w: u32, h: u32) -> Frame {
    let mut c = Canvas::new(w, h);
    render_input(sc, titles, id, &mut c, 1.0, 0, None, NO_TF);
    c.into_frame()
}

fn render_program(sc: &Scene, titles: &TitleCache, cv: &mut Canvas) {
    match &sc.tr {
        None => {
            if let Some(p) = sc.program {
                render_input(sc, titles, p, cv, 1.0, 0, None, NO_TF);
            }
        }
        Some(tr) => {
            let a = match tr.from {
                Some(f) => render_scene_input(sc, titles, f, cv.w, cv.h),
                None => Canvas::new(cv.w, cv.h).into_frame(),
            };
            let b = render_scene_input(sc, titles, tr.to, cv.w, cv.h);
            apply_transition(cv, &a, &b, tr.effect, tr.p);
        }
    }
    for (id, amount, effect) in &sc.overlays {
        let e = smooth(*amount);
        let (op, tf) = match effect {
            Effect::Cut => (1.0, NO_TF),
            Effect::Zoom | Effect::Fly | Effect::CrossZoom => (e, Tf { scale: e.max(0.01), dx: 0.0, dy: 0.0 }),
            Effect::Slide | Effect::Wipe | Effect::Cube => (1.0, Tf { scale: 1.0, dx: 1.0 - e, dy: 0.0 }),
            _ => (*amount, NO_TF),
        };
        render_input(sc, titles, *id, cv, op, 0, None, tf);
    }
    if sc.ftb > 0.0 {
        cv.darken(1.0 - sc.ftb);
    }
}

pub fn spawn(studio: Shared, views: SharedViews, ctx: egui::Context) {
    std::thread::Builder::new()
        .name("ferromix-video".into())
        .spawn(move || run(studio, views, ctx))
        .expect("video thread");
}

fn run(studio: Shared, views: SharedViews, ctx: egui::Context) {
    let epoch = Instant::now();
    let mut next = Instant::now();
    let mut titles = TitleCache::default();
    let mut tick: u64 = 0;
    let mut fps_count = 0u32;
    let mut fps_since = Instant::now();
    let mut render_acc = 0.0f32;
    let mut late = 0u64;
    loop {
        let (fps, w, h) = {
            let s = studio.lock();
            (s.settings.fps.max(1), s.settings.width.max(16), s.settings.height.max(16))
        };
        let period = Duration::from_secs_f64(1.0 / fps as f64);
        next += period;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else if now - next > period * 4 {
            next = now;
            late += 1;
        }
        let t0 = Instant::now();
        let sc = {
            let mut s = studio.lock();
            s.tick(t0);
            capture(&s, t0, epoch.elapsed().as_secs_f32())
        };
        titles.update(&sc, w, h);
        let mut cv = Canvas::new(w, h);
        render_program(&sc, &titles, &mut cv);
        let program = cv.into_frame();
        for o in &sc.outputs {
            match o.source {
                OutSource::Program => o.push_video(&program),
                OutSource::Input(id) => o.push_video(&render_scene_input(&sc, &titles, id, w, h)),
            }
        }
        let preview = sc.preview.map(|p| render_scene_input(&sc, &titles, p, w / 2, h / 2));
        let thumbs = if tick.is_multiple_of(6) {
            let mut m = HashMap::new();
            for id in &sc.order {
                m.insert(*id, render_scene_input(&sc, &titles, *id, THUMB_W, THUMB_H));
            }
            Some(m)
        } else {
            None
        };
        let snapshot = {
            let mut s = studio.lock();
            std::mem::take(&mut s.snapshot_request).then(|| s.settings.record_dir.clone())
        };
        if let Some(dir) = snapshot {
            let p = program.clone();
            let st = studio.clone();
            std::thread::spawn(move || {
                let path = std::path::PathBuf::from(dir)
                    .join(format!("FerroMix_{}.png", chrono::Local::now().format("%Y-%m-%d_%H-%M-%S")));
                let res = image::save_buffer(&path, &p.data, p.w, p.h, image::ExtendedColorType::Rgba8);
                let msg = match res {
                    Ok(_) => trf!("Снимок сохранён: {}", "Standbild gespeichert: {}", "Snapshot saved: {}", path.display()),
                    Err(e) => trf!("Снимок: {e}", "Standbild: {e}", "Snapshot: {e}"),
                };
                st.lock().log(msg);
            });
        }
        let dt = t0.elapsed().as_secs_f32() * 1000.0;
        render_acc += dt;
        fps_count += 1;
        tick += 1;
        {
            let mut v = views.lock();
            v.program = Some(program);
            v.preview = preview;
            v.seq += 1;
            if let Some(t) = thumbs {
                v.thumbs = t;
                v.thumb_seq += 1;
            }
            v.late = late;
            if fps_since.elapsed() >= Duration::from_secs(1) {
                let el = fps_since.elapsed().as_secs_f32();
                v.fps = fps_count as f32 / el;
                v.render_ms = render_acc / fps_count.max(1) as f32;
                fps_count = 0;
                render_acc = 0.0;
                fps_since = Instant::now();
            }
        }
        ctx.request_repaint();
    }
}
