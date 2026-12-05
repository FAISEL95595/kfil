import json, urllib.request, urllib.parse, os, sys, time
out = sys.argv[1]
ids = [l.strip() for l in open(sys.argv[2]) if l.strip()]
UA = {"User-Agent": "media-dedupe-research/0.1"}
os.makedirs(out, exist_ok=True)
for n, i in enumerate(ids, 1):
    fn = os.path.join(out, f"ia{n:02d}.mp3")
    if os.path.exists(fn):
        continue
    try:
        d = json.load(urllib.request.urlopen(urllib.request.Request("https://archive.org/metadata/" + i, headers=UA), timeout=60))
        mp3 = sorted((f for f in d["files"] if f.get("format") == "VBR MP3" and not f["name"].startswith("_")), key=lambda f: f["name"])
        url = "https://archive.org/download/" + i + "/" + urllib.parse.quote(mp3[0]["name"])
        with urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=180) as r:
            open(fn, "wb").write(r.read())
        print("ok", n, flush=True)
        time.sleep(1)
    except Exception as e:
        print("fail", n, i, repr(e)[:200], flush=True)
