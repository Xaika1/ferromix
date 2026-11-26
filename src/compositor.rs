use rayon::prelude::*;
use std::sync::Arc;

#[derive(Clone)]
pub struct Frame {
    pub w: u32,
    pub h: u32,
    pub data: Arc<Vec<u8>>,
}

impl Frame {
    pub fn new(w: u32, h: u32, data: Vec<u8>) -> Self {
        Self { w, h, data: Arc::new(data) }
    }

    pub fn solid(w: u32, h: u32, c: [u8; 4]) -> Self {
        Self::new(w, h, c.repeat((w * h) as usize))
    }
}

pub struct Canvas {
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
}

impl Canvas {
    pub fn new(w: u32, h: u32) -> Self {
        Self { w, h, data: [0u8, 0, 0, 255].repeat((w * h) as usize) }
    }

    pub fn into_frame(self) -> Frame {
        Frame::new(self.w, self.h, self.data)
    }

    pub fn darken(&mut self, k: f32) {
        let k = (k.clamp(0.0, 1.0) * 256.0) as u32;
        if k >= 256 {
            return;
        }
        self.data.par_chunks_mut(self.w as usize * 4).for_each(|row| {
            for p in row.as_chunks_mut::<4>().0 {
                p[0] = ((p[0] as u32 * k) >> 8) as u8;
                p[1] = ((p[1] as u32 * k) >> 8) as u8;
                p[2] = ((p[2] as u32 * k) >> 8) as u8;
            }
        });
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn full(w: u32, h: u32) -> Self {
        Self::new(0.0, 0.0, w as f32, h as f32)
    }

    pub fn scaled(self, s: f32) -> Self {
        let cx = self.x + self.w / 2.0;
        let cy = self.y + self.h / 2.0;
        let w = self.w * s;
        let h = self.h * s;
        Self::new(cx - w / 2.0, cy - h / 2.0, w, h)
    }

    pub fn offset(self, dx: f32, dy: f32) -> Self {
        Self::new(self.x + dx, self.y + dy, self.w, self.h)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ChromaFx {
    pub key: [f32; 3],
    pub tolerance: f32,
    pub softness: f32,
    pub spill: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Fx {
    pub opacity: f32,
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub chroma: Option<ChromaFx>,
}

impl Default for Fx {
    fn default() -> Self {
        Self { opacity: 1.0, brightness: 0.0, contrast: 1.0, saturation: 1.0, chroma: None }
    }
}

impl Fx {
    pub fn opacity(o: f32) -> Self {
        Self { opacity: o, ..Default::default() }
    }

    fn plain(&self) -> bool {
        self.chroma.is_none()
            && self.brightness.abs() < 0.001
            && (self.contrast - 1.0).abs() < 0.001
            && (self.saturation - 1.0).abs() < 0.001
    }
}

#[inline]
fn cbcr(r: f32, g: f32, b: f32) -> (f32, f32) {
    (-0.168_736 * r - 0.331_264 * g + 0.5 * b, 0.5 * r - 0.418_688 * g - 0.081_312 * b)
}

struct Prepared {
    fx: Fx,
    key_cbcr: (f32, f32),
    key_dom: usize,
}

impl Prepared {
    fn new(fx: &Fx) -> Self {
        let (key_cbcr, key_dom) = match &fx.chroma {
            Some(c) => {
                let k = c.key;
                let dom = if k[1] >= k[0] && k[1] >= k[2] {
                    1
                } else if k[2] >= k[0] {
                    2
                } else {
                    0
                };
                (cbcr(k[0], k[1], k[2]), dom)
            }
            None => ((0.0, 0.0), 1),
        };
        Self { fx: *fx, key_cbcr, key_dom }
    }

    #[inline]
    fn shade(&self, px: &[u8]) -> ([f32; 3], f32) {
        let mut c = [px[0] as f32 / 255.0, px[1] as f32 / 255.0, px[2] as f32 / 255.0];
        let mut a = px[3] as f32 / 255.0;
        if let Some(ch) = &self.fx.chroma {
            let (cb, cr) = cbcr(c[0], c[1], c[2]);
            let d = ((cb - self.key_cbcr.0).powi(2) + (cr - self.key_cbcr.1).powi(2)).sqrt();
            let k = ((d - ch.tolerance) / ch.softness.max(0.001)).clamp(0.0, 1.0);
            a *= k;
            if ch.spill > 0.0 {
                let i = self.key_dom;
                let o = [c[(i + 1) % 3], c[(i + 2) % 3]];
                let limit = o[0].max(o[1]);
                if c[i] > limit {
                    c[i] = limit + (c[i] - limit) * (1.0 - ch.spill);
                }
            }
        }
        let fx = &self.fx;
        for v in c.iter_mut() {
            *v = (*v - 0.5) * fx.contrast + 0.5 + fx.brightness;
        }
        if (fx.saturation - 1.0).abs() > 0.001 {
            let l = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
            for v in c.iter_mut() {
                *v = l + (*v - l) * fx.saturation;
            }
        }
        for v in c.iter_mut() {
            *v = v.clamp(0.0, 1.0);
        }
        (c, a * fx.opacity)
    }
}

pub fn draw(canvas: &mut Canvas, src: &Frame, dst: RectF, crop: [f32; 4], fx: &Fx) {
    if fx.opacity <= 0.002 || dst.w < 0.5 || dst.h < 0.5 || src.w == 0 || src.h == 0 {
        return;
    }
    if src.data.len() < (src.w * src.h * 4) as usize {
        return;
    }
    let cw = canvas.w as i32;
    let chh = canvas.h as i32;
    let x0 = (dst.x.floor() as i32).max(0);
    let x1 = ((dst.x + dst.w).ceil() as i32).min(cw);
    let y0 = (dst.y.floor() as i32).max(0);
    let y1 = ((dst.y + dst.h).ceil() as i32).min(chh);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let sw = src.w as f32;
    let sh = src.h as f32;
    let sx0 = crop[0].clamp(0.0, 1.0) * sw;
    let sx1 = (1.0 - crop[2].clamp(0.0, 1.0)) * sw;
    let sy0 = crop[1].clamp(0.0, 1.0) * sh;
    let sy1 = (1.0 - crop[3].clamp(0.0, 1.0)) * sh;
    if sx1 <= sx0 || sy1 <= sy0 {
        return;
    }
    let max_x = src.w as i32 - 1;
    let max_y = src.h as i32 - 1;
    let xmap: Vec<usize> = (x0..x1)
        .map(|x| {
            let u = (x as f32 + 0.5 - dst.x) / dst.w;
            ((sx0 + u * (sx1 - sx0)) as i32).clamp(0, max_x) as usize * 4
        })
        .collect();
    let plain = fx.plain();
    let op = (fx.opacity.clamp(0.0, 1.0) * 256.0) as u32;
    let prep = Prepared::new(fx);
    let stride = canvas.w as usize * 4;
    let sstride = src.w as usize * 4;
    let sdata: &[u8] = &src.data;
    let xo = x0 as usize * 4;
    canvas
        .data
        .par_chunks_mut(stride)
        .enumerate()
        .skip(y0 as usize)
        .take((y1 - y0) as usize)
        .for_each(|(y, row)| {
            let v = (y as f32 + 0.5 - dst.y) / dst.h;
            let sy = ((sy0 + v * (sy1 - sy0)) as i32).clamp(0, max_y) as usize;
            let srow = &sdata[sy * sstride..(sy + 1) * sstride];
            let drow = &mut row[xo..xo + xmap.len() * 4];
            for (d, &sx) in drow.as_chunks_mut::<4>().0.iter_mut().zip(xmap.iter()) {
                let s = &srow[sx..sx + 4];
                if plain {
                    let a = (s[3] as u32 * op) >> 8;
                    if a >= 255 {
                        d[0] = s[0];
                        d[1] = s[1];
                        d[2] = s[2];
                    } else if a > 0 {
                        let ia = 255 - a;
                        d[0] = ((s[0] as u32 * a + d[0] as u32 * ia) / 255) as u8;
                        d[1] = ((s[1] as u32 * a + d[1] as u32 * ia) / 255) as u8;
                        d[2] = ((s[2] as u32 * a + d[2] as u32 * ia) / 255) as u8;
                    }
                } else {
                    let (c, a) = prep.shade(s);
                    if a <= 0.002 {
                        continue;
                    }
                    let ia = 1.0 - a;
                    for k in 0..3 {
                        d[k] = (c[k] * 255.0 * a + d[k] as f32 * ia) as u8;
                    }
                }
            }
        });
}

pub fn fill(canvas: &mut Canvas, rect: RectF, color: [u8; 4]) {
    let f = Frame::solid(1, 1, color);
    draw(canvas, &f, rect, [0.0; 4], &Fx::default());
}
