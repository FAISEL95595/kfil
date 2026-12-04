import sys, os, json, subprocess, hashlib
import numpy as np

FPS = 11025 / 1365.0


def fingerprint(path, cache_dir):
    st = os.stat(path)
    key = hashlib.sha1(f"{os.path.abspath(path)}|{st.st_size}|{st.st_mtime_ns}".encode()).hexdigest()
    cp = os.path.join(cache_dir, key + ".npy")
    if os.path.exists(cp):
        return np.load(cp)
    raw = subprocess.run(["ffmpeg", "-v", "error", "-i", path, "-vn", "-f", "chromaprint", "-fp_format", "raw", "-"],
                         capture_output=True, check=True).stdout
    fp = np.frombuffer(raw, dtype="<u4").copy()
    np.save(cp, fp)
    return fp


def _bits(fp):
    return ((fp[:, None] >> np.arange(32, dtype=np.uint32)) & 1).astype(np.float32) * 2 - 1


def lag_scores(a, b, min_overlap):
    la, lb = len(a), len(b)
    n = 1 << int(np.ceil(np.log2(la + lb)))
    fa = np.fft.rfft(_bits(a), n=n, axis=0)
    fb = np.fft.rfft(_bits(b), n=n, axis=0)
    corr = np.fft.irfft((fa * np.conj(fb)).sum(axis=1), n=n)
    lags = np.arange(-(lb - 1), la)
    c = np.concatenate([corr[n - (lb - 1):], corr[:la]])
    overlap = np.minimum(lb, la - lags) - np.maximum(0, -lags)
    ok = overlap >= min_overlap
    return lags[ok], np.rint(c[ok]).astype(np.int64), overlap[ok]


def best_run(a, b, lag, win, thr, max_gap):
    i0 = max(0, lag)
    j0 = max(0, -lag)
    m = min(len(a) - i0, len(b) - j0)
    err = np.bitwise_count(a[i0:i0 + m] ^ b[j0:j0 + m]).astype(np.float32) / 32.0
    if m < win:
        sm = np.full(m, err.mean())
    else:
        k = np.ones(win, dtype=np.float32) / win
        sm = np.convolve(err, k, mode="same")
    good = sm < thr
    best = (0, 0, 0)
    start = None
    gap = 0
    last_good = -1
    for i in range(m):
        if good[i]:
            if start is None:
                start = i
            last_good = i
            gap = 0
        elif start is not None:
            gap += 1
            if gap > max_gap:
                L = last_good - start + 1
                if L > best[0]:
                    best = (L, start, last_good)
                start = None
                gap = 0
    if start is not None:
        L = last_good - start + 1
        if L > best[0]:
            best = (L, start, last_good)
    L, s, e = best
    seg_ber = float(err[s:e + 1].mean()) if L else 1.0
    exact = float((a[i0 + s:i0 + e + 1] == b[j0 + s:j0 + e + 1]).mean()) if L else 0.0
    return {"lag": int(lag), "run": int(L), "a_start": i0 + s, "b_start": j0 + s, "ber": seg_ber, "exact": exact,
            "global_ber": float(err.mean())}


def match(a, b, min_overlap_s=8.0, win_s=4.0, thr=0.33, gap_s=2.0, topk=5):
    mo = int(min_overlap_s * FPS)
    if min(len(a), len(b)) < mo:
        mo = min(len(a), len(b))
    lags, c, ov = lag_scores(a, b, mo)
    order = np.argsort(-c)
    picked = []
    for idx in order:
        if len(picked) >= topk:
            break
        if all(abs(lags[idx] - p) > int(2 * FPS) for p in picked):
            picked.append(int(lags[idx]))
    res = max((best_run(a, b, lg, int(win_s * FPS), thr, int(gap_s * FPS)) for lg in picked), key=lambda r: r["run"])
    short = min(len(a), len(b))
    res["run_s"] = res["run"] / FPS
    res["coverage_short"] = res["run"] / short
    res["coverage_long"] = res["run"] / max(len(a), len(b))
    res["lag_s"] = res["lag"] / FPS
    return res


def classify(r, dup_cov=0.8, long_cov=0.6, part_s=20.0):
    if r["coverage_short"] >= dup_cov:
        return "same" if r["coverage_long"] >= long_cov else "contained"
    if r["run_s"] >= part_s:
        return "partial"
    return "different"


if __name__ == "__main__":
    cache = sys.argv[1]
    os.makedirs(cache, exist_ok=True)
    files = sys.argv[2:]
    fps = {f: fingerprint(f, cache) for f in files}
    for i, f in enumerate(files):
        for g in files[i + 1:]:
            r = match(fps[f], fps[g])
            print(json.dumps({"a": f, "b": g, "cls": classify(r), **{k: (round(v, 3) if isinstance(v, float) else v) for k, v in r.items()}}))


def stretch(fp, s):
    m = int(round(len(fp) * s))
    idx = np.clip(np.round(np.arange(m) / s).astype(np.int64), 0, len(fp) - 1)
    return fp[idx]


def match_speed(a, b, smin=0.94, smax=1.06, coarse=0.01, fine=0.002, **kw):
    best = None
    for s in np.arange(smin, smax + 1e-9, coarse):
        r = match(a, stretch(b, s), **kw)
        r["speed"] = float(s)
        if best is None or r["run"] > best["run"]:
            best = r
    c = best["speed"]
    for s in np.arange(c - coarse, c + coarse + 1e-9, fine):
        r = match(a, stretch(b, s), **kw)
        r["speed"] = float(s)
        if r["run"] > best["run"]:
            best = r
    best["coverage_short"] = best["run"] / min(len(a), int(round(len(b) * best["speed"])))
    best["coverage_long"] = best["run"] / max(len(a), int(round(len(b) * best["speed"])))
    return best
