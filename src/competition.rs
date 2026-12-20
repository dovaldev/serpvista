use crate::{
    search::{Hit, Query, matches},
    store::Result,
};
use scraper::{Html, Selector};
use std::{
    collections::{BTreeMap, HashSet},
    net::{Ipv4Addr, ToSocketAddrs},
    path::PathBuf,
    process::Command,
};
use url::Url;

fn public(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_documentation()
        || a == 0
        || a >= 224
        || a == 100 && (64..128).contains(&b)
        || a == 198 && (18..=19).contains(&b)
        || a == 192 && (b == 0 && c == 0 || b == 88 && c == 99))
}
fn clean(raw: &str) -> Result<Url> {
    let mut u = Url::parse(raw).map_err(|_| "URL inválida")?;
    if u.scheme() != "https"
        || u.port().is_some()
        || u.domain()
            .is_none_or(|h| !h.contains('.') || h.ends_with(".local") || h.ends_with(".localhost"))
        || !u.username().is_empty()
        || u.password().is_some()
    {
        return Err("Solo dominios públicos HTTPS".into());
    }
    u.set_fragment(None);
    u.set_query(None);
    Ok(u)
}
fn get(u: &Url, ip: Ipv4Addr, limit: &str) -> Result<(String, String, String)> {
    let pin = format!("{}:443:{ip}", u.domain().unwrap());
    let out = Command::new("/usr/bin/curl")
        .args([
            "-q",
            "--globoff",
            "--silent",
            "--noproxy",
            "*",
            "--proto",
            "=https",
            "--resolve",
            &pin,
            "--connect-timeout",
            "4",
            "--max-time",
            "9",
            "--max-filesize",
            limit,
            "-A",
            "SerpVista/1.0 (+https://github.com/dovaldev/serpvista)",
            "-w",
            "\n%{http_code} %{content_type}",
            u.as_str(),
        ])
        .output()
        .map_err(|_| "Error de conexión")?;
    if !out.status.success() || out.stdout.len() > 3_001_000 {
        return Err("Sin acceso, tiempo agotado o página demasiado grande".into());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let (body, status) = text.rsplit_once('\n').ok_or("Respuesta incompleta")?;
    let (code, mime) = status.split_once(' ').ok_or("Estado desconocido")?;
    Ok((code.into(), mime.to_lowercase(), body.into()))
}
fn fetch(u: &Url) -> Result<String> {
    let ip = (u.domain().unwrap(), 443)
        .to_socket_addrs()
        .map_err(|_| "DNS no disponible")?
        .find_map(|s| match s.ip() {
            std::net::IpAddr::V4(v) if public(v) => Some(v),
            _ => None,
        })
        .ok_or("Sin IPv4 pública")?;
    let mut robots = u.clone();
    robots.set_path("/robots.txt");
    let (code, mime, rules) = get(&robots, ip, "512000")?;
    match code.as_str() {
        "404" | "410" => {}
        "200"
            if !mime.contains("html")
                && robotstxt::DefaultMatcher::default().one_agent_allowed_by_robots(
                    &rules,
                    "SerpVista",
                    u.as_str(),
                ) => {}
        _ => return Err(format!("robots.txt restringido o no verificable ({code})")),
    }
    let (code, mime, body) = get(u, ip, "3000000")?;
    if code != "200" || !mime.starts_with("text/html") {
        return Err(format!("Sin HTML directo ({code})"));
    }
    Ok(body)
}
fn short(s: &str, n: usize) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(n)
        .collect()
}
fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c:char|!c.is_alphanumeric()).filter(|w|w.len()>=3&&w.len()<32&&w.chars().any(char::is_alphabetic)&&!"and the with for are from this more your you how that all view our para con los las una del que por como más ver".split_whitespace().any(|a|a==*w)).map(String::from).collect()
}
#[derive(serde::Serialize, serde::Deserialize)]
struct Info {
    summary: Vec<String>,
    terms: Vec<String>,
    body: HashSet<String>,
}
fn extract(html: &str) -> Result<Info> {
    let doc = Html::parse_document(html);
    let select = |s: &str| Selector::parse(s).unwrap();
    let lines = |s: &str| {
        doc.select(&select(s))
            .take(80)
            .map(|el| short(&el.text().collect::<Vec<_>>().join(" "), 150))
            .filter(|v| !v.is_empty())
            .collect::<Vec<_>>()
    };
    let title = lines("title").into_iter().next().unwrap_or_default();
    let h = lines("h1");
    let subs = lines("h2, h3");
    let desc = doc
        .select(&select("meta[name=description]"))
        .next()
        .and_then(|e| e.attr("content"))
        .unwrap_or("");
    let prose = lines("main p,article p");
    let prose = if prose.is_empty() { lines("p") } else { prose };
    if h.is_empty() && subs.is_empty() && prose.is_empty()
        || [
            "just a moment",
            "access denied",
            "captcha",
            "attention required",
        ]
        .iter()
        .any(|v| title.to_lowercase().contains(v))
    {
        return Err("Contenido insuficiente o verificación".into());
    }
    let mut counts = BTreeMap::new();
    let mut body = HashSet::new();
    for (s, k) in [
        (&title, 6),
        (&h.join(" "), 5),
        (&short(desc, 240), 3),
        (&subs.join(" "), 2),
        (&prose.join(" "), 1),
    ] {
        for w in words(s) {
            *counts.entry(w.clone()).or_insert(0) += k;
            body.insert(w);
        }
    }
    let mut ranked = counts.into_iter().collect::<Vec<_>>();
    ranked.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let terms = ranked
        .into_iter()
        .take(12)
        .map(|(w, _)| w)
        .collect::<Vec<_>>();
    let mut phrases = BTreeMap::new();
    for line in std::iter::once(&title).chain(&h).chain(&subs).chain(&prose) {
        let lower = line.to_lowercase();
        let tokens = lower
            .split_whitespace()
            .map(|t| t.trim_matches(|c: char| !c.is_alphanumeric()))
            .collect::<Vec<_>>();
        let mut seen = HashSet::new();
        for n in [3, 2] {
            for group in tokens.windows(n) {
                if group.iter().all(|w| body.contains(*w)) {
                    let phrase = group.join(" ");
                    if seen.insert(phrase.clone()) {
                        *phrases.entry(phrase).or_insert(0) += 1;
                    }
                }
            }
        }
    }
    let mut phrases = phrases
        .into_iter()
        .filter(|(_, count)| *count > 1)
        .collect::<Vec<_>>();
    phrases.sort_by_key(|(phrase, count)| {
        std::cmp::Reverse((*count, phrase.split_whitespace().count()))
    });
    let mut selected: Vec<String> = vec![];
    for (phrase, _) in phrases {
        if !selected.iter().any(|existing| existing.contains(&phrase)) {
            selected.push(phrase)
        }
        if selected.len() == 6 {
            break;
        }
    }
    let mut summary = vec![
        format!("Título · {title}"),
        format!("H1 ({}) · {}", h.len(), short(&h.join(" / "), 150)),
        format!(
            "H2 y H3 ({}) · {}",
            subs.len(),
            short(&subs.join(" / "), 260)
        ),
        format!("Descripción · {}", short(desc, 190)),
        format!("Términos · {}", terms.join(", ")),
    ];
    if !selected.is_empty() {
        summary.push(format!("Frases repetidas · {}", selected.join(" / ")))
    }
    Ok(Info {
        summary,
        terms,
        body,
    })
}
pub struct Report {
    pub rows: Vec<String>,
    pub file: PathBuf,
    pub query: Query,
}
pub fn build(q: Query, hits: Vec<Hit>, manual: bool) -> Result<Report> {
    generate(q, hits, manual, None)
}
fn generate(
    q: Query,
    hits: Vec<Hit>,
    manual: bool,
    root: Option<&std::path::Path>,
) -> Result<Report> {
    let mut targets = vec![];
    let mut sites = HashSet::new();
    let mut own = clean(&format!("https://{}/", q.domain))?;
    for hit in hits {
        let Ok(u) = clean(&hit.link) else { continue };
        if matches(u.as_str(), &q.domain) {
            if own.path() == "/" {
                own = u
            }
            continue;
        }
        let host = u.domain().unwrap().trim_start_matches("www.").to_owned();
        if sites.insert(host) {
            targets.push(u)
        }
    }
    if targets.is_empty() {
        return Err("Sin competidores HTTPS. Abre una lectura o pega URL públicas.".into());
    }
    let total = targets.len();
    targets.truncate(5);
    let mut rows = vec![
        format!(
            "{} · {} · {} · {} · {}",
            q.domain,
            q.term,
            q.place(),
            q.device(),
            chrono::Local::now().format("%d/%m/%Y %H:%M")
        ),
        format!(
            "{} · {} de {total} competidores · Portada = solo referencia, puede diferir del resultado.",
            if manual {
                "Lista manual"
            } else {
                "Lectura de Google"
            },
            targets.len()
        ),
    ];
    let mut base = None;
    let mut gaps = BTreeMap::new();
    let mut ok = 0;
    for (i, u) in std::iter::once(own).chain(targets).enumerate() {
        let role = if i == 0 {
            "Tu web".into()
        } else {
            format!("Competidor {i}")
        };
        rows.push(format!(
            "{role} · {}{}",
            u,
            if u.path() == "/" { " (portada)" } else { "" }
        ));
        match read_page(&u, root) {
            Err(e) => rows.push(format!("Omitida · {e}")),
            Ok(info) => {
                rows.extend(info.summary);
                if i == 0 {
                    base = Some(info.body)
                } else {
                    ok += 1;
                    if let Some(known) = &base {
                        let absent = info
                            .terms
                            .into_iter()
                            .filter(|w| !known.contains(w))
                            .collect::<Vec<_>>();
                        for w in &absent {
                            *gaps.entry(w.clone()).or_insert(0) += 1;
                        }
                        if !absent.is_empty() {
                            rows.push(format!(
                                "Términos ausentes en tu muestra · {}",
                                absent.join(", ")
                            ))
                        }
                    }
                }
            }
        }
    }
    let mut actions = vec![format!("Prioridades · Páginas rivales leídas {ok}")];
    if let Some(known) = base.filter(|_| ok > 0) {
        let missing = words(&q.term)
            .into_iter()
            .filter(|w| !known.contains(w))
            .collect::<Vec<_>>();
        if !missing.is_empty() {
            actions.push(format!("1 · Revisa si la página responde a «{}». No se detectaron estos términos en la muestra: {}. Úsalos solo si corresponden a la oferta.",q.term,missing.join(", ")))
        }
        let mut common = gaps
            .into_iter()
            .filter(|(_, n)| *n >= 2)
            .collect::<Vec<_>>();
        common.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        if !common.is_empty() {
            actions.push(format!(
                "Contrasta estos temas en una sección o guía propia · {}",
                common
                    .iter()
                    .take(8)
                    .map(|(w, n)| format!("{w} ({n}/{ok})"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        }
        actions.push("Valida la intención en las URL exactas antes de editar. Compara después la misma consulta, mercado y dispositivo.".into())
    } else {
        actions.push("Sin comparación válida. Prueba URL directas que permitan la lectura.".into())
    }
    actions.push("Términos de títulos, descripción, encabezados y párrafos muestreados. No demuestran volumen, posición ni causalidad.".into());
    rows.splice(2..2, actions);
    let folder = root
        .map(|r| r.to_path_buf())
        .unwrap_or_else(crate::store::dir)
        .join("Informes");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let file = folder.join(format!(
        "{}-{}.txt",
        chrono::Local::now().format("%Y%m%d-%H%M%S-%3f"),
        q.domain
    ));
    std::fs::write(&file, rows.join("\n\n")).map_err(|e| e.to_string())?;
    Ok(Report {
        rows,
        file,
        query: q,
    })
}
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Audit {
    pub query: Query,
    pub time: i64,
    pub source: String,
    pub file: Option<PathBuf>,
    pub status: String,
}
impl Audit {
    pub fn open(&self) -> Result<Report> {
        let file = self.file.clone().ok_or_else(|| self.status.clone())?;
        let text = std::fs::read_to_string(&file).map_err(|_| "No se pudo leer el informe")?;
        Ok(Report {
            query: self.query.clone(),
            file,
            rows: text.split("\n\n").map(String::from).collect(),
        })
    }
}

fn next_job(d: &crate::store::Data, now: i64) -> Option<&crate::search::Scan> {
    if (d.paused && d.blocked.is_none()) || d.audits_off {
        return None;
    }
    d.tracks
        .iter()
        .filter_map(|t| {
            let s = d
                .scans(&t.query)
                .find(|s| !s.manual && !s.hits.is_empty())?;
            let old = d.audits.iter().find(|r| r.query == s.query);
            if let Some(r) = old {
                if now - r.time < 86400 || r.source == s.time {
                    return None;
                }
            }
            Some((old.map_or(0, |r| r.time), s))
        })
        .min_by_key(|x| x.0)
        .map(|x| x.1)
}

pub fn automatic(root: &std::path::Path) -> Result<()> {
    use crate::store::{edit, load};
    let lock = std::fs::File::create(root.join("competition.lock")).map_err(|e| e.to_string())?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => return Ok(()),
        Err(e) => return Err(e.to_string()),
    }
    let now = chrono::Local::now().timestamp();
    let d = load(root)?;
    let Some(s) = next_job(&d, now) else {
        return Ok(());
    };
    let q = s.query.clone();
    edit(root, |d| d.auditing = Some((q.clone(), now)))?;
    let result = generate(q.clone(), s.hits.clone(), false, Some(root));
    edit(root, |d| {
        d.auditing = None;
        d.audits
            .retain(|a| a.query != q && d.tracks.iter().any(|t| t.query == a.query));
        if !d.tracks.iter().any(|t| t.query == q) {
            return;
        }
        let (file, status) = match result {
            Ok(r) => {
                let msg = if r
                    .rows
                    .iter()
                    .any(|l| l.starts_with("Sin comparación válida"))
                {
                    "Parcial".into()
                } else {
                    "Ver informe".into()
                };
                (Some(r.file), msg)
            }
            Err(e) => (None, e),
        };
        d.audits.push(Audit {
            query: q,
            time: now,
            source: s.time.clone(),
            file,
            status,
        });
    })?;
    Ok(())
}

#[derive(serde::Serialize, serde::Deserialize)]
struct CachedPage {
    url: String,
    time: i64,
    info: Result<Info>,
}
fn read_page(u: &Url, root: Option<&std::path::Path>) -> Result<Info> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let Some(root) = root else {
        return fetch(u).and_then(|s| extract(&s));
    };
    let folder = root.join("page-cache");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let mut key = DefaultHasher::new();
    u.as_str().hash(&mut key);
    let file = folder.join(format!("{:016x}.json", key.finish()));
    let now = chrono::Local::now().timestamp();
    if let Ok(bytes) = std::fs::read(&file)
        && let Ok(c) = serde_json::from_slice::<CachedPage>(&bytes)
        && c.url == u.as_str()
        && now - c.time < 86400
    {
        return c.info;
    }
    let info = fetch(u).and_then(|s| extract(&s));
    let c = CachedPage {
        url: u.to_string(),
        time: now,
        info,
    };
    if let Ok(bytes) = serde_json::to_vec(&c) {
        let _ = std::fs::write(file, bytes);
    }
    c.info
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schedule_is_per_market_and_device_and_ignores_manual() {
        use crate::store::{Data, Track};
        let mut d = Data::default();
        let q = Query::new(["example.org", "paper", "en-US", ""].map(String::from)).unwrap();
        let hits = crate::search::pasted("https://a.org/").unwrap();
        for (domain, market, mobile) in [
            ("example.org", "en-US", false),
            ("example.org", "en-US", true),
            ("example.org", "en-CA", false),
            ("b.org", "en-US", false),
        ] {
            let mut k = q.clone();
            k.domain = domain.into();
            k.market = market.into();
            k.mobile = mobile;
            d.tracks.push(Track {
                query: k.clone(),
                error: String::new(),
                last: 0,
            });
            d.record(k, hits.clone(), true);
        }
        assert!(next_job(&d, 10).is_none());
        for t in d.tracks.clone() {
            d.record(t.query, hits.clone(), false);
        }
        d.paused = true;
        assert!(next_job(&d, 10).is_none());
        d.blocked = Some(q.clone());
        d.audits_off = true;
        assert!(next_job(&d, 10).is_none());
        d.audits_off = false;
        for t in &d.tracks {
            let s = next_job(&d, 10).unwrap();
            assert_eq!(s.query, t.query);
            d.audits.push(Audit {
                query: s.query.clone(),
                time: 10,
                source: s.time.clone(),
                file: None,
                status: String::new(),
            });
        }
        assert!(next_job(&d, 90000).is_none());
        d.history[4].time = "new reading".into();
        assert!(next_job(&d, 200).is_none());
        assert_eq!(next_job(&d, 90000).unwrap().query, q);
    }
    #[test]
    fn boundaries() {
        for s in [
            "http://a.org",
            "https://user@a.org",
            "https://127.1",
            "https://[::1]",
            "https://example.com:444/",
        ] {
            assert!(clean(s).is_err())
        }
        for s in [
            "127.0.0.1",
            "192.168.10.1",
            "100.64.1.2",
            "169.254.169.254",
            "10.0.0.5",
            "172.16.0.1",
            "198.18.1.1",
        ] {
            assert!(!public(s.parse().unwrap()))
        }
        assert_eq!(
            clean("https://a.org/test?token=x#y").unwrap().as_str(),
            "https://a.org/test"
        );
    }
    #[test]
    fn phrases_preserve_word_order() {
        let i = extract("<h1>Digital scrapbook paper</h1><p>Digital scrapbook paper</p>").unwrap();
        assert!(
            i.summary
                .last()
                .unwrap()
                .contains("digital scrapbook paper")
        );
    }
    #[test]
    fn sample() {
        let i=extract("<title>Ocean</title><h1>Ocean</h1><h2>Printable</h2><script>hidden</script><p>Blue</p>").unwrap();
        assert_eq!(i.terms[0], "ocean");
        assert!(i.body.contains("printable"));
        assert!(!i.body.contains("hidden"));
        assert!(extract("<title>Access denied</title><p>test</p>").is_err())
    }
    #[test]
    #[ignore]
    fn live_report() {
        let q = Query::new(
            ["SITE", "TERM", "MARKET", ""].map(|v| std::env::var(v).unwrap_or_default()),
        )
        .unwrap();
        let hits = crate::search::pasted(&std::env::var("PUBLIC_URLS").unwrap()).unwrap();
        let report = build(q, hits, true).unwrap();
        println!("{}", report.file.display());
    }
}
