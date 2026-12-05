use realfft::num_complex::Complex32;
use realfft::RealFftPlanner;

pub const FLAT: u64 = u64::MAX;

#[derive(Clone, Debug)]
pub struct AlignParams {
    pub fps: f64,
    pub bits: u32,
    pub min_overlap_s: f64,
    pub win_s: f64,
    pub thr: f32,
    pub gap_s: f64,
    pub topk: usize,
}

impl AlignParams {
    pub fn audio() -> AlignParams {
        AlignParams { fps: crate::audio::FPS, bits: 32, min_overlap_s: 8.0, win_s: 4.0, thr: 0.33, gap_s: 2.0, topk: 5 }
    }

    pub fn video(step: f64) -> AlignParams {
        let fps = 1.0 / step;
        AlignParams { fps, bits: 64, min_overlap_s: (3.0 * step).max(4.0), win_s: (3.0 * step).max(3.0), thr: 0.27, gap_s: (2.0 * step).max(3.0), topk: 5 }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Aligned {
    pub lag: i64,
    pub run: usize,
    pub a_start: usize,
    pub b_start: usize,
    pub err: f32,
    pub speed: f64,
    pub len_a: usize,
    pub len_b: usize,
}

impl Aligned {
    pub fn cov_a(&self) -> f64 {
        self.run as f64 / self.len_a.max(1) as f64
    }

    pub fn cov_b(&self) -> f64 {
        self.run as f64 / self.len_b.max(1) as f64
    }

    pub fn cov_short(&self) -> f64 {
        self.run as f64 / self.len_a.min(self.len_b).max(1) as f64
    }

    pub fn cov_long(&self) -> f64 {
        self.run as f64 / self.len_a.max(self.len_b).max(1) as f64
    }
}

struct Spectra {
    n: usize,
    acc: Vec<Vec<Complex32>>,
}

fn spectra(planner: &mut RealFftPlanner<f32>, v: &[u64], bits: u32, n: usize) -> Spectra {
    let fft = planner.plan_fft_forward(n);
    let mut out = Vec::with_capacity(bits as usize);
    let mut buf = vec![0f32; n];
    for k in 0..bits {
        for (i, x) in buf.iter_mut().enumerate() {
            *x = if i < v.len() {
                if v[i] == FLAT {
                    0.0
                } else if (v[i] >> k) & 1 == 1 {
                    1.0
                } else {
                    -1.0
                }
            } else {
                0.0
            };
        }
        let mut spec = fft.make_output_vec();
        let _ = fft.process(&mut buf, &mut spec);
        out.push(spec);
    }
    Spectra { n, acc: out }
}

fn correlate(planner: &mut RealFftPlanner<f32>, a: &Spectra, b: &Spectra, la: usize, lb: usize, min_overlap: usize) -> Vec<(i64, f32)> {
    let n = a.n;
    let mut sum = vec![Complex32::new(0.0, 0.0); n / 2 + 1];
    for (sa, sb) in a.acc.iter().zip(b.acc.iter()) {
        for ((s, x), y) in sum.iter_mut().zip(sa.iter()).zip(sb.iter()) {
            *s += x * y.conj();
        }
    }
    let ifft = planner.plan_fft_inverse(n);
    let mut out = vec![0f32; n];
    let _ = ifft.process(&mut sum, &mut out);
    let mut res = Vec::with_capacity(la + lb);
    for lag in -(lb as i64 - 1)..(la as i64) {
        let ov = (lb as i64).min(la as i64 - lag) - (0i64).max(-lag);
        if ov < min_overlap as i64 {
            continue;
        }
        let idx = if lag >= 0 { lag as usize } else { (n as i64 + lag) as usize };
        res.push((lag, out[idx] / n as f32));
    }
    res
}

fn pick_lags(mut c: Vec<(i64, f32)>, topk: usize, sep: i64) -> Vec<i64> {
    c.sort_by(|x, y| y.1.partial_cmp(&x.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut picked: Vec<i64> = Vec::new();
    for (lag, _) in c.into_iter().take(4000) {
        if picked.len() >= topk {
            break;
        }
        if picked.iter().all(|p| (lag - p).abs() > sep) {
            picked.push(lag);
        }
    }
    picked
}

pub fn best_run(a: &[u64], b: &[u64], lag: i64, p: &AlignParams) -> Aligned {
    let i0 = lag.max(0) as usize;
    let j0 = (-lag).max(0) as usize;
    let m = a.len().saturating_sub(i0).min(b.len().saturating_sub(j0));
    let mut res = Aligned { lag, len_a: a.len(), len_b: b.len(), speed: 1.0, err: 1.0, ..Default::default() };
    if m == 0 {
        return res;
    }
    let bits = p.bits as f32;
    let err: Vec<f32> = (0..m)
        .map(|k| {
            let x = a[i0 + k];
            let y = b[j0 + k];
            if x == FLAT && y == FLAT {
                0.15
            } else if x == FLAT || y == FLAT {
                0.5
            } else {
                (x ^ y).count_ones() as f32 / bits
            }
        })
        .collect();
    let win = ((p.win_s * p.fps).round() as usize).max(1);
    let mut pre = vec![0f64; m + 1];
    for k in 0..m {
        pre[k + 1] = pre[k] + err[k] as f64;
    }
    let h1 = (win - 1) / 2;
    let h2 = win - 1 - h1;
    let max_gap = (p.gap_s * p.fps).round() as usize;
    let mut best = (0usize, 0usize, 0usize);
    let mut start: Option<usize> = None;
    let mut last_good = 0usize;
    let mut gap = 0usize;
    for k in 0..m {
        let lo = k.saturating_sub(h1);
        let hi = (k + h2 + 1).min(m);
        let sm = (pre[hi] - pre[lo]) / (hi - lo) as f64;
        if (sm as f32) < p.thr {
            if start.is_none() {
                start = Some(k);
            }
            last_good = k;
            gap = 0;
        } else if let Some(s) = start {
            gap += 1;
            if gap > max_gap {
                let l = last_good - s + 1;
                if l > best.0 {
                    best = (l, s, last_good);
                }
                start = None;
                gap = 0;
            }
        }
    }
    if let Some(s) = start {
        let l = last_good - s + 1;
        if l > best.0 {
            best = (l, s, last_good);
        }
    }
    let (l, s, e) = best;
    if l > 0 {
        res.run = l;
        res.a_start = i0 + s;
        res.b_start = j0 + s;
        res.err = ((pre[e + 1] - pre[s]) / l as f64) as f32;
    }
    res
}

pub fn align(a: &[u64], b: &[u64], p: &AlignParams) -> Aligned {
    let mut planner = RealFftPlanner::<f32>::new();
    let n = (a.len() + b.len()).next_power_of_two();
    let sa = spectra(&mut planner, a, p.bits, n);
    align_with(&mut planner, a, &sa, b, p)
}

fn align_with(planner: &mut RealFftPlanner<f32>, a: &[u64], sa: &Spectra, b: &[u64], p: &AlignParams) -> Aligned {
    let n = sa.n;
    let sb = spectra(planner, b, p.bits, n);
    let mo = ((p.min_overlap_s * p.fps) as usize).min(a.len()).min(b.len()).max(1);
    let c = correlate(planner, sa, &sb, a.len(), b.len(), mo);
    let lags = pick_lags(c, p.topk, (2.0 * p.fps) as i64);
    let mut best = Aligned { len_a: a.len(), len_b: b.len(), speed: 1.0, err: 1.0, ..Default::default() };
    for lag in lags {
        let r = best_run(a, b, lag, p);
        if r.run > best.run {
            best = r;
        }
    }
    best
}

pub fn stretch(v: &[u64], s: f64) -> Vec<u64> {
    let m = ((v.len() as f64) * s).round() as usize;
    (0..m).map(|i| v[((i as f64 / s).round() as usize).min(v.len() - 1)]).collect()
}

pub fn align_speed(a: &[u64], b: &[u64], p: &AlignParams, lo: f64, hi: f64) -> Aligned {
    let mut planner = RealFftPlanner::<f32>::new();
    let n = (a.len() + ((b.len() as f64) * hi).ceil() as usize + 2).next_power_of_two();
    let sa = spectra(&mut planner, a, p.bits, n);
    let mut best: Option<Aligned> = None;
    let try_speed = |s: f64, planner: &mut RealFftPlanner<f32>, best: &mut Option<Aligned>| {
        let bs = if (s - 1.0).abs() < 1e-9 { b.to_vec() } else { stretch(b, s) };
        if bs.len() + a.len() > n {
            return;
        }
        let mut r = align_with(planner, a, &sa, &bs, p);
        r.speed = s;
        r.b_start = ((r.b_start as f64) / s).round() as usize;
        r.len_b = bs.len();
        if best.as_ref().map(|x| r.run > x.run).unwrap_or(true) {
            *best = Some(r);
        }
    };
    let mut s = lo;
    while s <= hi + 1e-9 {
        try_speed(s, &mut planner, &mut best);
        s += 0.01;
    }
    let c = best.as_ref().map(|x| x.speed).unwrap_or(1.0);
    let mut s = c - 0.01;
    while s <= c + 0.01 + 1e-9 {
        if (s - c).abs() > 1e-6 {
            try_speed(s, &mut planner, &mut best);
        }
        s += 0.002;
    }
    best.unwrap_or_default()
}
