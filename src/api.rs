use crate::i18n::tr;
use crate::input::InputKind;
use crate::compositor::Frame;
use crate::mixer::SharedViews;
use crate::studio::{Effect, OvState, Shared, Studio};
use std::collections::HashMap;
use std::sync::atomic::Ordering;

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                let hex = |c: u8| (c as char).to_digit(16);
                match (hex(b[i + 1]), hex(b[i + 2])) {
                    (Some(h), Some(l)) => {
                        out.push((h * 16 + l) as u8);
                        i += 2;
                    }
                    _ => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_query(q: &str) -> HashMap<String, String> {
    q.split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (decode(k).to_lowercase(), decode(v))
        })
        .collect()
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn state_xml(s: &Studio) -> String {
    let mut x = format!("<ferromix><version>{}</version>", env!("CARGO_PKG_VERSION"));
    x.push_str("<inputs>");
    for (n, i) in s.inputs.iter().enumerate() {
        let state = if i.rt.playing.load(Ordering::SeqCst) { "Running" } else { "Paused" };
        let slides = if matches!(i.cfg.kind, InputKind::Presentation(_)) {
            let c = i.rt.slides.lock();
            format!(" selectedIndex=\"{}\" slideCount=\"{}\"", c.index + 1, c.count)
        } else {
            String::new()
        };
        x.push_str(&format!(
            "<input key=\"{}\" number=\"{}\" type=\"{}\" title=\"{}\" error=\"{}\" state=\"{}\" muted=\"{}\" volume=\"{:.0}\" loop=\"{}\"{}>{}</input>",
            i.cfg.id,
            n + 1,
            i.cfg.kind.api_type(),
            esc(&i.cfg.name),
            esc(&i.rt.error.lock().clone().unwrap_or_default()),
            state,
            !i.cfg.audio_on,
            i.cfg.volume * 100.0,
            i.cfg.looping,
            slides,
            esc(&i.cfg.name)
        ));
    }
    x.push_str("</inputs><overlays>");
    for (k, o) in s.overlays.iter().enumerate() {
        let num = o
            .input
            .filter(|_| o.state != OvState::Off)
            .and_then(|id| s.number_of(id))
            .map(|n| n.to_string())
            .unwrap_or_default();
        x.push_str(&format!("<overlay number=\"{}\">{num}</overlay>", k + 1));
    }
    let num = |id: Option<u32>| id.and_then(|i| s.number_of(i)).map(|n| n.to_string()).unwrap_or_default();
    x.push_str(&format!(
        "</overlays><preview>{}</preview><active>{}</active><fadeToBlack>{}</fadeToBlack><recording>{}</recording><streaming>{}</streaming><multiCorder>{}</multiCorder><playList>{}</playList><audio><master volume=\"{:.0}\" muted=\"{}\" headphonesVolume=\"{:.0}\"/></audio></ferromix>",
        num(s.preview),
        num(s.program),
        s.ftb_on,
        s.outputs.record.is_some(),
        s.outputs.streaming(),
        !s.outputs.multicorder.is_empty(),
        s.playlist_active,
        s.master.volume * 100.0,
        s.master.muted,
        s.master.phones_volume * 100.0
    ));
    x
}

