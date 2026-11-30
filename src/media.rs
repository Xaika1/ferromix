use crate::i18n::tr;
use crate::compositor::Frame;
use crate::input::{InputConfig, InputKind, InputRuntime};
use anyhow::{Context, Result, anyhow};
use gst::prelude::*;
use gstreamer as gst;
use gstreamer_app as gst_app;
use gstreamer_video as gst_video;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

pub const ACAPS: &str = "audio/x-raw,format=F32LE,rate=48000,channels=2,layout=interleaved";

#[derive(Clone)]
pub struct DeviceEntry {
    pub name: String,
    pub caps: Vec<String>,
}

fn device_cache() -> &'static Mutex<HashMap<String, gst::Device>> {
    static C: OnceLock<Mutex<HashMap<String, gst::Device>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

fn caps_entries(caps: &gst::Caps) -> Vec<String> {
    let mut out: Vec<(i32, i32, i32, String)> = Vec::new();
    for s in caps.iter() {
        let name = s.name().as_str().to_string();
        if !name.starts_with("video/") && !name.starts_with("image/") {
            continue;
        }
        let (Ok(w), Ok(h)) = (s.get::<i32>("width"), s.get::<i32>("height")) else { continue };
        let mut fps: Vec<gst::Fraction> = Vec::new();
        if let Ok(f) = s.get::<gst::Fraction>("framerate") {
            fps.push(f);
        } else if let Ok(list) = s.get::<gst::List>("framerate") {
            for v in list.iter() {
                if let Ok(f) = v.get::<gst::Fraction>() {
                    fps.push(f);
                }
            }
        }
        let best = fps
            .into_iter()
            .filter(|f| f.denom() != 0)
            .max_by(|a, b| {
                (a.numer() as f64 / a.denom() as f64).total_cmp(&(b.numer() as f64 / b.denom() as f64))
            });
        let mut desc = format!("{name},width={w},height={h}");
        let mut rate = 0;
        if let Some(f) = best {
            desc.push_str(&format!(",framerate={}/{}", f.numer(), f.denom()));
            rate = f.numer() / f.denom().max(1);
        }
        if name == "video/x-raw"
            && let Ok(fmt) = s.get::<String>("format") {
                desc.push_str(&format!(",format={fmt}"));
            }
        out.push((w, h, rate, desc));
    }
    out.sort_by_key(|a| std::cmp::Reverse((a.0 * a.1, a.2)));
    let mut seen = std::collections::HashSet::new();
    out.into_iter().filter(|e| seen.insert(e.3.clone())).map(|e| e.3).collect()
}

pub fn list_devices(class: &str) -> Vec<DeviceEntry> {
    let mon = gst::DeviceMonitor::new();
    let _ = mon.add_filter(Some(class), None);
    if mon.start().is_err() {
        return Vec::new();
    }
    let devs: Vec<gst::Device> = mon.devices().into_iter().collect();
    mon.stop();
    let mut out = Vec::new();
    let mut cache = device_cache().lock();
    let mut names: HashMap<String, usize> = HashMap::new();
    for d in devs {
        let api = d
            .properties()
            .and_then(|p| p.get::<String>("device.api").ok())
            .unwrap_or_default();
        let mut name = d.display_name().to_string();
        if !api.is_empty() {
            name = format!("{name} [{api}]");
        }
        let n = names.entry(name.clone()).or_insert(0);
        *n += 1;
        if *n > 1 {
            name = format!("{name} #{n}");
        }
        let caps = d.caps().map(|c| caps_entries(&c)).unwrap_or_default();
        cache.insert(name.clone(), d);
        out.push(DeviceEntry { name, caps });
    }
    out
}

