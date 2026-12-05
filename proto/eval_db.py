import sys, os, json, sqlite3, itertools, collections
db, var_dir = sys.argv[1], sys.argv[2]
truth = json.load(open(os.path.join(var_dir, "truth.json")))
con = sqlite3.connect(db)
files = {r[0]: os.path.basename(r[1]) for r in con.execute("SELECT id,path FROM files WHERE gone=0 AND kind IN (2,3)")}
group = {n: n for n in files.values()}
kind = {}
for t in truth:
    group[t["variant"]] = t["base"]; kind[t["variant"]] = t["kind"]
for a, b in [("ia37.mp3", "ia38.mp3"), ("wm01.ogg", "wm02.ogg")]:
    group[b] = a
fillers = ["ia26.mp3", "ia27.mp3", "ia29.mp3"]
bases = ["ia01.mp3", "ia05.mp3", "ia08.mp3", "ia12.mp3", "ia14.mp3", "ia19.mp3", "ia23.mp3", "wm03.ogg"]
inside_has = {}
for bi, b in enumerate(bases):
    v = [t["variant"] for t in truth if t["base"] == b and t["kind"] == "inside_long"][0]
    inside_has[v] = {fillers[bi % 3], fillers[(bi + 1) % 3]}
def expected(a, b):
    ga, gb = group.get(a, a), group.get(b, b); ka, kb = kind.get(a, ""), kind.get(b, "")
    if ga == gb:
        if {ka, kb} & {"pitch_up1"}: return "pitch"
        if "inside_long" in (ka, kb) and ka != kb: return "contained"
        return "same"
    for x, y in ((a, b), (b, a)):
        if x in inside_has and group.get(y, y) in inside_has[x] and kind.get(y, "") == "": return "contained"
        if x in inside_has and y in inside_has and inside_has[x] & inside_has[y]: return "partial"
    if {a, b} == {"ia40.mp3", "ia41.mp3"}: return "take"
    return "different"
got = {}
for a, b, rel in con.execute("SELECT a,b,rel FROM matches WHERE rel IN (1,4,5,6,10)"):
    if a in files and b in files:
        got[tuple(sorted((files[a], files[b])))] = {1: "same", 4: "same", 5: "contained", 6: "partial", 10: "jingle"}[rel]
cm = collections.Counter(); bad = []
names = sorted(files.values())
for a, b in itertools.combinations(names, 2):
    e = expected(a, b); g = got.get((a, b), "none")
    cm[(e, g)] += 1
    if (e in ("same", "contained") and g != e) or (e == "different" and g not in ("none", "jingle")):
        bad.append((e, g, a, b))
cols = ["same", "contained", "partial", "jingle", "none"]
print("expected".ljust(11), *[c.ljust(10) for c in cols])
for e in sorted(set(k[0] for k in cm)):
    print(e.ljust(11), *[str(cm[(e, c)]).ljust(10) for c in cols])
print("problems:", len(bad))
for x in bad[:25]: print("  ", x)
