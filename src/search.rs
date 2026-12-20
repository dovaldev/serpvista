use serde::{Deserialize, Serialize};
use std::process::Command;
use url::Url;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Query {
    pub domain: String,
    pub term: String,
    pub market: String,
    pub city: String,

    pub mobile: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Hit {
    pub title: String,
    pub link: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AuditTrail {
    pub engine: String,
    pub reason: String,
    pub pages: Vec<(usize, usize, usize)>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Scan {
    #[serde(default)]
    pub audit: AuditTrail,
    pub query: Query,
    pub time: String,
    #[serde(default)]
    pub measured_at: i64,
    pub manual: bool,
    pub hits: Vec<Hit>,
}
impl Scan {
    pub fn comparable(&self, other: &Self) -> bool {
        self.query == other.query
            && self.manual == other.manual
            && self.audit.engine == other.audit.engine
            && self
                .hits
                .iter()
                .any(|h| h.title.ends_with(" · Solo dominio"))
                == other
                    .hits
                    .iter()
                    .any(|h| h.title.ends_with(" · Solo dominio"))
    }
    pub fn rank(&self) -> Option<usize> {
        self.hits
            .iter()
            .position(|h| matches(&h.link, &self.query.domain))
            .map(|n| n + 1)
    }
    pub fn label(&self) -> String {
        self.rank().map(|n| format!("#{n}")).unwrap_or_else(|| {
            if self.hits.len() >= 100 {
                ">100".into()
            } else {
                format!("{} leídos", self.hits.len())
            }
        })
    }
}
pub fn host(s: &str) -> Option<String> {
    let u = Url::parse(s).ok()?;
    if !["https", "http"].contains(&u.scheme())
        || !u.username().is_empty()
        || u.password().is_some()
    {
        return None;
    }
    let h = u.domain()?.trim_end_matches('.');
    Some(h.strip_prefix("www.").unwrap_or(h).to_owned())
}
pub fn matches(link: &str, d: &str) -> bool {
    host(link).is_some_and(|h| h == d || h.ends_with(&format!(".{d}")))
}
impl Query {
    pub fn new(fields: [String; 4]) -> Result<Self, String> {
        let [domain, term, market, city] = fields.map(|s| s.trim().to_owned());
        let domain = host(&if domain.contains("://") {
            domain
        } else {
            format!("https://{domain}")
        })
        .filter(|s| s.contains('.') && !s.split('.').any(str::is_empty))
        .ok_or("Introduce un dominio, por ejemplo rust-lang.org")?;
        if term.is_empty() {
            return Err("Escribe una palabra clave".into());
        }
        let (lang, cc) = market
            .split_once('-')
            .ok_or("Usa idioma-país, por ejemplo es-ES")?;
        if ![lang, cc]
            .iter()
            .all(|v| v.len() == 2 && v.bytes().all(|b| b.is_ascii_alphabetic()))
        {
            return Err("Usa dos letras para el idioma y dos para el país".into());
        }
        Ok(Self {
            domain,
            term,
            market: format!("{}-{}", lang.to_ascii_lowercase(), cc.to_ascii_uppercase()),
            city,

            mobile: false,
        })
    }
    pub fn device(&self) -> &'static str {
        if self.mobile { "Móvil" } else { "Escritorio" }
    }
    pub fn place(&self) -> String {
        format!("{} {}", self.market, self.city).trim().to_string()
    }
    pub fn url(&self, suggest: bool) -> Url {
        let mut url = Url::parse(if suggest {
            "https://suggestqueries.google.com/complete/search?client=firefox"
        } else {
            "https://www.google.com/search?pws=0"
        })
        .unwrap();
        let (lang, cc) = self.market.split_once('-').unwrap_or(("en", "US"));
        let term = format!("{} {}", self.term, self.city);
        url.query_pairs_mut()
            .append_pair("q", term.trim())
            .append_pair("gl", &cc.to_ascii_lowercase())
            .append_pair("hl", lang);
        url
    }
}
fn fetch(url: Url) -> Result<String, String> {
    let r = Command::new("/usr/bin/curl")
        .args([
            "-q",
            "-fsSL",
            "--proto",
            "=https",
            "--max-time",
            "18",
            "--max-filesize",
            "5000000",
            url.as_str(),
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if !r.status.success() {
        return Err(
            "No se pudo consultar el buscador. Comprueba la conexión o abre la búsqueda.".into(),
        );
    }
    Ok(String::from_utf8_lossy(&r.stdout).to_string())
}
pub fn suggest(q: &Query) -> Result<Vec<String>, String> {
    let data = fetch(q.url(true))?;
    let v: serde_json::Value =
        serde_json::from_str(&data).map_err(|_| "Respuesta no reconocida")?;
    let values: Vec<String> =
        serde_json::from_value(v[1].clone()).map_err(|_| "No se recibieron sugerencias")?;
    let mut unique = vec![];
    for item in values {
        let val = item.trim();
        if !val.is_empty()
            && val.to_lowercase() != q.term.to_lowercase()
            && !unique
                .iter()
                .any(|old: &String| old.eq_ignore_ascii_case(val))
        {
            unique.push(val.to_string());
        }
    }
    if unique.is_empty() {
        Err("Google no ofreció variantes. Prueba un término más corto.".into())
    } else {
        Ok(unique)
    }
}
pub fn pasted(s: &str) -> Result<Vec<Hit>, String> {
    let hits = s
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| {
            Ok(Hit {
                title: host(l).ok_or("Copia una URL http(s) por línea, en orden")?,
                link: l.into(),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    if hits.is_empty() {
        return Err("Copia las URL de los resultados primero".into());
    }
    Ok(hits)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boundaries() {
        assert!(matches("https://doc.rust-lang.org/a", "rust-lang.org"));
        assert!(!matches("https://evilmysite.org", "mysite.org"));
        assert!(!matches("https://mysite.org.evil.com", "mysite.org"));
        assert!(host("file:///etc").is_none());
    }
    #[test]
    fn no_false_absence() {
        assert!(pasted("").is_err());
        assert!(pasted("https://a.com\njavascript:x").is_err());
    }
    #[test]
    fn location() {
        let q = Query::new(["example.org", "a & b", "es-es", "León"].map(String::from)).unwrap();
        assert_eq!(
            q.url(false).query().unwrap(),
            "pws=0&q=a+%26+b+Le%C3%B3n&gl=es&hl=es"
        );
    }
    #[test]
    fn external_login_and_checkpoint_are_separate() {
        let q = Query::new(
            ["example.org", "prints & paper + ?", "es-CA", "Montréal"].map(String::from),
        )
        .unwrap();
        let login = external_url(&q, 30, true);
        assert_eq!(login.host_str(), Some("accounts.google.com"));
        let back = login
            .query_pairs()
            .find(|(k, _)| k == "continue")
            .unwrap()
            .1;
        let result = external_url(&q, 30, false);
        assert_eq!(back, "https://www.google.com/");
        assert_eq!(login.path(), "/AccountChooser");
        assert_eq!(result.host_str(), Some("www.google.com"));
        assert!(
            result
                .query_pairs()
                .any(|(k, v)| k == "q" && v == "prints & paper + ? Montréal")
        );
        assert!(result.query_pairs().any(|(k, v)| k == "start" && v == "30"));
        assert_eq!(external_url(&q, 0, false), q.url(false));
    }
    #[test]
    fn ordered_results() {
        let q = Query::new(["example.org", "test", "en-US", ""].map(String::from)).unwrap();
        let s = Scan {
            audit: Default::default(),
            query: q,
            hits: pasted("https://a.org\nhttps://sub.example.org/").unwrap(),
            time: String::new(),
            measured_at: 0,
            manual: true,
        };
        assert_eq!(s.rank(), Some(2));
    }
}

pub const LOGIN: &str = "Google pide iniciar sesión para ver más resultados.";
pub const VERIFY: &str = "Verificación de Google. Abre la sesión y reanuda el monitor.";
pub fn result_url(q: &Query, offset: usize) -> Url {
    let mut url = q.url(false);
    if offset > 0 {
        url.query_pairs_mut()
            .append_pair("start", &offset.to_string());
    }
    url
}
fn external_url(q: &Query, offset: usize, login: bool) -> Url {
    let results = result_url(q, offset);
    if !login {
        return results;
    }
    let mut url = Url::parse("https://accounts.google.com/AccountChooser").unwrap();
    url.query_pairs_mut()
        .append_pair("continue", "https://www.google.com/");
    url
}
pub fn show(q: &Query, login: bool) -> Result<(), String> {
    let state = crate::store::load(&crate::store::dir())?;
    let now = chrono::Local::now().timestamp();
    if login {
        if !state.chrome || now - state.chrome_seen >= 150 {
            return Err(
                "Sin conexión con la extensión. Pulsa Conectar Chrome antes de iniciar sesión."
                    .into(),
            );
        }
        crate::store::edit(&crate::store::dir(), |d| d.chrome_login_at = now)?;
        return Ok(());
    }
    let offset = state
        .progress
        .filter(|p| p.query == *q)
        .map_or(0, |p| p.offset);
    let destination = external_url(q, offset, login);
    let status = Command::new("/usr/bin/open")
        .args(["-b", "com.google.Chrome", destination.as_str()])
        .status();
    if status.is_ok_and(|s| s.success()) {
        Ok(())
    } else {
        Err("No se pudo abrir Google Chrome.".into())
    }
}
fn browser(q: &Query, offset: usize) -> Result<Command, String> {
    let mut cmd = Command::new(
        std::env::current_exe()
            .map_err(|e| e.to_string())?
            .with_file_name("../Helpers/SerpVista Google.app/Contents/MacOS/Browser"),
    );
    let url = result_url(q, offset);
    cmd.arg(url.as_str());
    if q.mobile {
        cmd.arg("--mobile");
    }
    Ok(cmd)
}
#[derive(Deserialize, Debug)]
pub struct Page {
    pub hits: Vec<Hit>,
    pub next: Option<usize>,
}
pub fn search(q: &Query, offset: usize) -> Result<Page, String> {
    let r = timed_output(&mut browser(q, offset)?, std::time::Duration::from_secs(32))?;
    match r.status.code() {
        Some(4) => Err(VERIFY.into()),
        Some(6) => Err(LOGIN.into()),
        Some(0) => {
            let page: Page =
                serde_json::from_slice(&r.stdout).map_err(|_| "Respuesta no reconocida")?;
            if page.hits.is_empty() || page.hits.iter().any(|h| host(&h.link).is_none()) {
                Err("Sin resultados legibles. Abre la sesión para revisar.".into())
            } else {
                Ok(page)
            }
        }
        _ => Err("Google no respondió o cambió de página".into()),
    }
}

// WebKit's main loop can stall before its own timer fires. Bound the child
// from outside and drain its pipe concurrently, even on large result pages.
pub fn timed_output(
    cmd: &mut Command,
    limit: std::time::Duration,
) -> Result<std::process::Output, String> {
    use std::{
        io::Read,
        process::{Output, Stdio},
        thread,
        time::{Duration, Instant},
    };
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut pipe = child.stdout.take().unwrap();
    let reader = thread::spawn(move || {
        let mut buf = Vec::new();
        pipe.read_to_end(&mut buf).map(|_| buf)
    });
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            let stdout = reader
                .join()
                .map_err(|_| "Error de lectura")?
                .map_err(|e| e.to_string())?;
            return Ok(Output {
                status,
                stdout,
                stderr: vec![],
            });
        }
        if start.elapsed() >= limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Tiempo de espera agotado".into());
        }
        thread::sleep(Duration::from_millis(150));
    }
}
#[test]
fn stops_stalled_process() {
    assert!(
        timed_output(
            Command::new("/bin/sleep").arg("3"),
            std::time::Duration::from_millis(80)
        )
        .is_err()
    );
}
