use kfil_engine::align::{align, align_speed, stretch, AlignParams};
use kfil_engine::imagesig::sig_from_gray;
use kfil_engine::pool::Control;
use kfil_engine::scan::{is_excluded_dir, ScanRules};
use kfil_engine::seqindex::{candidates, IndexParams};
use std::path::Path;

fn rng(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}

fn song(seed: u64, n: usize) -> Vec<u64> {
    let mut s = seed;
    (0..n).map(|_| rng(&mut s) & 0xffff_ffff).collect()
}

fn noisy(v: &[u64], seed: u64, flips: u32) -> Vec<u64> {
    let mut s = seed;
    v.iter()
        .map(|x| {
            let mut y = *x;
            for _ in 0..flips {
                y ^= 1 << (rng(&mut s) % 32);
            }
            y
        })
        .collect()
}

#[test]
fn excludes_system_dirs() {
    let r = ScanRules::default();
    assert!(is_excluded_dir(Path::new("C:/Windows"), &r));
    assert!(is_excluded_dir(Path::new("C:/Program Files"), &r));
    assert!(is_excluded_dir(Path::new("D:/Users/x/AppData"), &r));
    assert!(is_excluded_dir(Path::new("/storage/emulated/0/Android/data"), &r));
    assert!(is_excluded_dir(Path::new("/home/x/proj/node_modules"), &r));
    assert!(!is_excluded_dir(Path::new("/home/x/Music"), &r));
    assert!(!is_excluded_dir(Path::new("D:/Photos"), &r));
}

#[test]
fn align_finds_intro_offset() {
    let a = song(1, 1600);
    let mut b = song(9, 60);
    b.extend(noisy(&a, 3, 3));
    let r = align(&a, &b, &AlignParams::audio());
    assert!(r.cov_short() > 0.95, "{r:?}");
    assert_eq!(r.b_start as i64 - r.a_start as i64, 60);
}

#[test]
fn align_speed_recovers_tempo() {
    let a = song(2, 1500);
    let b = noisy(&stretch(&a, 1.0 / 1.04), 5, 2);
    let plain = align(&a, &b, &AlignParams::audio());
    let fast = align_speed(&a, &b, &AlignParams::audio(), 0.94, 1.06);
    assert!(fast.cov_short() > 0.9, "{fast:?}");
    assert!(fast.run > plain.run);
}

#[test]
fn index_finds_pairs_only() {
    let a = song(10, 1200);
    let b = noisy(&a, 11, 3);
    let c = song(12, 1200);
    let d = song(13, 1200);
    let seqs: Vec<&[u64]> = vec![&a, &c, &b, &d];
    let ctl = Control::new(1);
    let p = IndexParams { value_bits: 32, masks: 3, bin: 16, max_score: 25, mem_budget: 64 << 20 };
    let c = candidates(&seqs, 40, &p, &ctl);
    assert!(c.iter().any(|x| (x.a, x.b) == (0, 2)), "{c:?}");
    assert!(c.iter().all(|x| (x.a, x.b) == (0, 2)), "{c:?}");
}

#[test]
fn image_hash_survives_rotation() {
    let img = image::GrayImage::from_fn(200, 150, |x, y| image::Luma([((x * 3 + y * y / 40) % 256) as u8]));
    let rot = image::imageops::rotate90(&img);
    let a = sig_from_gray(&img);
    let b = sig_from_gray(&rot);
    let best = (0..8).map(|o| (a.ph[o] ^ b.ph[0]).count_ones()).min().unwrap();
    assert!(best <= 6, "best {best}");
}

#[test]
fn group_ids_unique_with_shared_partials() {
    use kfil_engine::group::{build, GroupOptions};
    use kfil_engine::model::{Kind, MatchDetail, Rel};
    use kfil_engine::store::Store;
    let dir = std::env::temp_dir().join(format!("kfil-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("g.db");
    let _ = std::fs::remove_file(&db);
    let mut st = Store::open(db.to_str().unwrap()).unwrap();
    for i in 0..4 {
        st.upsert_file(&format!("/x/{i}.mp3"), &format!("{i}.mp3"), 100, 1, Kind::Audio, 1).unwrap();
    }
    let d = MatchDetail { len: 30.0, speed: 1.0, ..Default::default() };
    st.put_match(1, 2, Rel::ContainedAudio, 0.9, &d).unwrap();
    st.put_match(1, 3, Rel::ContainedAudio, 0.9, &d).unwrap();
    st.put_match(1, 4, Rel::PartialAudio, 0.5, &d).unwrap();
    st.commit().unwrap();
    let g = build(&st, &GroupOptions { include_partial: true, ..Default::default() }).unwrap();
    let mut ids: Vec<i64> = g.iter().map(|x| x.id).collect();
    let n = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(n, 3);
    assert_eq!(ids.len(), 3);
}

#[test]
fn segments_find_different_middle() {
    use kfil_engine::align::segments;
    let a = song(30, 1700);
    let mut b = a[..560].to_vec();
    b.extend(song(31, 240));
    b.extend_from_slice(&a[800..]);
    let b = noisy(&b, 32, 2);
    let m = segments(&a, &b, &AlignParams::audio(), 1.0);
    assert_eq!(m.segs.len(), 2, "{m:?}");
    let fps = kfil_engine::audio::FPS;
    assert!((m.segs[0].a1 - 560.0 / fps).abs() < 2.5, "{m:?}");
    assert!((m.segs[1].a0 - 800.0 / fps).abs() < 2.5, "{m:?}");
}