fn find_device(name: &str, class: &str) -> Option<gst::Device> {
    if let Some(d) = device_cache().lock().get(name) {
        return Some(d.clone());
    }
    let list = list_devices(class);
    let cache = device_cache().lock();
    if let Some(d) = cache.get(name) {
        return Some(d.clone());
    }
    let needle = name.trim().to_lowercase();
    list.iter()
        .find(|e| needle.is_empty() || e.name.to_lowercase().contains(&needle))
        .and_then(|e| cache.get(&e.name).cloned())
}

fn store_video(rt: &InputRuntime, sample: &gst::Sample) {
    let (Some(buf), Some(caps)) = (sample.buffer(), sample.caps()) else { return };
    let Ok(info) = gst_video::VideoInfo::from_caps(caps) else { return };
    let Ok(map) = buf.map_readable() else { return };
    let w = info.width() as usize;
    let h = info.height() as usize;
    let stride = info.stride()[0] as usize;
    let off = info.offset()[0];
    let data = map.as_slice();
    let row = w * 4;
    if w == 0 || h == 0 || data.len() < off + stride * (h - 1) + row {
        return;
    }
    let mut out = Vec::with_capacity(row * h);
    if stride == row {
        out.extend_from_slice(&data[off..off + row * h]);
    } else {
        for y in 0..h {
            let s = off + y * stride;
            out.extend_from_slice(&data[s..s + row]);
        }
    }
    *rt.frame.lock() = Some(Frame::new(w as u32, h as u32, out));
}

fn store_audio(rt: &InputRuntime, sample: &gst::Sample) {
    let Some(buf) = sample.buffer() else { return };
    let Ok(map) = buf.map_readable() else { return };
    let f: Vec<f32> = map
        .as_slice()
        .as_chunks::<4>().0.iter()
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    rt.has_audio.store(true, Ordering::SeqCst);
    rt.push_audio(&f);
}

fn hook_sinks(bin: &gst::Bin, rt: &Arc<InputRuntime>) {
    if let Some(v) = bin.by_name("vsink").and_then(|e| e.downcast::<gst_app::AppSink>().ok()) {
        let r1 = rt.clone();
        let r2 = rt.clone();
        v.set_callbacks(
            gst_app::AppSinkCallbacks::builder()
                .new_sample(move |s| {
                    let sample = s.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                    store_video(&r1, &sample);
                    Ok(gst::FlowSuccess::Ok)
                })
                .new_preroll(move |s| {
                    let sample = s.pull_preroll().map_err(|_| gst::FlowError::Eos)?;
                    store_video(&r2, &sample);
                    Ok(gst::FlowSuccess::Ok)
                })
                .build(),
        );
    }
    if let Some(a) = bin.by_name("asink").and_then(|e| e.downcast::<gst_app::AppSink>().ok()) {
        let r = rt.clone();
        a.set_callbacks(
            gst_app::AppSinkCallbacks::builder()
                .new_sample(move |s| {
                    let sample = s.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                    store_audio(&r, &sample);
                    Ok(gst::FlowSuccess::Ok)
                })
                .build(),
        );
    }
}

fn video_tail(sync: bool) -> String {
    format!(
        "videoconvert n-threads=4 ! video/x-raw,format=RGBA ! appsink name=vsink sync={sync} max-buffers=1 drop=true"
    )
}

fn audio_tail(sync: bool) -> String {
    format!("audioconvert ! audioresample ! {ACAPS} ! appsink name=asink sync={sync} max-buffers=50 drop=true")
}

