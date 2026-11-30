use crate::i18n::tr;
use crate::compositor::Frame;
use crate::media::ACAPS;
use crate::studio::{Container, Settings};
use anyhow::{Context, Result, anyhow};
use gst::prelude::*;
use gstreamer as gst;
use gstreamer_app as gst_app;
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OutSource {
    Program,
    Input(u32),
}

pub enum OutKind {
    Record { path: PathBuf, container: Container },
    Stream { url: String },
    VirtualCam { device: String },
}

pub const VIDEO_ENCODERS: [&str; 8] =
    ["x264enc", "nvh264enc", "vah264enc", "qsvh264enc", "mfh264enc", "amfh264enc", "vaapih264enc", "openh264enc"];

pub fn available_encoders() -> Vec<String> {
    VIDEO_ENCODERS
        .iter()
        .filter(|e| gst::ElementFactory::find(e).is_some())
        .map(|s| s.to_string())
        .collect()
}

fn pick_encoder(pref: &str) -> Result<String> {
    if pref != "auto" && gst::ElementFactory::find(pref).is_some() {
        return Ok(pref.to_string());
    }
    available_encoders()
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("{}", trf!("не найден H.264-кодировщик (установите gst-plugins-ugly / x264)", "kein H.264-Encoder gefunden (gst-plugins-ugly / x264 installieren)", "no H.264 encoder found (install gst-plugins-ugly / x264)")))
}

fn venc_desc(enc: &str, kbps: u32, gop: u32) -> String {
    match enc {
        "x264enc" => format!(
            "x264enc bitrate={kbps} speed-preset=veryfast tune=zerolatency key-int-max={gop} ! video/x-h264,profile=high"
        ),
        "openh264enc" => format!("openh264enc bitrate={} gop-size={gop}", kbps * 1000),
        "vaapih264enc" => format!("vaapih264enc bitrate={kbps} keyframe-period={gop}"),
        "vah264enc" => format!("vah264enc bitrate={kbps} key-int-max={gop}"),
        other => format!("{other} bitrate={kbps} gop-size={gop}"),
    }
}

fn aac_desc(kbps: u32) -> Result<String> {
    let bps = kbps * 1000;
    for e in ["avenc_aac", "fdkaacenc", "voaacenc", "faac", "mfaacenc"] {
        if gst::ElementFactory::find(e).is_some() {
            return Ok(format!("{e} bitrate={bps}"));
        }
    }
    Err(anyhow!("{}", trf!("не найден AAC-кодировщик (установите gst-libav)", "kein AAC-Encoder gefunden (gst-libav installieren)", "no AAC encoder found (install gst-libav)")))
}

struct Bytes(Arc<Vec<u8>>);

impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

pub struct Output {
    pub label: String,
    pub source: OutSource,
    pipeline: gst::Pipeline,
    vsrc: gst_app::AppSrc,
    asrc: Option<gst_app::AppSrc>,
    frames: AtomicU64,
    samples: AtomicU64,
    pub started: Instant,
    pub error: Mutex<Option<String>>,
    pub stopped: AtomicBool,
    pub finished: AtomicBool,
    w: u32,
    h: u32,
    fps: u32,
}

