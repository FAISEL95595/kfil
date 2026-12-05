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

fn crop_box(vf: &VideoFrames) -> (u32, u32, u32, u32) {
    let (w, h) = (vf.width, vf.height);
    let mut row_max = vec![0f32; h as usize];
    let mut col_max = vec![0f32; w as usize];
    let stride = (vf.frames.len() / 40).max(1);
    for f in vf.frames.iter().step_by(stride) {
        for y in 0..h {
            let mut s = 0u32;
            for x in 0..w {
                s += f[(y * w + x) as usize] as u32;
            }
            let m = s as f32 / w as f32;
            if m > row_max[y as usize] {
                row_max[y as usize] = m;
            }
        }
        for x in 0..w {
            let mut s = 0u32;
            for y in 0..h {
                s += f[(y * w + x) as usize] as u32;
            }
            let m = s as f32 / h as f32;
            if m > col_max[x as usize] {
                col_max[x as usize] = m;
            }
        }
    }
    let dark = 20.0;
    let top = row_max.iter().position(|v| *v > dark).unwrap_or(0) as u32;
    let bottom = h - row_max.iter().rev().position(|v| *v > dark).unwrap_or(0) as u32;
    let left = col_max.iter().position(|v| *v > dark).unwrap_or(0) as u32;
    let right = w - col_max.iter().rev().position(|v| *v > dark).unwrap_or(0) as u32;
    if bottom <= top + h / 4 || right <= left + w / 4 {
        return (0, 0, w, h);
    }
    (left, top, right - left, bottom - top)
}

pub fn sig_from_frames(vf: &VideoFrames) -> VideoSig {
    let (x0, y0, cw, ch) = crop_box(vf);
    let frames = vf
        .frames
        .iter()
        .map(|f| {
            let g = GrayImage::from_raw(vf.width, vf.height, f.clone()).unwrap_or_else(|| GrayImage::new(vf.width, vf.height));
            let c = imageops::crop_imm(&g, x0, y0, cw, ch).to_image();
            let (h, flat) = phash_only(&c);
            if flat {
                FLAT
            } else {
                h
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