fn connect_decoder(pipeline: &gst::Pipeline, decoder: &gst::Element, rt: &Arc<InputRuntime>, sync: bool) {
    let pw = pipeline.downgrade();
    let rt = rt.clone();
    let has_v = Arc::new(AtomicBool::new(false));
    let has_a = Arc::new(AtomicBool::new(false));
    decoder.connect_pad_added(move |_, pad| {
        let Some(pipeline) = pw.upgrade() else { return };
        let caps = pad.current_caps().unwrap_or_else(|| pad.query_caps(None));
        let Some(s) = caps.structure(0) else { return };
        let name = s.name().as_str().to_string();
        let desc = if name.starts_with("video/") && !has_v.swap(true, Ordering::SeqCst) {
            format!("queue max-size-buffers=3 ! {}", video_tail(sync))
        } else if name.starts_with("audio/") && !has_a.swap(true, Ordering::SeqCst) {
            format!("queue ! {}", audio_tail(sync))
        } else {
            return;
        };
        let Ok(bin) = gst::parse::bin_from_description(&desc, true) else { return };
        hook_sinks(&bin, &rt);
        if pipeline.add(&bin).is_err() {
            return;
        }
        let _ = bin.sync_state_with_parent();
        if let Some(sink) = bin.static_pad("sink") {
            let _ = pad.link(&sink);
        }
    });
}

fn spawn_bus(pipeline: gst::Pipeline, rt: Arc<InputRuntime>) {
    std::thread::spawn(move || {
        let Some(bus) = pipeline.bus() else { return };
        while !rt.closed.load(Ordering::SeqCst) {
            let Some(msg) = bus.timed_pop(gst::ClockTime::from_mseconds(200)) else { continue };
            match msg.view() {
                gst::MessageView::Eos(_) => {
                    if rt.looping.load(Ordering::SeqCst) {
                        let _ = pipeline
                            .seek_simple(gst::SeekFlags::FLUSH | gst::SeekFlags::KEY_UNIT, gst::ClockTime::ZERO);
                    } else {
                        rt.eos.store(true, Ordering::SeqCst);
                        rt.playing.store(false, Ordering::SeqCst);
                        let _ = pipeline.set_state(gst::State::Paused);
                    }
                }
                gst::MessageView::Error(e) => {
                    let src = msg.src().map(|s| s.name().to_string()).unwrap_or_default();
                    *rt.error.lock() = Some(format!("{src}: {}", e.error()));
                }
                _ => {}
            }
        }
        let _ = pipeline.set_state(gst::State::Null);
    });
}

fn finish(pipeline: gst::Pipeline, rt: &Arc<InputRuntime>, state: gst::State) -> Result<()> {
    hook_sinks(pipeline.upcast_ref::<gst::Bin>(), rt);
    pipeline.set_state(state).context(tr("не удалось запустить источник", "Quelle konnte nicht gestartet werden", "could not start the source"))?;
    rt.playing.store(state == gst::State::Playing, Ordering::SeqCst);
    *rt.pipeline.lock() = Some(pipeline.clone());
    spawn_bus(pipeline, rt.clone());
    Ok(())
}

fn launch(desc: &str) -> Result<gst::Pipeline> {
    gst::parse::launch(desc)
        .with_context(|| format!("GStreamer: {desc}"))?
        .downcast::<gst::Pipeline>()
        .map_err(|_| anyhow!("{}", trf!("ожидался pipeline", "Pipeline erwartet", "pipeline expected")))
}

fn uri_for(path: &str) -> Result<String> {
    if path.contains("://") {
        return Ok(path.to_string());
    }
    let p = std::path::Path::new(path);
    let abs = if p.is_absolute() { p.to_path_buf() } else { std::env::current_dir()?.join(p) };
    Ok(gst::glib::filename_to_uri(&abs, None)?.to_string())
}

fn start_uri(uri: &str, rt: &Arc<InputRuntime>, live: bool) -> Result<()> {
    let pipeline = gst::Pipeline::new();
    let dec = gst::ElementFactory::make("uridecodebin").property("uri", uri).build()?;
    pipeline.add(&dec)?;
    connect_decoder(&pipeline, &dec, rt, true);
    finish(pipeline, rt, if live { gst::State::Playing } else { gst::State::Paused })
}

pub fn load_image(path: &str) -> Result<Frame> {
    let img = image::open(path).with_context(|| trf!("не удалось открыть {path}", "{path} konnte nicht geöffnet werden", "could not open {path}"))?.to_rgba8();
    let (w, h) = img.dimensions();
    Ok(Frame::new(w, h, img.into_raw()))
}