fn state_json(s: &Studio) -> String {
    let inputs: Vec<serde_json::Value> = s
        .inputs
        .iter()
        .enumerate()
        .map(|(n, i)| {
            serde_json::json!({
                "number": n + 1,
                "key": i.cfg.id,
                "title": i.cfg.name,
                "type": i.cfg.kind.api_type(),
                "active": s.program == Some(i.cfg.id),
                "preview": s.preview == Some(i.cfg.id),
                "audio": i.cfg.audio_on,
                "hasAudio": i.rt.has_audio.load(Ordering::SeqCst) || matches!(i.cfg.kind, InputKind::AudioDevice { .. }),
                "volume": (i.cfg.volume * 100.0).round(),
                "overlays": (0..4).filter(|k| s.overlays[*k].shows(i.cfg.id)).map(|k| k + 1).collect::<Vec<_>>(),
                "slides": matches!(i.cfg.kind, InputKind::Presentation(_)).then(|| {
                    let c = i.rt.slides.lock();
                    serde_json::json!({"index": if c.count == 0 { 0 } else { c.index + 1 }, "count": c.count, "label": c.label(), "scroll": c.scroll})
                }),
            })
        })
        .collect();
    serde_json::json!({
        "lang": crate::i18n::current().code(),
        "inputs": inputs,
        "recording": s.outputs.record.is_some(),
        "streaming": s.outputs.streaming(),
        "multiCorder": !s.outputs.multicorder.is_empty(),
        "playList": s.playlist_active,
        "fadeToBlack": s.ftb_on,
        "master": {"volume": (s.master.volume * 100.0).round(), "muted": s.master.muted},
        "transitions": s.transitions.iter().map(|t| serde_json::json!({"effect": t.effect.name(), "duration": t.duration_ms})).collect::<Vec<_>>(),
    })
    .to_string()
}