impl Output {
    pub fn start(kind: OutKind, st: &Settings, source: OutSource, label: String) -> Result<Arc<Output>> {
        let (w, h, fps) = (st.width, st.height, st.fps);
        let vcaps = format!("video/x-raw,format=RGBA,width={w},height={h},framerate={fps}/1");
        let vhead = format!(
            "appsrc name=vsrc format=time is-live=true caps=\"{vcaps}\" ! queue max-size-buffers=30 max-size-bytes=0 max-size-time=0 leaky=downstream ! videoconvert n-threads=4"
        );
        let ahead = format!(
            "appsrc name=asrc format=time is-live=true caps=\"{ACAPS}\" ! queue max-size-time=1000000000 leaky=downstream ! audioconvert ! audioresample"
        );
        let encoded = |ts: bool| -> Result<(String, String)> {
            let enc = pick_encoder(&st.encoder)?;
            let fmt = if enc == "openh264enc" { "I420" } else { "NV12" };
            let v = format!(
                "{vhead} ! video/x-raw,format={fmt} ! {} ! h264parse config-interval=-1{} ! queue",
                venc_desc(&enc, st.video_kbps, fps * 2),
                if ts { " ! video/x-h264,stream-format=byte-stream,alignment=au" } else { "" }
            );
            let a = format!("{ahead} ! {} ! aacparse ! queue", aac_desc(st.audio_kbps)?);
            Ok((v, a))
        };
        let (desc, audio) = match &kind {
            OutKind::Record { container, .. } => {
                let (v, a) = encoded(*container == Container::Ts)?;
                let mux = match container {
                    Container::Mp4 => "mp4mux name=mux fragment-duration=1000",
                    Container::Mkv => "matroskamux name=mux",
                    Container::Flv => "flvmux name=mux",
                    Container::Ts => "mpegtsmux name=mux",
                };
                (format!("{v} ! mux. {a} ! mux. {mux} ! filesink name=fsink"), true)
            }
            OutKind::Stream { url } => {
                let (v, a) = encoded(url.starts_with("srt://"))?;
                if url.starts_with("srt://") {
                    (format!("{v} ! mux. {a} ! mux. mpegtsmux name=mux ! srtsink name=ssink wait-for-connection=false"), true)
                } else {
                    (format!("{v} ! mux. {a} ! mux. flvmux name=mux streamable=true ! rtmp2sink name=ssink"), true)
                }
            }
            OutKind::VirtualCam { .. } => {
                (format!("{vhead} ! video/x-raw,format=YUY2 ! v4l2sink name=vcsink sync=false"), false)
            }
        };
        let pipeline = gst::parse::launch(&desc)
            .with_context(|| tr("не удалось собрать выход (проверьте плагины GStreamer)", "Ausgang konnte nicht aufgebaut werden (GStreamer-Plugins prüfen)", "could not build the output (check GStreamer plugins)"))?
            .downcast::<gst::Pipeline>()
            .map_err(|_| anyhow!("{}", trf!("ожидался pipeline", "Pipeline erwartet", "pipeline expected")))?;
        match &kind {
            OutKind::Record { path, .. } => {
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                pipeline
                    .by_name("fsink")
                    .ok_or_else(|| anyhow!("filesink"))?
                    .set_property("location", path.to_string_lossy().to_string());
            }
            OutKind::Stream { url } => {
                let sink = pipeline.by_name("ssink").ok_or_else(|| anyhow!("sink"))?;
                if url.starts_with("srt://") {
                    sink.set_property("uri", url.as_str());
                } else {
                    sink.set_property("location", url.as_str());
                }
            }
            OutKind::VirtualCam { device } => {
                pipeline
                    .by_name("vcsink")
                    .ok_or_else(|| anyhow!("v4l2sink"))?
                    .set_property("device", device.as_str());
            }
        }
        let vsrc = pipeline
            .by_name("vsrc")
            .and_then(|e| e.downcast::<gst_app::AppSrc>().ok())
            .ok_or_else(|| anyhow!("appsrc"))?;
        let asrc = if audio {
            pipeline.by_name("asrc").and_then(|e| e.downcast::<gst_app::AppSrc>().ok())
        } else {
            None
        };
        pipeline.set_state(gst::State::Playing).context(tr("выход не запустился", "Ausgang konnte nicht gestartet werden", "output did not start"))?;
        let out = Arc::new(Output {
            label,
            source,
            pipeline,
            vsrc,
            asrc,
            frames: AtomicU64::new(0),
            samples: AtomicU64::new(0),
            started: Instant::now(),
            error: Mutex::new(None),
            stopped: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            w,
            h,
            fps,
        });
        let o = out.clone();
        std::thread::spawn(move || o.watch());
        Ok(out)
    }

    fn watch(&self) {
        let Some(bus) = self.pipeline.bus() else { return };
        let mut stop_at: Option<Instant> = None;
        loop {
            if self.stopped.load(Ordering::SeqCst) && stop_at.is_none() {
                stop_at = Some(Instant::now());
            }
            if stop_at.is_some_and(|t| t.elapsed() > Duration::from_secs(6)) {
                break;
            }
            let Some(msg) = bus.timed_pop(gst::ClockTime::from_mseconds(200)) else { continue };
            match msg.view() {
                gst::MessageView::Eos(_) => break,
                gst::MessageView::Error(e) => {
                    *self.error.lock() = Some(format!("{}", e.error()));
                    self.stopped.store(true, Ordering::SeqCst);
                    break;
                }
                _ => {}
            }
        }
        let _ = self.pipeline.set_state(gst::State::Null);
        self.finished.store(true, Ordering::SeqCst);
    }

    pub fn is_live(&self) -> bool {
        !self.stopped.load(Ordering::SeqCst)
    }

    pub fn push_video(&self, f: &Frame) {
        if !self.is_live() || f.w != self.w || f.h != self.h {
            return;
        }
        let n = self.frames.fetch_add(1, Ordering::SeqCst);
        let mut buf = gst::Buffer::from_slice(Bytes(f.data.clone()));
        if let Some(b) = buf.get_mut() {
            let d = 1_000_000_000u64 / self.fps.max(1) as u64;
            b.set_pts(gst::ClockTime::from_nseconds(n * d));
            b.set_duration(gst::ClockTime::from_nseconds(d));
        }
        let _ = self.vsrc.push_buffer(buf);
    }

    pub fn push_audio(&self, s: &[f32]) {
        let Some(a) = &self.asrc else { return };
        if !self.is_live() {
            return;
        }
        let frames = (s.len() / 2) as u64;
        let n = self.samples.fetch_add(frames, Ordering::SeqCst);
        let mut bytes = Vec::with_capacity(s.len() * 4);
        for x in s {
            bytes.extend_from_slice(&x.to_le_bytes());
        }
        let mut buf = gst::Buffer::from_mut_slice(bytes);
        if let Some(b) = buf.get_mut() {
            b.set_pts(gst::ClockTime::from_nseconds(n * 1_000_000_000 / 48_000));
            b.set_duration(gst::ClockTime::from_nseconds(frames * 1_000_000_000 / 48_000));
        }
        let _ = a.push_buffer(buf);
    }

    pub fn stop(&self) {
        if self.stopped.swap(true, Ordering::SeqCst) {
            return;
        }
        let _ = self.vsrc.end_of_stream();
        if let Some(a) = &self.asrc {
            let _ = a.end_of_stream();
        }
    }

    pub fn stop_blocking(&self) {
        self.stop();
        let t = Instant::now();
        while !self.finished.load(Ordering::SeqCst) && t.elapsed() < Duration::from_secs(7) {
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }
}
