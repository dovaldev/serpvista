use crate::{
    search::{LOGIN, Page, Query, VERIFY, host, result_url},
    store::{self, Result},
};
use serde_json::{Value, json};
use std::io::{Read, Write};

pub const ORIGIN: &str = "chrome-extension://pomodnjhneobjeepingbglmeleeapogd/";
fn receive(mut input: impl Read) -> Result<Value> {
    let mut len = [0u8; 4];
    input
        .read_exact(&mut len)
        .map_err(|_| "Chrome desconectado")?;
    let len = u32::from_ne_bytes(len) as usize;
    if !(1..=512_000).contains(&len) {
        return Err("Tamaño no válido".into());
    }
    let mut bytes = vec![0; len];
    input
        .read_exact(&mut bytes)
        .map_err(|_| "Mensaje incompleto")?;
    serde_json::from_slice(&bytes).map_err(|_| "Mensaje no válido".into())
}
fn send(value: Value) -> Result<()> {
    let mut out = std::io::stdout().lock();
    let data = value.to_string();
    out.write_all(&(data.len() as u32).to_ne_bytes())
        .and_then(|_| out.write_all(data.as_bytes()))
        .and_then(|_| out.flush())
        .map_err(|_| "Chrome desconectado".into())
}
fn parse(value: Value, expected: &str) -> Result<Page> {
    if value["url"] != expected {
        return Err("Chrome devolvió otra consulta".into());
    }
    match value["status"].as_str() {
        Some("login") => return Err(LOGIN.into()),
        Some("verify") => return Err(VERIFY.into()),
        Some("ok") => {}
        _ => return Err("No se pudo leer la página de Chrome".into()),
    }
    let page: Page =
        serde_json::from_value(value["page"].clone()).map_err(|_| "Datos de Chrome no válidos")?;
    if page.hits.is_empty()
        || page.hits.len() > 30
        || page
            .hits
            .iter()
            .any(|h| host(&h.link).is_none() || h.link.len() > 8192 || h.title.len() > 1024)
    {
        return Err("Sin resultados válidos de Chrome".into());
    }
    Ok(page)
}
fn read_message() -> Result<Value> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(receive(std::io::stdin().lock()));
    });
    rx.recv_timeout(std::time::Duration::from_secs(40))
        .map_err(|_| "Tiempo de espera de Chrome agotado")?
}
pub fn search(q: &Query, offset: usize) -> Result<Page> {
    let url = result_url(q, offset);
    send(json!({"type":"search","url":url.as_str(),"mobile":q.mobile}))?;
    parse(read_message()?, url.as_str())
}
pub fn run() -> Result<()> {
    let input = read_message()?;
    let action = input["action"].as_str().ok_or("Missing action")?;
    if !matches!(action, "install" | "tick" | "resume" | "signed-in") {
        return Err("Unknown action".into());
    }
    let root = store::dir();
    let now = chrono::Local::now().timestamp();
    let d = store::load(&root)?;
    if !d.chrome || now - d.chrome_seen > 60 || action != "tick" {
        store::edit(&root, |d| {
            let first = !d.chrome;
            if first {
                d.chrome = true;
                // Never combine rankings from two different browser sessions.
                if let Some(p) = d.progress.as_mut() {
                    *p = store::Progress::new(p.query.clone(), now, p.once);
                }
            }
            d.chrome_seen = now;
            if action == "signed-in" {
                d.chrome_returned = now;
                d.chrome_login_at = 0;
            }
            if d.blocked.is_some()
                && (action == "resume"
                    || (action == "signed-in" || first && action == "install") && d.login_required)
            {
                // Chrome sends resume when the challenge tab returns to the
                // original query and offset. Only release that checkpoint.
                if action == "resume"
                    && !d.login_required
                    && d.progress
                        .as_ref()
                        .is_some_and(|p| Some(&p.query) == d.blocked.as_ref())
                {
                    d.last_recovery = now;
                    d.next_at = now;
                }
                d.resume()
            }
        })?;
    }
    if action == "signed-in" {
        // Only foreground our installed dashboard on a return from the account chooser.
        // Never inherit the Chrome native messaging pipes in another process.
        if let Some(app) = std::env::var_os("HOME")
            .map(|home| std::path::PathBuf::from(home).join("Applications/SerpVista.app"))
            && std::env::current_exe().ok().as_ref() == Some(&app.join("Contents/MacOS/SerpVista"))
        {
            use std::process::{Command, Stdio};
            let _ = Command::new("/usr/bin/open")
                .arg(app)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
    if d.chrome_login_at > 0 && action != "signed-in" {
        store::edit(&root, |d| d.chrome_login_at = 0)?;
        if now - d.chrome_login_at < 150 {
            return send(
                json!({"type":"done","openLogin":true,"login":d.login_required,"blocked":d.blocked.is_some(),"paused":d.paused}),
            );
        }
    }
    // A native port can carry several sequential jobs. Do not start a second
    // browser task while the extension is still reading the preceding page.
    loop {
        let start = std::time::Instant::now();
        let jitter = chrono::Local::now().timestamp_subsec_nanos() as u64 % 1001;
        store::tick_mode(&root, true)?;
        let state = store::load(&root)?;
        let now = chrono::Local::now().timestamp();
        if !state.fast(now)
            || state.paused
            || state.blocked.is_some()
            || state.chrome_login_at > 0
            || state.next_at > now + 6
            || state.current.is_some()
            || (state.progress.is_none() && state.priority.is_none() && state.due(now).is_none())
        {
            break;
        }
        let delay = std::time::Duration::from_millis(5000 + jitter);
        std::thread::sleep(delay.saturating_sub(start.elapsed()));
        let latest = store::load(&root)?;
        if !latest.fast(chrono::Local::now().timestamp()) || latest.chrome_login_at > 0 {
            break;
        }
    }
    let d = store::load(&root)?;
    send(
        json!({"type":"done","login":d.login_required,"blocked":d.blocked.is_some(),"paused":d.paused,"count":d.progress.as_ref().map(|p|p.hits.len())}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid_frame() {
        assert!(receive(&u32::MAX.to_ne_bytes()[..]).is_err());
        assert!(receive(&[2, 0, 0, 0, 123][..]).is_err());
    }
    #[test]
    fn requires_expected_search() {
        let m = json!({"url":"a","status":"ok","page":{"hits":[{"link":"https://example.org/","title":"Test"}],"next":40}});
        assert!(parse(m.clone(), "b").is_err());
        assert_eq!(parse(m, "a").unwrap().next, Some(40));
        assert_eq!(
            parse(json!({"url":"a","status":"login"}), "a").unwrap_err(),
            LOGIN
        );
    }
}
