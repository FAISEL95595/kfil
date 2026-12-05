use crate::align::FLAT;
use crate::pool::Control;
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct IndexParams {
    pub value_bits: u32,
    pub masks: usize,
    pub bin: i64,
    pub max_score: u32,
    pub mem_budget: usize,
}

#[derive(Clone, Debug)]
pub struct Candidate {
    pub a: usize,
    pub b: usize,
    pub score: u32,
}

fn key_bits_for(entries_per_mask: usize) -> u32 {
    let l = (entries_per_mask.max(2) as f64).log2().ceil() as u32;
    (l + 6).clamp(22, 28)
}

fn shifts(value_bits: u32, key_bits: u32, masks: usize) -> Vec<u32> {
    let span = value_bits.saturating_sub(key_bits);
    (0..masks).map(|i| if masks <= 1 { 0 } else { (span as usize * i / (masks - 1)) as u32 }).collect()
}

pub fn candidates(seqs: &[&[u64]], min_len: usize, p: &IndexParams, ctl: &Control) -> Vec<Candidate> {
    let total: usize = seqs.iter().filter(|s| s.len() >= min_len).map(|s| s.len()).sum();
    if total == 0 {
        return Vec::new();
    }
    let kb = key_bits_for(total);
    let sh = shifts(p.value_bits, kb, p.masks);
    let kmask: u64 = (1u64 << kb) - 1;
    let entries = total * p.masks;
    let passes = ((entries * 12) / p.mem_budget.max(1 << 20) + 1).max(1) as u64;
    let avg = entries as f64 / (p.masks as f64 * (1u64 << kb) as f64);
    let cap = ((avg * 8.0).ceil() as usize).max(48);
    let mut acc: Vec<(u64, i32, u32)> = Vec::new();
    for pass in 0..passes {
        if ctl.cancelled() {
            return Vec::new();
        }
        let mut ent: Vec<(u64, u32, u32)> = Vec::with_capacity(entries / passes as usize + 16);
        for (fi, s) in seqs.iter().enumerate() {
            if s.len() < min_len {
                continue;
            }
            for (pos, v) in s.iter().enumerate() {
                if *v == FLAT {
                    continue;
                }
                for (mi, shift) in sh.iter().enumerate() {
                    let k = ((v >> shift) & kmask) | ((mi as u64) << kb);
                    if k % passes == pass {
                        ent.push((k, fi as u32, pos as u32));
                    }
                }
            }
        }
        ent.sort_unstable_by_key(|e| e.0);
        let mut votes: Vec<(u64, i32)> = Vec::new();
        let mut i = 0;
        while i < ent.len() {
            let mut j = i + 1;
            while j < ent.len() && ent[j].0 == ent[i].0 {
                j += 1;
            }
            let g = &ent[i..j];
            if g.len() > 1 && g.len() <= cap {
                for x in 0..g.len() {
                    for y in (x + 1)..g.len() {
                        let (fa, pa, fb, pb) = if g[x].1 < g[y].1 {
                            (g[x].1, g[x].2, g[y].1, g[y].2)
                        } else if g[x].1 > g[y].1 {
                            (g[y].1, g[y].2, g[x].1, g[x].2)
                        } else {
                            continue;
                        };
                        let d = pa as i64 - pb as i64;
                        let bin = d.div_euclid(p.bin) as i32;
                        votes.push((((fa as u64) << 32) | fb as u64, bin));
                    }
                }
            }
            i = j;
        }
        drop(ent);
        votes.sort_unstable();
        let mut k = 0;
        while k < votes.len() {
            let mut l = k + 1;
            while l < votes.len() && votes[l] == votes[k] {
                l += 1;
            }
            acc.push((votes[k].0, votes[k].1, (l - k) as u32));
            k = l;
        }
    }
    acc.sort_unstable_by_key(|e| (e.0, e.1));
    let mut merged: Vec<(u64, i32, u32)> = Vec::with_capacity(acc.len());
    for e in acc {
        match merged.last_mut() {
            Some(m) if m.0 == e.0 && m.1 == e.1 => m.2 += e.2,
            _ => merged.push(e),
        }
    }
    let mut scores: Vec<(u64, u32)> = Vec::new();
    let mut i = 0;
    while i < merged.len() {
        let mut j = i + 1;
        while j < merged.len() && merged[j].0 == merged[i].0 {
            j += 1;
        }
        let g = &merged[i..j];
        let map: HashMap<i32, u32> = g.iter().map(|e| (e.1, e.2)).collect();
        let best = g
            .iter()
            .map(|e| map.get(&(e.1 - 1)).copied().unwrap_or(0) + e.2 + map.get(&(e.1 + 1)).copied().unwrap_or(0))
            .max()
            .unwrap_or(0);
        scores.push((merged[i].0, best));
        i = j;
    }
    let mut nz: Vec<u32> = scores.iter().map(|s| s.1).collect();
    nz.sort_unstable();
    let med = if nz.is_empty() { 1 } else { nz[nz.len() / 2] };
    let thr = (med * 8).clamp(10, p.max_score);
    let mut out = Vec::new();
    for (pair, sc) in scores {
        let a = (pair >> 32) as usize;
        let b = (pair & 0xffff_ffff) as usize;
        let short = seqs[a].len().min(seqs[b].len());
        let need = thr.min(((short as f64) * 0.04 * p.masks as f64).max(4.0) as u32);
        if sc >= need {
            out.push(Candidate { a, b, score: sc });
        }
    }
    out
}
