use crate::align::{align, align_speed, AlignParams, Aligned};
use crate::audio::{self, FAST};
use crate::imagesig::ImageSig;
use crate::model::{Level, MatchDetail, Rel, FAMILY_AUDIO, FAMILY_VIDEO};
use crate::pool::{run_items, Control};
use crate::seqindex::{candidates, IndexParams};
use crate::store::{Store, SIG_AUDIO, SIG_AUDIO_FAST, SIG_IMAGE, SIG_VIDEO};
use crate::video::VideoSig;
use anyhow::Result;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

pub const IMG_CAND: u32 = 14;
pub const IMG_SAME: u32 = 10;
pub const IMG_DH_SAME: u32 = 18;
pub const IMG_CROP_SAME: u32 = 8;
pub const PARTIAL_S: f64 = 20.0;
pub const JINGLE_MAX_S: f64 = 75.0;

pub struct Progress<'a> {
    pub done: &'a AtomicUsize,
    pub total: &'a AtomicUsize,
}

fn inverse_orient(o: u8) -> u8 {
    match o {
        1 => 3,
        3 => 1,
        x => x,
    }
}

pub fn match_images(store: &Mutex<Store>, ctl: &Control, prog: &Progress) -> Result<usize> {
    let raw = store.lock().sigs(SIG_IMAGE)?;
    let sigs: Vec<(i64, ImageSig)> = raw.into_iter().filter_map(|(id, b)| ImageSig::from_bytes(&b).map(|s| (id, s))).collect();
    let n = sigs.len();
    prog.total.store(n, Ordering::SeqCst);
    prog.done.store(0, Ordering::SeqCst);
    let tables: Vec<(u32, u32)> = if n < 100_000 { vec![(0, 8)] } else { vec![(0, 16), (5, 16)] };
    let mut buckets: Vec<HashMap<u64, Vec<u32>>> = Vec::new();
    for (rot, cb) in &tables {
        let chunks = 64 / cb;
        let mut m: HashMap<u64, Vec<u32>> = HashMap::new();
        for (i, (_, s)) in sigs.iter().enumerate() {
            if s.flat {
                continue;
            }
            let v = s.ph[0].rotate_left(*rot);
            for c in 0..chunks {
                let key = ((c as u64) << 32) | ((v >> (c * cb)) & ((1u64 << cb) - 1));
                m.entry(key).or_default().push(i as u32);
            }
        }
        buckets.push(m);
    }
    let mut best: HashMap<(u32, u32), (u32, u8)> = HashMap::new();
    let mut cropped: HashMap<(u32, u32), (u32, u8)> = HashMap::new();
    for (i, (_, s)) in sigs.iter().enumerate() {
        if i % 2048 == 0 {
            if ctl.cancelled() {
                return Ok(0);
            }
            prog.done.store(i, Ordering::SeqCst);
        }
        if s.flat {
            continue;
        }
        for o in 0..11u8 {
            let q = if o < 8 { s.ph[o as usize] } else { s.crops[(o - 8) as usize] };
            if o >= 8 && q == 0 {
                continue;
            }
            for (t, (rot, cb)) in tables.iter().enumerate() {
                let chunks = 64 / cb;
                let qv = q.rotate_left(*rot);
                for c in 0..chunks {
                    let key = ((c as u64) << 32) | ((qv >> (c * cb)) & ((1u64 << cb) - 1));
                    if let Some(list) = buckets[t].get(&key) {
                        if list.len() > 20_000 {
                            continue;
                        }
                        for &j in list {
                            let j = j as usize;
                            if j == i {
                                continue;
                            }
                            let d = (q ^ sigs[j].1.ph[0]).count_ones();
                            if d > IMG_CAND {
                                continue;
                            }
                            let (k, oo) = if i < j { ((i as u32, j as u32), o) } else { ((j as u32, i as u32), inverse_orient(o)) };
                            let e = if o >= 8 { cropped.entry(k).or_insert((u32::MAX, 0)) } else { best.entry(k).or_insert((u32::MAX, 0)) };
                            if d < e.0 || (d == e.0 && oo == 0) {
                                *e = (d, oo);
                            }
                        }
                    }
                }
            }
        }
    }
    let mut st = store.lock();
    st.delete_rels(&[Rel::SameImage, Rel::CroppedImage])?;
    let mut found = 0;
    for (k, (d, o)) in &cropped {
        if *d > IMG_CROP_SAME || best.get(k).map(|b| b.0 <= IMG_SAME).unwrap_or(false) {
            continue;
        }
        let (a, _) = &sigs[k.0 as usize];
        let (b, _) = &sigs[k.1 as usize];
        let detail = MatchDetail { orient: 0, dist: *d, speed: 1.0, cov_a: *o as f64, ..Default::default() };
        st.put_match(*a, *b, Rel::CroppedImage, 1.0 - *d as f64 / 64.0, &detail)?;
        found += 1;
    }
    for ((i, j), (d, o)) in best {
        let (a, sa) = &sigs[i as usize];
        let (b, sb) = &sigs[j as usize];
        if d > IMG_SAME {
            continue;
        }
        let dh = (sa.dh ^ sb.dh).count_ones();
        if o == 0 && dh > IMG_DH_SAME {
            continue;
        }
        let detail = MatchDetail { orient: o, dist: d, speed: 1.0, ..Default::default() };
        st.put_match(*a, *b, Rel::SameImage, 1.0 - d as f64 / 64.0, &detail)?;
        found += 1;
    }
    st.commit()?;
    prog.done.store(n, Ordering::SeqCst);
    Ok(found)
}

