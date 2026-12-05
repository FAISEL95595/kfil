use kfil_engine::decode::{AudioSink, Ffmpeg, Host, HostDecoder, VideoFrames};
use kfil_engine::group::{Group, GroupOptions};
use kfil_engine::level::{self, Bench, Device};
use kfil_engine::model::{Kind, Level};
use kfil_engine::scan::ScanRules;
use kfil_engine::{Engine, RunConfig};
use std::sync::{Arc, Mutex};

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum KfilError {
    #[error("{msg}")]
    Failed { msg: String },
}

impl From<anyhow::Error> for KfilError {
    fn from(e: anyhow::Error) -> Self {
        KfilError::Failed { msg: format!("{e:#}") }
    }
}

#[derive(Clone, Copy, Debug, uniffi::Enum)]
pub enum FfiLevel {
    Basic,
    Normal,
    Full,
}

impl From<FfiLevel> for Level {
    fn from(l: FfiLevel) -> Level {
        match l {
            FfiLevel::Basic => Level::Basic,
            FfiLevel::Normal => Level::Normal,
            FfiLevel::Full => Level::Full,
        }
    }
}

impl From<Level> for FfiLevel {
    fn from(l: Level) -> FfiLevel {
        match l {
            Level::Basic => FfiLevel::Basic,
            Level::Normal => FfiLevel::Normal,
            Level::Full => FfiLevel::Full,
        }
    }
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FfiRules {
    pub roots: Vec<String>,
    pub excludes: Vec<String>,
    pub skip_system: bool,
    pub skip_hidden: bool,
    pub skip_program_dirs: bool,
    pub min_size: u64,
    pub images: bool,
    pub audio: bool,
    pub video: bool,
    pub other: bool,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FfiGroupOptions {
    pub roots: Vec<String>,
    pub preferred: Vec<String>,
    pub include_partial: bool,
    pub include_similar: bool,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FfiStatus {
    pub state: String,
    pub phase: String,
    pub phase_index: u32,
    pub phases: u32,
    pub done: u64,
    pub total: u64,
    pub current: String,
    pub files: u64,
    pub groups: u64,
    pub reclaim: i64,
    pub error: Option<String>,
    pub elapsed_s: f64,
    pub eta_s: Option<f64>,
    pub threads: u32,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FfiMember {
    pub id: i64,
    pub path: String,
    pub size: i64,
    pub mtime: i64,
    pub kind: String,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub duration: Option<f64>,
    pub keep: bool,
    pub selected: bool,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FfiLink {
    pub a: i64,
    pub b: i64,
    pub rel: String,
    pub score: f64,
    pub a_start: f64,
    pub b_start: f64,
    pub len: f64,
    pub speed: f64,
    pub orient: u8,
    pub dist: u32,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FfiGroup {
    pub id: i64,
    pub kind: String,
    pub top: String,
    pub members: Vec<FfiMember>,
    pub links: Vec<FfiLink>,
    pub reclaim: i64,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FfiSummary {
    pub groups: u32,
    pub images: u32,
    pub audio: u32,
    pub video: u32,
    pub other: u32,
    pub reclaim: i64,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FfiDevice {
    pub cores: u32,
    pub big_cores: u32,
    pub ram_mb: u64,
    pub low_ram: bool,
    pub gpu: bool,
    pub mobile: bool,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FfiBench {
    pub audio_s_per_min: f64,
    pub image_s_per_mp: f64,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FfiEstimate {
    pub level: FfiLevel,
    pub seconds: f64,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FfiAudioInfo {
    pub handle: u64,
    pub rate: u32,
    pub channels: u32,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FfiFrames {
    pub step: f64,
    pub width: u32,
    pub height: u32,
    pub src_width: u32,
    pub src_height: u32,
    pub duration: f64,
    pub pixels: Vec<u8>,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FfiGray {
    pub width: u32,
    pub height: u32,
    pub src_width: u32,
    pub src_height: u32,
    pub pixels: Vec<u8>,
}

#[uniffi::export(with_foreign)]
pub trait FfiDecoder: Send + Sync {
    fn audio_open(&self, path: String) -> Option<FfiAudioInfo>;
    fn audio_read(&self, handle: u64) -> Option<Vec<u8>>;
    fn audio_close(&self, handle: u64);
    fn video_frames(&self, path: String, step: f64, width: u32, height: u32, max_seconds: f64) -> Option<FfiFrames>;
    fn image_gray(&self, path: String, max_side: u32) -> Option<FfiGray>;
    fn prefers_images(&self) -> bool;
}

struct Foreign(Arc<dyn FfiDecoder>);

impl HostDecoder for Foreign {
    fn audio(&self, path: &str, max_seconds: f64, sink: &mut dyn AudioSink) -> anyhow::Result<()> {
        let info = self.0.audio_open(path.to_string()).ok_or_else(|| anyhow::anyhow!("host cannot decode audio"))?;
        if !sink.start(info.rate, info.channels) {
            self.0.audio_close(info.handle);
            anyhow::bail!("sink refused");
        }
        let limit = (max_seconds * info.rate as f64 * info.channels as f64) as u64;
        let mut got = 0u64;
        let mut res = Ok(());
        loop {
            match self.0.audio_read(info.handle) {
                Some(bytes) if bytes.len() >= 2 => {
                    let chunk: Vec<i16> = bytes.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
                    got += chunk.len() as u64;
                    if !sink.push(&chunk) || got >= limit {
                        break;
                    }
                }
                _ => break,
            }
        }
        if got == 0 {
            res = Err(anyhow::anyhow!("no audio"));
        }
        self.0.audio_close(info.handle);
        res
    }

    fn video(&self, path: &str, step: f64, w: u32, h: u32, max_seconds: f64) -> anyhow::Result<VideoFrames> {
        let f = self.0.video_frames(path.to_string(), step, w, h, max_seconds).ok_or_else(|| anyhow::anyhow!("host cannot decode video"))?;
        let fs = (f.width * f.height) as usize;
        if fs == 0 || f.pixels.len() < fs {
            anyhow::bail!("no frames");
        }
        Ok(VideoFrames {
            step: f.step,
            width: f.width,
            height: f.height,
            src_width: f.src_width,
            src_height: f.src_height,
            duration: f.duration,
            frames: f.pixels.chunks_exact(fs).map(|c| c.to_vec()).collect(),
        })
    }

    fn image(&self, path: &str, max_side: u32) -> anyhow::Result<(image::GrayImage, u32, u32)> {
        let g = self.0.image_gray(path.to_string(), max_side).ok_or_else(|| anyhow::anyhow!("host cannot decode image"))?;
        let img = image::GrayImage::from_raw(g.width, g.height, g.pixels).ok_or_else(|| anyhow::anyhow!("bad image buffer"))?;
        Ok((img, g.src_width, g.src_height))
    }

    fn prefer_images(&self) -> bool {
        self.0.prefers_images()
    }
}

fn kind_name(k: Kind) -> String {
    match k {
        Kind::Image => "image",
        Kind::Audio => "audio",
        Kind::Video => "video",
        Kind::Other => "other",
    }
    .to_string()
}

fn conv_group(g: &Group) -> FfiGroup {
    FfiGroup {
        id: g.id,
        kind: kind_name(g.kind),
        top: g.top.name().to_string(),
        members: g
            .members
            .iter()
            .map(|m| FfiMember {
                id: m.id,
                path: m.path.clone(),
                size: m.size,
                mtime: m.mtime,
                kind: kind_name(m.kind),
                width: m.width,
                height: m.height,
                duration: m.duration,
                keep: m.keep,
                selected: m.selected,
            })
            .collect(),
        links: g
            .links
            .iter()
            .map(|l| FfiLink {
                a: l.a,
                b: l.b,
                rel: l.rel.name().to_string(),
                score: l.score,
                a_start: l.detail.a_start,
                b_start: l.detail.b_start,
                len: l.detail.len,
                speed: l.detail.speed,
                orient: l.detail.orient,
                dist: l.detail.dist,
            })
            .collect(),
        reclaim: g.reclaim,
    }
}

fn opts(o: &FfiGroupOptions) -> GroupOptions {
    GroupOptions { roots: o.roots.clone(), preferred: o.preferred.clone(), include_partial: o.include_partial, include_similar: o.include_similar }
}

#[derive(uniffi::Object)]
pub struct KfilEngine {
    eng: Engine,
    cache: Mutex<Vec<Group>>,
}

#[uniffi::export]
impl KfilEngine {
    #[uniffi::constructor]
    pub fn new(db_path: String, decoder: Option<Arc<dyn FfiDecoder>>, ffmpeg_dir: Option<String>) -> Result<Arc<Self>, KfilError> {
        let host: Option<Host> = match decoder {
            Some(d) => Some(Arc::new(Foreign(d))),
            None => Ffmpeg::at(ffmpeg_dir).map(|f| Arc::new(f) as Host),
        };
        Ok(Arc::new(KfilEngine { eng: Engine::new(&db_path, host)?, cache: Mutex::new(Vec::new()) }))
    }

    pub fn has_video_decoder(&self) -> bool {
        self.eng.has_host()
    }

    pub fn start(&self, rules: FfiRules, level: FfiLevel, threads: u32, options: FfiGroupOptions, model_path: Option<String>, similar_threshold: Option<f32>) -> Result<(), KfilError> {
        let r = ScanRules {
            roots: rules.roots,
            excludes: rules.excludes,
            skip_system: rules.skip_system,
            skip_hidden: rules.skip_hidden,
            skip_program_dirs: rules.skip_program_dirs,
            min_size: rules.min_size,
            images: rules.images,
            audio: rules.audio,
            video: rules.video,
            other: rules.other,
        };
        self.eng.start(RunConfig { rules: r, level: level.into(), threads, group: opts(&options), model_path, similar_threshold })?;
        Ok(())
    }

    pub fn pause(&self) {
        self.eng.pause();
    }

    pub fn resume(&self) {
        self.eng.resume();
    }

    pub fn cancel(&self) {
        self.eng.cancel();
    }

    pub fn set_threads(&self, n: u32) {
        self.eng.set_threads(n);
    }

    pub fn status(&self) -> FfiStatus {
        let s = self.eng.status();
        FfiStatus {
            state: s.state,
            phase: s.phase,
            phase_index: s.phase_index,
            phases: s.phases,
            done: s.done,
            total: s.total,
            current: s.current,
            files: s.files,
            groups: s.groups,
            reclaim: s.reclaim,
            error: s.error,
            elapsed_s: s.elapsed_s,
            eta_s: s.eta_s,
            threads: s.threads,
        }
    }

    pub fn refresh_groups(&self, options: FfiGroupOptions) -> Result<FfiSummary, KfilError> {
        let g = self.eng.groups(&opts(&options))?;
        let mut s = FfiSummary { groups: g.len() as u32, images: 0, audio: 0, video: 0, other: 0, reclaim: 0 };
        for x in &g {
            match x.kind {
                Kind::Image => s.images += 1,
                Kind::Audio => s.audio += 1,
                Kind::Video => s.video += 1,
                Kind::Other => s.other += 1,
            }
            s.reclaim += x.reclaim;
        }
        *self.cache.lock().unwrap() = g;
        Ok(s)
    }

    pub fn groups_page(&self, kind: Option<String>, offset: u32, limit: u32) -> Vec<FfiGroup> {
        let c = self.cache.lock().unwrap();
        c.iter()
            .filter(|g| kind.as_ref().map(|k| kind_name(g.kind) == *k).unwrap_or(true))
            .skip(offset as usize)
            .take(limit as usize)
            .map(conv_group)
            .collect()
    }

    pub fn remove_files(&self, ids: Vec<i64>) -> Result<(), KfilError> {
        self.eng.remove_files(&ids)?;
        let mut c = self.cache.lock().unwrap();
        for g in c.iter_mut() {
            g.members.retain(|m| !ids.contains(&m.id));
            g.links.retain(|l| !ids.contains(&l.a) && !ids.contains(&l.b));
        }
        c.retain(|g| g.members.len() >= 2 && !g.links.is_empty());
        Ok(())
    }

    pub fn segment_map(&self, a: i64, b: i64) -> Result<Option<FfiSegMap>, KfilError> {
        Ok(self.eng.segment_map(a, b)?.map(|(m, src)| FfiSegMap {
            speed: m.speed,
            segs: m.segs.iter().map(|x| FfiSeg { a0: x.a0, a1: x.a1, b0: x.b0, b1: x.b1 }).collect(),
            a_len: m.a_len,
            b_len: m.b_len,
            source: src.to_string(),
        }))
    }

    pub fn estimate(&self, device: FfiDevice, bench: FfiBench, threads: u32, embed_s_per_image: f64) -> Result<Vec<FfiEstimate>, KfilError> {
        let d = to_device(&device);
        let b = Bench { audio_s_per_min: bench.audio_s_per_min, image_s_per_mp: bench.image_s_per_mp };
        Ok(self.eng.estimate(&d, &b, threads, embed_s_per_image)?.into_iter().map(|e| FfiEstimate { level: e.level.into(), seconds: e.seconds }).collect())
    }
}

fn to_device(d: &FfiDevice) -> Device {
    Device { cores: d.cores, big_cores: d.big_cores, ram_mb: d.ram_mb, low_ram: d.low_ram, gpu: d.gpu, mobile: d.mobile }
}

#[uniffi::export]
pub fn benchmark() -> FfiBench {
    let b = level::benchmark();
    FfiBench { audio_s_per_min: b.audio_s_per_min, image_s_per_mp: b.image_s_per_mp }
}

#[uniffi::export]
pub fn recommend(estimates: Vec<FfiEstimate>, device: FfiDevice) -> FfiLevel {
    let est: Vec<level::Estimate> = estimates.into_iter().map(|e| level::Estimate { level: e.level.into(), seconds: e.seconds }).collect();
    level::recommend(&est, &to_device(&device)).into()
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FfiSeg {
    pub a0: f64,
    pub a1: f64,
    pub b0: f64,
    pub b1: f64,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FfiSegMap {
    pub speed: f64,
    pub segs: Vec<FfiSeg>,
    pub a_len: f64,
    pub b_len: f64,
    pub source: String,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FfiModelCheck {
    pub ok: bool,
    pub error: Option<String>,
    pub dims: u32,
    pub threshold: f32,
    pub name: String,
    pub seconds_per_image: f64,
}

#[uniffi::export]
pub fn check_model(path: String) -> FfiModelCheck {
    let info = kfil_engine::embed::ModelInfo::for_model(&path);
    let img = image::GrayImage::from_fn(256, 256, |x, y| image::Luma([((x * 3) ^ (y * 5)) as u8]));
    let probe = kfil_engine::embed::Embedder::load(&path).and_then(|e| {
        let v = e.embed(&img)?;
        let t = std::time::Instant::now();
        e.embed(&img)?;
        e.embed(&img)?;
        Ok((v, t.elapsed().as_secs_f64() / 2.0))
    });
    match probe {
        Ok((v, s)) if v.len() >= 16 => FfiModelCheck { ok: true, error: None, dims: v.len() as u32, threshold: info.threshold, name: info.name, seconds_per_image: s },
        Ok((v, _)) => FfiModelCheck { ok: false, error: Some(format!("output too small ({})", v.len())), dims: v.len() as u32, threshold: info.threshold, name: info.name, seconds_per_image: 0.0 },
        Err(e) => FfiModelCheck { ok: false, error: Some(format!("{e:#}")), dims: 0, threshold: info.threshold, name: info.name, seconds_per_image: 0.0 },
    }
}

#[uniffi::export]
pub fn engine_version() -> String {
    kfil_engine::version().to_string()
}