pub fn start_input(cfg: &InputConfig, rt: &Arc<InputRuntime>, out_w: u32, out_h: u32, fps: u32) -> Result<()> {
    rt.looping.store(cfg.looping, Ordering::SeqCst);
    match &cfg.kind {
        InputKind::Video { path } => start_uri(&uri_for(path)?, rt, false),
        InputKind::Stream { url } => start_uri(url, rt, true),
        InputKind::Image { path } => {
            *rt.frame.lock() = Some(load_image(path)?);
            Ok(())
        }
        InputKind::Colour { .. } | InputKind::Title(_) | InputKind::MultiView => Ok(()),
        InputKind::TestPattern { pattern, tone } => {
            let mut d = format!(
                "videotestsrc is-live=true pattern={pattern} ! video/x-raw,width={out_w},height={out_h},framerate={fps}/1 ! {}",
                video_tail(false)
            );
            if *tone {
                d.push_str(&format!(
                    " audiotestsrc is-live=true wave=sine freq=1000 volume=0.25 ! {}",
                    audio_tail(false)
                ));
            }
            finish(launch(&d)?, rt, gst::State::Playing)
        }
        InputKind::Camera { device, caps } => {
            let dev = find_device(device, "Video/Source").ok_or_else(|| anyhow!("{}", trf!("камера «{device}» не найдена", "Kamera „{device}“ nicht gefunden", "camera “{device}” not found")))?;
            let v4l2_path = dev.properties().and_then(|p| p.get::<String>("api.v4l2.path").ok());
            let src = match v4l2_path {
                Some(path) if gst::ElementFactory::find("v4l2src").is_some() => {
                    gst::ElementFactory::make("v4l2src").property("device", path).build()?
                }
                _ => dev.create_element(None).context(tr("не удалось открыть камеру", "Kamera konnte nicht geöffnet werden", "could not open the camera"))?,
            };
            let pipeline = gst::Pipeline::new();
            let filter = gst::ElementFactory::make("capsfilter").build()?;
            if !caps.is_empty()
                && let Ok(c) = caps.parse::<gst::Caps>() {
                    filter.set_property("caps", &c);
                }
            let dec = gst::ElementFactory::make("decodebin").build()?;
            pipeline.add_many([&src, &filter, &dec])?;
            gst::Element::link_many([&src, &filter, &dec])?;
            connect_decoder(&pipeline, &dec, rt, false);
            finish(pipeline, rt, gst::State::Playing)
        }
        InputKind::AudioDevice { device } => {
            let dev = find_device(device, "Audio/Source").ok_or_else(|| anyhow!("{}", trf!("устройство «{device}» не найдено", "Gerät „{device}“ nicht gefunden", "device “{device}” not found")))?;
            let src = dev.create_element(None).context(tr("не удалось открыть аудиоустройство", "Audiogerät konnte nicht geöffnet werden", "could not open the audio device"))?;
            let pipeline = gst::Pipeline::new();
            let bin = gst::parse::bin_from_description(&format!("queue ! {}", audio_tail(false)), true)?;
            pipeline.add(&src)?;
            pipeline.add(&bin)?;
            src.link(&bin)?;
            finish(pipeline, rt, gst::State::Playing)
        }
        InputKind::Screen { monitor } => start_screen(*monitor, rt, fps),
        InputKind::Presentation(spec) => {
            crate::present::start(spec.clone(), rt.clone(), out_w, out_h);
            Ok(())
        }
    }
}

