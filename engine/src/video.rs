use crate::align::FLAT;
use crate::decode::{Host, VideoFrames};
use crate::imagesig::phash_only;
use anyhow::{anyhow, Result};
use image::{imageops, GrayImage};

pub const FW: u32 = 64;
pub const FH: u32 = 64;
pub const MAX_SECONDS: f64 = 6.0 * 3600.0;

pub struct VideoSig {
    pub step: f64,
    pub src_w: u32,
    pub src_h: u32,
    pub duration: f64,
    pub frames: Vec<u64>,
}

fn profiles(f: &[u8], w: u32, h: u32) -> (Vec<f32>, Vec<f32>) {
    let mut rows = vec![0f32; h as usize];
    let mut cols = vec![0f32; w as usize];
    for y in 0..h {
        for x in 0..w {
            let v = f[(y * w + x) as usize] as f32;
            rows[y as usize] += v;
            cols[x as usize] += v;
        }
    }
    for r in rows.iter_mut() {
        *r /= w as f32;
    }
    for c in cols.iter_mut() {
        *c /= h as f32;
    }
    (rows, cols)
}

fn box_from(rows: &[f32], cols: &[f32], w: u32, h: u32) -> (u32, u32, u32, u32) {
    let dark = 20.0;
    let top = rows.iter().position(|v| *v > dark).unwrap_or(0) as u32;
    let bottom = h - rows.iter().rev().position(|v| *v > dark).unwrap_or(0) as u32;
    let left = cols.iter().position(|v| *v > dark).unwrap_or(0) as u32;
    let right = w - cols.iter().rev().position(|v| *v > dark).unwrap_or(0) as u32;
    let (l, t, r, b) = if bottom <= top + h / 4 || right <= left + w / 4 { (0, 0, w, h) } else { (left, top, right, bottom) };
    let mx = (r - l) * 12 / 100;
    let my = (b - t) * 12 / 100;
    (l + mx, t + my, (r - l) - 2 * mx, (b - t) - 2 * my)
}

pub fn sig_from_frames(vf: &VideoFrames) -> VideoSig {
    let (w, h) = (vf.width, vf.height);
    let prof: Vec<(Vec<f32>, Vec<f32>)> = vf.frames.iter().map(|f| profiles(f, w, h)).collect();
    let half = ((15.0 / vf.step).round() as usize).max(2);
    let n = vf.frames.len();
    let frames = (0..n)
        .map(|i| {
            let lo = i.saturating_sub(half);
            let hi = (i + half + 1).min(n);
            let mut rows = vec![0f32; h as usize];
            let mut cols = vec![0f32; w as usize];
            for (pr, pc) in &prof[lo..hi] {
                for (a, b) in rows.iter_mut().zip(pr) {
                    *a = a.max(*b);
                }
                for (a, b) in cols.iter_mut().zip(pc) {
                    *a = a.max(*b);
                }
            }
            let (x0, y0, cw, ch) = box_from(&rows, &cols, w, h);
            let g = GrayImage::from_raw(w, h, vf.frames[i].clone()).unwrap_or_else(|| GrayImage::new(w, h));
            let c = imageops::crop_imm(&g, x0, y0, cw, ch).to_image();
            let (hash, flat) = phash_only(&c);
            if flat {
                FLAT
            } else {
                hash
            }
        })
        .collect();
    VideoSig { step: vf.step, src_w: vf.src_width, src_h: vf.src_height, duration: vf.duration, frames }
}

pub fn compute(path: &str, host: Option<&Host>, step: f64) -> Result<VideoSig> {
    let h = host.ok_or_else(|| anyhow!("no video decoder"))?;
    let vf = h.video(path, step, FW, FH, MAX_SECONDS)?;
    Ok(sig_from_frames(&vf))
}

impl VideoSig {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(20 + self.frames.len() * 8);
        b.extend_from_slice(&(self.step as f32).to_le_bytes());
        b.extend_from_slice(&self.src_w.to_le_bytes());
        b.extend_from_slice(&self.src_h.to_le_bytes());
        b.extend_from_slice(&(self.duration as f32).to_le_bytes());
        for f in &self.frames {
            b.extend_from_slice(&f.to_le_bytes());
        }
        b
    }

    pub fn from_bytes(b: &[u8]) -> Option<VideoSig> {
        if b.len() < 16 {
            return None;
        }
        let f32at = |i: usize| f32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let u32at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let frames = b[16..].chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect();
        Some(VideoSig { step: f32at(0) as f64, src_w: u32at(4), src_h: u32at(8), duration: f32at(12) as f64, frames })
    }
}
