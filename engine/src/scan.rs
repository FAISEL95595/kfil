use crate::model::Kind;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScanRules {
    pub roots: Vec<String>,
    pub excludes: Vec<String>,
    pub skip_system: bool,
    pub skip_hidden: bool,
    pub skip_program_dirs: bool,
    pub min_size: u64,
    pub images: bool,
    pub audio: bool,
    pub video: bool,
    pub other: bool,
}

impl Default for ScanRules {
    fn default() -> Self {
        ScanRules {
            roots: Vec::new(),
            excludes: Vec::new(),
            skip_system: true,
            skip_hidden: true,
            skip_program_dirs: true,
            min_size: 1,
            images: true,
            audio: true,
            video: true,
            other: true,
        }
    }
}

impl ScanRules {
    pub fn wants(&self, k: Kind) -> bool {
        match k {
            Kind::Image => self.images,
            Kind::Audio => self.audio,
            Kind::Video => self.video,
            Kind::Other => self.other,
        }
    }
}

const ANY_LEVEL: &[&str] = &[
    "$recycle.bin",
    "system volume information",
    "$windows.~bt",
    "$windows.~ws",
    "$winreagent",
    "windows.old",
    "config.msi",
    "msocache",
    "node_modules",
    ".git",
    ".svn",
    ".hg",
    "__pycache__",
    ".gradle",
    ".venv",
    "venv",
    "site-packages",
    "steamapps",
    "steamlibrary",
    "appdata",
    "lost+found",
    ".trash-1000",
    ".thumbnails",
];

const DRIVE_TOP: &[&str] = &[
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "recovery",
    "perflogs",
    "intel",
    "amd",
    "nvidia",
    "drivers",
    "$sysreset",
    "onedrivetemp",
];

const UNIX_SYSTEM: &[&str] = &[
    "/proc", "/sys", "/dev", "/run", "/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/etc", "/var", "/boot",
    "/snap", "/opt", "/srv", "/system", "/vendor", "/apex", "/System", "/Library", "/Applications", "/private",
    "/cores",
];

pub fn is_excluded_dir(path: &Path, rules: &ScanRules) -> bool {
    let name = match path.file_name().and_then(|n| n.to_str()) {
        Some(n) => n,
        None => return false,
    };
    let lower = name.to_lowercase();
    if rules.excludes.iter().any(|e| same_path(path, Path::new(e))) {
        return true;
    }
    if rules.skip_hidden && name.starts_with('.') {
        return true;
    }
    if !rules.skip_system {
        return false;
    }
    if ANY_LEVEL.contains(&lower.as_str()) {
        return true;
    }
    if lower.ends_with(".app") || lower.ends_with(".framework") || lower.ends_with(".bundle") {
        return true;
    }
    let parent = path.parent();
    if let Some(p) = parent {
        if is_drive_root(p) && DRIVE_TOP.contains(&lower.as_str()) {
            return true;
        }
        let pl = p.file_name().and_then(|n| n.to_str()).map(|s| s.to_lowercase()).unwrap_or_default();
        if pl == "android" && (lower == "data" || lower == "obb") {
            return true;
        }
    }
    let s = path.to_string_lossy();
    if UNIX_SYSTEM.iter().any(|u| s == *u) {
        return true;
    }
    if rules.skip_program_dirs && looks_like_program_dir(path) {
        return true;
    }
    false
}

fn is_drive_root(p: &Path) -> bool {
    let s = p.to_string_lossy();
    let b = s.as_bytes();
    (b.len() == 3 && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')) || (b.len() == 2 && b[1] == b':')
}

fn same_path(a: &Path, b: &Path) -> bool {
    let x = a.to_string_lossy().trim_end_matches(['/', '\\']).to_lowercase();
    let y = b.to_string_lossy().trim_end_matches(['/', '\\']).to_lowercase();
    x == y
}

pub fn looks_like_program_dir(path: &Path) -> bool {
    let rd = match std::fs::read_dir(path) {
        Ok(r) => r,
        Err(_) => return false,
    };
    let mut exe = 0;
    let mut lib = 0;
    let mut marker = false;
    for e in rd.flatten().take(400) {
        let n = e.file_name().to_string_lossy().to_lowercase();
        if n.ends_with(".exe") {
            exe += 1;
        } else if n.ends_with(".dll") || n.ends_with(".sys") {
            lib += 1;
        } else if n == "unins000.exe" || n == "uninstall.exe" || n == "steam_api.dll" || n == "steam_api64.dll" {
            marker = true;
        }
        if marker || (exe >= 1 && lib >= 2) {
            return true;
        }
    }
    marker || (exe >= 1 && lib >= 2)
}

pub struct Found {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub mtime: i64,
    pub kind: Kind,
}

pub fn walk<F: FnMut(Found) -> bool>(rules: &ScanRules, mut f: F) -> usize {
    let mut n = 0usize;
    for root in &rules.roots {
        let it = walkdir::WalkDir::new(root).follow_links(false).into_iter().filter_entry(|e| {
            if e.depth() == 0 || !e.file_type().is_dir() {
                return true;
            }
            !is_excluded_dir(e.path(), rules)
        });
        for e in it.flatten() {
            if !e.file_type().is_file() {
                continue;
            }
            let p: PathBuf = e.path().to_path_buf();
            let fname = e.file_name().to_string_lossy().to_string();
            if rules.skip_hidden && fname.starts_with('.') {
                continue;
            }
            let md = match e.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            let size = md.len();
            if size < rules.min_size {
                continue;
            }
            let kind = Kind::from_path(&p);
            if !rules.wants(kind) {
                continue;
            }
            let mtime = md
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            n += 1;
            if !f(Found { path: p.to_string_lossy().to_string(), name: fname, size, mtime, kind }) {
                return n;
            }
        }
    }
    n
}
