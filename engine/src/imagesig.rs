use anyhow::{anyhow, Result};
use image::{imageops, GrayImage, ImageReader, Luma};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageSig {
    pub ph: [u64; 8],
    pub dh: u64,
    pub flat: bool,
    pub crops: [u64; 3],
}

pub const CROPS: [f32; 3] = [0.9, 0.8, 0.7];

pub struct Decoded {
    pub gray: GrayImage,
    pub width: u32,
    pub height: u32,
}

pub fn decode_small(path: &str) -> Result<Decoded> {
    decode_max(path, 128)
}

pub fn decode_max(path: &str, side: u32) -> Result<Decoded> {
    let mut r = ImageReader::open(path)?.with_guessed_format()?;
    let mut lim = image::Limits::default();
    lim.max_alloc = Some(768 << 20);
    r.limits(lim);
    let img = r.decode()?;
    let (w, h) = (img.width(), img.height());
    if w < 8 || h < 8 {
        return Err(anyhow!("too small"));
    }
    let small = if w > side * 2 || h > side * 2 { img.thumbnail(side, side) } else { img };
    Ok(Decoded { gray: small.to_luma8(), width: w, height: h })
}

fn cos_table() -> &'static [[f32; 32]; 8] {
    static T: OnceLock<[[f32; 32]; 8]> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = [[0f32; 32]; 8];
        for (u, row) in t.iter_mut().enumerate() {
            let a = if u == 0 { (1.0f64 / 32.0).sqrt() } else { (2.0f64 / 32.0).sqrt() };
            for (x, v) in row.iter_mut().enumerate() {
                *v = (a * (((2 * x + 1) as f64) * u as f64 * std::f64::consts::PI / 64.0).cos()) as f32;
            }
        }
        t
    })
}

fn phash(m: &[[f32; 32]; 32]) -> u64 {
    let c = cos_table();
    let mut t = [[0f32; 32]; 8];
    for u in 0..8 {
        for y in 0..32 {
            let mut s = 0f32;
            for x in 0..32 {
                s += c[u][x] * m[x][y];
            }
            t[u][y] = s;
        }
    }
    let mut d = [0f32; 64];
    for u in 0..8 {
        for v in 0..8 {
            let mut s = 0f32;
            for y in 0..32 {
                s += t[u][y] * c[v][y];
            }
            d[u * 8 + v] = s;
        }
    }
    let mut sorted: Vec<f32> = d[1..].to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let med = (sorted[31] + sorted[32]) / 2.0;
    let mut bits = 0u64;
    for (i, v) in d.iter().enumerate() {
        if *v > med {
            bits |= 1 << i;
        }
    }
    bits
}

fn orient(m: &[[f32; 32]; 32], o: u8) -> [[f32; 32]; 32] {
    let mut r = [[0f32; 32]; 32];
    for x in 0..32 {
        for y in 0..32 {
            let (sx, sy) = match o {
                0 => (x, y),
                1 => (y, 31 - x),
                2 => (31 - x, 31 - y),
                3 => (31 - y, x),
                4 => (31 - x, y),
                5 => (x, 31 - y),
                6 => (y, x),
                _ => (31 - y, 31 - x),
            };
            r[x][y] = m[sx][sy];
        }
    }
    r
}

pub fn sig_from_gray(g: &GrayImage) -> ImageSig {
    let s32 = imageops::resize(g, 32, 32, imageops::FilterType::Triangle);
    let mut m = [[0f32; 32]; 32];
    let mut sum = 0f64;
    let mut sum2 = 0f64;
    for (x, y, Luma([v])) in s32.enumerate_pixels() {
        let f = *v as f32;
        m[x as usize][y as usize] = f;
        sum += f as f64;
        sum2 += (f as f64) * (f as f64);
    }
    let mean = sum / 1024.0;
    let sd = (sum2 / 1024.0 - mean * mean).max(0.0).sqrt();
    let mut ph = [0u64; 8];
    for o in 0..8u8 {
        ph[o as usize] = phash(&orient(&m, o));
    }
    let s98 = imageops::resize(g, 9, 8, imageops::FilterType::Triangle);
    let mut dh = 0u64;
    let mut i = 0;
    for y in 0..8 {
        for x in 0..8 {
            if s98.get_pixel(x, y)[0] < s98.get_pixel(x + 1, y)[0] {
                dh |= 1 << i;
            }
            i += 1;
        }
    }
    let mut crops = [0u64; 3];
    for (i, c) in CROPS.iter().enumerate() {
        let cw = ((g.width() as f32) * c).round().max(8.0) as u32;
        let ch = ((g.height() as f32) * c).round().max(8.0) as u32;
        let x0 = (g.width() - cw.min(g.width())) / 2;
        let y0 = (g.height() - ch.min(g.height())) / 2;
        let sub = imageops::crop_imm(g, x0, y0, cw.min(g.width()), ch.min(g.height())).to_image();
        crops[i] = phash_only(&sub).0;
    }
    ImageSig { ph, dh, flat: sd < 4.0, crops }
}

impl ImageSig {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity(73);
        for p in self.ph {
            v.extend_from_slice(&p.to_le_bytes());
        }
        v.extend_from_slice(&self.dh.to_le_bytes());
        v.push(self.flat as u8);
        for c in self.crops {
            v.extend_from_slice(&c.to_le_bytes());
        }
        v
    }

    pub fn from_bytes(b: &[u8]) -> Option<ImageSig> {
        if b.len() < 73 {
            return None;
        }
        let mut ph = [0u64; 8];
        for (i, p) in ph.iter_mut().enumerate() {
            *p = u64::from_le_bytes(b[i * 8..i * 8 + 8].try_into().ok()?);
        }
        let dh = u64::from_le_bytes(b[64..72].try_into().ok()?);
        let mut crops = [0u64; 3];
        if b.len() >= 97 {
            for (i, c) in crops.iter_mut().enumerate() {
                *c = u64::from_le_bytes(b[73 + i * 8..81 + i * 8].try_into().ok()?);
            }
        }
        Some(ImageSig { ph, dh, flat: b[72] != 0, crops })
    }
}

pub fn phash_only(g: &GrayImage) -> (u64, bool) {
    let s32 = imageops::resize(g, 32, 32, imageops::FilterType::Triangle);
    let mut m = [[0f32; 32]; 32];
    let mut sum = 0f64;
    let mut sum2 = 0f64;
    for (x, y, Luma([v])) in s32.enumerate_pixels() {
        let f = *v as f32;
        m[x as usize][y as usize] = f;
        sum += f as f64;
        sum2 += (f as f64) * (f as f64);
    }
    let mean = sum / 1024.0;
    let sd = (sum2 / 1024.0 - mean * mean).max(0.0).sqrt();
    (phash(&m), sd < 6.0)
}
