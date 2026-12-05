import json, urllib.request, urllib.parse, urllib.error, os, sys, time
out = sys.argv[1]
titles = [l for l in open(sys.argv[2], encoding="utf-8").read().splitlines() if l.strip()]
UA = {"User-Agent": "media-dedupe-research/0.1 (test script; low volume)"}
os.makedirs(out, exist_ok=True)
urls = {}
for i in range(0, len(titles), 40):
    q = "|".join("File:" + t for t in titles[i:i + 40])
    u = "https://commons.wikimedia.org/w/api.php?" + urllib.parse.urlencode({"action": "query", "titles": q, "prop": "imageinfo", "iiprop": "url|size", "format": "json"})
    d = json.load(urllib.request.urlopen(urllib.request.Request(u, headers=UA)))
    for p in d["query"]["pages"].values():
        if "imageinfo" in p:
            urls[p["title"][5:]] = (p["imageinfo"][0]["url"], p["imageinfo"][0]["size"])
for n, t in enumerate(titles, 1):
    if t not in urls:
        continue
    url, size = urls[t]
    fn = os.path.join(out, f"{n:02d}.{t.rsplit('.', 1)[1]}")
    tries = 0
    while not (os.path.exists(fn) and os.path.getsize(fn) == size) and tries <= 8:
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=120) as r:
                open(fn, "wb").write(r.read())
            print("ok", n, flush=True)
            time.sleep(4)
        except urllib.error.HTTPError as e:
            tries += 1
            time.sleep(int(e.headers.get("Retry-After") or 0) or min(300, 20 * tries))
