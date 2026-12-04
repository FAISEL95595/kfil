import sys, os, json, time, itertools
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import audio_match as am

orig_dir, var_dir, cache, out = sys.argv[1:5]
os.makedirs(cache, exist_ok=True)
truth = json.load(open(os.path.join(var_dir, "truth.json")))
files = sorted(os.path.join(orig_dir, f) for f in os.listdir(orig_dir) if f.rsplit(".", 1)[-1] in ("mp3", "ogg", "oga", "flac", "wav"))
files += sorted(os.path.join(var_dir, t["variant"]) for t in truth)
name = lambda p: os.path.basename(p)

group = {name(f): name(f) for f in files}
kind = {}
for t in truth:
    group[t["variant"]] = t["base"]
    kind[t["variant"]] = t["kind"]
for a, b in [("ia37.mp3", "ia38.mp3"), ("ia40.mp3", "ia41.mp3"), ("wm01.ogg", "wm02.ogg")]:
    group[b] = a
fillers = ["ia26.mp3", "ia27.mp3", "ia29.mp3"]
bases = ["ia01.mp3", "ia05.mp3", "ia08.mp3", "ia12.mp3", "ia14.mp3", "ia19.mp3", "ia23.mp3", "wm03.ogg"]
inside_has = {}
for bi, b in enumerate(bases):
    v = [t["variant"] for t in truth if t["base"] == b and t["kind"] == "inside_long"][0]
    inside_has[v] = {fillers[bi % 3], fillers[(bi + 1) % 3]}
covers = [{"ia21.mp3", "ia31.mp3", "ia32.mp3"}, {"ia24.mp3", "ia33.mp3", "ia34.mp3", "ia35.mp3"},
          {"ia08.mp3", "ia36.mp3", "ia37.mp3", "ia38.mp3", "ia39.mp3"}, {"ia02.mp3", "ia40.mp3", "ia41.mp3", "ia42.mp3", "ia43.mp3", "ia44.mp3"}]
cover_of = {}
for ci, c in enumerate(covers):
    for f in c:
        cover_of[f] = ci


def expected(a, b):
    ga, gb = group[a], group[b]
    ka, kb = kind.get(a, ""), kind.get(b, "")
    if ga == gb:
        if {ka, kb} & {"pitch_up1", "tempo_105"}:
            return "limit"
        if "inside_long" in (ka, kb) and not (ka == kb):
            return "contained"
        return "same"
    for x, y in ((a, b), (b, a)):
        if x in inside_has and group[y] in inside_has[x] and kind.get(y, "") == "":
            return "contained"
        if x in inside_has and y in inside_has and inside_has[x] & inside_has[y]:
            return "partial_ok"
    if cover_of.get(ga) is not None and cover_of.get(ga) == cover_of.get(gb):
        return "cover"
    return "different"


t0 = time.time()
fps = {}
fp_time = {}
for f in files:
    s = time.time()
    fps[name(f)] = am.fingerprint(f, cache)
    fp_time[name(f)] = time.time() - s
t_fp = time.time() - t0
maxlen = max(len(v) for v in fps.values())
n = 1 << int(np.ceil(np.log2(2 * maxlen)))
spec = {k: np.fft.rfft(am._bits(v), n=n, axis=0).astype(np.complex64) for k, v in fps.items()}


def fast_match(a, b, min_overlap_s=8.0, win_s=4.0, thr=0.33, gap_s=2.0, topk=5):
    A, B = fps[a], fps[b]
    la, lb = len(A), len(B)
    corr = np.fft.irfft((spec[a] * np.conj(spec[b])).sum(axis=1), n=n)
    lags = np.arange(-(lb - 1), la)
    c = np.concatenate([corr[n - (lb - 1):], corr[:la]])
    ov = np.minimum(lb, la - lags) - np.maximum(0, -lags)
    mo = min(int(min_overlap_s * am.FPS), la, lb)
    ok = ov >= mo
    lags, c = lags[ok], c[ok]
    order = np.argsort(-c)
    picked = []
    for idx in order[:200]:
        if len(picked) >= topk:
            break
        if all(abs(lags[idx] - p) > int(2 * am.FPS) for p in picked):
            picked.append(int(lags[idx]))
    r = max((am.best_run(A, B, lg, int(win_s * am.FPS), thr, int(gap_s * am.FPS)) for lg in picked), key=lambda r: r["run"])
    r["run_s"] = r["run"] / am.FPS
    r["coverage_short"] = r["run"] / min(la, lb)
    r["coverage_long"] = r["run"] / max(la, lb)
    r["lag_s"] = r["lag"] / am.FPS
    return r


t1 = time.time()
rows = []
names = [name(f) for f in files]
for a, b in itertools.combinations(names, 2):
    r = fast_match(a, b)
    rows.append({"a": a, "b": b, "exp": expected(a, b), "got": am.classify(r), "ka": kind.get(a, ""), "kb": kind.get(b, ""),
                 "run_s": round(r["run_s"], 1), "cs": round(r["coverage_short"], 3), "cl": round(r["coverage_long"], 3),
                 "ber": round(r["ber"], 3), "exact": round(r["exact"], 3), "lag_s": round(r["lag_s"], 2)})
t_match = time.time() - t1
with open(out, "w") as f:
    for r in rows:
        f.write(json.dumps(r) + "\n")
durs = {k: len(v) / am.FPS for k, v in fps.items()}
print(json.dumps({"files": len(names), "pairs": len(rows), "fp_total_s": round(t_fp, 1),
                  "fp_per_audio_min_s": round(t_fp / (sum(durs.values()) / 60), 3),
                  "match_total_s": round(t_match, 1), "match_per_pair_ms": round(1000 * t_match / len(rows), 2)}))
