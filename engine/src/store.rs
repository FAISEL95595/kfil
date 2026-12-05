use crate::model::{Kind, MatchDetail, Rel};
use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use std::time::{Duration, Instant};

pub const SIG_IMAGE: i64 = 1;
pub const SIG_EMBED: i64 = 2;
pub const SIG_AUDIO: i64 = 3;
pub const SIG_VIDEO: i64 = 4;
pub const SIG_AUDIO_FAST: i64 = 5;

const SCHEMA: &str = "
PRAGMA journal_mode=WAL;
PRAGMA synchronous=NORMAL;
CREATE TABLE IF NOT EXISTS files(
  id INTEGER PRIMARY KEY,
  path TEXT UNIQUE NOT NULL,
  name TEXT NOT NULL,
  size INTEGER NOT NULL,
  mtime INTEGER NOT NULL,
  kind INTEGER NOT NULL,
  seen INTEGER NOT NULL,
  born INTEGER NOT NULL,
  quick TEXT,
  full TEXT,
  gone INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS files_size ON files(size);
CREATE INDEX IF NOT EXISTS files_quick ON files(quick);
CREATE INDEX IF NOT EXISTS files_full ON files(full);
CREATE TABLE IF NOT EXISTS sig(
  file_id INTEGER NOT NULL,
  kind INTEGER NOT NULL,
  level INTEGER NOT NULL,
  data BLOB,
  err TEXT,
  PRIMARY KEY(file_id, kind)
);
CREATE TABLE IF NOT EXISTS meta(
  file_id INTEGER PRIMARY KEY,
  width INTEGER,
  height INTEGER,
  duration REAL,
  bitrate INTEGER
);
CREATE TABLE IF NOT EXISTS matches(
  a INTEGER NOT NULL,
  b INTEGER NOT NULL,
  rel INTEGER NOT NULL,
  score REAL NOT NULL,
  detail TEXT,
  PRIMARY KEY(a, b, rel)
);
CREATE INDEX IF NOT EXISTS matches_b ON matches(b);
CREATE TABLE IF NOT EXISTS verified(
  a INTEGER NOT NULL,
  b INTEGER NOT NULL,
  family INTEGER NOT NULL,
  PRIMARY KEY(a, b, family)
);
CREATE TABLE IF NOT EXISTS state(k TEXT PRIMARY KEY, v TEXT);
";

#[derive(Clone, Debug)]
pub struct FileRow {
    pub id: i64,
    pub path: String,
    pub size: i64,
    pub mtime: i64,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Upsert {
    New,
    Changed,
    Same,
}

pub struct Store {
    pub conn: Connection,
    in_tx: bool,
    pending: usize,
    since: Instant,
}

impl Store {
    pub fn open(path: &str) -> Result<Store> {
        let conn = Connection::open(path)?;
        conn.busy_timeout(Duration::from_secs(30))?;
        conn.execute_batch(SCHEMA)?;
        Ok(Store { conn, in_tx: false, pending: 0, since: Instant::now() })
    }

    fn begin(&mut self) -> Result<()> {
        if !self.in_tx {
            self.conn.execute_batch("BEGIN")?;
            self.in_tx = true;
            self.since = Instant::now();
        }
        Ok(())
    }

    fn after(&mut self) -> Result<()> {
        self.pending += 1;
        if self.pending >= 2000 || self.since.elapsed() > Duration::from_millis(1500) {
            self.commit()?;
        }
        Ok(())
    }

    pub fn commit(&mut self) -> Result<()> {
        if self.in_tx {
            self.conn.execute_batch("COMMIT")?;
            self.in_tx = false;
            self.pending = 0;
        }
        Ok(())
    }

    pub fn get_state(&self, k: &str) -> Result<Option<String>> {
        Ok(self.conn.query_row("SELECT v FROM state WHERE k=?", [k], |r| r.get(0)).optional()?)
    }

    pub fn set_state(&mut self, k: &str, v: &str) -> Result<()> {
        self.begin()?;
        self.conn.execute("INSERT INTO state(k,v) VALUES(?,?) ON CONFLICT(k) DO UPDATE SET v=excluded.v", [k, v])?;
        self.after()
    }

    pub fn next_scan_id(&mut self) -> Result<i64> {
        let cur: i64 = self.get_state("scan_id")?.and_then(|v| v.parse().ok()).unwrap_or(0);
        self.set_state("scan_id", &(cur + 1).to_string())?;
        self.commit()?;
        Ok(cur + 1)
    }

    pub fn upsert_file(&mut self, path: &str, name: &str, size: i64, mtime: i64, kind: Kind, scan: i64) -> Result<(i64, Upsert)> {
        self.begin()?;
        let found: Option<(i64, i64, i64)> = self
            .conn
            .prepare_cached("SELECT id,size,mtime FROM files WHERE path=?")?
            .query_row([path], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()?;
        let res = match found {
            Some((id, s, m)) if s == size && m == mtime => {
                self.conn.prepare_cached("UPDATE files SET seen=?, gone=0 WHERE id=?")?.execute(params![scan, id])?;
                (id, Upsert::Same)
            }
            Some((id, _, _)) => {
                self.conn
                    .prepare_cached("UPDATE files SET size=?,mtime=?,kind=?,seen=?,quick=NULL,full=NULL,gone=0 WHERE id=?")?
                    .execute(params![size, mtime, kind.code(), scan, id])?;
                self.forget_content(id)?;
                (id, Upsert::Changed)
            }
            None => {
                self.conn
                    .prepare_cached("INSERT INTO files(path,name,size,mtime,kind,seen,born) VALUES(?,?,?,?,?,?,?)")?
                    .execute(params![path, name, size, mtime, kind.code(), scan, scan])?;
                (self.conn.last_insert_rowid(), Upsert::New)
            }
        };
        self.after()?;
        Ok(res)
    }

    fn forget_content(&mut self, id: i64) -> Result<()> {
        self.conn.prepare_cached("DELETE FROM sig WHERE file_id=?")?.execute([id])?;
        self.conn.prepare_cached("DELETE FROM meta WHERE file_id=?")?.execute([id])?;
        self.conn.prepare_cached("DELETE FROM matches WHERE a=? OR b=?")?.execute([id, id])?;
        self.conn.prepare_cached("DELETE FROM verified WHERE a=? OR b=?")?.execute([id, id])?;
        Ok(())
    }

    pub fn finish_walk(&mut self, scan: i64, roots: &[String]) -> Result<usize> {
        self.commit()?;
        self.begin()?;
        let mut gone = 0usize;
        for root in roots {
            let like = format!("{}%", root.replace('%', "\\%").replace('_', "\\_"));
            gone += self.conn.execute(
                "UPDATE files SET gone=1 WHERE seen<? AND gone=0 AND path LIKE ? ESCAPE '\\'",
                params![scan, like],
            )?;
        }
        let moved: Vec<(i64, i64, String)> = {
            let mut st = self.conn.prepare(
                "SELECT n.id, o.id, n.path FROM files n JOIN files o
                 ON o.gone=1 AND o.size=n.size AND o.mtime=n.mtime AND o.name=n.name AND o.kind=n.kind
                 WHERE n.born=? AND n.gone=0 AND n.size>0",
            )?;
            let rows = st.query_map([scan], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        let mut used = std::collections::HashSet::new();
        for (new_id, old_id, path) in moved {
            if !used.insert(old_id) || !used.insert(-new_id) {
                continue;
            }
            self.conn.execute("DELETE FROM files WHERE id=?", [new_id])?;
            self.conn.execute("UPDATE files SET path=?, gone=0, seen=? WHERE id=?", params![path, scan, old_id])?;
        }
        let old: Vec<i64> = {
            let mut st = self.conn.prepare("SELECT id FROM files WHERE gone=1 AND seen<?")?;
            let rows = st.query_map([scan - 3], |r| r.get(0))?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        for id in old {
            self.forget_content(id)?;
            self.conn.execute("DELETE FROM files WHERE id=?", [id])?;
        }
        self.conn.execute("DELETE FROM matches WHERE a IN (SELECT id FROM files WHERE gone=1) OR b IN (SELECT id FROM files WHERE gone=1)", [])?;
        self.commit()?;
        Ok(gone)
    }

    pub fn mark_removed(&mut self, ids: &[i64]) -> Result<()> {
        self.begin()?;
        for id in ids {
            self.forget_content(*id)?;
            self.conn.execute("DELETE FROM files WHERE id=?", [id])?;
        }
        self.commit()
    }

    pub fn size_collisions(&self, min_size: i64) -> Result<Vec<FileRow>> {
        let mut st = self.conn.prepare(
            "SELECT id,path,size,mtime,kind FROM files WHERE gone=0 AND size>=? AND quick IS NULL AND size IN
             (SELECT size FROM files WHERE gone=0 AND size>=? GROUP BY size HAVING COUNT(*)>1) ORDER BY size",
        )?;
        let rows = st.query_map(params![min_size, min_size], row_file)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn set_quick(&mut self, id: i64, q: &str) -> Result<()> {
        self.begin()?;
        self.conn.prepare_cached("UPDATE files SET quick=? WHERE id=?")?.execute(params![q, id])?;
        self.after()
    }

    pub fn quick_collisions(&self) -> Result<Vec<FileRow>> {
        let mut st = self.conn.prepare(
            "SELECT id,path,size,mtime,kind FROM files WHERE gone=0 AND full IS NULL AND quick IN
             (SELECT quick FROM files WHERE gone=0 AND quick IS NOT NULL GROUP BY quick HAVING COUNT(*)>1) ORDER BY size",
        )?;
        let rows = st.query_map([], row_file)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn set_full(&mut self, id: i64, h: &str) -> Result<()> {
        self.begin()?;
        self.conn.prepare_cached("UPDATE files SET full=? WHERE id=?")?.execute(params![h, id])?;
        self.after()
    }

    pub fn identical_sets(&self) -> Result<Vec<Vec<i64>>> {
        let mut st = self.conn.prepare(
            "SELECT full, id FROM files WHERE gone=0 AND full IN
             (SELECT full FROM files WHERE gone=0 AND full IS NOT NULL GROUP BY full HAVING COUNT(*)>1) ORDER BY full, id",
        )?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        let mut out: Vec<Vec<i64>> = Vec::new();
        let mut last = String::new();
        for r in rows {
            let (h, id) = r?;
            if h != last {
                out.push(Vec::new());
                last = h;
            }
            out.last_mut().unwrap().push(id);
        }
        Ok(out)
    }

    pub fn todo_sig(&self, kinds: &[Kind], sig: i64, level: i64) -> Result<Vec<FileRow>> {
        let codes: Vec<String> = kinds.iter().map(|k| k.code().to_string()).collect();
        let sql = format!(
            "SELECT f.id,f.path,f.size,f.mtime,f.kind FROM files f LEFT JOIN sig s ON s.file_id=f.id AND s.kind=?
             WHERE f.gone=0 AND f.size>0 AND f.kind IN ({}) AND (s.file_id IS NULL OR (s.level<? AND s.err IS NULL))
             AND f.id NOT IN (SELECT b FROM matches WHERE rel=1)
             ORDER BY f.id",
            codes.join(",")
        );
        let mut st = self.conn.prepare(&sql)?;
        let rows = st.query_map(params![sig, level], row_file)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn put_sig(&mut self, id: i64, sig: i64, level: i64, data: Option<&[u8]>, err: Option<&str>) -> Result<()> {
        self.begin()?;
        self.conn
            .prepare_cached(
                "INSERT INTO sig(file_id,kind,level,data,err) VALUES(?,?,?,?,?)
                 ON CONFLICT(file_id,kind) DO UPDATE SET level=excluded.level,data=excluded.data,err=excluded.err",
            )?
            .execute(params![id, sig, level, data, err])?;
        self.after()
    }

    pub fn put_meta(&mut self, id: i64, w: Option<i64>, h: Option<i64>, dur: Option<f64>, bitrate: Option<i64>) -> Result<()> {
        self.begin()?;
        self.conn
            .prepare_cached(
                "INSERT INTO meta(file_id,width,height,duration,bitrate) VALUES(?,?,?,?,?)
                 ON CONFLICT(file_id) DO UPDATE SET
                 width=COALESCE(excluded.width,width), height=COALESCE(excluded.height,height),
                 duration=COALESCE(excluded.duration,duration), bitrate=COALESCE(excluded.bitrate,bitrate)",
            )?
            .execute(params![id, w, h, dur, bitrate])?;
        self.after()
    }

    pub fn sigs(&self, sig: i64) -> Result<Vec<(i64, Vec<u8>)>> {
        let mut st = self.conn.prepare(
            "SELECT s.file_id, s.data FROM sig s JOIN files f ON f.id=s.file_id
             WHERE s.kind=? AND s.data IS NOT NULL AND f.gone=0 ORDER BY s.file_id",
        )?;
        let rows = st.query_map([sig], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn sigs_with_mtime(&self, sig: i64) -> Result<Vec<(i64, i64, Vec<u8>)>> {
        let mut st = self.conn.prepare(
            "SELECT s.file_id, f.mtime, s.data FROM sig s JOIN files f ON f.id=s.file_id
             WHERE s.kind=? AND s.data IS NOT NULL AND f.gone=0 ORDER BY f.mtime",
        )?;
        let rows = st.query_map([sig], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn sig_of(&self, id: i64, sig: i64) -> Result<Option<Vec<u8>>> {
        Ok(self
            .conn
            .prepare_cached("SELECT data FROM sig WHERE file_id=? AND kind=? AND data IS NOT NULL")?
            .query_row(params![id, sig], |r| r.get(0))
            .optional()?)
    }

    pub fn is_verified(&self, a: i64, b: i64, family: i64) -> Result<bool> {
        let (a, b) = if a < b { (a, b) } else { (b, a) };
        Ok(self
            .conn
            .prepare_cached("SELECT 1 FROM verified WHERE a=? AND b=? AND family=?")?
            .query_row(params![a, b, family], |_| Ok(()))
            .optional()?
            .is_some())
    }

    pub fn set_verified(&mut self, a: i64, b: i64, family: i64) -> Result<()> {
        let (a, b) = if a < b { (a, b) } else { (b, a) };
        self.begin()?;
        self.conn.prepare_cached("INSERT OR IGNORE INTO verified(a,b,family) VALUES(?,?,?)")?.execute(params![a, b, family])?;
        self.after()
    }

    pub fn put_match(&mut self, a: i64, b: i64, rel: Rel, score: f64, detail: &MatchDetail) -> Result<()> {
        let (a, b, d) = if a < b { (a, b, detail.clone()) } else { (b, a, swap_detail(detail)) };
        self.begin()?;
        self.conn
            .prepare_cached(
                "INSERT INTO matches(a,b,rel,score,detail) VALUES(?,?,?,?,?)
                 ON CONFLICT(a,b,rel) DO UPDATE SET score=excluded.score, detail=excluded.detail",
            )?
            .execute(params![a, b, rel.code(), score, serde_json::to_string(&d)?])?;
        self.after()
    }

    pub fn delete_rels(&mut self, rels: &[Rel]) -> Result<()> {
        self.begin()?;
        for r in rels {
            self.conn.execute("DELETE FROM matches WHERE rel=?", [r.code()])?;
        }
        self.commit()
    }

    pub fn matches_of(&self, rels: &[Rel]) -> Result<Vec<(i64, i64, Rel, f64, MatchDetail)>> {
        let codes: Vec<String> = rels.iter().map(|r| r.code().to_string()).collect();
        let sql = format!(
            "SELECT m.a,m.b,m.rel,m.score,m.detail FROM matches m JOIN files fa ON fa.id=m.a JOIN files fb ON fb.id=m.b
             WHERE fa.gone=0 AND fb.gone=0 AND m.rel IN ({})",
            codes.join(",")
        );
        let mut st = self.conn.prepare(&sql)?;
        let rows = st.query_map([], |r| {
            let d: Option<String> = r.get(4)?;
            Ok((
                r.get(0)?,
                r.get(1)?,
                Rel::from_code(r.get(2)?).unwrap_or(Rel::Identical),
                r.get(3)?,
                d.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default(),
            ))
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn file(&self, id: i64) -> Result<Option<FileRow>> {
        Ok(self
            .conn
            .prepare_cached("SELECT id,path,size,mtime,kind FROM files WHERE id=?")?
            .query_row([id], row_file)
            .optional()?)
    }

    pub fn meta(&self, id: i64) -> Result<(Option<i64>, Option<i64>, Option<f64>, Option<i64>)> {
        Ok(self
            .conn
            .prepare_cached("SELECT width,height,duration,bitrate FROM meta WHERE file_id=?")?
            .query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .optional()?
            .unwrap_or((None, None, None, None)))
    }

    pub fn inventory(&self) -> Result<Vec<(Kind, i64, i64)>> {
        let mut st = self.conn.prepare("SELECT kind, COUNT(*), COALESCE(SUM(size),0) FROM files WHERE gone=0 GROUP BY kind")?;
        let rows = st.query_map([], |r| Ok((Kind::from_code(r.get(0)?), r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
}

fn row_file(r: &rusqlite::Row) -> rusqlite::Result<FileRow> {
    Ok(FileRow { id: r.get(0)?, path: r.get(1)?, size: r.get(2)?, mtime: r.get(3)?, kind: Kind::from_code(r.get(4)?) })
}

pub fn swap_detail(d: &MatchDetail) -> MatchDetail {
    MatchDetail {
        a_start: d.b_start,
        b_start: d.a_start,
        len: d.len,
        speed: if d.speed > 0.0 { 1.0 / d.speed } else { d.speed },
        err: d.err,
        cov_a: d.cov_b,
        cov_b: d.cov_a,
        orient: d.orient,
        dist: d.dist,
    }
}