fn with_segments(a: &[u64], b: &[u64], p: &AlignParams, r: Aligned) -> Aligned {
    let map = crate::align::segments(a, b, p, r.speed);
    let total = (map.shared() * p.fps).round() as usize;
    if total <= r.run || map.segs.is_empty() {
        return r;
    }
    let mut out = r;
    out.run = total;
    out.a_start = (map.segs[0].a0 * p.fps).round() as usize;
    out.b_start = (map.segs[0].b0 * p.fps).round() as usize;
    out
}

pub fn classify_audio(r: &Aligned, fps: f64) -> Option<Rel> {
    if r.cov_short() >= 0.8 {
        return Some(if r.cov_long() >= 0.6 { Rel::SameAudio } else { Rel::ContainedAudio });
    }
    if r.run as f64 / fps >= PARTIAL_S {
        return Some(Rel::PartialAudio);
    }
    None
}

pub fn classify_video(r: &Aligned, fps: f64) -> Option<Rel> {
    let run_s = r.run as f64 / fps;
    if r.cov_short() >= 0.8 && run_s >= 2.0 {
        return Some(if r.cov_long() >= 0.6 { Rel::SameVideo } else { Rel::ContainedVideo });
    }
    if run_s >= PARTIAL_S || (r.cov_short() >= 0.5 && run_s >= 8.0) {
        return Some(Rel::PartialVideo);
    }
    None
}

fn detail_from(r: &Aligned, fps: f64) -> MatchDetail {
    MatchDetail {
        a_start: r.a_start as f64 / fps,
        b_start: r.b_start as f64 / fps,
        len: r.run as f64 / fps,
        speed: r.speed,
        err: r.err as f64,
        cov_a: r.cov_a(),
        cov_b: r.cov_b(),
        orient: 0,
        dist: 0,
    }
}