fn call(s: &mut Studio, f: &str, q: &HashMap<String, String>) -> Result<(), String> {
    let input = || -> Result<u32, String> {
        let key = q.get("input").ok_or(tr("Не указан параметр Input", "Parameter Input fehlt", "Parameter Input is missing"))?;
        s.resolve(key).ok_or_else(|| trf!("Вход «{key}» не найден", "Eingang „{key}“ nicht gefunden", "Input “{key}” not found"))
    };
    let target = || -> Option<u32> { q.get("input").and_then(|k| s.resolve(k)) };
    let value = q.get("value").cloned().unwrap_or_default();
    let num = |d: f32| value.trim().parse::<f32>().unwrap_or(d);
    let dur = q.get("duration").and_then(|d| d.parse::<u32>().ok());
    let fl = f.to_lowercase();
    if let Some(e) = Effect::from_name(&fl) {
        if let Some(id) = target() {
            s.preview = Some(id);
        }
        let ms = dur.unwrap_or_else(|| s.transitions.iter().find(|t| t.effect == e).map(|t| t.duration_ms).unwrap_or(500));
        if e == Effect::Cut {
            s.cut();
        } else {
            s.transition(e, ms);
        }
        return Ok(());
    }
    if let Some(n) = fl.strip_prefix("transition").and_then(|n| n.parse::<usize>().ok())
        && (1..=4).contains(&n) {
            s.transition_slot(n - 1);
            return Ok(());
        }
    if let Some(rest) = fl.strip_prefix("overlayinput") {
        if rest == "alloff" {
            s.overlays_off();
            return Ok(());
        }
        let ch = rest.chars().next().and_then(|c| c.to_digit(10)).ok_or(tr("Неверный номер оверлея", "Ungültige Overlay-Nummer", "Invalid overlay number"))? as usize;
        if !(1..=4).contains(&ch) {
            return Err(tr("Номер оверлея 1..4", "Overlay-Nummer 1..4", "Overlay number 1..4").into());
        }
        let ch = ch - 1;
        match &rest[1..] {
            "" => {
                let id = input()?;
                s.overlay_toggle(ch, id);
            }
            "in" => {
                let id = input()?;
                s.overlay_in(ch, id);
            }
            "out" | "off" => s.overlay_out(ch),
            _ => return Err(trf!("Неизвестная функция {f}", "Unbekannte Funktion {f}", "Unknown function {f}")),
        }
        return Ok(());
    }
    match fl.as_str() {
        "checkupdate" => crate::update::check(true),
        "cutdirect" | "activeinput" => {
            let id = input()?;
            s.cut_to(id);
        }
        "quickplay" => {
            let id = input()?;
            s.quick_play(id);
        }
        "previewinput" => {
            let id = input()?;
            s.set_preview(id);
        }
        "previewinputnext" => s.preview_step(1),
        "previewinputprevious" => s.preview_step(-1),
        "fadetoblack" => s.toggle_ftb(),
        "startrecording" => s.start_record(),
        "stoprecording" => s.stop_record(),
        "startstoprecording" => s.toggle_record(),
        "startstreaming" => {
            if !s.outputs.streaming() {
                s.toggle_streaming()
            }
        }
        "stopstreaming" => {
            if s.outputs.streaming() {
                s.toggle_streaming()
            }
        }
        "startstopstreaming" => s.toggle_streaming(),
        "startmulticorder" => {
            if s.outputs.multicorder.is_empty() {
                s.toggle_multicorder()
            }
        }
        "stopmulticorder" => {
            if !s.outputs.multicorder.is_empty() {
                s.toggle_multicorder()
            }
        }
        "snapshot" => s.snapshot_request = true,
        "nextitem" | "previousitem" | "selectindex" | "lastitem" | "scrollup" | "scrolldown" | "setscroll" => {
            let id = match q.get("input") {
                Some(_) => input()?,
                None => s.slide_target().ok_or(tr("Нет входа-презентации в эфире или предпросмотре", "Keine Präsentation in Programm oder Vorschau", "No presentation in program or preview"))?,
            };
            let i = s.find(id).ok_or(tr("Вход не найден", "Eingang nicht gefunden", "Input not found"))?;
            if !matches!(i.cfg.kind, InputKind::Presentation(_)) {
                return Err(tr("Вход не является презентацией", "Eingang ist keine Präsentation", "Input is not a presentation").into());
            }
            let mut c = i.rt.slides.lock();
            match fl.as_str() {
                "nextitem" => c.next(),
                "previousitem" => c.prev(),
                "lastitem" => c.last(),
                "selectindex" => c.goto((num(1.0).max(1.0) as usize) - 1),
                "scrollup" => c.scroll_by(-1.0),
                "scrolldown" => c.scroll_by(1.0),
                _ => {
                    c.scroll = (num(0.0) / 100.0).clamp(0.0, 1.0);
                    c.since = std::time::Instant::now();
                }
            }
        }
        "startplaylist" => s.playlist_start(),
        "stopplaylist" => s.playlist_stop(),
        "nextplaylistentry" => s.playlist_next(),
        "play" | "pause" | "playpause" | "restart" | "loopon" | "loopoff" | "setposition" => {
            let id = input()?;
            let i = s.find_mut(id).ok_or(tr("Вход не найден", "Eingang nicht gefunden", "Input not found"))?;
            let rt = i.rt.clone();
            match fl.as_str() {
                "play" => rt.play(),
                "pause" => rt.pause(),
                "playpause" => {
                    if rt.playing.load(Ordering::SeqCst) {
                        rt.pause()
                    } else {
                        rt.play()
                    }
                }
                "restart" => rt.restart(),
                "setposition" => rt.seek_secs(num(0.0) as f64 / 1000.0),
                _ => {
                    let on = fl == "loopon";
                    i.cfg.looping = on;
                    rt.looping.store(on, Ordering::SeqCst);
                }
            }
        }
        "setvolume" | "audioon" | "audiooff" | "audio" | "setbalance" | "audioautoon" | "audioautooff" | "solo" => {
            let id = input()?;
            let i = s.find_mut(id).ok_or(tr("Вход не найден", "Eingang nicht gefunden", "Input not found"))?;
            match fl.as_str() {
                "setvolume" => i.cfg.volume = (num(100.0) / 100.0).clamp(0.0, 1.0),
                "audioon" => i.cfg.audio_on = true,
                "audiooff" => i.cfg.audio_on = false,
                "audio" => i.cfg.audio_on = !i.cfg.audio_on,
                "setbalance" => i.cfg.balance = num(0.0).clamp(-1.0, 1.0),
                "audioautoon" => i.cfg.audio_auto = true,
                "audioautooff" => i.cfg.audio_auto = false,
                _ => i.cfg.solo = !i.cfg.solo,
            }
        }
        "setmastervolume" => s.master.volume = (num(100.0) / 100.0).clamp(0.0, 1.0),
        "masteraudioon" => s.master.muted = false,
        "masteraudiooff" => s.master.muted = true,
        "setheadphonesvolume" => s.master.phones_volume = (num(80.0) / 100.0).clamp(0.0, 1.0),
        "settext" | "startcountdown" | "stopcountdown" | "resetcountdown" | "setcountdown" => {
            let id = input()?;
            let i = s.find_mut(id).ok_or(tr("Вход не найден", "Eingang nicht gefunden", "Input not found"))?;
            let InputKind::Title(spec) = &mut i.cfg.kind else { return Err(tr("Вход не является титром", "Eingang ist kein Titel", "Input is not a title").into()) };
            match fl.as_str() {
                "settext" => spec.text = value.clone(),
                "setcountdown" => spec.countdown_secs = num(300.0).max(0.0) as u32,
                "startcountdown" => i.rt.countdown.lock().start(),
                "stopcountdown" => i.rt.countdown.lock().stop(),
                _ => i.rt.countdown.lock().reset(),
            }
        }
        "setzoom" | "setpanx" | "setpany" | "setalpha" => {
            let id = input()?;
            let i = s.find_mut(id).ok_or(tr("Вход не найден", "Eingang nicht gefunden", "Input not found"))?;
            match fl.as_str() {
                "setzoom" => i.cfg.pos.zoom = num(1.0).clamp(0.01, 5.0),
                "setpanx" => i.cfg.pos.pan_x = num(0.0).clamp(-2.0, 2.0),
                "setpany" => i.cfg.pos.pan_y = num(0.0).clamp(-2.0, 2.0),
                _ => i.cfg.color.opacity = (num(255.0) / 255.0).clamp(0.0, 1.0),
            }
        }
        "addinput" => {
            let (t, arg) = value.split_once('|').unwrap_or((value.as_str(), ""));
            let arg = arg.trim().to_string();
            let kind = match t.trim().to_lowercase().as_str() {
                "video" => InputKind::Video { path: arg },
                "image" => InputKind::Image { path: arg },
                "colour" | "color" => {
                    let h = arg.trim_start_matches('#');
                    let c = |i: usize| h.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok()).unwrap_or(0);
                    InputKind::Colour { color: [c(0), c(2), c(4), 255] }
                }
                "title" | "gt" => InputKind::Title(crate::input::TitleSpec { text: arg, ..Default::default() }),
                "clock" => InputKind::Title(crate::dialogs::clock_spec()),
                "ticker" => InputKind::Title(crate::input::TitleSpec { text: arg, ticker: true, vpos: crate::input::VPos::Bottom, font_size: 48.0, ..Default::default() }),
                "test" => InputKind::TestPattern { pattern: if arg.is_empty() { "smpte".into() } else { arg }, tone: true },
                "stream" => InputKind::Stream { url: arg },
                "audio" => InputKind::AudioDevice { device: arg },
                "capture" | "camera" => InputKind::Camera { device: arg, caps: String::new() },
                "desktop" | "screen" => InputKind::Screen { monitor: arg.parse().unwrap_or(0) },
                "virtual" | "multiview" => InputKind::MultiView,
                "presentation" | "powerpoint" | "pdf" | "web" | "browser" | "slides" => {
                    let items: Vec<String> = arg.split('|').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
                    if items.is_empty() {
                        return Err(tr("Value=Presentation|файл_или_адрес|…", "Value=Presentation|Datei_oder_Adresse|…", "Value=Presentation|file_or_address|…").into());
                    }
                    InputKind::Presentation(crate::input::PresentSpec { items, ..Default::default() })
                }
                other => return Err(trf!("Неизвестный тип входа {other}", "Unbekannter Eingangstyp {other}", "Unknown input type {other}")),
            };
            let name = q.get("title").cloned();
            s.add_input(kind, name);
        }
        "removeinput" => {
            let id = input()?;
            s.remove_input(id);
        }
        "setlayer" | "setmultiviewoverlay" => {
            let id = input()?;
            let (idx, key) = value.split_once(',').ok_or(tr("Value=номер_слоя,вход", "Value=Ebenennummer,Eingang", "Value=layer_number,input"))?;
            let idx: usize = idx.trim().parse::<usize>().map_err(|_| tr("номер слоя", "Ebenennummer", "layer number"))?.max(1) - 1;
            let other = s.resolve(key).ok_or(tr("Вход слоя не найден", "Eingang der Ebene nicht gefunden", "Layer input not found"))?;
            let i = s.find_mut(id).ok_or(tr("Вход не найден", "Eingang nicht gefunden", "Input not found"))?;
            while i.cfg.layers.len() <= idx {
                let n = i.cfg.layers.len() as f32;
                i.cfg.layers.push(crate::input::Layer {
                    input: other,
                    pos: crate::input::Position { zoom: 0.3, pan_x: 0.31, pan_y: -0.31 + n * 0.2, ..Default::default() },
                    enabled: true,
                });
            }
            i.cfg.layers[idx].input = other;
            i.cfg.layers[idx].enabled = true;
        }
        "setfader" => s.set_tbar(num(0.0) / 255.0),
        "setcrop" => {
            let id = input()?;
            let v: Vec<f32> = value.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            if v.len() != 4 {
                return Err(tr("Value=слева,сверху,справа,снизу (0..1)", "Value=links,oben,rechts,unten (0..1)", "Value=left,top,right,bottom (0..1)").into());
            }
            let i = s.find_mut(id).ok_or(tr("Вход не найден", "Eingang nicht gefunden", "Input not found"))?;
            i.cfg.pos.crop = [v[0].clamp(0.0, 1.0), v[1].clamp(0.0, 1.0), v[2].clamp(0.0, 1.0), v[3].clamp(0.0, 1.0)];
        }
        "setbrightness" | "setcontrast" | "setsaturation" => {
            let id = input()?;
            let i = s.find_mut(id).ok_or(tr("Вход не найден", "Eingang nicht gefunden", "Input not found"))?;
            match fl.as_str() {
                "setbrightness" => i.cfg.color.brightness = num(0.0).clamp(-1.0, 1.0),
                "setcontrast" => i.cfg.color.contrast = num(1.0).clamp(0.0, 3.0),
                _ => i.cfg.color.saturation = num(1.0).clamp(0.0, 3.0),
            }
        }
        "chromakeyon" | "chromakeyoff" | "setchromakeycolor" | "setchromakeytolerance" => {
            let id = input()?;
            let i = s.find_mut(id).ok_or(tr("Вход не найден", "Eingang nicht gefunden", "Input not found"))?;
            match fl.as_str() {
                "chromakeyon" => i.cfg.chroma.enabled = true,
                "chromakeyoff" => i.cfg.chroma.enabled = false,
                "setchromakeytolerance" => i.cfg.chroma.tolerance = num(0.12).clamp(0.0, 1.0),
                _ => {
                    let h = value.trim().trim_start_matches('#');
                    let c = |k: usize| h.get(k..k + 2).and_then(|x| u8::from_str_radix(x, 16).ok());
                    match (c(0), c(2), c(4)) {
                        (Some(r), Some(g), Some(b)) => i.cfg.chroma.key = [r, g, b],
                        _ => return Err("Value=RRGGBB".into()),
                    }
                }
            }
        }
        "playlistadd" => {
            let id = input()?;
            let secs = num(0.0).max(0.0);
            s.playlist.entries.push(crate::studio::PlaylistEntry { input: id, duration_s: secs });
        }
        "playlistclear" => {
            s.playlist_active = false;
            s.playlist.entries.clear();
        }
        "multicorderadd" | "multicorderremove" => {
            let id = input()?;
            s.outputs.mc_inputs.retain(|x| *x != id);
            if fl == "multicorderadd" {
                s.outputs.mc_inputs.push(id);
            }
        }
        "setstreamurl" => {
            let (n, url) = value.split_once(',').ok_or(tr("Value=номер,адрес", "Value=Nummer,Adresse", "Value=number,address"))?;
            let n: usize = n.trim().parse::<usize>().map_err(|_| tr("номер направления 1..3", "Zielnummer 1..3", "destination number 1..3"))?;
            if !(1..=3).contains(&n) {
                return Err(tr("номер направления 1..3", "Zielnummer 1..3", "destination number 1..3").into());
            }
            let d = &mut s.settings.streams[n - 1];
            d.url = url.trim().to_string();
            d.key = q.get("key").cloned().unwrap_or_default();
            d.enabled = !d.url.is_empty();
        }
        "setrecordformat" => {
            s.settings.container = match value.trim().to_lowercase().as_str() {
                "mp4" => crate::studio::Container::Mp4,
                "mkv" => crate::studio::Container::Mkv,
                "flv" => crate::studio::Container::Flv,
                "ts" => crate::studio::Container::Ts,
                _ => return Err("Value=mp4|mkv|flv|ts".into()),
            }
        }
        "startvirtualcamera" | "stopvirtualcamera" => {
            if s.outputs.vcam.is_some() != (fl == "startvirtualcamera") {
                s.toggle_vcam();
            }
        }
        "savepreset" | "openpreset" => {
            let path = std::path::PathBuf::from(value.trim());
            if value.trim().is_empty() {
                return Err(tr("Value=путь к файлу .fmx", "Value=Pfad zur .fmx-Datei", "Value=path to the .fmx file").into());
            }
            if fl == "savepreset" {
                crate::preset::save_preset(&path, &s.to_preset()).map_err(|e| format!("{e:#}"))?;
                s.preset_path = Some(path);
            } else {
                let p = crate::preset::load_preset(&path).map_err(|e| format!("{e:#}"))?;
                s.apply_preset(p);
                s.preset_path = Some(path);
            }
        }
        "setinputname" => {
            let id = input()?;
            if let Some(i) = s.find_mut(id) {
                i.cfg.name = value.clone();
            }
        }
        _ => return Err(trf!("Неизвестная функция {f}", "Unbekannte Funktion {f}", "Unknown function {f}")),
    }
    Ok(())
}

