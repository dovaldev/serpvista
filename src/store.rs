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
    #[serde(default)]
    pub fast_until: i64,
    #[serde(default)]
    pub verification_level: u8,
    #[serde(default)]
    pub clean_pages: u32,
    #[serde(default)]
    pub last_verification: i64,
    #[serde(default)]
    pub last_recovery: i64,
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
    #[serde(default)]
    pub audit: AuditTrail,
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
            audit: Default::default(),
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
        let raw = page.hits.len();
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
        self.audit
            .pages
            .push((self.offset, raw, self.hits.len() - before));
        let stop = if self
            .hits
            .iter()
            .any(|h| matches(&h.link, &self.query.domain))
        {
            "Dominio encontrado"
        } else if self.hits.len() >= 100 {
            "100 leídos"
        } else if self.hits.len() == before {
            "Página repetida"
        } else if self.pages >= 20 {
            "Límite de páginas"
        } else {
            ""
        };
        self.audit.reason = stop.into();
        if !stop.is_empty() {
            return true;
        }
        if let Some(next) = page
            .next
            .filter(|n| *n > self.offset && *n <= self.offset + 10)
        {
            self.offset = next;
            false
        } else {
            self.audit.reason = if page.next.is_some() {
                "Paginación inválida"
            } else {
                "Sin página siguiente"
            }
            .into();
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
    pub fn fast(&self, now: i64) -> bool {
        self.chrome && now < self.fast_until
    }
    pub fn spacing(&self, now: i64) -> i64 {
        let baseline = if self.fast(now + 6) { 5 } else { SPACING };
        baseline.max(match self.verification_level {
            0 => 0,
            1 => 30,
            2 => 60,
            3 => 120,
            _ => 180,
        })
    }
    fn verification(&mut self, now: i64) {
        self.last_verification = now;
        self.clean_pages = 0;
        self.verification_level = self.verification_level.saturating_add(1).min(4);
    }
    fn clean_page(&mut self) {
        if self.verification_level == 0 {
            return;
        }
        self.clean_pages = self.clean_pages.saturating_add(1);
        // Keep the 30-second floor for this session after a challenge.
        if self.clean_pages >= 30 && self.verification_level > 1 {
            self.verification_level -= 1;
            self.clean_pages = 0;
        }
    }
    pub fn set_fast(&mut self, now: i64, on: bool) {
        if on && !self.fast(now) && self.clean_pages >= 30 && now - self.last_verification >= 3600 {
            self.verification_level = 0;
            self.clean_pages = 0;
        }
        self.fast_until = if on && self.chrome { now + 3600 } else { 0 };
        if self.fast(now)
            && !self.paused
            && self.blocked.is_none()
            && self.next_at == self.started + SPACING
        {
            self.next_at = self.started + self.spacing(now).max(6);
        } else if !self.fast(now) && self.started > 0 {
            self.next_at = self.next_at.max(self.started + SPACING)
        }
    }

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
        self.record_audited(q, hits, manual, Default::default())
    }
    fn record_audited(
        &mut self,
        q: Query,
        hits: Vec<Hit>,
        manual: bool,
        audit: AuditTrail,
    ) -> Option<String> {
        let measured = Local::now();
        let scan = Scan {
            audit,
            measured_at: measured.timestamp(),
            manual,
            query: q.clone(),
            time: measured.format("%d/%m/%Y · %H:%M").to_string(),
            hits,
        };
        let message = self.scans(&q).find(|s| s.manual == manual).and_then(|old| {
            if !old.comparable(&scan) || old.rank() == scan.rank() {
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
        let spacing = d.spacing(now);
        let p = d.progress.as_mut()?;
        if now - p.since > 3600 {
            *p = Progress::new(p.query.clone(), now, p.once);
        }
        p.audit.engine = if chrome { "Chrome" } else { "WebKit" }.into();
        d.current = Some(p.query.clone());
        d.started = now;
        if chrome {
            d.chrome_seen = now;
        }
        d.next_at = now + spacing;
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
                let before = p.hits.len();
                let finished = p.append(page);
                if p.hits.len() > before && d.last_recovery != now {
                    d.clean_page()
                }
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
                d.record_audited(q, p.hits, false, p.audit)
            }
            Err(e) => {
                let blocked = e == VERIFY || e == LOGIN;
                if blocked {
                    if e == VERIFY {
                        d.verification(now)
                    }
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
                        let mut audit = p.audit;
                        audit.reason = "Lectura interrumpida".into();
                        d.record_audited(q.clone(), p.hits, false, audit);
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
    if root.join("report-domain.txt").exists()
        && let Err(e) = report(root)
    {
        eprintln!("Report: {e}")
    }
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
pub fn report(root: &Path) -> Result<()> {
    let domain = fs::read_to_string(root.join("report-domain.txt")).map_err(err)?;
    let d = load(root)?;
    let mut tmp = tempfile::NamedTempFile::new_in(root).map_err(err)?;
    tmp.write_all(&[0xef, 0xbb, 0xbf]).map_err(err)?;
    let mut w = csv::Writer::from_writer(&mut tmp);
    w.write_record([
        "Consulta",
        "Mercado",
        "Dispositivo",
        "Ciudad",
        "Estado actual",
        "Leídos en curso",
        "Última lectura",
        "Posición observada",
        "URL observada",
        "Leídos guardados",
        "Resultado guardado",
        "Motor",
        "Solo dominio",
        "Páginas registradas (inicio:extraídos:nuevos)",
        "Último error",
    ])
    .map_err(err)?;
    for t in d.tracks.iter().filter(|t| t.query.domain == domain.trim()) {
        let q = &t.query;
        let s = d.scans(q).find(|s| !s.manual);
        let live = d.progress.as_ref().filter(|p| p.query == *q);
        let rank = s.and_then(Scan::rank);
        let hit = s.and_then(|s| rank.and_then(|i| s.hits.get(i - 1)));
        let state = if live.is_some() {
            if d.paused { "Pausa" } else { "En curso" }
        } else if !t.error.is_empty() {
            "Revisar"
        } else if t.last == 0 {
            "En cola"
        } else {
            "Registrada"
        };
        let label = match s {
            Some(s) if !s.audit.reason.is_empty() => s.audit.reason.as_str(),
            Some(_) if rank.is_some() => "Dominio encontrado",
            Some(s) if s.hits.len() == 100 => "100 leídos",
            Some(_) => "Parcial",
            None => "Sin lectura",
        };
        let row = [
            q.term.clone(),
            q.market.clone(),
            q.device().into(),
            q.city.clone(),
            state.into(),
            live.map(|p| p.hits.len().to_string()).unwrap_or_default(),
            s.map(|s| s.time.clone()).unwrap_or_default(),
            rank.map(|n| n.to_string()).unwrap_or_default(),
            hit.filter(|h| !h.title.ends_with(" · Solo dominio"))
                .map(|h| h.link.clone())
                .unwrap_or_default(),
            s.map(|s| s.hits.len().to_string()).unwrap_or_default(),
            label.into(),
            s.map(|s| s.audit.engine.clone()).unwrap_or_default(),
            s.map(|s| {
                s.hits
                    .iter()
                    .filter(|h| h.title.ends_with(" · Solo dominio"))
                    .count()
                    .to_string()
            })
            .unwrap_or_default(),
            s.map(|s| {
                s.audit
                    .pages
                    .iter()
                    .map(|(a, b, c)| format!("{a}:{b}:{c}"))
                    .collect::<Vec<_>>()
                    .join(" | ")
            })
            .unwrap_or_default(),
            t.error.clone(),
        ];
        w.write_record(row.map(|v| {
            if v.trim_start().starts_with(['=', '+', '-', '@']) {
                format!("'{v}")
            } else {
                v
            }
        }))
        .map_err(err)?;
    }
    w.flush().map_err(err)?;
    drop(w);
    tmp.persist(root.join("rank-report.csv")).map_err(err)?;
    Ok(())
}
#[test]
fn report_separates_partial_active_and_manual() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("report-domain.txt"), "example.org").unwrap();
    edit(root, |d| {
        let q = Query::new(["example.org", "=test", "en-US", ""].map(String::from)).unwrap();
        d.tracks.push(Track {
            query: q.clone(),
            last: 0,
            error: String::new(),
        });
        d.record(q.clone(), pasted("https://a.org").unwrap(), false);
        d.record(q.clone(), pasted("https://example.org").unwrap(), true);
        let mut p = Progress::new(q, 1, false);
        assert!(!p.append(Page {
            hits: pasted("https://b.org").unwrap(),
            next: Some(10)
        }));
        assert!(p.append(Page {
            hits: pasted("https://b.org").unwrap(),
            next: Some(20)
        }));
        assert_eq!(p.audit.pages, vec![(0, 1, 1), (10, 1, 0)]);
        assert_eq!(p.audit.reason, "Página repetida");
        d.progress = Some(p);
    })
    .unwrap();
    report(root).unwrap();
    let mut reader = csv::Reader::from_path(root.join("rank-report.csv")).unwrap();
    let row = reader.records().next().unwrap().unwrap();
    assert_eq!(&row[0], "'=test");
    assert_eq!(&row[4], "En curso");
    assert_eq!(&row[7], "");
    assert_eq!(&row[10], "Parcial");
}

#[test]
fn no_rank_delta_across_engines_or_hostname_fallback() {
    let mut d = Data::default();
    let q = Query::new(["example.org", "test", "en-US", ""].map(String::from)).unwrap();
    let chrome = AuditTrail {
        engine: "Chrome".into(),
        ..Default::default()
    };
    let mut first = pasted("https://example.org").unwrap();
    let second = pasted("https://b.org\nhttps://example.org").unwrap();
    d.record(q.clone(), first.clone(), false);
    assert!(
        d.record_audited(q.clone(), second.clone(), false, chrome.clone())
            .is_none()
    );
    assert!(
        d.record_audited(q.clone(), first.clone(), false, chrome.clone())
            .is_some()
    );
    first[0].title.push_str(" · Solo dominio");
    d.record_audited(q.clone(), first, false, chrome.clone());
    assert!(d.record_audited(q, second, false, chrome).is_none());
}

#[test]
fn fast_only_shortens_normal_waits() {
    let mut d = Data {
        chrome: true,
        started: 100,
        next_at: 190,
        ..Data::default()
    };
    d.set_fast(102, true);
    assert_eq!(d.next_at, 106);
    assert!(!d.fast(3702));
    d.set_fast(103, false);
    assert_eq!(d.next_at, 190);
    d.next_at = 400;
    d.set_fast(103, true);
    assert_eq!(d.next_at, 400);
    d.chrome = false;
    assert!(!d.fast(104));
}

#[test]
fn verification_slows_the_next_page_and_recovers_gradually() {
    let mut d = Data {
        chrome: true,
        fast_until: 4000,
        ..Data::default()
    };
    assert_eq!(d.spacing(100), 5);
    for expected in [30, 60, 120, 180, 180] {
        d.verification(101);
        assert_eq!(d.spacing(102), expected);
    }
    for _ in 0..29 {
        d.clean_page()
    }
    assert_eq!(d.spacing(150), 180);
    d.clean_page();
    assert_eq!(d.spacing(151), 120);
    for _ in 0..100 {
        d.clean_page()
    }
    assert_eq!(d.spacing(152), 30);
    assert_eq!(d.spacing(4200), 90);
    d.set_fast(4300, true);
    assert_eq!(d.spacing(4301), 5);
}
