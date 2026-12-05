use crate::pool::Control;
use anyhow::{bail, Result};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use xxhash_rust::xxh3::Xxh3;

const EDGE: u64 = 16 * 1024;

pub fn quick_hash(path: &str, size: u64) -> Result<String> {
    let mut f = File::open(path)?;
    let mut h = Xxh3::new();
    h.update(&size.to_le_bytes());
    let mut buf = vec![0u8; EDGE as usize];
    let n = read_full(&mut f, &mut buf)?;
    h.update(&buf[..n]);
    if size > 2 * EDGE {
        f.seek(SeekFrom::Start(size / 2))?;
        let n = read_full(&mut f, &mut buf[..4096])?;
        h.update(&buf[..n]);
        f.seek(SeekFrom::Start(size - EDGE))?;
        let n = read_full(&mut f, &mut buf)?;
        h.update(&buf[..n]);
    }
    Ok(format!("{:032x}", h.digest128()))
}

pub fn full_hash(path: &str, ctl: &Control, worker: usize) -> Result<String> {
    let mut f = File::open(path)?;
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut since = 0usize;
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        since += n;
        if since >= 64 << 20 {
            since = 0;
            if !ctl.checkpoint(worker) {
                bail!("cancelled");
            }
        }
    }
    Ok(h.finalize().to_hex().to_string())
}

fn read_full(f: &mut File, buf: &mut [u8]) -> Result<usize> {
    let mut got = 0;
    while got < buf.len() {
        let n = f.read(&mut buf[got..])?;
        if n == 0 {
            break;
        }
        got += n;
    }
    Ok(got)
}
