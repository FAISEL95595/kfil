# כפיל · Kfil

**מוצא קבצים כפולים — וגם תמונות, שירים וסרטונים שהם אותו דבר אחרי שינוי.**
הקטנה, קידוד אחר, סיבוב, חיתוך, פתיח או סיום שונים, פרסומת בתחילת הסרטון, מהירות שונה, שיר בתוך קובץ ארוך, קליפ מול קובץ השמע שלו.

**Finds duplicate files — and photos, songs and videos that are the same content after changes:** resizing, re-encoding, rotation, cropping, a different intro or outro, an ad at the start, a small speed change, a song inside a longer file, a music video vs. its audio.

- Windows · Linux · macOS · Android
- Nothing is deleted automatically — the system recycle bin or a quarantine folder, with restore
- Works offline, open source (GPL-3.0-or-later)

## Download

See [Releases](https://github.com/FAISEL95595/kfil/releases): `.msi` for Windows, `.deb` for Linux, `.apk` for Android.
Android needs the "All files access" permission.

## How it works

Rust engine (`engine/`) shared by all platforms: perceptual image hashes (with rotations and crops), Chromaprint audio fingerprints aligned with an FFT cross-correlation and a ±6% speed search, per-frame video hashes, an inverted candidate index so it scales to large collections, recurring-jingle detection, resumable SQLite state. Details (Hebrew): [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Command line

```
cargo build --release -p kfil-cli
kfil scan --db my.db --level normal ~/Music ~/Pictures
kfil groups --db my.db --partial
```

## Build the apps

```
./tools/gen-bindings.sh
./tools/build-android-libs.sh        # Android only
cd apps && ./gradlew :desktop:run
cd apps && ./gradlew :android:assembleDebug
```
Video on desktop uses `ffmpeg`/`ffprobe` (bundled in the Windows installer, from PATH elsewhere).