#[cfg(target_os = "windows")]
fn start_screen(monitor: u32, rt: &Arc<InputRuntime>, fps: u32) -> Result<()> {
    let d = format!(
        "d3d11screencapturesrc monitor-index={monitor} show-cursor=true ! d3d11download ! videorate ! video/x-raw,framerate={fps}/1 ! {}",
        video_tail(false)
    );
    match launch(&d) {
        Ok(p) => finish(p, rt, gst::State::Playing),
        Err(_) => {
            let d = format!(
                "gdiscreencapsrc monitor={monitor} cursor=true ! video/x-raw,framerate={fps}/1 ! {}",
                video_tail(false)
            );
            finish(launch(&d)?, rt, gst::State::Playing)
        }
    }
}

#[cfg(target_os = "linux")]
fn start_screen(_monitor: u32, rt: &Arc<InputRuntime>, fps: u32) -> Result<()> {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() && gst::ElementFactory::find("ximagesrc").is_some() {
        let d = format!(
            "ximagesrc use-damage=false show-pointer=true ! video/x-raw,framerate={fps}/1 ! {}",
            video_tail(false)
        );
        return finish(launch(&d)?, rt, gst::State::Playing);
    }
    let rt = rt.clone();
    std::thread::spawn(move || {
        if let Err(e) = pollster::block_on(portal_capture(&rt)) {
            *rt.error.lock() = Some(trf!("Захват экрана: {e}", "Bildschirmaufnahme: {e}", "Screen capture: {e}"));
        }
    });
    Ok(())
}

#[cfg(target_os = "linux")]
async fn portal_capture(rt: &Arc<InputRuntime>) -> Result<()> {
    use ashpd::desktop::PersistMode;
    use ashpd::desktop::screencast::{CursorMode, Screencast, SelectSourcesOptions, SourceType};
    use std::os::fd::AsRawFd;
    use std::time::Duration;
    let proxy = Screencast::new().await?;
    let session = proxy.create_session(Default::default()).await?;
    proxy
        .select_sources(
            &session,
            SelectSourcesOptions::default()
                .set_cursor_mode(CursorMode::EMBEDDED)
                .set_sources(SourceType::MONITOR | SourceType::WINDOW)
                .set_multiple(false)
                .set_persist_mode(PersistMode::DoNot),
        )
        .await?;
    let resp = proxy.start(&session, None, Default::default()).await?.response()?;
    let node = resp
        .streams()
        .first()
        .map(|s| s.pipe_wire_node_id())
        .ok_or_else(|| anyhow!("{}", trf!("источник не выбран", "keine Quelle ausgewählt", "no source selected")))?;
    let fd = proxy.open_pipe_wire_remote(&session, Default::default()).await?;
    let d = format!(
        "pipewiresrc fd={} path={node} do-timestamp=true keepalive-time=1000 always-copy=true ! videoconvert ! {}",
        fd.as_raw_fd(),
        video_tail(false)
    );
    finish(launch(&d)?, rt, gst::State::Playing)?;
    while !rt.closed.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(300));
    }
    let _ = session.close().await;
    drop(fd);
    Ok(())
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn start_screen(_monitor: u32, rt: &Arc<InputRuntime>, fps: u32) -> Result<()> {
    let d = format!("avfvideosrc capture-screen=true ! video/x-raw,framerate={fps}/1 ! {}", video_tail(false));
    finish(launch(&d)?, rt, gst::State::Playing)
}

pub fn missing_plugins() -> Vec<&'static str> {
    let need = [
        ("uridecodebin", "gst-plugins-base"),
        ("videotestsrc", "gst-plugins-base"),
        ("mp4mux", "gst-plugins-good"),
        ("flvmux", "gst-plugins-good"),
        ("autoaudiosink", "gst-plugins-good"),
        ("rtmp2sink", "gst-plugins-bad"),
        ("h264parse", "gst-plugins-bad"),
        ("avdec_h264", "gst-libav"),
    ];
    let mut out: Vec<&'static str> = Vec::new();
    for (el, pkg) in need {
        if gst::ElementFactory::find(el).is_none() && !out.contains(&pkg) {
            out.push(pkg);
        }
    }
    out
}
