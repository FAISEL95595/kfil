use crate::model::{Kind, Level};
use rusty_chromaprint::{Configuration, Fingerprinter};
use serde::{Deserialize, Serialize};
use std::time::Instant;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Device {
    pub cores: u32,
    pub big_cores: u32,
    pub ram_mb: u64,
    pub low_ram: bool,
    pub gpu: bool,
    pub mobile: bool,
}

impl Device {
    pub fn local() -> Device {
        Device { cores: num_cpus::get() as u32, big_cores: num_cpus::get_physical() as u32, ram_mb: 0, low_ram: false, gpu: false, mobile: false }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Bench {
    pub audio_s_per_min: f64,
    pub image_s_per_mp: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Estimate {
    pub level: Level,
    pub seconds: f64,
}

pub fn benchmark() -> Bench {
    let rate = 44100u32;
    let secs = 15usize;
    let mut pcm = Vec::with_capacity(rate as usize * secs * 2);
    let mut seed = 12345u32;
    for i in 0..rate as usize * secs {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let t = i as f64 / rate as f64;
        let tone = (t * 2.0 * std::f64::consts::PI * (220.0 + 110.0 * (t * 0.5).sin())).sin() * 8000.0;
        let noise = ((seed >> 16) as i32 - 32768) as f64 * 0.05;
        let v = (tone + noise) as i16;
        pcm.push(v);
        pcm.push(v);
    }
    let t0 = Instant::now();
    let mut fp = Fingerprinter::new(&Configuration::preset_test2());
    let _ = fp.start(rate, 2);
    fp.consume(&pcm);
    fp.finish();
    let fp_s = t0.elapsed().as_secs_f64();
    let audio_s_per_min = fp_s / secs as f64 * 60.0 * 2.2;
    let (w, h) = (1600u32, 1200u32);
    let img = image::RgbImage::from_fn(w, h, |x, y| {
        let v = ((x * 7 + y * 13) ^ (x * y / 97)) as u8;
        image::Rgb([v, v.wrapping_mul(3), (x / 7) as u8])
    });
    let mut jpg = Vec::new();
    let _ = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 85).encode_image(&img);
    let t1 = Instant::now();
    let reps = 3;
    for _ in 0..reps {
        if let Ok(d) = image::load_from_memory(&jpg) {
            let small = d.thumbnail(128, 128).to_luma8();
            let _ = crate::imagesig::sig_from_gray(&small);
        }
    }
    let img_s = t1.elapsed().as_secs_f64() / reps as f64;
    Bench { audio_s_per_min, image_s_per_mp: img_s / ((w * h) as f64 / 1e6) }
}

pub fn estimate(inv: &[(Kind, i64, i64)], dev: &Device, b: &Bench, threads: u32) -> Vec<Estimate> {
    let mut img_mp = 0.0;
    let mut audio_min = 0.0;
    let mut video_min = 0.0;
    let mut files = 0.0;
    let mut img_count = 0.0;
    for (k, n, bytes) in inv {
        files += *n as f64;
        match k {
            Kind::Image => {
                img_mp += *bytes as f64 / 350_000.0;
                img_count += *n as f64;
            }
            Kind::Audio => audio_min += *bytes as f64 / 1_000_000.0,
            Kind::Video => video_min += *bytes as f64 / 8_000_000.0,
            Kind::Other => {}
        }
    }
    let par = threads.max(1).min(dev.cores.max(1)) as f64 * if dev.mobile { 0.7 } else { 0.9 };
    let audio = audio_min * b.audio_s_per_min;
    let images = img_mp * b.image_s_per_mp;
    let video_audio = video_min * b.audio_s_per_min;
    let video_frames_1 = video_min * b.audio_s_per_min * 6.0;
    let video_frames_5 = video_frames_1 * 0.3;
    let cpu = (b.image_s_per_mp / 0.02).max(0.2);
    let embed = img_count * 0.06 * cpu;
    let base = files * 0.0004 + images + audio + video_audio;
    let basic = (base + video_frames_5) / par;
    let normal = (base + video_frames_1) / par;
    let full = (base + video_frames_1 + embed + audio * 0.25) / par;
    vec![
        Estimate { level: Level::Basic, seconds: basic },
        Estimate { level: Level::Normal, seconds: normal },
        Estimate { level: Level::Full, seconds: full },
    ]
}

pub fn recommend(est: &[Estimate], dev: &Device) -> Level {
    let limit = if dev.mobile { 3.0 * 3600.0 } else { 2.0 * 3600.0 };
    let get = |l: Level| est.iter().find(|e| e.level == l).map(|e| e.seconds).unwrap_or(f64::MAX);
    if !dev.low_ram && get(Level::Full) <= limit {
        Level::Full
    } else if get(Level::Normal) <= limit * 1.5 {
        Level::Normal
    } else {
        Level::Basic
    }
}
