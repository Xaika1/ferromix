use crate::i18n::tr;
use crate::input::InputRuntime;
use crate::media::ACAPS;
use crate::mixer::SharedViews;
use crate::output::{OutSource, Output};
use crate::studio::Shared;
use gst::prelude::*;
use gstreamer as gst;
use gstreamer_app as gst_app;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

const CHUNK: usize = 480;
const PRIME: usize = CHUNK * 2 * 4;

struct Strip {
    id: u32,
    rt: Arc<InputRuntime>,
    gain: f32,
    balance: f32,
    on: bool,
    solo: bool,
    vis: f32,
    auto: bool,
}

struct Monitor {
    pipeline: gst::Pipeline,
    src: gst_app::AppSrc,
    pts: u64,
}

impl Monitor {
    fn new() -> Option<Monitor> {
        let d = format!(
            "appsrc name=src format=time is-live=true caps=\"{ACAPS}\" ! queue max-size-time=200000000 leaky=downstream ! audioconvert ! audioresample ! autoaudiosink sync=false"
        );
        let pipeline = gst::parse::launch(&d).ok()?.downcast::<gst::Pipeline>().ok()?;
        let src = pipeline.by_name("src")?.downcast::<gst_app::AppSrc>().ok()?;
        pipeline.set_state(gst::State::Playing).ok()?;
        Some(Monitor { pipeline, src, pts: 0 })
    }

    fn push(&mut self, s: &[f32]) {
        let mut bytes = Vec::with_capacity(s.len() * 4);
        for x in s {
            bytes.extend_from_slice(&x.to_le_bytes());
        }
        let frames = (s.len() / 2) as u64;
        let mut buf = gst::Buffer::from_mut_slice(bytes);
        if let Some(b) = buf.get_mut() {
            b.set_pts(gst::ClockTime::from_nseconds(self.pts * 1_000_000_000 / 48_000));
        }
        self.pts += frames;
        let _ = self.src.push_buffer(buf);
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

pub fn spawn(studio: Shared, views: SharedViews) {
    std::thread::Builder::new()
        .name("ferromix-audio".into())
        .spawn(move || run(studio, views))
        .expect("audio thread");
}

fn run(studio: Shared, views: SharedViews) {
    let period = Duration::from_micros((CHUNK as u64 * 1_000_000) / 48_000);
    let mut next = Instant::now();
    let mut gains: HashMap<u32, f32> = HashMap::new();
    let mut monitor: Option<Monitor> = None;
    let mut monitor_failed = false;
    let mut chunk = vec![0f32; CHUNK * 2];
    let mut master = vec![0f32; CHUNK * 2];
    let mut phones = vec![0f32; CHUNK * 2];
    loop {
        next += period;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else if now - next > Duration::from_millis(200) {
            next = now;
        }
        let (strips, mgain, mmute, phones_on, phones_vol, outputs) = {
            let s = studio.lock();
            let t = Instant::now();
            let strips: Vec<Strip> = s
                .inputs
                .iter()
                .map(|i| Strip {
                    id: i.cfg.id,
                    rt: i.rt.clone(),
                    gain: i.cfg.gain(),
                    balance: i.cfg.balance,
                    on: i.cfg.audio_on,
                    solo: i.cfg.solo,
                    vis: s.visibility(i.cfg.id, t),
                    auto: i.cfg.audio_auto,
                })
                .collect();
            let outs: Vec<Arc<Output>> = s.outputs.all();
            (strips, s.master.volume * s.master.volume, s.master.muted, s.master.phones, s.master.phones_volume, outs)
        };
        let any_solo = strips.iter().any(|s| s.solo);
        master.iter_mut().for_each(|x| *x = 0.0);
        phones.iter_mut().for_each(|x| *x = 0.0);
        let mut per_input: HashMap<u32, Vec<f32>> = HashMap::new();
        let mc_ids: Vec<u32> = outputs
            .iter()
            .filter_map(|o| match o.source {
                OutSource::Input(id) => Some(id),
                _ => None,
            })
            .collect();
        for st in &strips {
            chunk.iter_mut().for_each(|x| *x = 0.0);
            let mut got = false;
            {
                let mut r = st.rt.audio.lock();
                if !r.primed && r.buf.len() >= PRIME {
                    r.primed = true;
                }
                if r.primed {
                    let n = r.buf.len().min(CHUNK * 2);
                    for (d, s) in chunk.iter_mut().zip(r.buf.drain(..n)) {
                        *d = s;
                    }
                    if n < CHUNK * 2 {
                        r.primed = false;
                    }
                    got = n > 0;
                }
            }
            let vis = if st.auto { st.vis } else { 1.0 };
            let target = if st.on { st.gain * vis } else { 0.0 };
            let cur = gains.get(&st.id).copied().unwrap_or(target);
            gains.insert(st.id, target);
            if !got {
                continue;
            }
            let lb = (1.0 - st.balance).min(1.0);
            let rb = (1.0 + st.balance).min(1.0);
            let mut peak = [0f32; 2];
            for i in 0..CHUNK {
                let g = cur + (target - cur) * (i as f32 / CHUNK as f32);
                let l = chunk[i * 2] * g * lb;
                let r = chunk[i * 2 + 1] * g * rb;
                chunk[i * 2] = l;
                chunk[i * 2 + 1] = r;
                peak[0] = peak[0].max(l.abs());
                peak[1] = peak[1].max(r.abs());
            }
            {
                let mut lv = st.rt.levels.lock();
                lv[0] = lv[0].max(peak[0]);
                lv[1] = lv[1].max(peak[1]);
            }
            for (m, c) in master.iter_mut().zip(chunk.iter()) {
                *m += *c;
            }
            if any_solo && st.solo {
                for (p, c) in phones.iter_mut().zip(chunk.iter()) {
                    *p += *c;
                }
            }
            if mc_ids.contains(&st.id) {
                per_input.insert(st.id, chunk.clone());
            }
        }
        let mg = if mmute { 0.0 } else { mgain };
        let mut mpeak = [0f32; 2];
        for (i, m) in master.iter_mut().enumerate() {
            *m = (*m * mg).clamp(-1.0, 1.0);
            mpeak[i % 2] = mpeak[i % 2].max(m.abs());
        }
        {
            let mut v = views.lock();
            v.master_levels[0] = v.master_levels[0].max(mpeak[0]);
            v.master_levels[1] = v.master_levels[1].max(mpeak[1]);
        }
        let silent = vec![0f32; CHUNK * 2];
        for o in &outputs {
            match o.source {
                OutSource::Program => o.push_audio(&master),
                OutSource::Input(id) => o.push_audio(per_input.get(&id).unwrap_or(&silent)),
            }
        }
        if phones_on {
            if monitor.is_none() && !monitor_failed {
                monitor = Monitor::new();
                monitor_failed = monitor.is_none();
                if monitor_failed {
                    studio.lock().log(tr("Наушники: не удалось открыть аудиовыход (нужен gst-plugins-good)", "Kopfhörer: Audioausgang konnte nicht geöffnet werden (gst-plugins-good wird benötigt)", "Headphones: could not open audio output (gst-plugins-good required)"));
                }
            }
            if let Some(m) = monitor.as_mut() {
                let src = if any_solo { &phones } else { &master };
                let pv = phones_vol * phones_vol;
                let out: Vec<f32> = src.iter().map(|x| (x * pv).clamp(-1.0, 1.0)).collect();
                m.push(&out);
            }
        } else {
            monitor = None;
            monitor_failed = false;
        }
    }
}