const PAGE: &str = include_str!("web.html");

pub const DISCOVERY_PORT: u16 = 53588;

pub fn host_name() -> String {
    std::env::var("COMPUTERNAME")
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string()))
        .or_else(|| std::env::var("HOSTNAME").ok())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "FerroMix".into())
}

pub fn local_ips() -> Vec<std::net::Ipv4Addr> {
    let virt = ["docker", "br-", "veth", "virbr", "vethernet", "virtualbox", "vmware", "vbox", "tun", "tap", "wg", "clash", "zerotier", "tailscale", "hyper-v", "loopback", "lo"];
    let mut v: Vec<(u32, std::net::Ipv4Addr)> = local_ip_address::list_afinet_netifas()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(name, ip)| match ip {
            std::net::IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_link_local() && !ip.is_unspecified() => {
                let o = ip.octets();
                let range = if o[0] == 192 && o[1] == 168 {
                    0
                } else if o[0] == 10 {
                    1
                } else if o[0] == 172 && (16..32).contains(&o[1]) {
                    2
                } else if o[0] == 198 && (o[1] == 18 || o[1] == 19) {
                    9
                } else {
                    5
                };
                let n = name.to_lowercase();
                let penalty = if virt.iter().any(|x| n.starts_with(x) || n.contains(x)) { 10 } else { 0 };
                Some((range + penalty, ip))
            }
            _ => None,
        })
        .collect();
    v.sort_by_key(|x| x.0);
    let mut out: Vec<std::net::Ipv4Addr> = Vec::new();
    for (_, ip) in v {
        if !out.contains(&ip) {
            out.push(ip);
        }
    }
    out
}

