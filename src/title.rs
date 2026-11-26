use crate::compositor::Frame;
use crate::input::{HAlign, InputRuntime, TitleSpec, VPos};
use ab_glyph::{Font, FontArc, Glyph, PxScale, ScaleFont, point};
use std::sync::OnceLock;

pub fn font_candidates(bold: bool) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    if cfg!(windows) {
        let win = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
        let names: &[&str] = if bold { &["segoeuib.ttf", "arialbd.ttf"] } else { &["segoeui.ttf", "arial.ttf"] };
        for n in names {
            v.push(format!("{win}\\Fonts\\{n}"));
        }
    } else {
        let names: &[&str] = if bold {
            &[
                "/usr/share/fonts/noto/NotoSans-Bold.ttf",
                "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
                "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
                "/usr/share/fonts/liberation/LiberationSans-Bold.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
            ]
        } else {
            &[
                "/usr/share/fonts/noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/TTF/DejaVuSans.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            ]
        };
        v.extend(names.iter().map(|s| s.to_string()));
    }
    v
}

pub fn font_bytes(bold: bool) -> Option<Vec<u8>> {
    font_candidates(bold).iter().find_map(|p| std::fs::read(p).ok())
}

fn fonts() -> &'static Option<(FontArc, FontArc)> {
    static F: OnceLock<Option<(FontArc, FontArc)>> = OnceLock::new();
    F.get_or_init(|| {
        let load = |b: bool| font_bytes(b).and_then(|d| FontArc::try_from_vec(d).ok());
        let regular = load(false)?;
        let bold = load(true).unwrap_or_else(|| regular.clone());
        Some((regular, bold))
    })
}

pub fn expand(text: &str, rt: &InputRuntime, spec: &TitleSpec) -> String {
    if !text.contains('{') {
        return text.to_string();
    }
    let now = chrono::Local::now();
    let mut s = text
        .replace("{time}", &now.format("%H:%M:%S").to_string())
        .replace("{hm}", &now.format("%H:%M").to_string())
        .replace("{date}", &now.format("%d.%m.%Y").to_string());
    if s.contains("{countdown}") || s.contains("{elapsed}") {
        let el = rt.countdown.lock().total_elapsed().as_secs();
        let left = (spec.countdown_secs as u64).saturating_sub(el);
        let f = |t: u64| {
            if t >= 3600 {
                format!("{}:{:02}:{:02}", t / 3600, (t / 60) % 60, t % 60)
            } else {
                format!("{:02}:{:02}", t / 60, t % 60)
            }
        };
        s = s.replace("{countdown}", &f(left)).replace("{elapsed}", &f(el));
    }
    s
}

fn layout_line(font: &FontArc, scale: PxScale, text: &str) -> (Vec<Glyph>, f32) {
    let sf = font.as_scaled(scale);
    let mut x = 0.0;
    let mut prev = None;
    let mut v = Vec::new();
    for ch in text.chars() {
        let id = sf.glyph_id(ch);
        if let Some(p) = prev {
            x += sf.kern(p, id);
        }
        v.push(id.with_scale_and_position(scale, point(x, 0.0)));
        x += sf.h_advance(id);
        prev = Some(id);
    }
    (v, x)
}

fn blend(buf: &mut [u8], w: u32, h: u32, x: i32, y: i32, c: [u8; 4], cov: f32) {
    if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
        return;
    }
    let a = cov.clamp(0.0, 1.0) * c[3] as f32 / 255.0;
    if a <= 0.0 {
        return;
    }
    let i = (y as usize * w as usize + x as usize) * 4;
    let da = buf[i + 3] as f32 / 255.0;
    let oa = a + da * (1.0 - a);
    if oa <= 0.0 {
        return;
    }
    for k in 0..3 {
        let v = (c[k] as f32 * a + buf[i + k] as f32 * da * (1.0 - a)) / oa;
        buf[i + k] = v.clamp(0.0, 255.0) as u8;
    }
    buf[i + 3] = (oa * 255.0) as u8;
}

fn fill_rect(buf: &mut [u8], w: u32, h: u32, x: f32, y: f32, rw: f32, rh: f32, c: [u8; 4]) {
    let x0 = x.max(0.0) as i32;
    let y0 = y.max(0.0) as i32;
    let x1 = ((x + rw) as i32).min(w as i32);
    let y1 = ((y + rh) as i32).min(h as i32);
    for yy in y0..y1 {
        for xx in x0..x1 {
            blend(buf, w, h, xx, yy, c, 1.0);
        }
    }
}

