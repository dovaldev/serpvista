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
    #[serde(default)]
    pub chrome: bool,
    #[serde(default)]
    pub chrome_seen: i64,
    #[serde(default)]
    pub chrome_login_at: i64,
    #[serde(default)]
    pub chrome_returned: i64,
    #[serde(default)]
    pub audits: Vec<crate::competition::Audit>,
    #[serde(default)]
    pub audits_off: bool,
    #[serde(default)]
    pub auditing: Option<(Query, i64)>,
    #[serde(default)]
    pub login_required: bool,
    #[serde(default)]
    pub domains: Vec<String>,
    pub history: Vec<Scan>,
    pub interval: u32,
    pub paused: bool,
    pub heartbeat: i64,
    #[serde(default)]
    pub current: Option<Query>,
    #[serde(default)]
    pub started: i64,
    #[serde(default)]
    pub batch: usize,
    #[serde(default)]
    pub progress: Option<Progress>,
    #[serde(default)]
    pub priority: Option<Query>,
    #[serde(default)]
    pub next_at: i64,
    #[serde(default)]
    pub blocked: Option<Query>,
}
pub const SPACING: i64 = 90;
#[derive(Clone, Serialize, Deserialize)]
pub struct Progress {
    pub query: Query,
    pub hits: Vec<Hit>,
    pub offset: usize,
    pub pages: usize,
    pub since: i64,
    pub once: bool,
    #[serde(default)]
    pub retries: u8,
}
fn result_key(link: &str) -> String {
    let Ok(mut u) = url::Url::parse(link) else {
        return link.into();
    };
    u.set_fragment(None);
    let params: Vec<_> = u
        .query_pairs()
        .filter(|(k, _)| !k.starts_with("utm_") && !matches!(k.as_ref(), "gclid" | "fbclid"))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    u.set_query(None);
    if !params.is_empty() {
        u.query_pairs_mut().extend_pairs(params);
    }
    u.to_string()
}
impl Progress {
    pub fn new(query: Query, since: i64, once: bool) -> Self {
        Self {
            query,
            hits: vec![],
            offset: 0,
            pages: 0,
            since,
            once,
            retries: 0,
        }
    }
    pub fn append(&mut self, page: Page) -> bool {
        self.retries = 0;
        let before = self.hits.len();
        for hit in page.hits {
            let key = result_key(&hit.link);
            let duplicate = self.hits.iter().any(|old| {
                result_key(&old.link) == key
                    && (old.title == hit.title || !hit.title.ends_with(" · Solo dominio"))
            });
            if duplicate {
                continue;
            }
            self.hits.push(hit);
            if self.hits.len() == 100 {
                break;
            }
        }
        self.pages += 1;
        if self.hits.len() == before
            || self.hits.len() >= 100
            || self.pages >= 20
            || self
                .hits
                .iter()
                .any(|h| matches(&h.link, &self.query.domain))
        {
            return true;
        }
        if let Some(next) = page
            .next
            .filter(|n| *n > self.offset && *n <= self.offset + 10)
        {
            self.offset = next;
            false
        } else {
            true
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Track {
    pub query: Query,
    pub last: i64,
    pub error: String,
}
impl Data {
    pub fn replace_track(&mut self, old: &Query, new: Query) -> Result<()> {
        if old != &new && self.tracks.iter().any(|t| t.query == new) {
            return Err("Ya existe esa combinación".into());
        }
        let t = self
            .tracks
            .iter_mut()
            .find(|t| t.query == *old)
            .ok_or("El seguimiento ya no existe")?;
        if old == &new {
            return Ok(());
        }
        if self.blocked.as_ref() == Some(old) || self.current.as_ref() == Some(old) {
            return Err("Espera a que termine la página activa o la verificación".into());
        }
        if self.priority.as_ref() == Some(old) {
            self.priority = None
        }
        if self.progress.as_ref().is_some_and(|p| p.query == *old) {
            self.progress = None
        }
        *t = Track {
            query: new,
            last: 0,
            error: String::new(),
        };
        Ok(())
    }
    pub fn resume(&mut self) {
        self.paused = false;
        self.blocked = None;
        self.login_required = false;
        for t in &mut self.tracks {
            if t.error == VERIFY || t.error == LOGIN {
                t.last = 0;
                t.error.clear()
            }
        }
    }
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
    pub fn scanning(&self, now: i64) -> Option<&Query> {
        self.current
            .as_ref()
            .filter(|_| (0..45).contains(&(now - self.started)))
    }
    pub fn pending(&self, now: i64) -> usize {
        self.tracks
            .iter()
            .filter(|t| {
                t.last == 0
                    || now - t.last >= i64::from(self.minutes()) * 60
                    || self.scanning(now) == Some(&t.query)
                    || self.progress.as_ref().is_some_and(|p| p.query == t.query)
            })
            .count()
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
        let measured = Local::now();
        let scan = Scan {
            measured_at: measured.timestamp(),
            manual,
            query: q.clone(),
            time: measured.format("%d/%m/%Y · %H:%M").to_string(),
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
    let _ = timed_output(
        Command::new("/usr/bin/osascript").args([
            "-e",
            "on run argv",
            "-e",
            "display notification (item 1 of argv) with title \"SerpVista\"",
            "-e",
            "end run",
            "--",
            msg,
        ]),
        std::time::Duration::from_secs(6),
    );
}
pub fn tick(root: &Path) -> Result<()> {
    tick_mode(root, false)
}
pub fn tick_mode(root: &Path, chrome: bool) -> Result<()> {
    let now = Local::now().timestamp();
    fs::create_dir_all(root).map_err(err)?;
    let lease = File::create(root.join("monitor.lock")).map_err(err)?;
    match lease.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => return Ok(()),
        Err(e) => return Err(err(e)),
    }
    let state = load(root)?;
    if state.chrome != chrome {
        return Ok(());
    }
    if state.paused
        || now < state.next_at
        || (state.progress.is_none() && state.priority.is_none() && state.due(now).is_none())
    {
        if now - state.heartbeat >= 300 || state.current.is_some() {
            edit(root, |d| {
                d.current = None;
                d.heartbeat = now;
            })?
        }
        return Ok(());
    }
    let Some((q, offset)) = edit(root, |d| {
        d.heartbeat = now;
        d.current = None;
        if d.chrome != chrome || d.paused || now < d.next_at {
            return None;
        }
        if d.progress
            .as_ref()
            .is_some_and(|p| !p.once && !d.tracks.iter().any(|t| t.query == p.query))
        {
            d.progress = None
        }
        if d.progress.is_none() {
            let q = d.priority.take().or_else(|| d.due(now))?;
            let once = !d.tracks.iter().any(|t| t.query == q);
            d.progress = Some(Progress::new(q, now, once));
        }
        let p = d.progress.as_mut()?;
        if now - p.since > 3600 {
            *p = Progress::new(p.query.clone(), now, p.once);
        }
        d.current = Some(p.query.clone());
        d.started = now;
        d.next_at = now + SPACING;
        Some((p.query.clone(), p.offset))
    })?
    else {
        return Ok(());
    };
    let result = if chrome {
        crate::chrome::search(&q, offset)
    } else {
        search(&q, offset)
    };
    let msg = edit(root, |d| {
        d.current = None;
        let p = d.progress.as_mut()?;
        if d.chrome != chrome || p.query != q || p.offset != offset {
            return None;
        }
        if !p.once && !d.tracks.iter().any(|t| t.query == q) {
            d.progress = None;
            return None;
        }
        match result {
            Ok(page) => {
                let finished = p.append(page);
                if let Some(t) = d.tracks.iter_mut().find(|t| t.query == q) {
                    t.error.clear();
                    if finished {
                        t.last = Local::now().timestamp();
                    }
                }
                if !finished {
                    return None;
                }
                let p = d.progress.take()?;
                d.record(q, p.hits, false)
            }
            Err(e) => {
                let blocked = e == VERIFY || e == LOGIN;
                if blocked {
                    d.paused = true;
                    d.login_required = e == LOGIN;
                    d.blocked = Some(q.clone());
                    d.next_at = now + 300;
                } else if p.retries == 0 {
                    p.retries = 1;
                    d.next_at = now + 300;
                    return None;
                } else {
                    let p = d.progress.take()?;
                    if !p.hits.is_empty() {
                        d.record(q.clone(), p.hits, false);
                    }
                }
                if let Some(t) = d.tracks.iter_mut().find(|t| t.query == q) {
                    t.last = now;
                    t.error = e.clone();
                }
                Some(format!("{} · {}", q.domain, e))
            }
        }
    })?;
    if let Some(msg) = msg {
        notify(&msg)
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
    fn edit_retains_history() {
        let mut d = Data::default();
        let old = sample();
        let mut new = old.clone();
        new.term = "edited".into();
        d.tracks.push(Track {
            query: old.clone(),
            last: 42,
            error: String::new(),
        });
        d.record(old.clone(), pasted("https://a.org").unwrap(), false);
        d.replace_track(&old, new.clone()).unwrap();
        assert_eq!(d.tracks[0].query, new);
        assert_eq!(d.history[0].query, old);
        assert_eq!(d.tracks[0].last, 0);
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
    fn progress_expires_and_legacy_data_loads() {
        let mut d: Data = serde_json::from_str(
            r#"{"heartbeat":0,"interval":60,"history":[],"paused":false,"tracks":[]}"#,
        )
        .unwrap();
        assert!(d.scanning(101).is_none());
        d.tracks.push(Track {
            query: sample(),
            last: 100,
            error: String::new(),
        });
        d.current = Some(sample());
        d.started = 100;
        assert_eq!(d.scanning(102), Some(&sample()));
        assert_eq!(d.pending(102), 1);
        assert!(d.scanning(146).is_none());
        assert_eq!(d.pending(146), 0);
        d.current = None;
        assert_eq!(d.pending(3700), 1);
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
    fn tracking_parameters_do_not_inflate_ranks() {
        assert_eq!(
            result_key("https://a.org/?utm_medium=x&id=3&gclid=y#top"),
            result_key("https://a.org/?id=3")
        );
        assert_ne!(
            result_key("https://a.org/?id=4"),
            result_key("https://a.org/?id=3")
        );
    }
    #[test]
    fn hundred_and_duplicates() {
        let hit = |n| Hit {
            title: format!("Item {n}"),
            link: format!("https://other.org/{n}"),
        };
        let mut p = Progress::new(sample(), 10, false);
        for i in 0..10 {
            let mut hits = (i * 10..i * 10 + 10).map(hit).collect::<Vec<_>>();
            if i > 0 {
                hits.insert(0, hit(i * 10 - 1));
            }
            assert_eq!(
                p.append(Page {
                    hits,
                    next: Some((i + 1) * 10)
                }),
                i == 9
            );
        }
        assert_eq!(p.hits.len(), 100);
        let mut d = Data::default();
        d.record(sample(), p.hits.clone(), false);
        assert_eq!(d.history[0].label(), ">100");
        p.hits[99].link = "https://example.org/".into();
        d.record(sample(), p.hits, false);
        assert_eq!(d.history[1].rank(), Some(100));
    }
    #[test]
    fn partial_resume() {
        let mut p = Progress::new(sample(), 1, false);
        assert!(!p.append(Page {
            hits: pasted("https://a.org\nhttps://b.org").unwrap(),
            next: Some(10)
        }));
        let mut p: Progress = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        assert_eq!(p.offset, 10);
        assert!(p.append(Page {
            hits: pasted("https://b.org\nhttps://example.org").unwrap(),
            next: Some(20)
        }));
        let mut d = Data::default();
        d.record(sample(), p.hits, false);
        assert_eq!(d.history[0].rank(), Some(3));
        let mut p = Progress::new(sample(), 1, false);
        assert!(p.append(Page {
            hits: pasted("https://a.org").unwrap(),
            next: None
        }));
        d.record(sample(), p.hits, false);
        assert_eq!(d.history[1].label(), "1 leídos");
    }
    #[test]
    fn resume_preserves_cooldown_and_checkpoint() {
        let mut d = Data::default();
        let q = sample();
        d.paused = true;
        d.blocked = Some(q.clone());
        d.next_at = 400;
        d.tracks.push(Track {
            query: q.clone(),
            error: VERIFY.into(),
            last: 100,
        });
        let mut p = Progress::new(q, 100, false);
        assert!(!p.append(Page {
            hits: pasted("https://a.org").unwrap(),
            next: Some(10)
        }));
        d.progress = Some(p);
        d.resume();
        assert!(!d.paused && d.blocked.is_none());
        assert_eq!(d.next_at, 400);
        assert_eq!(d.progress.as_ref().unwrap().offset, 10);
        assert!(d.tracks[0].error.is_empty());
    }
    #[test]
    fn idle_tick_does_not_consume_a_page_or_a_priority() {
        let root = tempfile::tempdir().unwrap();
        edit(root.path(), |d| {
            d.next_at = Local::now().timestamp() + SPACING;
            d.priority = Some(sample());
        })
        .unwrap();
        tick(root.path()).unwrap();
        let d = load(root.path()).unwrap();
        assert_eq!(d.priority, Some(sample()));
        assert!(d.history.is_empty() && d.current.is_none());
    }
    #[test]
    fn repeated_page_is_partial() {
        let mut p = Progress::new(sample(), 1, false);
        for n in 1..=2 {
            assert_eq!(
                p.append(Page {
                    hits: pasted("https://a.org").unwrap(),
                    next: Some(10 * n)
                }),
                n == 2
            );
        }
        assert_eq!(p.hits.len(), 1);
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
