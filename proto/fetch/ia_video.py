import json, urllib.request, urllib.parse, os, sys, time
out = sys.argv[1]; ids = sys.argv[2:]
UA = {"User-Agent": "media-dedupe-research/0.1"}
os.makedirs(out, exist_ok=True)
for n, i in enumerate(ids, 1):
    fn = os.path.join(out, f"v{n:02d}.mp4")
    if os.path.exists(fn): continue
    try:
        d = json.load(urllib.request.urlopen(urllib.request.Request("https://archive.org/metadata/" + i, headers=UA), timeout=60))
        mp4 = [f for f in d["files"] if f["name"].endswith(".mp4")]
        mp4.sort(key=lambda f: int(f.get("size", 1 << 40)))
        mp4 = [f for f in mp4 if int(f.get("size", 0)) < 120 << 20]
        if not mp4: print("none", i); continue
        url = "https://archive.org/download/" + i + "/" + urllib.parse.quote(mp4[0]["name"])
        with urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=600) as r: open(fn, "wb").write(r.read())
        print("ok", n, i, mp4[0]["name"], mp4[0].get("size"), flush=True)
    except Exception as e:
        print("fail", i, repr(e)[:150], flush=True)
