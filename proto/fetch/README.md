# Test media (all public domain / free)

- `ia_audio.py /data/kfil-test/ia ia_audio_ids.txt` — 44 archive.org 78rpm transfers (incl. real duplicate transfers and other performances of the same songs)
- `wm_audio.py /data/kfil-test/wm wm_titles.txt` — Wikimedia Commons anthem recordings (rate limited: Retry-After up to 10 min)
- `ia_video.py /data/kfil-test/vid ColorHar1956 0707MiscColorShots 099842 098403 010131-001 rpcolormagic 098511 000581_202005` — Prelinger color films
- `../make_variants.py` — audio variants, `../make_media.py` — video + image variants, `../eval_db.py` / `../eval_media.py` — accuracy tables from a kfil database
