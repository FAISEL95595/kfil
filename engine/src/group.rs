use crate::model::{Kind, MatchDetail, Rel};
use crate::store::Store;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Member {
    pub id: i64,
    pub path: String,
    pub size: i64,
    pub mtime: i64,
    pub kind: Kind,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub duration: Option<f64>,
    pub keep: bool,
    pub selected: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Link {
    pub a: i64,
    pub b: i64,
    pub rel: Rel,
    pub score: f64,
    pub detail: MatchDetail,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Group {
    pub id: i64,
    pub kind: Kind,
    pub top: Rel,
    pub members: Vec<Member>,
    pub links: Vec<Link>,
    pub reclaim: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GroupOptions {
    #[serde(default)]
    pub roots: Vec<String>,
    pub preferred: Vec<String>,
    pub include_partial: bool,
    pub include_similar: bool,
}

fn rank(r: Rel) -> u8 {
    match r {
        Rel::Identical => 0,
        Rel::SameVideo => 1,
        Rel::SameAudio => 2,
        Rel::SameImage => 3,
        Rel::ContainedVideo => 4,
        Rel::ContainedAudio => 5,
        Rel::CroppedImage => 6,
        Rel::SimilarImage => 6,
        Rel::PartialVideo => 7,
        Rel::PartialAudio => 8,
        Rel::Jingle => 9,
    }
}

fn find(p: &mut HashMap<i64, i64>, x: i64) -> i64 {
    let mut r = x;
    while let Some(&q) = p.get(&r) {
        if q == r {
            break;
        }
        r = q;
    }
    let mut c = x;
    while let Some(&q) = p.get(&c) {
        if q == r {
            break;
        }
        p.insert(c, r);
        c = q;
    }
    r
}

fn lossless(path: &str) -> bool {
    let l = path.to_lowercase();
    [".flac", ".wav", ".alac", ".aiff", ".aif", ".ape", ".wv", ".png", ".tif", ".tiff"].iter().any(|e| l.ends_with(e))
}

fn quality(m: &Member, preferred: &[String]) -> (u8, i64, i64, i64, i64) {
    let pref = preferred.iter().any(|p| !p.is_empty() && m.path.to_lowercase().starts_with(&p.to_lowercase())) as u8;
    let pixels = m.width.unwrap_or(0) * m.height.unwrap_or(0);
    let bitrate = match m.duration {
        Some(d) if d > 1.0 => (m.size as f64 / d) as i64,
        _ => 0,
    };
    let q = match m.kind {
        Kind::Image => (pixels, lossless(&m.path) as i64, m.size),
        Kind::Video => (pixels, bitrate, m.size),
        Kind::Audio => (lossless(&m.path) as i64, bitrate, m.size),
        Kind::Other => (0, 0, -(m.path.len() as i64)),
    };
    (pref, q.0, q.1, q.2, -m.mtime)
}

fn auto_select(rel: Rel, kind: Kind) -> bool {
    match kind {
        Kind::Video => matches!(rel, Rel::Identical | Rel::SameVideo),
        _ => rel.strong(),
    }
}

pub fn build(store: &Store, opt: &GroupOptions) -> Result<Vec<Group>> {
    let mut rels = vec![Rel::Identical, Rel::SameImage, Rel::CroppedImage, Rel::SameAudio, Rel::SameVideo, Rel::ContainedAudio, Rel::ContainedVideo];
    if opt.include_partial {
        rels.push(Rel::PartialAudio);
        rels.push(Rel::PartialVideo);
    }
    if opt.include_similar {
        rels.push(Rel::SimilarImage);
    }
    let under = |p: &str| -> bool {
        opt.roots.is_empty()
            || opt.roots.iter().any(|r| {
                let r = r.trim_end_matches(['/', '\\']);
                p == r || (p.starts_with(r) && matches!(p.as_bytes().get(r.len()), Some(b'/') | Some(b'\\')))
            })
    };
    let mut keep_ids = std::collections::HashSet::new();
    if !opt.roots.is_empty() {
        let mut st = store.conn.prepare("SELECT id, path FROM files WHERE gone=0")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        for r in rows {
            let (id, path) = r?;
            if under(&path) {
                keep_ids.insert(id);
            }
        }
    }
    let rows: Vec<_> = store
        .matches_of(&rels)?
        .into_iter()
        .filter(|(a, b, _, _, _)| opt.roots.is_empty() || (keep_ids.contains(a) && keep_ids.contains(b)))
        .collect();
    let merging = |r: Rel| r.strong() || r == Rel::SimilarImage || r == Rel::CroppedImage;
    let mut parent: HashMap<i64, i64> = HashMap::new();
    for (a, b, _, _, _) in &rows {
        parent.entry(*a).or_insert(*a);
        parent.entry(*b).or_insert(*b);
    }
    for (a, b, _, _, _) in rows.iter().filter(|r| merging(r.2)) {
        parent.entry(*a).or_insert(*a);
        parent.entry(*b).or_insert(*b);
        let ra = find(&mut parent, *a);
        let rb = find(&mut parent, *b);
        if ra != rb {
            parent.insert(ra.max(rb), ra.min(rb));
        }
    }
    let ids: Vec<i64> = parent.keys().copied().collect();
    let mut comps: HashMap<i64, Vec<i64>> = HashMap::new();
    for id in ids {
        let r = find(&mut parent, id);
        comps.entry(r).or_default().push(id);
    }
    let mut links: HashMap<i64, Vec<Link>> = HashMap::new();
    let mut pairs: Vec<(Vec<i64>, Vec<Link>)> = Vec::new();
    for (a, b, rel, score, detail) in rows {
        let ra = find(&mut parent, a);
        let rb = find(&mut parent, b);
        let link = Link { a, b, rel, score, detail };
        if ra == rb {
            links.entry(ra).or_default().push(link);
        } else {
            pairs.push((vec![a.min(b), a.max(b)], vec![link]));
        }
    }
    let mut units: Vec<(i64, Vec<i64>, Vec<Link>)> = comps.into_iter().map(|(root, ids)| {
        let l = links.remove(&root).unwrap_or_default();
        (root, ids, l)
    }).collect();
    for (ids, l) in pairs {
        units.push(((ids[0] << 32) | ids[1], ids, l));
    }
    let mut out = Vec::new();
    for (root, mut members_ids, gl) in units {
        if gl.is_empty() {
            continue;
        }
        members_ids.sort_unstable();
        let mut members = Vec::new();
        for id in members_ids {
            if let Some(f) = store.file(id)? {
                let (w, h, d, _) = store.meta(id)?;
                members.push(Member {
                    id,
                    path: f.path,
                    size: f.size,
                    mtime: f.mtime,
                    kind: f.kind,
                    width: w,
                    height: h,
                    duration: d,
                    keep: false,
                    selected: false,
                });
            }
        }
        if members.len() < 2 {
            continue;
        }
        let mut kinds: HashMap<Kind, usize> = HashMap::new();
        for m in &members {
            *kinds.entry(m.kind).or_default() += 1;
        }
        let main_kind = kinds.into_iter().max_by_key(|(k, c)| (*c, k.code())).map(|x| x.0).unwrap_or(Kind::Other);
        let keeper = members
            .iter()
            .filter(|m| m.kind == main_kind)
            .max_by_key(|m| quality(m, &opt.preferred))
            .map(|m| m.id)
            .unwrap_or(members[0].id);
        let mut identical_to_keeper: Vec<i64> = vec![keeper];
        let mut changed = true;
        while changed {
            changed = false;
            for l in gl.iter().filter(|l| l.rel == Rel::Identical) {
                let (x, y) = (l.a, l.b);
                if identical_to_keeper.contains(&x) && !identical_to_keeper.contains(&y) {
                    identical_to_keeper.push(y);
                    changed = true;
                } else if identical_to_keeper.contains(&y) && !identical_to_keeper.contains(&x) {
                    identical_to_keeper.push(x);
                    changed = true;
                }
            }
        }
        for m in members.iter_mut() {
            m.keep = m.id == keeper;
            if m.keep {
                continue;
            }
            m.selected = m.kind == main_kind
                && gl.iter().any(|l| {
                    let other = if l.a == m.id { Some(l.b) } else if l.b == m.id { Some(l.a) } else { None };
                    other.map(|o| identical_to_keeper.contains(&o) && auto_select(l.rel, m.kind)).unwrap_or(false)
                });
        }
        let top = gl.iter().map(|l| l.rel).min_by_key(|r| rank(*r)).unwrap_or(Rel::Identical);
        let reclaim = members.iter().filter(|m| m.selected).map(|m| m.size).sum();
        out.push(Group { id: root, kind: main_kind, top, members, links: gl, reclaim });
    }
    out.sort_by(|a, b| b.reclaim.cmp(&a.reclaim).then(a.id.cmp(&b.id)));
    let mut seen = std::collections::HashSet::new();
    out.retain(|g| seen.insert(g.id));
    Ok(out)
}
