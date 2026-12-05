use anyhow::{anyhow, Result};
use kfil_engine::decode::{Ffmpeg, Host};
use kfil_engine::group::GroupOptions;
use kfil_engine::level::{self, Device};
use kfil_engine::model::Level;
use kfil_engine::scan::ScanRules;
use kfil_engine::{Engine, RunConfig};
use std::sync::Arc;
use std::time::Duration;

fn usage() -> ! {
    eprintln!("kfil scan --db FILE [--level basic|normal|full] [--threads N] [--no-images] [--no-audio] [--no-video] [--no-other] [--all-dirs] [--hidden] ROOT...");
    eprintln!("kfil groups --db FILE [--partial] [--similar] [--json] [--prefer DIR]...");
    eprintln!("kfil bench [--db FILE]");
    std::process::exit(2)
}

fn host() -> Option<Host> {
    Ffmpeg::find().map(|f| Arc::new(f) as Host)
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        usage();
    }
    let cmd = args[0].as_str();
    let mut db = String::from("kfil.db");
    let mut level = Level::Normal;
    let mut threads = 0u32;
    let mut rules = ScanRules::default();
    let mut gopt = GroupOptions::default();
    let mut json = false;
    let mut quiet = false;
    let mut model: Option<String> = None;
    let mut i = 1;
    while i < args.len() {
        let a = args[i].as_str();
        let mut val = || -> Result<String> {
            i += 1;
            args.get(i).cloned().ok_or_else(|| anyhow!("missing value for {a}"))
        };
        match a {
            "--db" => db = val()?,
            "--level" => {
                level = match val()?.as_str() {
                    "basic" => Level::Basic,
                    "full" => Level::Full,
                    _ => Level::Normal,
                }
            }
            "--threads" => threads = val()?.parse()?,
            "--no-images" => rules.images = false,
            "--no-audio" => rules.audio = false,
            "--no-video" => rules.video = false,
            "--no-other" => rules.other = false,
            "--all-dirs" => {
                rules.skip_system = false;
                rules.skip_program_dirs = false;
            }
            "--hidden" => rules.skip_hidden = false,
            "--exclude" => rules.excludes.push(val()?),
            "--partial" => gopt.include_partial = true,
            "--similar" => gopt.include_similar = true,
            "--prefer" => gopt.preferred.push(val()?),
            "--json" => json = true,
            "--quiet" => quiet = true,
            "--model" => model = Some(val()?),
            x if x.starts_with("--") => usage(),
            x => rules.roots.push(std::fs::canonicalize(x).map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|_| x.to_string())),
        }
        i += 1;
    }
    match cmd {
        "scan" => {
            if rules.roots.is_empty() {
                usage();
            }
            let eng = Engine::new(&db, host())?;
            eng.start(RunConfig { rules, level, threads, group: gopt, model_path: model.clone(), similar_threshold: None })?;
            loop {
                std::thread::sleep(Duration::from_millis(1000));
                let s = eng.status();
                if !quiet {
                    eprintln!(
                        "[{:>6.1}s] {} {}/{} {}/{} {}",
                        s.elapsed_s,
                        s.state,
                        s.phase_index + 1,
                        s.phases,
                        s.done,
                        s.total,
                        s.phase
                    );
                }
                if s.state != "running" && s.state != "paused" {
                    println!("{}", serde_json::to_string(&s)?);
                    break;
                }
            }
            eng.wait();
        }
        "groups" => {
            let eng = Engine::new(&db, None)?;
            let groups = eng.groups(&gopt)?;
            if json {
                println!("{}", serde_json::to_string(&groups)?);
            } else {
                for g in &groups {
                    println!("== group {} {:?} {:?} reclaim {}", g.id, g.kind, g.top, g.reclaim);
                    for m in &g.members {
                        let mark = if m.keep { "KEEP" } else if m.selected { "DEL " } else { "    " };
                        println!("  {mark} {} ({} bytes)", m.path, m.size);
                    }
                    for l in &g.links {
                        println!("     {} - {} {} {:.3} len={:.1}s at {:.1}/{:.1} speed={:.3} d={}", l.a, l.b, l.rel.name(), l.score, l.detail.len, l.detail.a_start, l.detail.b_start, l.detail.speed, l.detail.dist);
                    }
                }
                println!("{} groups", groups.len());
            }
        }
        "map" => {
            let eng = Engine::new(&db, None)?;
            let ids: Vec<i64> = rules.roots.iter().filter_map(|r| std::path::Path::new(r).file_name().and_then(|n| n.to_str()).and_then(|n| n.parse().ok())).collect();
            if ids.len() != 2 {
                usage();
            }
            match eng.segment_map(ids[0], ids[1])? {
                Some((m, src)) => {
                    println!("source {src} speed {:.3} a_len {:.1} b_len {:.1} shared {:.1}", m.speed, m.a_len, m.b_len, m.shared());
                    for x in &m.segs {
                        println!("  a {:7.1} - {:7.1}   b {:7.1} - {:7.1}", x.a0, x.a1, x.b0, x.b1);
                    }
                }
                None => println!("no fingerprints"),
            }
        }
        "bench" => {
            let dev = Device::local();
            let b = level::benchmark();
            println!("{}", serde_json::to_string(&dev)?);
            println!("{}", serde_json::to_string(&b)?);
            if std::path::Path::new(&db).exists() {
                let eng = Engine::new(&db, None)?;
                let est = eng.estimate(&dev, &b, dev.cores, 0.05)?;
                println!("{}", serde_json::to_string(&est)?);
                println!("recommended {:?}", level::recommend(&est, &dev));
            }
        }
        _ => usage(),
    }
    Ok(())
}
