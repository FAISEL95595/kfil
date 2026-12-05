import sys, os, json, subprocess
src, out = sys.argv[1], sys.argv[2]
V = os.path.join(out, "video"); I = os.path.join(out, "img")
os.makedirs(V, exist_ok=True); os.makedirs(I, exist_ok=True)
def ff(*a): subprocess.run(["ffmpeg", "-v", "error", "-y", *a], check=True)
films = sorted(f for f in os.listdir(src) if f.endswith(".mp4"))
truth = {"video": [], "img": []}
bases = []
silent = {}
for fi, f in enumerate(films):
    p = os.path.join(src, f)
    for k, start in enumerate((60, 330)):
        b = os.path.join(V, f"b{fi}{k}.mp4")
        has_a = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "a", "-show_entries", "stream=index", "-of", "csv=p=0", p], capture_output=True, text=True).stdout.strip() != ""
        if has_a:
            ff("-ss", str(start), "-t", "180", "-i", p, "-c:v", "libx264", "-crf", "23", "-preset", "veryfast", "-c:a", "aac", "-b:a", "128k", b)
        else:
            ff("-ss", str(start), "-t", "180", "-i", p, "-f", "lavfi", "-t", "180", "-i", "anullsrc=r=44100:cl=stereo", "-map", "0:v", "-map", "1:a", "-c:v", "libx264", "-crf", "23", "-preset", "veryfast", "-c:a", "aac", "-b:a", "64k", "-shortest", b)
        silent[os.path.basename(b)] = not has_a
        bases.append(b)
var_specs = {
    "low": ["-vf", "scale=320:-2", "-crf", "33"],
    "pillar": ["-vf", "scale=-2:360,pad=854:480:(ow-iw)/2:(oh-ih)/2", "-crf", "26"],
    "trim": None,
    "intro": None,
    "logo": ["-vf", "drawbox=x=iw-120:y=10:w=110:h=40:color=white@0.7:t=fill,drawtext=text='KFIL TV':x=w-112:y=20:fontsize=18:fontcolor=black", "-crf", "25"],
    "fps15": ["-vf", "fps=15", "-crf", "25"],
    "mirror": ["-vf", "hflip", "-crf", "25"],
    "inside": None,
    "speed105": ["-vf", "setpts=PTS/1.05", "-af", "atempo=1.05", "-crf", "25"],
    "audio": None,
}
for bi, b in enumerate(bases[:8]):
    stem = os.path.splitext(os.path.basename(b))[0]
    other = bases[(bi + 5) % len(bases)]
    other2 = bases[(bi + 9) % len(bases)]
    for name, spec in var_specs.items():
        o = os.path.join(V, f"{stem}__{name}.mp4")
        if name == "trim":
            ff("-ss", "10", "-t", "155", "-i", b, "-c:v", "libx264", "-crf", "25", "-preset", "veryfast", "-c:a", "aac", o)
        elif name == "intro":
            ff("-t", "12", "-i", other, "-i", b, "-filter_complex", "[0:v]scale=640:480,setsar=1[v0];[1:v]scale=640:480,setsar=1[v1];[0:a]aresample=44100[a0];[1:a]aresample=44100[a1];[v0][a0][v1][a1]concat=n=2:v=1:a=1[v][a]", "-map", "[v]", "-map", "[a]", "-c:v", "libx264", "-crf", "25", "-preset", "veryfast", "-c:a", "aac", o)
        elif name == "inside":
            ff("-i", other, "-i", b, "-i", other2, "-filter_complex", "[0:v]scale=640:480,setsar=1,fps=25[v0];[1:v]scale=640:480,setsar=1,fps=25[v1];[2:v]scale=640:480,setsar=1,fps=25[v2];[0:a]aresample=44100[a0];[1:a]aresample=44100[a1];[2:a]aresample=44100[a2];[v0][a0][v1][a1][v2][a2]concat=n=3:v=1:a=1[v][a]", "-map", "[v]", "-map", "[a]", "-c:v", "libx264", "-crf", "26", "-preset", "veryfast", "-c:a", "aac", o)
        elif name == "audio":
            if silent[os.path.basename(b)]:
                continue
            o = os.path.join(V, f"{stem}__audio.m4a")
            try:
                ff("-i", b, "-vn", "-c:a", "aac", "-b:a", "96k", o)
            except subprocess.CalledProcessError:
                continue
        else:
            ff("-i", b, *spec, "-c:v", "libx264", "-preset", "veryfast", "-c:a", "aac", o)
        truth["video"].append({"base": os.path.basename(b), "variant": os.path.basename(o), "kind": name, "other": os.path.basename(other), "other2": os.path.basename(other2)})
imgs = []
for fi, f in enumerate(films):
    p = os.path.join(src, f)
    for k in range(8):
        t = 40 + k * 55
        o = os.path.join(I, f"i{fi}{k}.jpg")
        ff("-ss", str(t), "-i", p, "-frames:v", "1", "-q:v", "2", o)
        imgs.append(o)
    o = os.path.join(I, f"i{fi}0_next.jpg")
    ff("-ss", str(40 + 2), "-i", p, "-frames:v", "1", "-q:v", "2", o)
    truth["img"].append({"base": f"i{fi}0.jpg", "variant": os.path.basename(o), "kind": "burst2s"})
img_specs = {
    "half": ["-vf", "scale=iw/2:-2", "-q:v", "4"],
    "q40": ["-q:v", "12"],
    "png": [],
    "rot90": ["-vf", "transpose=1", "-q:v", "3"],
    "flip": ["-vf", "hflip", "-q:v", "3"],
    "crop5": ["-vf", "crop=iw*0.9:ih*0.9", "-q:v", "3"],
    "crop15": ["-vf", "crop=iw*0.7:ih*0.7", "-q:v", "3"],
    "bright": ["-vf", "eq=brightness=0.08:contrast=1.1", "-q:v", "3"],
    "text": ["-vf", "drawtext=text='holiday 1955':x=20:y=h-40:fontsize=28:fontcolor=yellow", "-q:v", "3"],
    "gray": ["-vf", "format=gray", "-q:v", "3"],
    "blur": ["-vf", "gblur=sigma=1.5", "-q:v", "3"],
    "up2": ["-vf", "scale=iw*2:-2", "-q:v", "3"],
}
for b in imgs[::5][:11]:
    stem = os.path.splitext(os.path.basename(b))[0]
    for name, spec in img_specs.items():
        o = os.path.join(I, f"{stem}__{name}.{'png' if name == 'png' else 'jpg'}")
        ff("-i", b, *spec, o)
        truth["img"].append({"base": os.path.basename(b), "variant": os.path.basename(o), "kind": name})
truth["silent"] = silent
json.dump(truth, open(os.path.join(out, "truth_media.json"), "w"), indent=1)
print(len(bases), "base clips,", len(truth["video"]), "video variants,", len(imgs), "images,", len(truth["img"]), "image variants")
