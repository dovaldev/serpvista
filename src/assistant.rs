use crate::{search::Query, store::Data};
use std::io::Write;
use std::process::{Command, Stdio};

fn helper() -> Result<Command, String> {
    Ok(Command::new(
        std::env::current_exe()
            .map_err(|e| e.to_string())?
            .with_file_name("Assistant"),
    ))
}
pub fn configured() -> bool {
    helper()
        .and_then(|mut cmd| cmd.arg("status").status().map_err(|e| e.to_string()))
        .is_ok_and(|s| s.success())
}
fn context(data: &Data, q: &Query) -> String {
    let rows:Vec<_>=data.tracks.iter().filter(|t|t.query.domain==q.domain).take(100).map(|t|{
        let s=data.scans(&t.query).find(|s|!s.manual);
        serde_json::json!({"query":t.query.term,"market":t.query.market,"mobile":t.query.mobile,"rank":s.and_then(|s|s.rank()),"results_read":s.map(|s|s.hits.len()),"failed":!t.error.is_empty()})
    }).collect();
    serde_json::json!({"seed":q,"tracked":rows}).to_string()
}
pub fn payload(data: &Data, q: &Query, action: &str) -> String {
    if action == "ideas" {
        let terms = data
            .tracks
            .iter()
            .filter(|t| t.query.domain == q.domain)
            .map(|t| t.query.term.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        let terms = terms.into_iter().take(100).collect::<Vec<_>>();
        return serde_json::json!({"seed":q,"exclude":terms}).to_string();
    }
    context(data, q)
}
pub fn run(action: &str, body: String) -> Result<Vec<String>, String> {
    let mut child = helper()?
        .arg(action)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "No se pudo abrir el asistente de macOS")?;
    if let Some(mut input) = child.stdin.take() {
        let _ = input.write_all(body.as_bytes());
    }
    let out = child
        .wait_with_output()
        .map_err(|_| "El asistente no respondió")?;
    match out.status.code() {
        Some(0) if action == "configure" => Ok(vec![]),
        Some(0) => {
            let mut rows = vec![];
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let line = line.trim().trim_start_matches(['-', '•', '*']).trim();
                if line.is_empty()
                    || line.chars().count() > if action == "ideas" { 120 } else { 1200 }
                    || rows.contains(&line.to_string())
                {
                    continue;
                }
                rows.push(line.to_string());
                if rows.len() == 10 {
                    break;
                }
            }
            if rows.is_empty() {
                Err("Sin respuesta utilizable".into())
            } else {
                Ok(rows)
            }
        }
        Some(10) => Err("Operación cancelada".into()),
        Some(11) => Err("Añade tu clave de Command Code en IA".into()),
        Some(12) => Err("No se pudo modificar el Llavero".into()),
        Some(13) => Err("Clave no válida. Comprueba el formato.".into()),
        Some(14) => Err("Clave retirada del Llavero".into()),
        Some(15) => Err("Demasiados datos para esta consulta".into()),
        Some(16) => Err("No se pudo conectar con Command Code".into()),
        Some(17) => Err("Comprueba la clave y el acceso de tu plan a la API".into()),
        Some(18) => Err("Créditos o límite de uso de Command Code".into()),
        _ => Err("Command Code no devolvió una respuesta válida".into()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scope() {
        let mut d = Data::default();
        for domain in ["a.org", "private.org"] {
            let q = Query::new([domain, "topic", "en-US", ""].map(String::from)).unwrap();
            d.tracks.push(crate::store::Track {
                query: q,
                last: 0,
                error: "private diagnostic".into(),
            });
        }
        let s = context(&d, &d.tracks[0].query);
        assert!(s.contains("a.org"));
        assert!(!s.contains("private"));
        let ideas = payload(&d, &d.tracks[0].query, "ideas");
        assert!(!ideas.contains("private") && !ideas.contains("rank"));
        assert!(ideas.contains("exclude"));
    }
}
