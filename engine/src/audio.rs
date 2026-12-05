use crate::decode::{AudioSink, Host};
use crate::pool::Control;
use anyhow::{anyhow, bail, Result};
use rusty_chromaprint::{Configuration, Fingerprinter};
use std::fs::File;
use std::path::Path;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SErr;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

pub const FPS: f64 = 11025.0 / 1365.0;
pub const FAST: [f64; 2] = [1.12, 1.25];
pub const MAX_SECONDS: f64 = 4.0 * 3600.0;

pub struct AudioPrint {
    pub fp: Vec<u32>,
    pub fast: Vec<Vec<u32>>,
    pub duration: f64,
}

struct FpSink<'a> {
    main: Fingerprinter,
    extra: Vec<(f64, Fingerprinter)>,
    started: bool,
    rate: u32,
    channels: u32,
    frames: u64,
    max_frames: u64,
    since: u64,
    ctl: &'a Control,
    worker: usize,
    cancelled: bool,
    energy: f64,
    counted: u64,
}

impl<'a> AudioSink for FpSink<'a> {
    fn start(&mut self, rate: u32, channels: u32) -> bool {
        if self.started {
            return true;
        }
        if rate == 0 || channels == 0 || self.main.start(rate, channels).is_err() {
            return false;
        }
        for (f, fp) in self.extra.iter_mut() {
            if fp.start((rate as f64 * *f).round() as u32, channels).is_err() {
                return false;
            }
        }
        self.started = true;
        self.rate = rate;
        self.channels = channels;
        self.max_frames = (MAX_SECONDS * rate as f64) as u64;
        true
    }

    fn push(&mut self, data: &[i16]) -> bool {
        let ch = self.channels.max(1) as usize;
        let frames = (data.len() / ch) as u64;
        let room = self.max_frames.saturating_sub(self.frames);
        let take = frames.min(room) as usize;
        let slice = &data[..take * ch];
        for x in slice.iter().step_by(7) {
            let v = *x as f64;
            self.energy += v * v;
            self.counted += 1;
        }
        self.main.consume(slice);
        for (_, fp) in self.extra.iter_mut() {
            fp.consume(slice);
        }
        self.frames += take as u64;
        self.since += take as u64;
        if self.since > self.rate as u64 * 20 {
            self.since = 0;
            if !self.ctl.checkpoint(self.worker) {
                self.cancelled = true;
                return false;
            }
        }
        self.frames < self.max_frames
    }
}

pub fn fingerprint(path: &str, host: Option<&Host>, with_fast: bool, ctl: &Control, worker: usize) -> Result<AudioPrint> {
    let cfg = Configuration::preset_test2();
    let mut sink = new_sink(&cfg, with_fast, ctl, worker);
    let internal = symphonia_decode(path, &mut sink);
    if sink.cancelled {
        bail!("cancelled");
    }
    if internal.is_err() || sink.frames < sink.rate.max(1) as u64 {
        let h = match host {
            Some(h) => h,
            None => return Err(internal.err().unwrap_or_else(|| anyhow!("no audio"))),
        };
        sink = new_sink(&cfg, with_fast, ctl, worker);
        let r = h.audio(path, MAX_SECONDS, &mut sink);
        if sink.cancelled {
            bail!("cancelled");
        }
        if sink.frames == 0 {
            r?;
            bail!("no audio");
        }
    }
    let rms = if sink.counted > 0 { (sink.energy / sink.counted as f64).sqrt() } else { 0.0 };
    if rms < 40.0 {
        bail!("silent");
    }
    sink.main.finish();
    let fp = sink.main.fingerprint().to_vec();
    let mut fast = Vec::new();
    for (_, f) in sink.extra.iter_mut() {
        f.finish();
        fast.push(f.fingerprint().to_vec());
    }
    let duration = sink.frames as f64 / sink.rate.max(1) as f64;
    if fp.len() < 16 {
        bail!("audio too short");
    }
    Ok(AudioPrint { fp, fast, duration })
}

fn new_sink<'a>(cfg: &Configuration, with_fast: bool, ctl: &'a Control, worker: usize) -> FpSink<'a> {
    FpSink {
        main: Fingerprinter::new(cfg),
        extra: if with_fast { FAST.iter().map(|f| (*f, Fingerprinter::new(cfg))).collect() } else { Vec::new() },
        started: false,
        rate: 0,
        channels: 0,
        frames: 0,
        max_frames: u64::MAX,
        since: 0,
        ctl,
        worker,
        cancelled: false,
        energy: 0.0,
        counted: 0,
    }
}

fn symphonia_decode(path: &str, sink: &mut dyn AudioSink) -> Result<()> {
    let file = File::open(path)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = Path::new(path).extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe().format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL && t.codec_params.sample_rate.is_some())
        .ok_or_else(|| anyhow!("no audio track"))?;
    let track_id = track.id;
    let mut decoder = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default())?;
    let mut started = false;
    let mut sbuf: Option<SampleBuffer<i16>> = None;
    let mut errors = 0;
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SErr::IoError(_)) | Err(SErr::ResetRequired) => break,
            Err(e) => {
                if started {
                    break;
                }
                return Err(e.into());
            }
        };
        if packet.track_id() != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(buf) => {
                let spec = *buf.spec();
                if !started {
                    if !sink.start(spec.rate, spec.channels.count() as u32) {
                        bail!("sink refused");
                    }
                    started = true;
                }
                let need = buf.capacity() as u64;
                if sbuf.as_ref().map(|b| (b.capacity() as u64) < need * spec.channels.count() as u64).unwrap_or(true) {
                    sbuf = Some(SampleBuffer::new(need, spec));
                }
                let sb = sbuf.as_mut().unwrap();
                sb.copy_interleaved_ref(buf);
                if !sink.push(sb.samples()) {
                    return Ok(());
                }
            }
            Err(SErr::DecodeError(_)) => {
                errors += 1;
                if errors > 200 && !started {
                    bail!("undecodable");
                }
            }
            Err(e) => {
                if started {
                    break;
                }
                return Err(e.into());
            }
        }
    }
    if !started {
        bail!("no audio decoded");
    }
    Ok(())
}

pub fn to_bytes(v: &[u32]) -> Vec<u8> {
    let mut b = Vec::with_capacity(v.len() * 4);
    for x in v {
        b.extend_from_slice(&x.to_le_bytes());
    }
    b
}

pub fn from_bytes(b: &[u8]) -> Vec<u32> {
    b.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

pub fn fast_to_bytes(v: &[Vec<u32>]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&(v.len() as u32).to_le_bytes());
    for s in v {
        b.extend_from_slice(&(s.len() as u32).to_le_bytes());
        b.extend_from_slice(&to_bytes(s));
    }
    b
}

pub fn fast_from_bytes(b: &[u8]) -> Vec<Vec<u32>> {
    let mut out = Vec::new();
    if b.len() < 4 {
        return out;
    }
    let n = u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize;
    let mut p = 4;
    for _ in 0..n {
        if p + 4 > b.len() {
            break;
        }
        let l = u32::from_le_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]]) as usize;
        p += 4;
        if p + l * 4 > b.len() {
            break;
        }
        out.push(from_bytes(&b[p..p + l * 4]));
        p += l * 4;
    }
    out
}
