use crate::search::*;
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};
pub type Result<T> = std::result::Result<T, String>;
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Data {
    pub tracks: Vec<Track>,
    pub history: Vec<Scan>,
    pub interval: u32,
    pub paused: bool,
    pub heartbeat: i64,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Track {
    pub query: Query,
    pub last: i64,
    pub error: String,
}
impl Data {
    pub fn minutes(&self) -> u32 {
        if self.interval == 0 {
            60
        } else {
            self.interval
        }
    }
    pub fn scans<'a>(&'a self, q: &'a Query) -> impl Iterator<Item = &'a Scan> {
        self.history.iter().rev().filter(move |s| &s.query == q)
    }
    pub fn due(&self, now: i64) -> Option<Query> {
        self.tracks
            .iter()
            .filter(|t| {
                !self.paused && (t.last == 0 || now - t.last >= i64::from(self.minutes()) * 60)
            })
            .min_by_key(|t| t.last)
            .map(|t| t.query.clone())
    }
    pub fn record(&mut self, q: Query, hits: Vec<Hit>, manual: bool) -> Option<String> {
        let scan = Scan {
            manual,
            query: q.clone(),
            time: Local::now().format("%d/%m/%Y · %H:%M").to_string(),
            hits,
        };
        let message = self.scans(&q).find(|s| s.manual == manual).and_then(|old| {
            if old.rank() == scan.rank() {
                return None;
            }
            // A shorter page cannot establish loss of a previously visible position.
            if old
                .rank()
                .is_some_and(|p| scan.rank().is_none() && p > scan.hits.len())
                || scan
                    .rank()
                    .is_some_and(|p| old.rank().is_none() && p > old.hits.len())
            {
                return None;
            }
            Some(format!(
                "{} · {} · {} · {} → {}",
                q.domain,
                q.term,
                format!("{} {}", q.place(), q.device()),
                old.label(),
                scan.label()
            ))
        });
        self.history.push(scan);
        if self.history.len() > 5000 {
            self.history.remove(0);
        }
        message
    }
}
pub fn dir() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap()).join("Library/Application Support/SerpVista")
}
fn err(e: impl ToString) -> String {
    e.to_string()
}
pub fn load(root: &Path) -> Result<Data> {
    match fs::read(root.join("monitor.json")) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(err),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Data::default()),
        Err(e) => Err(err(e)),
    }
}
pub fn edit<T>(root: &Path, f: impl FnOnce(&mut Data) -> T) -> Result<T> {
    fs::create_dir_all(root).map_err(err)?;
    let lock = File::create(root.join("write.lock")).map_err(err)?;
    lock.lock().map_err(err)?;
    let mut data = load(root)?;
    let out = f(&mut data);
    let mut tmp = tempfile::NamedTempFile::new_in(root).map_err(err)?;
    serde_json::to_writer(&tmp, &data).map_err(err)?;
    tmp.flush().map_err(err)?;
    tmp.persist(root.join("monitor.json")).map_err(err)?;
    Ok(out)
}
pub fn notify(msg: &str) {
    let _ = Command::new("/usr/bin/osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            "display notification (item 1 of argv) with title \"SerpVista\"",
            "-e",
            "end run",
            "--",
            msg,
        ])
        .status();
}
pub fn tick(root: &Path) -> Result<()> {
    let now = Local::now().timestamp();
    edit(root, |d| d.heartbeat = now)?;
    for i in 0..8 {
        if i > 0 {
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
        let now = Local::now().timestamp();
        if load(root)?.due(now).is_none() {
            break;
        }
        let Some(q) = edit(root, |d| {
            let q = d.due(now)?;
            d.tracks.iter_mut().find(|t| t.query == q)?.last = now;
            Some(q)
        })?
        else {
            break;
        };
        let result = search(&q);
        let failed = result.is_err();
        let blocked = result.as_ref().is_err_and(|e| e == VERIFY);
        let message = edit(root, |d| {
            if blocked {
                d.paused = true;
            }
            let t = d.tracks.iter_mut().find(|t| t.query == q)?;
            match result {
                Ok(hits) => {
                    t.error.clear();
                    d.record(q, hits, false)
                }
                Err(e) => {
                    let first = t.error.is_empty() || blocked;
                    t.error = e;
                    first.then(|| format!("{} · {}", q.domain, t.error))
                }
            }
        })?;
        if let Some(msg) = message {
            notify(&msg)
        }
        if failed || load(root)?.due(Local::now().timestamp()).is_none() {
            break;
        }
    }
    Ok(())
}
pub fn export(d: &Data) -> Result<PathBuf> {
    let path = dir().join(format!(
        "Posiciones-{}.csv",
        Local::now().format("%Y%m%d-%H%M%S")
    ));
    let mut w = csv::Writer::from_path(&path).map_err(err)?;
    w.write_record([
        "Fecha",
        "Dominio",
        "Consulta",
        "Mercado",
        "Ciudad",
        "Motor",
        "Dispositivo",
        "Posición",
        "Resultados",
    ])
    .map_err(err)?;
    for s in &d.history {
        let q = &s.query;
        let row = [
            s.time.as_str(),
            &q.domain,
            &q.term,
            &q.market,
            &q.city,
            if s.manual { "Manual" } else { "Google" },
            q.device(),
            &s.label(),
            &s.hits.len().to_string(),
        ]
        .map(|s: &str| {
            if s.trim_start().starts_with(['=', '+', '-', '@']) {
                format!("'{s}")
            } else {
                s.to_owned()
            }
        });
        w.write_record(row).map_err(err)?;
    }
    w.flush().map_err(err)?;
    Ok(path)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Query {
        Query::new(["example.org", "test", "en-US", ""].map(String::from)).unwrap()
    }
    #[test]
    fn schedule() {
        let mut d = Data::default();
        d.tracks.push(Track {
            query: sample(),
            last: 100,
            error: String::new(),
        });
        assert!(d.due(3699).is_none());
        assert_eq!(d.due(3700), Some(sample()));
        d.paused = true;
        assert!(d.due(9999).is_none());
    }
    #[test]
    fn changes() {
        let mut d = Data::default();
        for (s, change) in [
            ("https://a.org\nhttps://example.org", false),
            ("https://a.org", false),
            ("https://example.org", true),
            ("https://example.org", false),
        ] {
            assert_eq!(
                d.record(sample(), pasted(s).unwrap(), false).is_some(),
                change
            )
        }
    }
    #[test]
    fn protect() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        edit(p, |d| d.interval = 30).unwrap();
        assert_eq!(load(p).unwrap().minutes(), 30);
        fs::write(p.join("monitor.json"), "oops").unwrap();
        assert!(edit(p, |_| ()).is_err());
    }
}