pub fn new_pin() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    h.write_u32(std::process::id());
    format!("{:06}", h.finish() % 1_000_000)
}

fn info_json(s: &Studio, port: u16) -> String {
    serde_json::json!({
        "app": "FerroMix",
        "version": env!("CARGO_PKG_VERSION"),
        "name": host_name(),
        "port": port,
        "pin": s.settings.remote_pin_enabled && !s.settings.remote_pin.is_empty(),
        "lang": crate::i18n::current().code(),
        "addresses": local_ips().iter().map(|i| i.to_string()).collect::<Vec<_>>(),
    })
    .to_string()
}

fn jpeg(f: &Frame, width: u32, quality: u8) -> Option<Vec<u8>> {
    let img = image::RgbaImage::from_raw(f.w, f.h, f.data.to_vec())?;
    let w = width.clamp(64, 1920).min(f.w.max(1));
    let h = ((f.h as u64 * w as u64) / f.w.max(1) as u64).max(1) as u32;
    let small = if w == f.w { img } else { image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle) };
    let rgb = image::DynamicImage::ImageRgba8(small).to_rgb8();
    let mut out = Vec::new();
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality.clamp(20, 95));
    enc.encode_image(&rgb).ok()?;
    Some(out)
}

fn authorized(req: &tiny_http::Request, q: &HashMap<String, String>, studio: &Shared) -> bool {
    if req.remote_addr().is_some_and(|a| a.ip().is_loopback()) {
        return true;
    }
    let (enabled, pin) = {
        let s = studio.lock();
        (s.settings.remote_pin_enabled, s.settings.remote_pin.clone())
    };
    if !enabled || pin.is_empty() {
        return true;
    }
    let header = req
        .headers()
        .iter()
        .find(|h| h.field.equiv("X-FerroMix-Pin"))
        .map(|h| h.value.as_str().trim().to_string());
    header.as_deref() == Some(pin.as_str()) || q.get("pin").map(|p| p.trim()) == Some(pin.as_str())
}

