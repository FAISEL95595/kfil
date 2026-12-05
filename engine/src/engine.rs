use crate::audio;
use crate::decode::Host;
use crate::group::{self, Group, GroupOptions};
use crate::hashing;
use crate::imagesig;
use crate::level::{self, Bench, Device, Estimate};
use crate::matcher::{self, Progress};
use crate::model::{Kind, Level, MatchDetail, Rel};
use crate::pool::{run_items, Control, RunState};
use crate::scan::{self, ScanRules};
use crate::store::{Store, SIG_AUDIO, SIG_AUDIO_FAST, SIG_EMBED, SIG_IMAGE, SIG_VIDEO};
use crate::video;
use anyhow::{anyhow, Result};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Instant;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RunConfig {
    pub rules: ScanRules,
    pub level: Level,
    pub threads: u32,
    pub group: GroupOptions,
    #[serde(default)]
    pub model_path: Option<String>,
    #[serde(default)]
    pub similar_threshold: Option<f32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Status {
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

pub const PHASES: [&str; 9] = ["scan", "exact", "images", "audio", "video", "match_images", "match_audio", "match_video", "groups"];

struct Inner {
    db: String,
    host: Option<Host>,
    ctl: Mutex<Option<Arc<Control>>>,
    store: Mutex<Option<Arc<Mutex<Store>>>>,
    status: Mutex<Status>,
    done: AtomicUsize,
    total: AtomicUsize,
    current: Mutex<String>,
    thread: Mutex<Option<JoinHandle<()>>>,
    groups: Mutex<Vec<Group>>,
    started: Mutex<Option<Instant>>,
    phase_started: Mutex<Option<Instant>>,
}

#[derive(Clone)]
pub struct Engine {
    inner: Arc<Inner>,
}

impl Engine {
    pub fn new(db: &str, host: Option<Host>) -> Result<Engine> {
        Store::open(db)?;
        Ok(Engine {
            inner: Arc::new(Inner {
                db: db.to_string(),
                host,
                ctl: Mutex::new(None),
                store: Mutex::new(None),
                status: Mutex::new(Status { state: "idle".into(), phases: PHASES.len() as u32, ..Default::default() }),
                done: AtomicUsize::new(0),
                total: AtomicUsize::new(0),
                current: Mutex::new(String::new()),
                thread: Mutex::new(None),
                groups: Mutex::new(Vec::new()),
                started: Mutex::new(None),
                phase_started: Mutex::new(None),
            }),
        })
    }

    pub fn running(&self) -> bool {
        let s = self.inner.status.lock().state.clone();
        s == "running" || s == "paused"
    }

    pub fn start(&self, cfg: RunConfig) -> Result<()> {
        if self.running() {
            return Err(anyhow!("already running"));
        }
        if let Some(h) = self.inner.thread.lock().take() {
            let _ = h.join();
        }
        let threads = if cfg.threads == 0 { num_cpus::get() as u32 } else { cfg.threads };
        let ctl = Arc::new(Control::new(threads as usize));
        *self.inner.ctl.lock() = Some(ctl.clone());
        {
            let mut st = self.inner.status.lock();
            *st = Status { state: "running".into(), phases: PHASES.len() as u32, threads, ..Default::default() };
        }
        *self.inner.started.lock() = Some(Instant::now());
        let inner = self.inner.clone();
        let h = std::thread::spawn(move || {
            let r = run(&inner, &cfg, &ctl);
            if let Some(s) = inner.store.lock().take() {
                let _ = s.lock().commit();
            }
            let mut st = inner.status.lock();
            match r {
                Ok(()) if ctl.cancelled() => st.state = "cancelled".into(),
                Ok(()) => st.state = "done".into(),
                Err(e) => {
                    st.state = "error".into();
                    st.error = Some(format!("{e:#}"));
                }
            }
            st.elapsed_s = inner.started.lock().map(|t| t.elapsed().as_secs_f64()).unwrap_or(0.0);
        });
        *self.inner.thread.lock() = Some(h);
        Ok(())
    }

    pub fn pause(&self) {
        if let Some(c) = self.inner.ctl.lock().as_ref() {
            c.set(RunState::Paused);
        }
        if let Some(s) = self.inner.store.lock().as_ref() {
            let _ = s.lock().commit();
        }
        let mut st = self.inner.status.lock();
        if st.state == "running" {
            st.state = "paused".into();
        }
    }

    pub fn resume(&self) {
        if let Some(c) = self.inner.ctl.lock().as_ref() {
            c.set(RunState::Running);
        }
        let mut st = self.inner.status.lock();
        if st.state == "paused" {
            st.state = "running".into();
        }
    }

    pub fn cancel(&self) {
        if let Some(c) = self.inner.ctl.lock().as_ref() {
            c.set(RunState::Cancelled);
        }
    }

    pub fn set_threads(&self, n: u32) {
        if let Some(c) = self.inner.ctl.lock().as_ref() {
            c.set_threads(n as usize);
            self.inner.status.lock().threads = c.threads() as u32;
        }
    }

    pub fn wait(&self) {
        if let Some(h) = self.inner.thread.lock().take() {
            let _ = h.join();
        }
    }

    pub fn status(&self) -> Status {
        let mut s = self.inner.status.lock().clone();
        if s.state == "running" || s.state == "paused" {
            s.done = self.inner.done.load(Ordering::SeqCst) as u64;
            s.total = self.inner.total.load(Ordering::SeqCst) as u64;
            s.current = self.inner.current.lock().clone();
            s.elapsed_s = self.inner.started.lock().map(|t| t.elapsed().as_secs_f64()).unwrap_or(0.0);
            if let Some(ps) = *self.inner.phase_started.lock() {
                let el = ps.elapsed().as_secs_f64();
                if s.done > 0 && s.total > s.done && el > 2.0 {
                    s.eta_s = Some(el / s.done as f64 * (s.total - s.done) as f64);
                }
            }
        }
        s
    }

    pub fn groups(&self, opt: &GroupOptions) -> Result<Vec<Group>> {
        let st = Store::open(&self.inner.db)?;
        let g = group::build(&st, opt)?;
        *self.inner.groups.lock() = g.clone();
        Ok(g)
    }

    pub fn remove_files(&self, ids: &[i64]) -> Result<()> {
        let mut st = Store::open(&self.inner.db)?;
        st.mark_removed(ids)
    }

    pub fn inventory(&self) -> Result<Vec<(Kind, i64, i64)>> {
        Store::open(&self.inner.db)?.inventory()
    }

    pub fn estimate(&self, dev: &Device, bench: &Bench, threads: u32, embed_s_per_image: f64) -> Result<Vec<Estimate>> {
        Ok(level::estimate(&self.inventory()?, dev, bench, threads, embed_s_per_image))
    }

    pub fn segment_map(&self, a: i64, b: i64) -> Result<Option<(crate::align::SegMap, &'static str)>> {
        use crate::align::{align_speed, segments, AlignParams};
        let st = Store::open(&self.inner.db)?;
        let dur = |id: i64| st.meta(id).ok().and_then(|m| m.2);
        if let (Some(x), Some(y)) = (st.sig_of(a, SIG_AUDIO)?, st.sig_of(b, SIG_AUDIO)?) {
            let va: Vec<u64> = audio::from_bytes(&x).into_iter().map(|v| v as u64).collect();
            let vb: Vec<u64> = audio::from_bytes(&y).into_iter().map(|v| v as u64).collect();
            let p = AlignParams::audio();
            let speed = align_speed(&va, &vb, &p, 0.94, 1.06).speed;
            let mut m = segments(&va, &vb, &p, speed);
            if let Some(d) = dur(a) {
                m.a_len = d;
            }
            if let Some(d) = dur(b) {
                m.b_len = d;
            }
            m.snap_edges(4.0);
            return Ok(Some((m, "audio")));
        }
        if let (Some(x), Some(y)) = (st.sig_of(a, SIG_VIDEO)?, st.sig_of(b, SIG_VIDEO)?) {
            if let (Some(va), Some(vb)) = (video::VideoSig::from_bytes(&x), video::VideoSig::from_bytes(&y)) {
                if (va.step - vb.step).abs() < 1e-6 {
                    let p = AlignParams::video(va.step);
                    let mut m = segments(&va.frames, &vb.frames, &p, 1.0);
                    if va.duration > 0.0 {
                        m.a_len = va.duration;
                    }
                    if vb.duration > 0.0 {
                        m.b_len = vb.duration;
                    }
                    m.snap_edges(2.0 * va.step.max(1.0));
                    return Ok(Some((m, "video")));
                }
            }
        }
        Ok(None)
    }

    pub fn has_host(&self) -> bool {
        self.inner.host.is_some()
    }

    pub fn db_path(&self) -> String {
        self.inner.db.clone()
    }
}

fn set_phase(inner: &Inner, i: usize) {
    let mut st = inner.status.lock();
    st.phase = PHASES[i].to_string();
    st.phase_index = i as u32;
    inner.done.store(0, Ordering::SeqCst);
    inner.total.store(0, Ordering::SeqCst);
    *inner.phase_started.lock() = Some(Instant::now());
}

fn run(inner: &Inner, cfg: &RunConfig, ctl: &Arc<Control>) -> Result<()> {
    let store = Arc::new(Mutex::new(Store::open(&inner.db)?));
    *inner.store.lock() = Some(store.clone());
    let host = inner.host.as_ref();
    let level = cfg.level;

    set_phase(inner, 0);
    let scan_id = store.lock().next_scan_id()?;
    let mut count = 0u64;
    let mut ok = true;
    scan::walk(&cfg.rules, |f| {
        if !ctl.checkpoint(0) {
            ok = false;
            return false;
        }
        count += 1;
        inner.done.store(count as usize, Ordering::SeqCst);
        if count % 64 == 0 {
            *inner.current.lock() = f.path.clone();
        }
        let _ = store.lock().upsert_file(&f.path, &f.name, f.size as i64, f.mtime, f.kind, scan_id);
        true
    });
    if !ok {
        return Ok(());
    }
    store.lock().finish_walk(scan_id, &cfg.rules.roots)?;
    inner.status.lock().files = count;

    set_phase(inner, 1);
    let todo = store.lock().size_collisions(1)?;
    inner.total.store(todo.len(), Ordering::SeqCst);
    if !run_items(ctl, todo, |_, f| {
        if let Ok(q) = hashing::quick_hash(&f.path, f.size as u64) {
            let _ = store.lock().set_quick(f.id, &q);
        }
        inner.done.fetch_add(1, Ordering::SeqCst);
    }) {
        return Ok(());
    }
    store.lock().commit()?;
    let todo = store.lock().quick_collisions()?;
    inner.done.store(0, Ordering::SeqCst);
    inner.total.store(todo.len(), Ordering::SeqCst);
    if !run_items(ctl, todo, |w, f| {
        *inner.current.lock() = f.path.clone();
        if let Ok(h) = hashing::full_hash(&f.path, ctl, w) {
            let _ = store.lock().set_full(f.id, &h);
        }
        inner.done.fetch_add(1, Ordering::SeqCst);
    }) {
        return Ok(());
    }
    {
        let mut st = store.lock();
        st.commit()?;
        st.delete_rels(&[Rel::Identical])?;
        for set in st.identical_sets()? {
            for other in &set[1..] {
                st.put_match(set[0], *other, Rel::Identical, 1.0, &MatchDetail { speed: 1.0, ..Default::default() })?;
            }
        }
        st.commit()?;
    }

    set_phase(inner, 2);
    if cfg.rules.images {
        let embedder = if level.embeddings() {
            cfg.model_path.as_deref().and_then(|p| crate::embed::Embedder::load(p).ok())
        } else {
            None
        };
        if let (Some(_), Some(p)) = (&embedder, cfg.model_path.as_deref()) {
            let id = model_id(p);
            let mut st = store.lock();
            if st.get_state("embed_model")?.as_deref() != Some(id.as_str()) {
                st.conn.execute("DELETE FROM sig WHERE kind=?", [SIG_EMBED])?;
                st.delete_rels(&[Rel::SimilarImage])?;
                st.set_state("embed_model", &id)?;
                st.commit()?;
            }
        }
        let mut todo = store.lock().todo_sig(&[Kind::Image], SIG_IMAGE, 2)?;
        if embedder.is_some() {
            let have: std::collections::HashSet<i64> = todo.iter().map(|f| f.id).collect();
            for f in store.lock().todo_sig(&[Kind::Image], SIG_EMBED, 1)? {
                if !have.contains(&f.id) {
                    todo.push(f);
                }
            }
        }
        let side = if embedder.is_some() { 256 } else { 128 };
        inner.total.store(todo.len(), Ordering::SeqCst);
        if !run_items(ctl, todo, |_, f| {
            *inner.current.lock() = f.path.clone();
            let via_host = |h: &Host| h.image(&f.path, side);
            let internal = || imagesig::decode_max(&f.path, side).map(|d| (d.gray, d.width, d.height));
            let r = match host {
                Some(h) if h.prefer_images() => via_host(h).or_else(|_| internal()),
                Some(h) => internal().or_else(|_| via_host(h)),
                None => internal(),
            };
            let emb = match (&r, &embedder) {
                (Ok((g, _, _)), Some(e)) => e.embed(g).ok(),
                _ => None,
            };
            let mut st = store.lock();
            match r {
                Ok((g, w, h)) => {
                    let sig = imagesig::sig_from_gray(&g);
                    let _ = st.put_sig(f.id, SIG_IMAGE, 2, Some(&sig.to_bytes()), None);
                    let _ = st.put_meta(f.id, Some(w as i64), Some(h as i64), None, None);
                    if let Some(v) = emb {
                        let b: Vec<u8> = v.iter().map(|x| *x as u8).collect();
                        let _ = st.put_sig(f.id, SIG_EMBED, 1, Some(&b), None);
                    }
                }
                Err(e) => {
                    let _ = st.put_sig(f.id, SIG_IMAGE, 2, None, Some(&format!("{e}")));
                    let _ = st.put_sig(f.id, SIG_EMBED, 1, None, Some(&format!("{e}")));
                }
            }
            inner.done.fetch_add(1, Ordering::SeqCst);
        }) {
            return Ok(());
        }
        store.lock().commit()?;
    }

    set_phase(inner, 3);
    if cfg.rules.audio || cfg.rules.video {
        let mut kinds = Vec::new();
        if cfg.rules.audio {
            kinds.push(Kind::Audio);
        }
        if cfg.rules.video {
            kinds.push(Kind::Video);
        }
        let mut todo = store.lock().todo_sig(&kinds, SIG_AUDIO, 1)?;
        let with_fast = level.resample_search();
        if with_fast {
            let extra = store.lock().todo_sig(&kinds, SIG_AUDIO_FAST, 1)?;
            let have: std::collections::HashSet<i64> = todo.iter().map(|f| f.id).collect();
            for f in extra {
                if !have.contains(&f.id) {
                    todo.push(f);
                }
            }
        }
        inner.total.store(todo.len(), Ordering::SeqCst);
        if !run_items(ctl, todo, |w, f| {
            *inner.current.lock() = f.path.clone();
            let r = audio::fingerprint(&f.path, host, with_fast, ctl, w);
            if ctl.cancelled() {
                return;
            }
            let mut st = store.lock();
            match r {
                Ok(p) => {
                    let _ = st.put_sig(f.id, SIG_AUDIO, 1, Some(&audio::to_bytes(&p.fp)), None);
                    if with_fast {
                        let _ = st.put_sig(f.id, SIG_AUDIO_FAST, 1, Some(&audio::fast_to_bytes(&p.fast)), None);
                    }
                    let _ = st.put_meta(f.id, None, None, Some(p.duration), None);
                }
                Err(e) => {
                    let msg = format!("{e}");
                    if msg != "cancelled" {
                        let _ = st.put_sig(f.id, SIG_AUDIO, 1, None, Some(&msg));
                        if with_fast {
                            let _ = st.put_sig(f.id, SIG_AUDIO_FAST, 1, None, Some(&msg));
                        }
                    }
                }
            }
            inner.done.fetch_add(1, Ordering::SeqCst);
        }) {
            return Ok(());
        }
        store.lock().commit()?;
    }

    set_phase(inner, 4);
    if cfg.rules.video && host.is_some() {
        let todo = store.lock().todo_sig(&[Kind::Video], SIG_VIDEO, level.video_sig_level())?;
        inner.total.store(todo.len(), Ordering::SeqCst);
        let step = level.video_step();
        if !run_items(ctl, todo, |_, f| {
            if !ctl.checkpoint(0) && ctl.cancelled() {
                return;
            }
            *inner.current.lock() = f.path.clone();
            let r = video::compute(&f.path, host, step);
            let mut st = store.lock();
            match r {
                Ok(v) => {
                    let _ = st.put_sig(f.id, SIG_VIDEO, level.video_sig_level(), Some(&v.to_bytes()), None);
                    let _ = st.put_meta(f.id, Some(v.src_w as i64), Some(v.src_h as i64), Some(v.duration).filter(|d| *d > 0.0), None);
                }
                Err(e) => {
                    let _ = st.put_sig(f.id, SIG_VIDEO, level.video_sig_level(), None, Some(&format!("{e}")));
                }
            }
            inner.done.fetch_add(1, Ordering::SeqCst);
        }) {
            return Ok(());
        }
        store.lock().commit()?;
    }

    let prog = Progress { done: &inner.done, total: &inner.total };
    set_phase(inner, 5);
    if cfg.rules.images {
        matcher::match_images(&store, ctl, &prog)?;
        if level.embeddings() {
            if let Some(p) = cfg.model_path.as_deref() {
                let t = cfg.similar_threshold.unwrap_or_else(|| crate::embed::ModelInfo::for_model(p).threshold);
                matcher::match_similar(&store, ctl, &prog, t)?;
            }
        }
    }
    if ctl.cancelled() {
        return Ok(());
    }
    set_phase(inner, 6);
    if cfg.rules.audio || cfg.rules.video {
        matcher::match_audio(&store, ctl, level, &prog)?;
        matcher::detect_jingles(&store, Rel::PartialAudio)?;
    }
    if ctl.cancelled() {
        return Ok(());
    }
    set_phase(inner, 7);
    if cfg.rules.video {
        matcher::match_video(&store, ctl, &prog)?;
        matcher::detect_jingles(&store, Rel::PartialVideo)?;
    }
    if ctl.cancelled() {
        return Ok(());
    }
    set_phase(inner, 8);
    let groups = {
        let st = store.lock();
        group::build(&st, &cfg.group)?
    };
    {
        let mut s = inner.status.lock();
        s.groups = groups.len() as u64;
        s.reclaim = groups.iter().map(|g| g.reclaim).sum();
    }
    *inner.groups.lock() = groups;
    Ok(())
}

fn model_id(path: &str) -> String {
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let q = crate::hashing::quick_hash(path, size).unwrap_or_default();
    format!("{size}-{q}")
}
