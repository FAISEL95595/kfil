import sys, os, json, subprocess

src_dir, out_dir = sys.argv[1], sys.argv[2]
bases = sys.argv[3].split(",")
fillers = sys.argv[4].split(",")
os.makedirs(out_dir, exist_ok=True)


def dur(p):
    return float(subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", p],
                                capture_output=True, text=True, check=True).stdout.strip())


def run(args):
    subprocess.run(["ffmpeg", "-v", "error", "-y"] + args, check=True)


def ad(seconds, seed):
    return ["-f", "lavfi", "-t", str(seconds), "-i",
            f"anoisesrc=color=pink:amplitude=0.25:seed={seed},volume=0.6[n];sine=f={300 + seed * 37}:r=44100[s];[n][s]amix=inputs=2:duration=shortest"]


truth = []
for bi, b in enumerate(bases):
    src = os.path.join(src_dir, b)
    stem = os.path.splitext(b)[0]
    d = dur(src)
    f1 = os.path.join(src_dir, fillers[bi % len(fillers)])
    f2 = os.path.join(src_dir, fillers[(bi + 1) % len(fillers)])
    jobs = {
        "mp3_128": ["-i", src, "-ac", "2", "-c:a", "libmp3lame", "-b:a", "128k"],
        "opus_32": ["-i", src, "-c:a", "libopus", "-b:a", "32k"],
        "mono22_mp3_64": ["-i", src, "-ac", "1", "-ar", "22050", "-c:a", "libmp3lame", "-b:a", "64k"],
        "trim5_10": ["-ss", "5", "-t", str(d - 15), "-i", src, "-c:a", "libmp3lame", "-b:a", "192k"],
        "ad7_aac": ad(7, bi + 1) + ["-i", src, "-filter_complex",
                   "[0:a]aresample=44100,aformat=channel_layouts=stereo[x];[1:a]aresample=44100,aformat=channel_layouts=stereo[y];[x][y]concat=n=2:v=0:a=1[o]",
                   "-map", "[o]", "-c:a", "aac", "-b:a", "96k"],
        "ad12_outro15_eq_quiet": ad(12, bi + 7) + ["-i", src] + ad(15, bi + 13) + ["-filter_complex",
                   "[0:a]aresample=44100,aformat=channel_layouts=stereo[x];[1:a]aresample=44100,aformat=channel_layouts=stereo[y];[2:a]aresample=44100,aformat=channel_layouts=stereo[z];[x][y][z]concat=n=3:v=0:a=1,volume=-6dB,highpass=f=150,lowpass=f=7000[o]",
                   "-map", "[o]", "-c:a", "libvorbis", "-q:a", "2"],
        "inside_long": ["-i", f1, "-i", src, "-i", f2, "-filter_complex",
                   "[0:a]aresample=44100,aformat=channel_layouts=stereo[x];[1:a]aresample=44100,aformat=channel_layouts=stereo[y];[2:a]aresample=44100,aformat=channel_layouts=stereo[z];[x][y][z]concat=n=3:v=0:a=1[o]",
                   "-map", "[o]", "-c:a", "libmp3lame", "-b:a", "128k"],
        "pitch_up1": ["-i", src, "-af", "aresample=44100,asetrate=44100*1.05946,aresample=44100,atempo=1/1.05946", "-c:a", "libmp3lame", "-b:a", "128k"],
        "tempo_105": ["-i", src, "-af", "atempo=1.05", "-c:a", "libmp3lame", "-b:a", "128k"],
        "tempo_101": ["-i", src, "-af", "atempo=1.01", "-c:a", "libmp3lame", "-b:a", "128k"],
    }
    ext = {"opus_32": "opus", "ad7_aac": "m4a", "ad12_outro15_eq_quiet": "ogg"}
    for name, args in jobs.items():
        out = os.path.join(out_dir, f"{stem}__{name}.{ext.get(name, 'mp3')}")
        run(args + [out])
        truth.append({"base": b, "variant": os.path.basename(out), "kind": name})
json.dump(truth, open(os.path.join(out_dir, "truth.json"), "w"), indent=1)
print(len(truth), "variants")