fn spawn_discovery(studio: Shared, port: u16) {
    std::thread::Builder::new()
        .name("ferromix-discovery".into())
        .spawn(move || {
            let Ok(sock) = std::net::UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)) else { return };
            let mut buf = [0u8; 256];
            loop {
                let Ok((n, from)) = sock.recv_from(&mut buf) else { continue };
                if !buf[..n].starts_with(b"FERROMIX_DISCOVER") {
                    continue;
                }
                let reply = info_json(&studio.lock(), port);
                let _ = sock.send_to(reply.as_bytes(), from);
            }
        })
        .ok();
}

pub fn spawn(studio: Shared, views: SharedViews, port: u16) {
    std::thread::Builder::new()
        .name("ferromix-api".into())
        .spawn(move || {
            let mut found = None;
            for p in port..port.saturating_add(10) {
                if let Ok(srv) = tiny_http::Server::http(("0.0.0.0", p)) {
                    found = Some((srv, p));
                    break;
                }
            }
            let Some((server, port)) = found else {
                studio.lock().log(trf!("Веб-API: порты {port}…{} заняты", "Web-API: Ports {port}…{} sind belegt", "Web API: ports {port}…{} are in use", port.saturating_add(9)));
                return;
            };
            {
                let mut s = studio.lock();
                s.api_url = Some(format!("http://localhost:{port}/"));
                s.api_port_actual = Some(port);
                s.log(trf!("Веб-контроллер: http://localhost:{port}/", "Web-Controller: http://localhost:{port}/", "Web controller: http://localhost:{port}/"));
            }
            spawn_discovery(studio.clone(), port);
            for req in server.incoming_requests() {
                let url = req.url().to_string();
                let (path, query) = url.split_once('?').unwrap_or((&url, ""));
                let q = parse_query(query);
                let path = path.trim_end_matches('/').to_string();
                let open = matches!(path.as_str(), "" | "/index.html" | "/api/info");
                let text = |s: String, ct: &'static str, code: u16| (s.into_bytes(), ct, code);
                let (body, ctype, code): (Vec<u8>, &str, u16) = if !open && !authorized(&req, &q, &studio) {
                    text(tr("Нужен PIN", "PIN erforderlich", "PIN required").to_string(), "text/plain; charset=utf-8", 401)
                } else {
                    match path.as_str() {
                        "" | "/index.html" => text(PAGE.to_string(), "text/html; charset=utf-8", 200),
                        "/api/info" => text(info_json(&studio.lock(), port), "application/json; charset=utf-8", 200),
                        "/api" | "/API" => {
                            let mut s = studio.lock();
                            match q.get("function") {
                                None => text(state_xml(&s), "text/xml; charset=utf-8", 200),
                                Some(f) => match call(&mut s, f, &q) {
                                    Ok(()) => text("Function completed successfully.".to_string(), "text/plain; charset=utf-8", 200),
                                    Err(e) => text(e, "text/plain; charset=utf-8", 500),
                                },
                            }
                        }
                        "/api/json" => text(state_json(&studio.lock()), "application/json; charset=utf-8", 200),
                        "/api/update" => text(crate::update::status_json(), "application/json; charset=utf-8", 200),
                        "/api/log" => {
                            let s = studio.lock();
                            let t = s.log.iter().map(|(t, m)| format!("{t} {m}\n")).collect::<String>();
                            text(t, "text/plain; charset=utf-8", 200)
                        }
                        "/api/frame" | "/api/thumb" => {
                            let w = q.get("w").and_then(|v| v.parse().ok()).unwrap_or(480);
                            let quality = q.get("q").and_then(|v| v.parse().ok()).unwrap_or(70);
                            let frame = if path == "/api/frame" {
                                let v = views.lock();
                                match q.get("src").map(|s| s.to_lowercase()).as_deref() {
                                    Some("preview") => v.preview.clone(),
                                    _ => v.program.clone(),
                                }
                            } else {
                                let id = q.get("input").and_then(|k| studio.lock().resolve(k));
                                id.and_then(|id| views.lock().thumbs.get(&id).cloned())
                            };
                            match frame.and_then(|f| jpeg(&f, w, quality)) {
                                Some(b) => (b, "image/jpeg", 200),
                                None => text("No frame".into(), "text/plain; charset=utf-8", 404),
                            }
                        }
                        _ => text("Not found".to_string(), "text/plain; charset=utf-8", 404),
                    }
                };
                let header = tiny_http::Header::from_bytes(&b"Content-Type"[..], ctype.as_bytes()).unwrap();
                let cors = tiny_http::Header::from_bytes(&b"Access-Control-Allow-Origin"[..], &b"*"[..]).unwrap();
                let cors_h = tiny_http::Header::from_bytes(&b"Access-Control-Allow-Headers"[..], &b"X-FerroMix-Pin"[..]).unwrap();
                let nocache = tiny_http::Header::from_bytes(&b"Cache-Control"[..], &b"no-store"[..]).unwrap();
                let resp = tiny_http::Response::from_data(body)
                    .with_status_code(code)
                    .with_header(header)
                    .with_header(cors)
                    .with_header(cors_h)
                    .with_header(nocache);
                let _ = req.respond(resp);
            }
        })
        .expect("api thread");
}