pub fn match_audio(store: &Mutex<Store>, ctl: &Control, level: Level, prog: &Progress) -> Result<usize> {
    let (main, fast) = {
        let st = store.lock();
        let main: Vec<(i64, Vec<u64>)> =
            st.sigs(SIG_AUDIO)?.into_iter().map(|(id, b)| (id, audio::from_bytes(&b).into_iter().map(|x| x as u64).collect())).collect();
        let fast: Vec<(i64, Vec<Vec<u64>>)> = if level.resample_search() {
            st.sigs(SIG_AUDIO_FAST)?
                .into_iter()
                .map(|(id, b)| (id, audio::fast_from_bytes(&b).into_iter().map(|v| v.into_iter().map(|x| x as u64).collect()).collect()))
                .collect()
        } else {
            Vec::new()
        };
        (main, fast)
    };
    let pos: HashMap<i64, usize> = main.iter().enumerate().map(|(i, (id, _))| (*id, i)).collect();
    let mut seqs: Vec<&[u64]> = main.iter().map(|(_, v)| v.as_slice()).collect();
    let mut owner: Vec<(usize, Option<usize>)> = (0..main.len()).map(|i| (i, None)).collect();
    for (id, list) in &fast {
        if let Some(&p) = pos.get(id) {
            for (fi, v) in list.iter().enumerate() {
                seqs.push(v.as_slice());
                owner.push((p, Some(fi)));
            }
        }
    }
    let params = IndexParams { value_bits: 32, masks: level.audio_masks(), bin: 16, max_score: 25, mem_budget: 256 << 20 };
    let cands = candidates(&seqs, 40, &params, ctl);
    let mut pairs: HashMap<(usize, usize), (u32, Option<(usize, usize)>)> = HashMap::new();
    for c in cands {
        let (oa, fa) = owner[c.a];
        let (ob, fb) = owner[c.b];
        if oa == ob || (fa.is_some() && fb.is_some()) {
            continue;
        }
        let fastv = match (fa, fb) {
            (Some(f), None) => Some((oa, f)),
            (None, Some(f)) => Some((ob, f)),
            _ => None,
        };
        let key = if oa < ob { (oa, ob) } else { (ob, oa) };
        let e = pairs.entry(key).or_insert((0, None));
        if fastv.is_none() && e.1.is_some() {
            *e = (c.score, None);
        } else if e.0 == 0 || (fastv.is_some() == e.1.is_some() && c.score > e.0) {
            *e = (c.score, fastv);
        }
    }
    let todo: Vec<((usize, usize), Option<(usize, usize)>)> = {
        let st = store.lock();
        pairs
            .into_iter()
            .filter(|((a, b), _)| !st.is_verified(main[*a].0, main[*b].0, FAMILY_AUDIO).unwrap_or(false))
            .map(|(k, (_, f))| (k, f))
            .collect()
    };
    prog.total.store(todo.len(), Ordering::SeqCst);
    prog.done.store(0, Ordering::SeqCst);
    let found = AtomicUsize::new(0);
    let p = AlignParams::audio();
    run_items(ctl, todo, |_, ((a, b), fastv)| {
        let (ida, va) = &main[a];
        let (idb, vb) = &main[b];
        let r = match fastv {
            None => with_segments(va, vb, &p, align_speed(va, vb, &p, 0.94, 1.06)),
            Some((o, fi)) => {
                let fseq = &fast.iter().find(|(id, _)| *id == main[o].0).map(|(_, l)| &l[fi]);
                match fseq {
                    Some(fs) => {
                        let other = if o == a { vb } else { va };
                        let mut r = align_speed(fs, other, &p, 0.94, 1.06);
                        r.a_start = (r.a_start as f64 * FAST[fi]).round() as usize;
                        r.speed *= FAST[fi];
                        if o != a {
                            std::mem::swap(&mut r.a_start, &mut r.b_start);
                            std::mem::swap(&mut r.len_a, &mut r.len_b);
                            r.speed = 1.0 / r.speed;
                        }
                        r
                    }
                    None => align_speed(va, vb, &p, 0.94, 1.06),
                }
            }
        };
        let rel = classify_audio(&r, p.fps);
        let mut st = store.lock();
        if let Some(rel) = rel {
            let _ = st.put_match(*ida, *idb, rel, r.cov_short(), &detail_from(&r, p.fps));
            found.fetch_add(1, Ordering::SeqCst);
        }
        let _ = st.set_verified(*ida, *idb, FAMILY_AUDIO);
        prog.done.fetch_add(1, Ordering::SeqCst);
    });
    store.lock().commit()?;
    Ok(found.load(Ordering::SeqCst))
}

pub fn match_video(store: &Mutex<Store>, ctl: &Control, prog: &Progress) -> Result<usize> {
    let sigs: Vec<(i64, VideoSig)> = store.lock().sigs(SIG_VIDEO)?.into_iter().filter_map(|(id, b)| VideoSig::from_bytes(&b).map(|s| (id, s))).collect();
    let seqs: Vec<&[u64]> = sigs.iter().map(|(_, s)| s.frames.as_slice()).collect();
    let params = IndexParams { value_bits: 64, masks: 4, bin: 4, max_score: 25, mem_budget: 128 << 20 };
    let cands = candidates(&seqs, 3, &params, ctl);
    let todo: Vec<(usize, usize)> = {
        let st = store.lock();
        cands
            .into_iter()
            .filter(|c| (sigs[c.a].1.step - sigs[c.b].1.step).abs() < 1e-6)
            .filter(|c| !st.is_verified(sigs[c.a].0, sigs[c.b].0, FAMILY_VIDEO).unwrap_or(false))
            .map(|c| (c.a, c.b))
            .collect()
    };
    prog.total.store(todo.len(), Ordering::SeqCst);
    prog.done.store(0, Ordering::SeqCst);
    let found = AtomicUsize::new(0);
    run_items(ctl, todo, |_, (a, b)| {
        let (ida, sa) = &sigs[a];
        let (idb, sb) = &sigs[b];
        let p = AlignParams::video(sa.step);
        let r = align(&sa.frames, &sb.frames, &p);
        let rel = classify_video(&r, p.fps);
        let mut st = store.lock();
        if let Some(rel) = rel {
            let _ = st.put_match(*ida, *idb, rel, r.cov_short(), &detail_from(&r, p.fps));
            found.fetch_add(1, Ordering::SeqCst);
        }
        let _ = st.set_verified(*ida, *idb, FAMILY_VIDEO);
        prog.done.fetch_add(1, Ordering::SeqCst);
    });
    store.lock().commit()?;
    Ok(found.load(Ordering::SeqCst))
}