fn draw_glyphs(buf: &mut [u8], w: u32, h: u32, font: &FontArc, glyphs: &[Glyph], ox: f32, oy: f32, c: [u8; 4]) {
    for g in glyphs {
        let mut g2 = g.clone();
        g2.position = point(g.position.x + ox, g.position.y + oy);
        if let Some(o) = font.outline_glyph(g2) {
            let bb = o.px_bounds();
            o.draw(|gx, gy, cov| {
                blend(buf, w, h, bb.min.x as i32 + gx as i32, bb.min.y as i32 + gy as i32, c, cov);
            });
        }
    }
}

fn draw_styled(buf: &mut [u8], w: u32, h: u32, font: &FontArc, glyphs: &[Glyph], x: f32, y: f32, spec: &TitleSpec, k: f32) {
    if spec.shadow {
        let d = (3.0 * k).max(1.0);
        draw_glyphs(buf, w, h, font, glyphs, x + d, y + d, [0, 0, 0, 170]);
    }
    if spec.outline > 0.0 {
        let o = (spec.outline * k).max(1.0);
        for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (-0.7, -0.7), (0.7, -0.7), (-0.7, 0.7), (0.7, 0.7)] {
            draw_glyphs(buf, w, h, font, glyphs, x + dx * o, y + dy * o, spec.outline_color);
        }
    }
    draw_glyphs(buf, w, h, font, glyphs, x, y, spec.color);
}

pub fn render_block(spec: &TitleSpec, text: &str, w: u32, h: u32) -> Frame {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let Some((reg, bold)) = fonts() else { return Frame::new(w, h, buf) };
    let font = if spec.bold { bold } else { reg };
    let k = h as f32 / 1080.0;
    let scale = PxScale::from((spec.font_size * k).max(4.0));
    let sf = font.as_scaled(scale);
    let line_h = sf.height() + sf.line_gap();
    let lines: Vec<(Vec<Glyph>, f32)> = text.lines().map(|l| layout_line(font, scale, l)).collect();
    if lines.is_empty() {
        return Frame::new(w, h, buf);
    }
    let block_w = lines.iter().map(|l| l.1).fold(0.0, f32::max);
    let block_h = line_h * lines.len() as f32;
    let (wf, hf) = (w as f32, h as f32);
    let margin = 0.05 * wf;
    let pad = 0.35 * scale.y;
    let bx = match spec.align {
        HAlign::Left => margin + pad,
        HAlign::Center => (wf - block_w) / 2.0,
        HAlign::Right => wf - margin - pad - block_w,
    };
    let by = match spec.vpos {
        VPos::Top => hf * 0.06 + pad,
        VPos::Center => (hf - block_h) / 2.0,
        VPos::LowerThird => (hf * 0.8 - block_h / 2.0).min(hf - block_h - pad - hf * 0.04),
        VPos::Bottom => hf - hf * 0.06 - pad - block_h,
    };
    if spec.bg_enabled {
        fill_rect(&mut buf, w, h, bx - pad, by - pad * 0.6, block_w + 2.0 * pad, block_h + 1.2 * pad, spec.bg_color);
    }
    for (i, (glyphs, lw)) in lines.iter().enumerate() {
        let lx = match spec.align {
            HAlign::Left => bx,
            HAlign::Center => (wf - lw) / 2.0,
            HAlign::Right => bx + block_w - lw,
        };
        let base = by + i as f32 * line_h + sf.ascent();
        draw_styled(&mut buf, w, h, font, glyphs, lx, base, spec, k);
    }
    Frame::new(w, h, buf)
}

pub fn render_strip(spec: &TitleSpec, text: &str, out_h: u32) -> Option<Frame> {
    let (reg, bold) = fonts().as_ref()?;
    let font = if spec.bold { bold } else { reg };
    let k = out_h as f32 / 1080.0;
    let scale = PxScale::from((spec.font_size * k).max(4.0));
    let sf = font.as_scaled(scale);
    let line = text.lines().collect::<Vec<_>>().join("   •   ");
    let (glyphs, lw) = layout_line(font, scale, &line);
    let pad = 0.3 * scale.y;
    let sw = (lw + 2.0 * pad + spec.outline * k * 2.0).ceil().max(1.0) as u32;
    let sh = (sf.height() + 2.0 * pad).ceil().max(1.0) as u32;
    let mut buf = vec![0u8; (sw * sh * 4) as usize];
    draw_styled(&mut buf, sw, sh, font, &glyphs, pad, pad + sf.ascent(), spec, k);
    Some(Frame::new(sw, sh, buf))
}
