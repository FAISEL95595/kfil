import sys, os, json, sqlite3, itertools, collections
db, mdir = sys.argv[1], sys.argv[2]
truth = json.load(open(os.path.join(mdir, "truth_media.json")))
con = sqlite3.connect(db)
files = {r[0]: os.path.basename(r[1]) for r in con.execute("SELECT id,path FROM files WHERE gone=0")}
REL = {11: "cropped", 1: "identical", 2: "same", 3: "similar", 4: "same_audio", 5: "contained_audio", 6: "partial_audio", 7: "same", 8: "contained", 9: "partial", 10: "jingle"}
got = collections.defaultdict(set)
for a, b, rel in con.execute("SELECT a,b,rel FROM matches"):
    if a in files and b in files:
        got[tuple(sorted((files[a], files[b])))].add(REL[rel])
def show(title, names, expected):
    cm = collections.Counter(); bad = []
    for a, b in itertools.combinations(sorted(names), 2):
        e = expected(a, b); g = got.get((a, b), set())
        key = "/".join(sorted(g)) or "none"
        cm[(e, key)] += 1
        if (e == "different" and g - {"jingle", "partial_audio", "partial"}) or (e == "same" and not (g & {"same", "identical"})) or (e == "same_audio" and not (g & {"same_audio", "same"})) or (e == "crop" and not (g & {"cropped"})) or (e == "contained" and not (g & {"contained", "same", "contained_audio"})):
            bad.append((e, key, a, b))
    print("==", title)
    for e in sorted(set(k[0] for k in cm)):
        row = {k[1]: v for k, v in cm.items() if k[0] == e}
        print("  ", e.ljust(12), dict(sorted(row.items(), key=lambda x: -x[1])))
    print("   problems:", len(bad))
    for x in bad[:20]: print("     ", x)
img = [n for n in files.values() if n.startswith("i")]
grp = {}
kind = {}
for t in truth["img"]:
    grp[t["variant"]] = t["base"]; kind[t["variant"]] = t["kind"]
def exp_img(a, b):
    ga, gb = grp.get(a, a), grp.get(b, b)
    if ga == gb:
        k = kind.get(a) or kind.get(b)
        if "burst2s" in (kind.get(a), kind.get(b)): return "burst"
        if "crop15" in (kind.get(a), kind.get(b)) or "crop5" in (kind.get(a), kind.get(b)):
            return "crop" if kind.get(a) is None or kind.get(b) is None else "crop_vs_variant"
        return "same"
    return "different"
show("images", img, exp_img)
vid = [n for n in files.values() if n.startswith("b")]
vg, vk, inside = {}, {}, {}
for t in truth["video"]:
    vg[t["variant"]] = t["base"]; vk[t["variant"]] = t["kind"]
    if t["kind"] == "inside": inside[t["variant"]] = {t["other"], t["other2"]}
def exp_vid(a, b):
    ga, gb = vg.get(a, a), vg.get(b, b); ka, kb = vk.get(a, ""), vk.get(b, "")
    if ga == gb:
        if "mirror" in (ka, kb) or "speed105" in (ka, kb): return "limit"
        if "inside" in (ka, kb) and ka != kb: return "contained"
        if "audio" in (ka, kb): return "same_audio" if ga in ("b00.mp4", "b01.mp4") else "silent"
        return "same"
    for x, y in ((a, b), (b, a)):
        if x in inside and gb in inside[x] if x == a else x in inside and ga in inside[x]: return "contained"
    return "different"
show("video", vid, exp_vid)