pub fn detect_jingles(store: &Mutex<Store>, partial: Rel) -> Result<usize> {
    let mut st = store.lock();
    let rows = st.matches_of(&[partial, Rel::Jingle])?;
    let rows: Vec<_> = rows.into_iter().filter(|r| r.2 == partial || (r.2 == Rel::Jingle && is_family(&r.4, partial))).collect();
    let mut per: HashMap<i64, Vec<(f64, f64, i64)>> = HashMap::new();
    for (a, b, _, _, d) in &rows {
        per.entry(*a).or_default().push((d.a_start, d.a_start + d.len, *b));
        per.entry(*b).or_default().push((d.b_start, d.b_start + d.len, *a));
    }
    let mut regions: HashMap<i64, Vec<(f64, f64)>> = HashMap::new();
    for (f, iv) in &per {
        let mut pts: Vec<f64> = iv.iter().flat_map(|x| [x.0, x.1]).collect();
        pts.sort_by(|x, y| x.partial_cmp(y).unwrap());
        pts.dedup();
        let mut reg: Vec<(f64, f64)> = Vec::new();
        for w in pts.windows(2) {
            let mid = (w[0] + w[1]) / 2.0;
            let mut partners: Vec<i64> = iv.iter().filter(|x| x.0 <= mid && mid <= x.1).map(|x| x.2).collect();
            partners.sort_unstable();
            partners.dedup();
            if partners.len() >= 3 && w[1] - w[0] <= JINGLE_MAX_S {
                match reg.last_mut() {
                    Some(l) if (l.1 - w[0]).abs() < 1e-6 => l.1 = w[1],
                    _ => reg.push((w[0], w[1])),
                }
            }
        }
        if !reg.is_empty() {
            regions.insert(*f, reg);
        }
    }
    for reg in regions.values_mut() {
        reg.retain(|(x, y)| y - x <= JINGLE_MAX_S);
    }
    let inside = |f: i64, s: f64, e: f64| -> bool {
        regions
            .get(&f)
            .map(|r| r.iter().map(|(x, y)| (y.min(e) - x.max(s)).max(0.0)).sum::<f64>() >= 0.8 * (e - s))
            .unwrap_or(false)
    };
    let mut changed = 0;
    for (a, b, rel, score, d) in rows {
        let jingle = inside(a, d.a_start, d.a_start + d.len) || inside(b, d.b_start, d.b_start + d.len);
        let want = if jingle { Rel::Jingle } else { partial };
        if want != rel {
            st.conn.execute("DELETE FROM matches WHERE a=? AND b=? AND rel=?", rusqlite::params![a, b, rel.code()])?;
            let mut dd = d.clone();
            dd.orient = if partial == Rel::PartialVideo { 1 } else { 0 };
            st.put_match(a, b, want, score, &dd)?;
            changed += 1;
        }
    }
    st.commit()?;
    Ok(changed)
}

fn is_family(d: &MatchDetail, partial: Rel) -> bool {
    (d.orient == 1) == (partial == Rel::PartialVideo)
}

pub const SIMILAR_COS: f32 = 0.90;
pub const SIMILAR_WINDOW_S: i64 = 15 * 60;

pub fn match_similar(store: &Mutex<Store>, ctl: &Control, prog: &Progress, threshold: f32) -> Result<usize> {
    let rows = store.lock().sigs_with_mtime(crate::store::SIG_EMBED)?;
    let v: Vec<(i64, i64, Vec<i8>)> = rows.into_iter().map(|(id, m, b)| (id, m, b.into_iter().map(|x| x as i8).collect())).collect();
    let strong: std::collections::HashSet<(i64, i64)> = store
        .lock()
        .matches_of(&[Rel::Identical, Rel::SameImage, Rel::CroppedImage])?
        .into_iter()
        .map(|(a, b, _, _, _)| (a.min(b), a.max(b)))
        .collect();
    prog.total.store(v.len(), Ordering::SeqCst);
    prog.done.store(0, Ordering::SeqCst);
    let mut found = Vec::new();
    for i in 0..v.len() {
        if i % 1024 == 0 {
            if ctl.cancelled() {
                return Ok(0);
            }
            prog.done.store(i, Ordering::SeqCst);
        }
        let (ia, ma, ea) = &v[i];
        for (ib, mb, eb) in v[i + 1..].iter() {
            if mb - ma > SIMILAR_WINDOW_S {
                break;
            }
            let c = crate::embed::cosine(ea, eb);
            if c >= threshold && !strong.contains(&((*ia).min(*ib), (*ia).max(*ib))) {
                found.push((*ia, *ib, c));
            }
        }
    }
    let mut st = store.lock();
    st.delete_rels(&[Rel::SimilarImage])?;
    for (a, b, c) in &found {
        st.put_match(*a, *b, Rel::SimilarImage, *c as f64, &MatchDetail { speed: 1.0, ..Default::default() })?;
    }
    st.commit()?;
    Ok(found.len())
}
