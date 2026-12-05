use anyhow::{anyhow, Result};
use image::GrayImage;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::Arc;

pub struct VideoFrames {
    pub step: f64,
    pub width: u32,
    pub height: u32,
    pub src_width: u32,
    pub src_height: u32,
    pub duration: f64,
    pub frames: Vec<Vec<u8>>,
}

pub trait AudioSink {
    fn start(&mut self, rate: u32, channels: u32) -> bool;
    fn push(&mut self, data: &[i16]) -> bool;
}

pub trait HostDecoder: Send + Sync {
    fn audio(&self, path: &str, max_seconds: f64, sink: &mut dyn AudioSink) -> Result<()>;
    fn video(&self, path: &str, step: f64, w: u32, h: u32, max_seconds: f64) -> Result<VideoFrames>;
    fn image(&self, path: &str, max_side: u32) -> Result<(GrayImage, u32, u32)>;
    fn prefer_images(&self) -> bool {
        false
    }
}

pub type Host = Arc<dyn HostDecoder>;

pub struct Ffmpeg {
    pub ffmpeg: String,
    pub ffprobe: String,
}

impl Ffmpeg {
    pub fn find() -> Option<Ffmpeg> {
        Ffmpeg::at(std::env::var("KFIL_FFMPEG_DIR").ok())
    }

    pub fn at(dir: Option<String>) -> Option<Ffmpeg> {
        let pick = |name: &str| -> String {
            match &dir {
                Some(d) => {
                    let exe = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
                    std::path::Path::new(d).join(exe).to_string_lossy().to_string()
                }
                None => name.to_string(),
            }
        };
        let f = Ffmpeg { ffmpeg: pick("ffmpeg"), ffprobe: pick("ffprobe") };
        let ok = cmd(&f.ffmpeg).arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
        if ok {
            Some(f)
        } else {
            None
        }
    }

    fn probe(&self, path: &str) -> (f64, u32, u32) {
        let out = cmd(&self.ffprobe)
            .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height:format=duration", "-of", "default=nw=1", path])
            .stderr(Stdio::null())
            .output();
        let mut d = 0.0;
        let mut w = 0;
        let mut h = 0;
        if let Ok(o) = out {
            for l in String::from_utf8_lossy(&o.stdout).lines() {
                if let Some(v) = l.strip_prefix("duration=") {
                    d = v.trim().parse().unwrap_or(0.0);
                } else if let Some(v) = l.strip_prefix("width=") {
                    w = v.trim().parse().unwrap_or(0);
                } else if let Some(v) = l.strip_prefix("height=") {
                    h = v.trim().parse().unwrap_or(0);
                }
            }
        }
        (d, w, h)
    }
}

fn cmd(exe: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000 | 0x0000_4000);
    }
    c
}

impl HostDecoder for Ffmpeg {
    fn audio(&self, path: &str, max_seconds: f64, sink: &mut dyn AudioSink) -> Result<()> {
        let mut child = cmd(&self.ffmpeg)
            .args(["-v", "error", "-nostdin", "-i", path, "-vn", "-t", &format!("{max_seconds}"), "-ac", "1", "-ar", "11025", "-f", "s16le", "-"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut out = child.stdout.take().ok_or_else(|| anyhow!("no stdout"))?;
        if !sink.start(11025, 1) {
            let _ = child.kill();
            return Err(anyhow!("sink refused"));
        }
        let mut buf = vec![0u8; 1 << 16];
        let mut carry: Option<u8> = None;
        let mut total = 0usize;
        loop {
            let n = out.read(&mut buf)?;
            if n == 0 {
                break;
            }
            let mut bytes: Vec<u8> = Vec::with_capacity(n + 1);
            if let Some(c) = carry.take() {
                bytes.push(c);
            }
            bytes.extend_from_slice(&buf[..n]);
            if bytes.len() % 2 == 1 {
                carry = bytes.pop();
            }
            let samples: Vec<i16> = bytes.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
            total += samples.len();
            if !sink.push(&samples) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(anyhow!("cancelled"));
            }
        }
        let st = child.wait()?;
        if total == 0 {
            return Err(anyhow!("no audio ({st})"));
        }
        Ok(())
    }

    fn video(&self, path: &str, step: f64, w: u32, h: u32, max_seconds: f64) -> Result<VideoFrames> {
        let (dur, sw, sh) = self.probe(path);
        if sw == 0 || sh == 0 {
            return Err(anyhow!("no video stream"));
        }
        let vf = format!("fps=1/{step},scale={w}:{h}:flags=area,format=gray");
        let out = cmd(&self.ffmpeg)
            .args(["-v", "error", "-nostdin", "-skip_frame", if step >= 3.0 { "nokey" } else { "noref" }, "-i", path, "-an", "-sn", "-t", &format!("{max_seconds}"), "-vf", &vf, "-f", "rawvideo", "-"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()?;
        let fs = (w * h) as usize;
        let frames: Vec<Vec<u8>> = out.stdout.chunks_exact(fs).map(|c| c.to_vec()).collect();
        if frames.is_empty() {
            return Err(anyhow!("no frames"));
        }
        Ok(VideoFrames { step, width: w, height: h, src_width: sw, src_height: sh, duration: dur, frames })
    }

    fn image(&self, path: &str, max_side: u32) -> Result<(GrayImage, u32, u32)> {
        let (_, sw, sh) = self.probe(path);
        let vf = format!("scale={max_side}:{max_side}:force_original_aspect_ratio=decrease:flags=area,format=gray");
        let out = cmd(&self.ffmpeg)
            .args(["-v", "error", "-nostdin", "-i", path, "-frames:v", "1", "-vf", &vf, "-f", "image2pipe", "-c:v", "pgm", "-"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()?;
        let img = image::load_from_memory_with_format(&out.stdout, image::ImageFormat::Pnm)?.to_luma8();
        let (w, h) = if sw > 0 { (sw, sh) } else { (img.width(), img.height()) };
        Ok((img, w, h))
    }
}
