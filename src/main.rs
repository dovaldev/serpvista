mod chrome;
use gpui_kit::prelude::FluentBuilder;
mod assistant;
mod competition;
mod search;
mod store;
use gpui_kit::{
    assets::IconName as I,
    component::{
        Theme, ThemeMode,
        input::{Input, InputState},
    },
    *,
};
use search::*;
use store::*;
const BG: u32 = 0x22252a;
const PANEL: u32 = 0x2c3036;
const DIM: u32 = 0xadb5bf;
const MINT: u32 = 0x9fcaba;
const WHITE: u32 = 0xe0e3e7;
const BORDER: u32 = 0x3b4047;
fn row() -> Div {
    div().flex().items_center().gap_3()
}
fn col() -> Div {
    div().flex().flex_col().gap_2()
}
fn muted(s: impl Into<SharedString>) -> Div {
    div()
        .text_color(rgb(DIM))
        .text_size(px(13.))
        .child(s.into())
}
fn card() -> Div {
    col()
        .p_4()
        .rounded_xl()
        .bg(rgb(PANEL))
        .border_1()
        .border_color(rgb(BORDER))
}
fn button(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Stateful<Div> {
    row()
        .id(id)
        .px_3()
        .h(px(32.))
        .rounded_md()
        .cursor_pointer()
        .flex_shrink_0()
        .bg(rgb(if on { MINT } else { 0x393f47 }))
        .text_color(rgb(if on { BG } else { WHITE }))
        .hover(move |d| d.bg(rgb(if on { 0xb4d5c7 } else { 0x464e58 })))
        .child(label.into())
}
fn line() -> Div {
    row()
        .py_2()
        .px_3()
        .border_b_1()
        .border_color(rgb(BORDER))
        .flex_shrink_0()
}
fn cell(s: impl Into<SharedString>, w: f32) -> Div {
    div().w(px(w)).truncate().child(s.into())
}
struct View {
    fields: [Entity<InputState>; 4],
    data: Data,
    tab: usize,
    mobile: bool,
    status: String,
    busy: bool,
    selected: Option<Scan>,
    ideas: Vec<String>,
    filter: usize,
    market: usize,
    site: Option<String>,
    editing: Option<Query>,
    key: bool,
    report: Option<competition::Report>,
    review: Vec<String>,
    source: String,
    seed: Option<Query>,
}
fn duration(seconds: i64) -> String {
    let n = seconds.max(0);
    match n {
        0..=59 => format!("{n} s"),
        60..=3599 => format!("{} min", n / 60),
        3600..=86399 => format!("{} h {} min", n / 3600, n / 60 % 60),
        _ => format!("{} d {} h", n / 86400, n / 3600 % 24),
    }
}
fn age(scan: Option<&Scan>, now: i64) -> String {
    let Some(s) = scan else {
        return "Sin lectura".into();
    };
    let stamp = if s.measured_at > 0 {
        Some(s.measured_at)
    } else {
        chrono::NaiveDateTime::parse_from_str(&s.time, "%d/%m/%Y · %H:%M")
            .ok()
            .and_then(|dt| dt.and_local_timezone(chrono::Local).earliest())
            .map(|dt| dt.timestamp())
    };
    stamp
        .map(|t| format!("hace {}", duration(now - t)))
        .unwrap_or_else(|| s.time.clone())
}
fn remaining(hits: usize, pages: usize, wait: i64, spacing: i64) -> String {
    let left = 100usize.saturating_sub(hits);
    if hits == 0 || pages == 0 || left == 0 {
        return format!("Faltan {left} para 100");
    }
    let more = (left * pages).div_ceil(hits);
    if pages + more > 20 {
        return format!("Faltan {left} para 100");
    }
    if spacing == 5 {
        let seconds = wait.max(0) + (more as i64 - 1) * 6 + 2;
        return format!("Faltan {left} para 100 · ≈ {seconds} s");
    }
    let seconds = wait.max(0) + (more as i64 - 1) * (spacing + 15) + 15;
    format!(
        "Faltan {left} para 100 · ≈ {} min al ritmo actual",
        (seconds + 59) / 60
    )
}
#[::core::prelude::v1::test]
fn live_timing() {
    assert_eq!(duration(-2), "0 s");
    assert_eq!(duration(59), "59 s");
    assert_eq!(duration(60), "1 min");
    assert_eq!(duration(3660), "1 h 1 min");
    assert_eq!(duration(94000), "1 d 2 h");
    assert_eq!(
        remaining(54, 6, 60, SPACING),
        "Faltan 46 para 100 · ≈ 10 min al ritmo actual"
    );
    assert_eq!(remaining(0, 0, 10, SPACING), "Faltan 100 para 100");
    let mut s:Scan=serde_json::from_str(r#"{"query":{"domain":"example.org","term":"test","market":"en-US","mobile":false,"city":""},"hits":[],"time":"20/12/2026 · 12:17","manual":false}"#).unwrap();
    let now = chrono::NaiveDateTime::parse_from_str("2026-12-20 12:20", "%Y-%m-%d %H:%M")
        .unwrap()
        .and_local_timezone(chrono::Local)
        .unwrap()
        .timestamp();
    assert_eq!(age(Some(&s), now), "hace 3 min");
    s.measured_at = now - 9;
    assert_eq!(age(Some(&s), now), "hace 9 s");
}
fn reading(d: &Data, q: &Query) -> Option<Scan> {
    d.progress
        .as_ref()
        .filter(|p| &p.query == q)
        .map(|p| Scan {
            audit: p.audit.clone(),
            query: q.clone(),
            hits: p.hits.clone(),
            manual: false,
            time: "En curso".into(),
            measured_at: 0,
        })
        .or_else(|| d.scans(q).find(|s| !s.manual).cloned())
}
impl View {
    fn reload(&mut self) {
        match load(&dir()) {
            Ok(d) => {
                if let Some(s) = &self.selected
                    && s.time == "En curso"
                {
                    self.selected = reading(&d, &s.query);
                }
                if d.chrome_returned > self.data.chrome_returned
                    && chrono::Local::now().timestamp() - d.chrome_returned < 60
                    && self.status.starts_with("Abriendo el selector")
                {
                    self.status.clear();
                }
                self.data = d
            }
            Err(e) => self.status = e,
        }
    }
    fn change(&mut self, f: impl FnOnce(&mut Data)) {
        if let Err(e) = edit(&dir(), f) {
            self.status = e
        }
        self.reload()
    }
    fn query(&self, cx: &App) -> store::Result<Query> {
        let mut q = Query::new(
            self.fields
                .each_ref()
                .map(|f| f.read(cx).value().to_string()),
        )?;
        q.mobile = self.mobile;
        Ok(q)
    }
    fn fill(&mut self, q: &Query, w: &mut Window, cx: &mut Context<Self>) {
        self.mobile = q.mobile;
        for (field, val) in self
            .fields
            .iter()
            .zip([&q.domain, &q.term, &q.market, &q.city])
        {
            field.update(cx, |v, cx| v.set_value(val.clone(), w, cx));
        }
    }
    fn save(&mut self, q: Query, hits: Vec<Hit>, manual: bool) {
        self.change(|d| {
            d.record(q.clone(), hits, manual);
            if !manual && let Some(t) = d.tracks.iter_mut().find(|t| t.query == q) {
                t.error.clear();
                t.last = chrono::Local::now().timestamp();
            }
        });
        self.selected = self.data.scans(&q).next().cloned();
        self.tab = 1;
    }
    fn compare(&mut self, manual: bool, cx: &mut Context<Self>) -> store::Result<()> {
        if self.busy {
            return Err("Hay otra solicitud en curso".into());
        }
        let q = self.query(cx)?;
        let hits = if manual {
            pasted(
                &cx.read_from_clipboard()
                    .and_then(|i| i.text())
                    .unwrap_or_default(),
            )?
        } else {
            reading(&self.data,&q).ok_or("Falta una lectura de esta consulta. Abre una posición en Resumen o pega las URL.")?.hits
        };
        self.site = Some(q.domain.clone());
        self.report = None;
        self.busy = true;
        self.tab = 6;
        self.status = "Leyendo páginas públicas de una en una…".into();
        cx.spawn(async move |this, cx| {
            let site = q.domain.clone();
            let result = cx
                .background_spawn(async move { competition::build(q, hits, manual) })
                .await;
            let _ = this.update(cx, |v, cx| {
                v.busy = false;
                v.status = match result {
                    Ok(report) if v.site.as_ref() == Some(&site) => {
                        v.report = Some(report);
                        "Informe guardado en este Mac".into()
                    }
                    Ok(_) => "Informe guardado en la carpeta Informes".into(),
                    Err(e) => e,
                };
                cx.notify()
            });
        })
        .detach();
        Ok(())
    }
    fn ai(&mut self, action: &'static str, cx: &mut Context<Self>) -> store::Result<()> {
        if self.busy {
            return Err("Hay otra solicitud en curso".into());
        }
        let seed = if action == "configure" {
            None
        } else {
            let q = self.query(cx)?;
            if self.site.as_ref().is_some_and(|s| s != &q.domain) {
                return Err(
                    "Selecciona el dominio en la barra lateral antes de enviarlo a la IA.".into(),
                );
            }
            Some(q)
        };
        let body = if action == "compare" {
            let report = self.report.as_ref().ok_or("Genera un informe primero")?;
            if seed.as_ref() != Some(&report.query) {
                return Err("Genera el informe para los datos actuales".into());
            }
            if report.rows.len() < 3 {
                return Err("Informe incompleto".into());
            }
            if report
                .rows
                .iter()
                .any(|r| r.starts_with("DeepSeek · Propuestas"))
            {
                return Err("Este informe ya tiene propuestas de IA. Abre un informe nuevo para repetir el análisis.".into());
            }
            serde_json::json!({"report":report.rows}).to_string()
        } else {
            seed.as_ref()
                .map(|q| assistant::payload(&self.data, q, action))
                .unwrap_or_default()
        };
        let original_file = self.report.as_ref().map(|r| r.file.clone());
        self.busy = true;
        self.status = if action == "configure" {
            "Configurando el Llavero…"
        } else {
            "Consultando DeepSeek…"
        }
        .into();
        cx.spawn(async move |this, cx| {
            let (result, key) = cx
                .background_spawn(async move {
                    let result = assistant::run(action, body);
                    (result, assistant::configured())
                })
                .await;
            let _ = this.update(cx, |v, cx| {
                v.busy = false;
                v.key = key;
                v.status.clear();
                if action != "compare"
                    && let Some(q) = &seed
                {
                    if v.site.as_ref().is_some_and(|s| s != &q.domain) {
                        cx.notify();
                        return;
                    }
                }
                match result {
                    Ok(_) if action == "configure" => {
                        v.status =
                            "Clave guardada en el Llavero. Aún no se ha probado con el proveedor."
                                .into()
                    }
                    Ok(rows) if action == "ideas" => {
                        v.ideas = rows;
                        v.source = "DeepSeek".into();
                        v.seed = seed;
                        v.tab = 3
                    }
                    Ok(rows) if action == "compare" => {
                        if let Some(report) = v.report.as_mut().filter(|r| {
                            Some(&r.file) == original_file.as_ref() && r.rows.len() >= 2
                        }) {
                            let mut items = vec!["DeepSeek · Propuestas para revisar".to_string()];
                            items.extend(rows);
                            report.rows.splice(2..2, items);
                            if std::fs::write(&report.file, report.rows.join("\n\n")).is_err() {
                                v.status = "No se pudo actualizar el archivo".into()
                            }
                            v.tab = 6;
                        } else if let Some(file) = original_file {
                            use std::io::Write;
                            v.status = match std::fs::OpenOptions::new()
                                .append(true)
                                .open(file)
                                .and_then(|mut f| {
                                    writeln!(
                                        f,
                                        "\n\nDeepSeek · Propuestas para revisar\n\n{}",
                                        rows.join("\n\n")
                                    )
                                }) {
                                Ok(()) => "Propuestas guardadas en el informe original.".into(),
                                Err(_) => "No se pudo actualizar el informe original.".into(),
                            }
                        }
                    }
                    Ok(rows) => {
                        v.review = rows;
                        v.tab = 5;
                    }
                    Err(e) => v.status = e,
                };
                cx.notify()
            });
        })
        .detach();
        Ok(())
    }
    fn act(&mut self, id: usize, cx: &mut Context<Self>) -> store::Result<()> {
        if id == 6 {
            let host = self.fields[0].read(cx).value().to_string();
            let domain = Query::new([host, "domain".into(), "en-US".into(), "".into()])?.domain;
            edit(&dir(), |d| {
                if !d.domains.contains(&domain) {
                    d.domains.push(domain.clone())
                }
            })?;
            self.reload();
            self.site = Some(domain);
            self.editing = None;
            self.tab = 4;
            self.status = "Dominio listo. Añade tu primera palabra clave.".into();
            return Ok(());
        }
        let q = self.query(cx)?;
        match id {
            0 => {
                if let Some(old) = self.editing.clone() {
                    edit(&dir(), |d| d.replace_track(&old, q.clone()))??;
                    self.editing = None;
                    self.site = Some(q.domain.clone());
                    self.reload();
                    self.status = "Cambios guardados. Se conserva el historial original.".into();
                    return Ok(());
                }
                if self.data.tracks.iter().any(|t| t.query == q) {
                    return Err("Ya estás siguiendo esta consulta".into());
                }
                self.site = Some(q.domain.clone());
                self.change(|d| {
                    d.tracks.push(Track {
                        query: q,
                        last: 0,
                        error: String::new(),
                    })
                });
                self.tab = 0;

                self.filter = 0;
                self.market = 0;
            }
            5 => {
                let lang = q.market.split('-').next().unwrap_or("en");
                self.site = Some(q.domain.clone());
                let mut added = 0;
                self.change(|d| {
                    for cc in ["US", "CA"] {
                        for mobile in [false, true] {
                            let mut copy = q.clone();
                            copy.market = format!("{lang}-{cc}");
                            copy.mobile = mobile;
                            if !d.tracks.iter().any(|t| t.query == copy) {
                                d.tracks.push(Track {
                                    query: copy,
                                    last: 0,
                                    error: String::new(),
                                });
                                added += 1;
                            }
                        }
                    }
                });
                self.status =
                    format!("{added} nuevos seguimientos · EE. UU. y Canadá en escritorio y móvil");
                self.tab = 4;
            }
            1 => {
                show(&q, true)?;
                self.status =
                    "Abriendo el selector de cuentas de Chrome. Puede tardar hasta 30 s.".into();
            }
            2 => {
                let s = cx
                    .read_from_clipboard()
                    .and_then(|i| i.text())
                    .unwrap_or_default();
                self.save(q, pasted(&s)?, true);
            }
            3 => {
                if self.data.paused {
                    return Err("Monitor en pausa. Reanuda antes de consultar.".into());
                }
                if self.data.progress.as_ref().is_some_and(|p| p.query == q) {
                    return Err("Búsqueda en curso. El avance aparece arriba.".into());
                }
                if self.data.priority.is_some() {
                    return Err("Ya hay una consulta prioritaria pendiente.".into());
                }
                edit(&dir(), |d| {
                    d.priority = Some(q);
                })?;
                self.reload();
                self.status =
                    "Consulta prioritaria en cola. Se respetará el intervalo entre páginas.".into();
            }
            _ => {
                if self.busy {
                    return Err("Ya hay una consulta en curso".into());
                }
                self.busy = true;
                self.site = Some(q.domain.clone());
                self.ideas.clear();
                self.editing = None;
                self.seed = None;
                self.status = "Consultando sugerencias…".into();
                cx.spawn(async move |this, cx| {
                    let lookup = q.clone();
                    let result = cx.background_spawn(async move { suggest(&lookup) }).await;
                    let _ = this.update(cx, |v, cx| {
                        v.busy = false;
                        v.status.clear();
                        match result {
                            Ok(ideas) => {
                                if v.site.as_ref().is_some_and(|s| s != &q.domain) {
                                    cx.notify();
                                    return;
                                }
                                v.source = "Google".into();
                                v.seed = Some(q);
                                v.ideas = ideas;
                                v.tab = 3;
                            }
                            Err(e) => v.status = e,
                        };
                        cx.notify()
                    });
                })
                .detach();
            }
        }
        Ok(())
    }
}
impl Render for View {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let d = &self.data;
        let now = chrono::Local::now().timestamp();
        let active = if d.chrome {
            now - d.chrome_seen < 150
        } else {
            now - d.heartbeat < 660
        };
        let current = d.scanning(now);
        let mut sites: Vec<String> = vec![];
        for t in &d.tracks {
            if !sites.contains(&t.query.domain) {
                sites.push(t.query.domain.clone())
            }
        }
        for name in &d.domains {
            if !sites.contains(name) {
                sites.push(name.clone())
            }
        }
        let mut domains = col()
            .gap_1()
            .min_h_0()
            .flex_1()
            .id("domains")
            .overflow_y_scroll();
        for (i, site) in std::iter::once(None)
            .chain(sites.iter().cloned().map(Some))
            .enumerate()
        {
            let selected = self.site == site;
            let label = site.clone().unwrap_or_else(|| "Todos los dominios".into());
            let total = d
                .tracks
                .iter()
                .filter(|t| site.as_ref().is_none_or(|name| name == &t.query.domain))
                .map(|t| (&t.query.domain, &t.query.term))
                .collect::<std::collections::BTreeSet<_>>()
                .len();
            let accent = if selected { MINT } else { 0x737e8b };
            domains = domains.child(
                row()
                    .gap_2()
                    .px_2()
                    .h(px(32.))
                    .flex_shrink_0()
                    .id(("domain", i))
                    .cursor_pointer()
                    .rounded_md()
                    .bg(rgb(if selected { 0x373e46 } else { 0x292c31 }))
                    .hover(|s| s.bg(rgb(BORDER)))
                    .child(div().size(px(6.)).rounded_full().bg(rgb(accent)))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .text_size(px(13.))
                            .text_color(rgb(if selected { WHITE } else { DIM }))
                            .child(label),
                    )
                    .child(muted(total.to_string()))
                    .on_click(cx.listener(move |v, _, w, cx| {
                        v.site = site.clone();
                        v.filter = 0;
                        v.market = 0;
                        v.status.clear();
                        v.ideas.clear();
                        v.report = None;
                        v.review.clear();
                        v.editing = None;
                        v.seed = None;
                        v.selected = None;
                        if let Some(t) = v
                            .data
                            .tracks
                            .iter()
                            .find(|t| Some(&t.query.domain) == v.site.as_ref())
                        {
                            v.fill(&t.query.clone(), w, cx);
                        } else if let Some(name) = v.site.clone() {
                            v.fields[0].update(cx, |f, cx| f.set_value(name, w, cx));
                            v.fields[1].update(cx, |f, cx| f.set_value("", w, cx));
                        }
                        if v.tab == 1 {
                            v.tab = 4;
                        }
                        cx.notify()
                    })),
            );
        }

        let names = [
            "Seguimiento",
            "Resultados",
            "Historial",
            "Ideas de palabras",
            "Resumen",
            "IA · DeepSeek",
            "Competencia",
        ];
        let mut side = col()
            .w(px(232.))
            .flex_shrink_0()
            .h_full()
            .bg(rgb(0x292c31))
            .p_4()
            .child(
                row()
                    .my_2()
                    .text_size(px(23.))
                    .font_weight(FontWeight::BOLD)
                    .child(
                        img(std::env::current_exe()
                            .unwrap()
                            .with_file_name("../Resources/Logo.png"))
                        .size(px(40.)),
                    )
                    .child("SerpVista"),
            );
        for (i, icon) in [
            (4, I::ChartColumnIncreasing),
            (0, I::MonitorSmartphone),
            (1, I::ScanSearch),
            (2, I::Clock),
            (3, I::Lightbulb),
            (6, I::ChartColumnIncreasing),
            (5, I::Sparkles),
        ] {
            side = side.child(
                row()
                    .id(("nav", i))
                    .px_3()
                    .h(px(34.))
                    .rounded_lg()
                    .cursor_pointer()
                    .bg(rgb(if self.tab == i { 0x354540 } else { 0x292c31 }))
                    .text_color(rgb(if self.tab == i { MINT } else { DIM }))
                    .hover(|s| s.bg(rgb(BORDER)))
                    .child(icon)
                    .child(names[i])
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.tab = i;
                        if i == 1
                            && v.selected.is_none()
                            && let Ok(q) = v.query(cx)
                        {
                            v.selected = reading(&v.data, &q)
                        }
                        v.editing = None;
                        v.reload();
                        cx.notify()
                    })),
            );
        }
        side = side
            .child(row().justify_between().mt_1().child(muted(format!("DOMINIOS · {}",sites.len()))).child(button("newdomain","+ Añadir",false).on_click(cx.listener(|v,_,w,cx|{
 v.tab=0;v.site=None;v.editing=None;v.status="Introduce un dominio y pulsa Guardar dominio. Puedes añadir palabras después.".into();v.ideas.clear();v.report=None;v.review.clear();
 for (i,val) in ["","","en-US",""].into_iter().enumerate(){v.fields[i].update(cx,|f,cx|f.set_value(val,w,cx));}cx.notify()
 }))))
            .child(domains)
            .child(div().h(px(1.)).bg(rgb(BORDER)))
            .child(
                row()
                    .text_color(rgb(if d.paused || !active { 0xd8b591 } else { MINT }))
                    .child(I::Activity)
                    .child(if d.paused {
                        "En pausa"
                    } else if active {
                        if d.chrome{"Chrome conectado"}else{"Monitor activo"}
                    } else {
                        "Sin señal"
                    }),
            )
            .child(
                button("chrome-settings",if d.chrome && active{"Chrome conectado"}else{"Conectar Chrome"},false).on_click(cx.listener(|v,_,_,cx|{
                    let folder=dir().join("Chrome");
                    if folder.is_dir(){
                        if let Ok(url)=url::Url::from_directory_path(folder){cx.open_url(url.as_str())}
                        v.status="En chrome://extensions activa el modo desarrollador y carga la carpeta Chrome sin empaquetar.".into();
                    }else{v.status="Instala SerpVista para configurar Chrome.".into()}
                    cx.notify()
                })),
            )
            .when(d.chrome,|sidebar| sidebar.child(button("fast-mode",if d.fast(now){
               if d.verification_level>0{format!("Adaptado · {} s · Parar",d.spacing(now))}else{format!("Ultra · {} min · Parar",(d.fast_until-now+59)/60)}
            }else{"Ultrarrápido · 1 h".into()},d.fast(now)).on_click(cx.listener(|v,_,_,cx|{
                let now=chrono::Local::now().timestamp();
                v.change(|d|d.set_fast(now,!d.fast(now)));
                v.status.clear();cx.notify()
            }))))
            .child(
                button("freq", format!("Cada {} min  ↻", d.minutes()), false).on_click(
                    cx.listener(|v, _, _, cx| {
                        v.change(|d| {
                            d.interval = match d.minutes() {
                                60 => 120,
                                120 => 360,
                                360 => 15,
                                15 => 30,
                                _ => 60,
                            }
                        });
                        cx.notify()
                    }),
                ),
            )
            .child(
                button(
                    "pause",
                    if d.paused { "Reanudar" } else { "Pausar" },
                    d.paused,
                )
                .on_click(cx.listener(|v, _, _, cx| {
                    v.change(|d| {
                        if d.paused {
                            d.resume()
                        } else {
                            d.paused = true
                        }
                    });
                    v.status.clear();
                    cx.notify()
                })),
            );
        let mut form = row();
        for (i, (name, width)) in [
            ("Dominio", 183.),
            ("Palabra clave", 0.),
            ("Idioma-país", 102.),
            ("Ciudad opcional", 148.),
        ]
        .into_iter()
        .enumerate()
        {
            let c = col().child(muted(name)).child(Input::new(&self.fields[i]));
            form = form.child(if width == 0. {
                c.flex_1()
            } else {
                c.w(px(width))
            });
        }
        let mut controls = row().gap_2().child(
            button(
                "device",
                if self.mobile {
                    "Móvil ↔"
                } else {
                    "Escritorio ↔"
                },
                false,
            )
            .on_click(cx.listener(|v, _, _, cx| {
                v.mobile = !v.mobile;
                cx.notify()
            })),
        );
        for (id, label) in [
            if self.editing.is_some() {
                "Guardar cambios"
            } else {
                "+ Seguir"
            },
            "Sesión externa ↗",
            "Pegar URLs",
            "Priorizar",
            "Ideas",
        ]
        .into_iter()
        .enumerate()
        {
            controls = controls.child(button(("action", id), label, id == 0).on_click(
                cx.listener(move |v, _, _, cx| {
                    v.status.clear();
                    if let Err(e) = v.act(id, cx) {
                        v.status = e
                    }
                    cx.notify()
                }),
            ));
        }
        if self.tab == 0 && self.editing.is_none() {
            controls = controls.child(button("four", "+ US y CA × 2", true).on_click(cx.listener(
                |v, _, _, cx| {
                    v.status.clear();
                    if let Err(e) = v.act(5, cx) {
                        v.status = e
                    };
                    cx.notify()
                },
            )));
        }
        let mut header = row().child(
            div()
                .text_size(px(24.))
                .font_weight(FontWeight::BOLD)
                .flex_1()
                .truncate()
                .child(if self.tab == 4 {
                    self.site
                        .clone()
                        .unwrap_or_else(|| "Todos los dominios".into())
                } else {
                    names[self.tab].to_owned()
                }),
        );
        if self.tab == 0 {
            if self.editing.is_some() {
                header = header.child(button("cancel", "Cancelar edición", false).on_click(
                    cx.listener(|v, _, w, cx| {
                        if let Some(q) = v.editing.take() {
                            v.fill(&q, w, cx)
                        }
                        v.status.clear();
                        cx.notify()
                    }),
                ));
            } else {
                header = header.child(button("domain-save", "Guardar dominio", true).on_click(
                    cx.listener(|v, _, _, cx| {
                        if let Err(e) = v.act(6, cx) {
                            v.status = e
                        }
                        cx.notify()
                    }),
                ));
            }
        }
        if self.tab == 4 {
            header = header.child(button("add", "+ Palabra clave", true).on_click(cx.listener(
                |v, _, w, cx| {
                    v.tab = 0;
                    v.editing = None;
                    v.fields[1].update(cx, |f, cx| f.set_value("", w, cx));
                    cx.notify()
                },
            )));
        }
        if self.tab == 1 && self.selected.is_some() {
            header = header.child(button("query-config", "Editar consulta", false).on_click(
                cx.listener(|v, _, w, cx| {
                    if let Some(s) = v.selected.clone() {
                        v.fill(&s.query, w, cx);
                    }
                    v.tab = 0;
                    cx.notify()
                }),
            ));
        }
        if self.tab == 6 {
            header = header.child(
                button(
                    "auto",
                    if d.audits_off {
                        "Activar análisis"
                    } else {
                        "Pausar análisis"
                    },
                    false,
                )
                .on_click(cx.listener(|v, _, _, cx| {
                    v.change(|d| d.audits_off = !d.audits_off);
                    cx.notify()
                })),
            );
            header = header.child(
                button("reports", "Mis informes", false).on_click(cx.listener(|v, _, _, cx| {
                    let folder = dir().join("Informes");
                    if folder.is_dir() {
                        if let Ok(url) = url::Url::from_directory_path(folder) {
                            cx.open_url(url.as_str())
                        }
                    } else {
                        v.status = "Genera tu primer informe para abrir la carpeta.".into();
                        cx.notify()
                    }
                })),
            );
        }
        header = header.child(
            button("export", "Exportar CSV", false).on_click(cx.listener(|v, _, _, cx| {
                let mut data = v.data.clone();
                data.history.retain(|s| {
                    v.site
                        .as_ref()
                        .is_none_or(|domain| domain == &s.query.domain)
                });
                match export(&data) {
                    Ok(p) => cx.reveal_path(&p),
                    Err(e) => v.status = e,
                }
                cx.notify()
            })),
        );
        let mut content = col().flex_1().min_w_0().p_5().gap_3().child(header);
        if self.tab == 6 {
            let mut actions = row().child(
                button(
                    "switch",
                    if self.mobile {
                        "Móvil ↔"
                    } else {
                        "Escritorio ↔"
                    },
                    false,
                )
                .on_click(cx.listener(|v, _, _, cx| {
                    v.mobile = !v.mobile;
                    cx.notify()
                })),
            );
            for (i, label) in [
                "Analizar resultados",
                "Analizar URL copiadas",
                "Priorizar con IA",
            ]
            .into_iter()
            .enumerate()
            {
                actions = actions.child(button(("comp", i), label, i == 0).on_click(cx.listener(
                    move |v, _, _, cx| {
                        if i == 2 && !v.key {
                            v.tab = 5;
                            v.status = "Añade tu clave y vuelve a Competencia.".into()
                        } else if let Err(e) = if i == 2 {
                            v.ai("compare", cx)
                        } else {
                            v.compare(i == 1, cx)
                        } {
                            v.status = e
                        }
                        cx.notify()
                    },
                )));
            }
            if let Some(r) = &self.report {
                let path = r.file.clone();
                actions = actions.child(
                    button("file", "Ver TXT", false)
                        .on_click(move |_, _, cx| cx.reveal_path(&path)),
                )
            }
            content=content.child(card().child(form).child(actions)
            .child(muted("Hasta 5 rivales · Una URL HTTPS por línea, incluida tu página · La IA recibe el informe con URL y puede consumir créditos.")));
        } else if self.tab == 5 || self.tab == 3 {
            let mut actions = row();
            if self.tab == 3 {
                actions = actions.child(button("discover", "Buscar en Google", true).on_click(
                    cx.listener(|v, _, _, cx| {
                        if let Err(e) = v.act(4, cx) {
                            v.status = e
                        }
                        cx.notify()
                    }),
                ));
            }
            for (i, action, label) in [
                (
                    0,
                    "configure",
                    if self.key {
                        "Gestionar clave"
                    } else {
                        "Añadir clave"
                    },
                ),
                (1, "ideas", "Ideas con IA"),
                (2, "review", "Analizar posiciones"),
            ] {
                if self.tab == 3 && i != 1 {
                    continue;
                }
                actions = actions.child(
                    button(
                        ("ai", i as usize),
                        label,
                        self.tab == 5 && (i == 0 && !self.key || i == 1 && self.key),
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if i != 0 && !v.key {
                            v.tab = 5;
                            v.status = "Configura tu clave antes de usar DeepSeek.".into();
                        } else if let Err(e) = v.ai(action, cx) {
                            v.status = e
                        }
                        cx.notify()
                    })),
                );
            }
            content = content.child(card().child(form).child(actions));
        } else if self.tab != 4 && self.tab != 2 && !(self.tab == 1 && self.selected.is_some()) {
            content=content.child(card().gap_2().child(form).child(controls).child(muted("País solicitado a Google · IP local · Ciudad añadida a la consulta · Móvil simulado")));
        }
        let pending = d.pending(now);
        let errors = d.tracks.iter().filter(|t| !t.error.is_empty()).count();
        let total = d.tracks.len();
        let done = d
            .tracks
            .iter()
            .filter(|t| {
                t.error.is_empty()
                    && current != Some(&t.query)
                    && t.last > 0
                    && now - t.last < i64::from(d.minutes()) * 60
                    && d.scans(&t.query).any(|s| !s.manual)
            })
            .count();

        let progress = d.progress.as_ref();
        let ratio = progress.map_or(done as f32 / total.max(1) as f32, |p| {
            p.hits.len().min(100) as f32 / 100.
        });
        let mut queue: Vec<_> = d
            .tracks
            .iter()
            .filter(|t| {
                (t.last == 0 || now - t.last >= i64::from(d.minutes()) * 60)
                    && !progress.is_some_and(|p| p.query == t.query)
                    && d.priority.as_ref() != Some(&t.query)
            })
            .collect();
        queue.sort_by_key(|t| t.last);
        let schedule = |t: &Track| -> (String, String) {
            let q = &t.query;
            if let Some(p) = progress.filter(|p| &p.query == q) {
                let status = if d.paused {
                    "En pausa"
                } else if !active {
                    "Sin señal"
                } else {
                    "En curso"
                };
                return (
                    status.into(),
                    format!(
                        "{} leídos · faltan {} para 100",
                        p.hits.len(),
                        100usize.saturating_sub(p.hits.len())
                    ),
                );
            }
            let priority = d.priority.as_ref() == Some(q);
            let slot = if priority {
                Some(0)
            } else {
                queue
                    .iter()
                    .position(|t| &t.query == q)
                    .map(|i| i + usize::from(d.priority.is_some()))
            };
            let Some(i) = slot else {
                let delay = t.last + i64::from(d.minutes()) * 60 - now;
                return (
                    String::new(),
                    format!("Vuelve a la cola en {}", duration(delay)),
                );
            };
            let label = if priority {
                "Prioridad".into()
            } else {
                format!("Cola · {}", i + 1)
            };
            let eta = if d.paused {
                "En pausa".into()
            } else if !active {
                "Sin señal".into()
            } else {
                // At least one request per preceding query and one more for an unfinished page sequence.
                let ahead = i as i64 + i64::from(progress.is_some() && current.is_none());
                let seconds = (d.next_at - now).max(0) + ahead * d.spacing(now);
                if seconds == 0 {
                    "Próximo turno".into()
                } else {
                    format!("Espera mínima de {}", duration(seconds))
                }
            };
            (label, eta)
        };
        let when = chrono::DateTime::from_timestamp(d.next_at.max(now), 0)
            .map(|t| {
                t.with_timezone(&chrono::Local)
                    .format("%H:%M:%S")
                    .to_string()
            })
            .unwrap_or_default();
        let (caption, detail) = if let Some(q) = current {
            (
                format!(
                    "Página {} · {} s",
                    progress.map_or(1, |p| p.pages + 1),
                    now - d.started
                ),
                format!(
                    "{}  /  {}  /  {} · {}",
                    q.domain,
                    q.term,
                    q.place(),
                    q.device()
                ),
            )
        } else if d.paused {
            (
                "En pausa".into(),
                if d.login_required {
                    format!(
                        "Google pide iniciar sesión · {} resultados guardados",
                        progress.map_or(0, |p| p.hits.len())
                    )
                } else if d.chrome && d.blocked.is_some() {
                    format!(
                        "Resuelve la verificación en Chrome · Continuará automáticamente en la página {}",
                        progress.map_or(1, |p| p.pages + 1)
                    )
                } else {
                    "Reanuda el monitor para continuar".into()
                },
            )
        } else if !active {
            (
                "Sin señal".into(),
                if d.chrome {
                    "Abre Chrome con la extensión de SerpVista activa".into()
                } else {
                    "El agente de macOS no está respondiendo".into()
                },
            )
        } else if let Some(p) = progress {
            (
                format!(
                    "{} {} · {} / 100",
                    if p.retries > 0 {
                        "Reintento pág."
                    } else {
                        "Página"
                    },
                    p.pages + 1,
                    p.hits.len()
                ),
                format!(
                    "{} · {} · {} · {}",
                    p.query.domain,
                    p.query.term,
                    p.query.market,
                    p.query.device()
                ),
            )
        } else if pending > 0 || d.priority.is_some() {
            (
                "En espera".into(),
                format!(
                    "{} pendientes · {} · {}",
                    pending,
                    if d.next_at > now {
                        format!("Desde {when}")
                    } else {
                        "Próximo ciclo ≤ 30 s".into()
                    },
                    if d.spacing(now) == 5 {
                        "Ultrarrápido · 5–6 s".into()
                    } else {
                        format!("Intervalo mínimo · {} s", d.spacing(now))
                    }
                ),
            )
        } else {
            ("Al día".into(), "Sin búsquedas pendientes".into())
        };
        let mut state =
            row()
                .gap_2()
                .text_color(rgb(if d.paused || !active { 0xd8b591 } else { MINT }));
        if current.is_some() || self.busy {
            state = state.child(row().gap_1().children((0..3).map(|i| {
                div().size(px(6.)).rounded_full().bg(rgb(if i == now % 3 {
                    MINT
                } else {
                    0x405852
                }))
            })))
        } else {
            state = state.child(I::Activity)
        }
        content = content.child(
            col()
                .gap_2()
                .child(
                    row()
                        .child(state.child(caption))
                        .child(muted(detail).flex_1().truncate())
                        .child(muted(format!(
                            "{pending} pendientes de {total} · {errors} errores"
                        ))),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(3.))
                        .rounded_full()
                        .bg(rgb(BORDER))
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .bg(rgb(0x77998e))
                                .w(relative(ratio)),
                        ),
                ),
        );
        if let Some(p) = progress {
            let q = p.query.clone();
            let wait = (d.next_at - now).max(0);
            let next = if current.is_some() {
                "Leyendo página".into()
            } else if wait > 0 {
                if d.verification_level > 0 && p.retries == 0 {
                    format!("Ritmo adaptado · próxima en ≥ {wait} s")
                } else if wait > 90 {
                    "Espera tras incidencia".to_string() + &format!(" · {wait} s")
                } else if d.fast(now) {
                    format!("Ultra · próxima en ≈ {wait} s")
                } else {
                    format!("Espera entre páginas · {wait} s")
                }
            } else {
                "Próximo turno".into()
            };
            let timing = if active && !d.paused {
                format!(
                    "{} · {} transcurridos · {}",
                    next,
                    duration(now - p.since),
                    remaining(
                        p.hits.len(),
                        p.pages,
                        if current.is_some() { 0 } else { wait },
                        d.spacing(now)
                    )
                )
            } else {
                format!("{} · {} · {} · {}", q.domain, q.term, q.place(), q.device())
            };
            content = content.child(
                row().child(muted(timing).flex_1().truncate()).child(
                    button(
                        "live-results",
                        format!("Ver lectura · {}/100", p.hits.len()),
                        false,
                    )
                    .on_click(cx.listener(move |v, _, w, cx| {
                        v.fill(&q, w, cx);
                        v.selected = reading(&v.data, &q);
                        v.tab = 1;
                        v.status.clear();
                        cx.notify()
                    })),
                ),
            );
        }
        if d.chrome && (0..60).contains(&(now - d.chrome_returned)) && !d.paused {
            content=content.child(muted("Chrome ha devuelto el control a SerpVista. El monitor usará ese perfil en la próxima búsqueda."));
        }
        if !self.status.is_empty() {
            content = content.child(div().text_color(rgb(0xdfbc98)).child(self.status.clone()));
        }
        if let Some(q) = d.blocked.clone().or_else(|| {
            d.tracks
                .iter()
                .find(|t| t.error == VERIFY)
                .map(|t| t.query.clone())
        }) {
            let mut actions = row().gap_2();
            for login in [true, false] {
                if login && !d.login_required {
                    continue;
                }
                let target = q.clone();
                let label = if login && (!d.chrome || !active) {
                    "Conectar Chrome"
                } else if login {
                    "Iniciar sesión en Google ↗"
                } else if d.login_required {
                    "Ver búsqueda ↗"
                } else {
                    "Abrir verificación ↗"
                };
                actions = actions.child(
                    button(
                        ("external", usize::from(login)),
                        label,
                        login == d.login_required,
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if login && (!v.data.chrome || !active) {
                            if let Ok(url)=url::Url::from_directory_path(dir().join("Chrome")){cx.open_url(url.as_str())}
                            v.status="En chrome://extensions carga esta carpeta sin empaquetar o activa SerpVista.".into();
                            cx.notify();return
                        }
                        v.status=match show(&target,login){
                            Err(e)=>e,
                            Ok(()) if login=>"Abriendo el selector de cuentas de Chrome. Puede tardar hasta 30 s.".into(),
                            Ok(())=>String::new()
                        };
                        cx.notify()
                    })),
                );
            }
            content=content.child(col().gap_1().child(actions.child(muted(format!("{} · {} · {}",q.domain,q.place(),q.device())).truncate())).child(muted(if d.chrome && active{"Si ya has iniciado sesión, pulsa Reanudar para probar la búsqueda en ese perfil."}else{"Pulsa Conectar Chrome para usar tu sesión. WebKit y Chrome tienen sesiones distintas."})));
        }
        let mut list = col()
            .gap_0()
            .min_h_0()
            .flex_1()
            .id(("body", self.tab))
            .overflow_y_scroll();
        match self.tab {
            0 => {
                let mut filters = row().gap_2();
                for (i, l) in ["Todos", "EE. UU.", "Canadá", "Ambos", "Escritorio", "Móvil"]
                    .into_iter()
                    .enumerate()
                {
                    if i == 3 {
                        filters = filters.child(div().flex_1());
                    }
                    filters = filters.child(
                        button(
                            ("filter", i),
                            l,
                            if i < 3 {
                                self.market == i
                            } else {
                                self.filter == i - 3
                            },
                        )
                        .on_click(cx.listener(move |v, _, _, cx| {
                            if i < 3 {
                                v.market = i
                            } else {
                                v.filter = i - 3
                            }
                            cx.notify()
                        })),
                    );
                }
                content = content.child(filters);
                let mut count = 0;
                let mut measured = 0;
                let mut top = 0;
                for (i, t) in d.tracks.iter().enumerate() {
                    let q = &t.query;
                    if self.site.as_ref().is_some_and(|s| s != &q.domain)
                        || self.filter != 0 && (self.filter == 2) != q.mobile
                        || !q.market.ends_with(["", "-US", "-CA"][self.market])
                    {
                        continue;
                    }
                    count += 1;
                    let mut scans = d.scans(q).filter(|s| !s.manual);
                    let latest = scans.next();
                    let prior = scans
                        .next()
                        .filter(|old| latest.is_some_and(|s| s.comparable(old)));
                    if latest.is_some() {
                        measured += 1
                    }
                    if latest.and_then(Scan::rank).is_some_and(|n| n <= 10) {
                        top += 1
                    }
                    let position = if let Some(p) = progress.filter(|p| &p.query == q) {
                        format!("{}/100", p.hits.len())
                    } else if !t.error.is_empty() {
                        "Revisar".into()
                    } else {
                        latest.map(Scan::label).unwrap_or_else(|| "En cola".into())
                    };
                    let previous = prior.map(Scan::label).unwrap_or_else(|| "—".into());
                    let query = q.clone();
                    let remove = q.clone();
                    let to_edit = q.clone();
                    let (turn, eta) = schedule(t);
                    list = list.child(
                        line()
                            .child(
                                col()
                                    .gap_0()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().truncate().child(q.term.clone()))
                                    .child(muted(format!("{} · {}",q.domain,age(latest,now))).truncate())
                                    .child(muted(eta).text_size(px(12.)).truncate()),
                            )
                            .child(cell(q.place(), 98.))
                            .child(cell(q.device(), 80.))
                            .child(cell(position, 78.).text_color(rgb(if t.error.is_empty() {
                                MINT
                            } else {
                                0xdfbc98
                            })))
                            .child(col().gap_0().child(cell(previous, 77.)).child(muted(turn).text_size(px(11.))))
                            .child(button(("view", i), "Ver", false).on_click(cx.listener(
                                move |v, _, w, cx| {
                                    v.fill(&query, w, cx);
                                    v.selected = reading(&v.data,&query);
                                    v.status = v
                                        .data
                                        .tracks
                                        .iter()
                                        .find(|t| t.query == query)
                                        .map(|t| t.error.clone())
                                        .unwrap_or_default();
                                    v.tab = 1;
                                    cx.notify()
                                },
                            )))
                            .child(button(("edit",i),"Editar",false).on_click(cx.listener(move|v,_,w,cx|{v.fill(&to_edit,w,cx);v.editing=Some(to_edit.clone());v.status="Editando este mercado y dispositivo. El historial anterior se conserva.".into();cx.notify()})))
                            .child(button(("remove", i), "Quitar", false).on_click(cx.listener(
                                move |v, _, _, cx| {
                                    v.change(|d| d.tracks.retain(|t| t.query != remove));
                                    v.status =
                                        "Seguimiento retirado. Se conserva el historial.".into();
                                    cx.notify()
                                },
                            ))),
                    );
                }
                content = content
                    .child(
                        row()
                            .child(
                                card()
                                    .flex_1()
                                    .child(muted("Seguimientos"))
                                    .child(count.to_string()),
                            )
                            .child(
                                card()
                                    .flex_1()
                                    .child(muted("Con medición"))
                                    .child(measured.to_string()),
                            )
                            .child(
                                card()
                                    .flex_1()
                                    .child(muted("En el top 10"))
                                    .child(top.to_string()),
                            ),
                    )
                    .child(
                        line()
                            .text_color(rgb(DIM))
                            .child(div().flex_1().child("Consulta / Dominio"))
                            .child(cell("Mercado", 98.))
                            .child(cell("Equipo", 80.))
                            .child(cell("Actual", 78.))
                            .child(cell("Antes", 77.))
                            .child(div().w(px(216.))),
                    );
                if count == 0 {
                    list = list.child(muted(
                        "Sin seguimientos en esta vista. Completa los campos y pulsa + Seguir.",
                    ));
                }
            }
            4 => {
                let tracks: Vec<_> = d
                    .tracks
                    .iter()
                    .filter(|t| self.site.as_ref().is_none_or(|s| s == &t.query.domain))
                    .collect();
                let other_count = tracks
                    .iter()
                    .filter(|t| {
                        !t.query.market.ends_with("-US") && !t.query.market.ends_with("-CA")
                    })
                    .count();
                if other_count > 0 {
                    content = content.child(muted(format!(
                        "Otros mercados · {other_count} seguimientos disponibles en Seguimiento"
                    )))
                }
                let tracks = tracks
                    .into_iter()
                    .filter(|t| t.query.market.ends_with("-US") || t.query.market.ends_with("-CA"))
                    .collect::<Vec<_>>();
                let mut groups = Vec::new();
                let mut best = None;
                let mut complete = 0;
                let mut measured = 0;
                let mut top = 0;
                for t in &tracks {
                    let q = &t.query;
                    let key = (
                        &q.domain,
                        &q.term,
                        &q.city,
                        q.market.split('-').next().unwrap_or(""),
                        if q.market.ends_with("-US") || q.market.ends_with("-CA") {
                            ""
                        } else {
                            q.market.as_str()
                        },
                    );
                    if !groups.contains(&key) {
                        groups.push(key)
                    }
                    if let Some(s) = d.scans(q).find(|s| !s.manual) {
                        measured += 1;
                        if s.rank().is_some() || s.hits.len() >= 100 {
                            complete += 1
                        }
                        if let Some(rank) = s.rank() {
                            if rank <= 10 {
                                top += 1
                            }
                            best = Some(best.map_or(rank, |n: usize| n.min(rank)));
                        }
                    }
                }
                let mut stats = row();
                for (icon, name, value, color) in [
                    (
                        I::ScanSearch,
                        "Palabras",
                        groups.len().to_string(),
                        0xa8bad2,
                    ),
                    (
                        I::Activity,
                        "Concluyentes",
                        format!("{complete} / {}", tracks.len()),
                        MINT,
                    ),
                    (
                        I::ChartColumnIncreasing,
                        "En top 10",
                        top.to_string(),
                        0xbcb5cf,
                    ),
                    (
                        I::Radar,
                        "Mejor posición",
                        best.map(|n| format!("#{n}")).unwrap_or_else(|| "—".into()),
                        0xd7bb92,
                    ),
                ] {
                    stats = stats.child(
                        card()
                            .flex_1()
                            .gap_1()
                            .child(row().text_color(rgb(color)).child(icon).child(muted(name)))
                            .child(
                                div()
                                    .text_size(px(24.))
                                    .font_weight(FontWeight::BOLD)
                                    .child(value),
                            ),
                    );
                }
                content = content.child(stats).child(
                    row()
                        .mt_2()
                        .child(
                            div()
                                .text_size(px(18.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Posiciones en Google"),
                        )
                        .child(div().flex_1())
                        .child(muted(format!(
                            "{} parciales · IP local · Móvil simulado",
                            measured - complete
                        ))),
                );
                let mut headings = line().child(muted("Palabra clave").flex_1());
                for (market, icon, label) in [
                    ("EE. UU.", I::Monitor, "PC"),
                    ("EE. UU.", I::Smartphone, "Móvil"),
                    ("Canadá", I::Monitor, "PC"),
                    ("Canadá", I::Smartphone, "Móvil"),
                ] {
                    headings = headings.child(
                        row()
                            .gap_1()
                            .justify_center()
                            .w(px(111.))
                            .text_color(rgb(DIM))
                            .text_size(px(12.))
                            .child(icon)
                            .child(format!("{market} · {label}")),
                    );
                }
                content = content.child(headings);
                for (i, (domain, term, city, lang, other)) in groups.iter().enumerate() {
                    let mut item = line().py_2().child(
                        col()
                            .gap_0()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child((*term).clone()))
                            .child(
                                muted(format!("{domain}  ·  {lang}  {city} {other}")).truncate(),
                            ),
                    );
                    for (j, (cc, mobile)) in
                        [("US", false), ("US", true), ("CA", false), ("CA", true)]
                            .into_iter()
                            .enumerate()
                    {
                        let track = tracks.iter().find(|t| {
                            let q = &t.query;
                            &q.domain == *domain
                                && &q.term == *term
                                && &q.city == *city
                                && q.market == format!("{lang}-{cc}")
                                && q.mobile == mobile
                        });
                        let Some(t) = track else {
                            item = item.child(muted("—").w(px(111.)).text_center());
                            continue;
                        };
                        let q = t.query.clone();
                        let mut scans = d.scans(&t.query).filter(|s| !s.manual);
                        let last = scans.next();
                        let prior = scans
                            .next()
                            .filter(|old| last.is_some_and(|s| s.comparable(old)));
                        let depth = progress
                            .filter(|p| p.query == q)
                            .map(|p| p.hits.len())
                            .or_else(|| last.map(|s| s.hits.len()))
                            .unwrap_or(0);
                        let (text, color, bg) = if !d.paused
                            && let Some(p) = progress.filter(|p| p.query == q)
                        {
                            (format!("{} / 100", p.hits.len()), MINT, 0x30413f)
                        } else if !t.error.is_empty() {
                            (
                                last.map(|s| format!("{} !", s.label()))
                                    .unwrap_or_else(|| "Revisar".into()),
                                0xe4ba95,
                                0x483d35,
                            )
                        } else if let Some(s) = last {
                            let mut text = s.label();
                            if let (Some(a), Some(b)) = (s.rank(), prior.and_then(Scan::rank)) {
                                if a != b {
                                    text.push_str(&format!(
                                        " {}{}",
                                        if a < b { "↑" } else { "↓" },
                                        a.abs_diff(b)
                                    ))
                                }
                            }
                            if s.rank().is_some() {
                                (text, MINT, 0x30413f)
                            } else {
                                (text, 0xbec8d1, 0x30363d)
                            }
                        } else {
                            ("En cola".into(), DIM, 0x2c3036)
                        };
                        let (turn, _) = schedule(t);
                        item = item.child(
                            div()
                                .id(("pos", i * 4 + j))
                                .w(px(111.))
                                .py_2()
                                .rounded_md()
                                .cursor_pointer()
                                .text_center()
                                .bg(rgb(bg))
                                .text_color(rgb(color))
                                .hover(|s| s.bg(rgb(0x424b54)))
                                .child(text)
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(rgb(0xc0c9d1))
                                        .child(age(last, now)),
                                )
                                .when(!turn.is_empty(), |el| {
                                    el.child(div().text_size(px(11.)).child(turn))
                                })
                                .child(
                                    div()
                                        .mt_1()
                                        .mx_2()
                                        .rounded_full()
                                        .bg(rgb(0x24282e))
                                        .h(px(3.))
                                        .child(
                                            div()
                                                .h_full()
                                                .rounded_full()
                                                .bg(rgb(color))
                                                .w(relative(depth.min(100) as f32 / 100.)),
                                        ),
                                )
                                .on_click(cx.listener(move |v, _, w, cx| {
                                    v.fill(&q, w, cx);
                                    v.selected = reading(&v.data, &q);
                                    v.status = v
                                        .data
                                        .tracks
                                        .iter()
                                        .find(|t| t.query == q)
                                        .map(|t| t.error.clone())
                                        .unwrap_or_default();
                                    v.tab = 1;
                                    cx.notify()
                                })),
                        );
                    }
                    list = list.child(item);
                }
                if groups.is_empty() {
                    list = list.child(muted("Añade tu primera palabra clave para empezar."))
                }
                list=list.child(muted("Concluyente = dominio encontrado o 100 resultados leídos · ! = interrupción · Pulsa para ver los enlaces.").mt_3());
            }
            1 => {
                if let Some(s) = &self.selected {
                    let q = &s.query;
                    content = content.child(
                        row()
                            .child(div().text_color(rgb(MINT)).child(s.label()))
                            .child(q.term.clone())
                            .child(muted(format!(
                                "{} · {} · {} · {}",
                                q.domain,
                                q.place(),
                                q.device(),
                                s.time
                            ))),
                    );
                    let opaque = s
                        .hits
                        .iter()
                        .filter(|h| h.title.ends_with(" · Solo dominio"))
                        .count();
                    content = content.child(muted(format!(
                        "{} · {} · {} solo dominio · Orden de enlaces orgánicos leídos, IP local",
                        if s.audit.engine.is_empty() {
                            "Sesión anterior"
                        } else {
                            &s.audit.engine
                        },
                        if s.manual {
                            "Manual"
                        } else if s.time == "En curso" {
                            "En curso"
                        } else if s.audit.reason.is_empty() {
                            "Sin desglose"
                        } else {
                            &s.audit.reason
                        },
                        opaque
                    )));
                    for (i, h) in s.hits.iter().enumerate() {
                        let link = h.link.clone();
                        list = list.child(
                            line()
                                .id(("hit", i))
                                .cursor_pointer()
                                .hover(|s| s.bg(rgb(PANEL)))
                                .text_color(rgb(if matches(&link, &q.domain) {
                                    MINT
                                } else {
                                    WHITE
                                }))
                                .child(muted(format!("{:02}", i + 1)).w(px(32.)))
                                .child(
                                    col()
                                        .gap_0()
                                        .min_w_0()
                                        .child(div().truncate().child(
                                            h.title.trim_end_matches(" · Solo dominio").to_owned(),
                                        ))
                                        .child(
                                            muted(if h.title.ends_with(" · Solo dominio") {
                                                format!(
                                                    "{}  ·  Portada",
                                                    host(&link).unwrap_or_default()
                                                )
                                            } else {
                                                link.clone()
                                            })
                                            .truncate(),
                                        ),
                                )
                                .on_click(move |_, _, cx| cx.open_url(&link)),
                        );
                    }
                } else {
                    list = list.child(muted(
                        "Pulsa Priorizar o copia una URL por línea en orden y pulsa Pegar URLs.",
                    ));
                }
            }
            2 => {
                for (i, s) in d
                    .history
                    .iter()
                    .rev()
                    .filter(|s| {
                        self.site
                            .as_ref()
                            .is_none_or(|site| site == &s.query.domain)
                    })
                    .take(200)
                    .enumerate()
                {
                    let scan = s.clone();
                    list = list.child(
                        line()
                            .child(cell(
                                format!("{}{}", s.time, if s.manual { " *" } else { "" }),
                                155.,
                            ))
                            .child(
                                col()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().truncate().child(s.query.term.clone()))
                                    .child(muted(s.query.domain.clone())),
                            )
                            .child(cell(s.query.place(), 85.))
                            .child(cell(s.query.device(), 83.))
                            .child(s.label())
                            .child(button(("scan", i), "Ver", false).on_click(cx.listener(
                                move |v, _, w, cx| {
                                    v.fill(&scan.query, w, cx);
                                    v.selected = Some(scan.clone());
                                    v.tab = 1;
                                    cx.notify()
                                },
                            ))),
                    );
                }
                if !d.history.iter().any(|s| {
                    self.site
                        .as_ref()
                        .is_none_or(|site| site == &s.query.domain)
                }) {
                    list = list.child(muted("Aquí aparecerán las mediciones válidas."));
                }
            }
            6 => {
                let visible = d
                    .tracks
                    .iter()
                    .filter(|t| {
                        self.site
                            .as_ref()
                            .is_none_or(|site| site == &t.query.domain)
                    })
                    .collect::<Vec<_>>();
                let ready = visible
                    .iter()
                    .filter(|t| {
                        d.audits
                            .iter()
                            .any(|a| a.query == t.query && a.file.is_some())
                    })
                    .count();
                let state = if d.audits_off || d.paused && d.blocked.is_none() {
                    "En pausa".into()
                } else if let Some((q, start)) = &d.auditing
                    && now - start < 180
                {
                    format!("Analizando {} · {}", q.domain, q.term)
                } else {
                    "Automático · Diario con lecturas nuevas · Sin IA".into()
                };
                list = list.child(
                    row()
                        .child(muted(state).truncate().flex_1())
                        .child(format!("{ready} / {} informes", visible.len())),
                );
                if let Some(report) = &self.report {
                    list = list.child(
                        button("back-audit", "← Todos los análisis", false).on_click(cx.listener(
                            |v, _, _, cx| {
                                v.report = None;
                                cx.notify()
                            },
                        )),
                    );
                    for text in &report.rows {
                        let strong = text.starts_with("Competidor ")
                            || text.starts_with("Tu web")
                            || text.starts_with("Prioridades")
                            || text.starts_with("DeepSeek");
                        list = list.child(
                            div()
                                .flex_shrink_0()
                                .p_2()
                                .rounded_md()
                                .when(strong, |v| v.bg(rgb(0x30413f)).text_color(rgb(MINT)))
                                .child(text.clone()),
                        );
                    }
                } else {
                    for (i, t) in visible.iter().enumerate() {
                        let q = &t.query;
                        let mut item = line().child(
                            col()
                                .flex_1()
                                .min_w_0()
                                .gap_0()
                                .child(div().truncate().child(q.term.clone()))
                                .child(muted(format!(
                                    "{}  ·  {}  ·  {}",
                                    q.domain,
                                    q.place(),
                                    q.device()
                                ))),
                        );
                        if let Some(a) = d.audits.iter().find(|a| a.query == *q) {
                            let audit = a.clone();
                            item = item.child(muted(a.source.clone())).child(
                                button(
                                    ("view-audit", i),
                                    if a.file.is_some() {
                                        a.status.clone()
                                    } else {
                                        "Sin rivales".into()
                                    },
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |v, _, w, cx| {
                                        match audit.open() {
                                            Ok(r) => {
                                                v.fill(&r.query, w, cx);
                                                v.site = Some(r.query.domain.clone());
                                                v.report = Some(r);
                                                v.status.clear()
                                            }
                                            Err(e) => v.status = e,
                                        };
                                        cx.notify()
                                    },
                                )),
                            );
                        } else {
                            item = item.child(muted(if d.scans(q).any(|s| !s.manual) {
                                "En cola"
                            } else {
                                "Espera resultados"
                            }));
                        }
                        list = list.child(item)
                    }
                }
            }
            5 => {
                list=list.child(card().gap_3()
 .child(row().text_color(rgb(0xc3bed6)).child(I::Sparkles).child(div().font_weight(FontWeight::BOLD).text_size(px(19.)).child("DeepSeek V4.1 Flash")).child(div().flex_1()).child(muted("Command Code API")))
 .child(muted(if self.key{"Clave guardada en el Llavero de macOS"}else{"Sin clave · Puedes seguir usando Google sin IA"}))
 .child("Genera palabras relacionadas o pide tres acciones SEO basadas en las mediciones de esta web.")
 .child(muted("Solo bajo petición · Se envían el dominio, la palabra, el mercado y hasta 100 seguimientos de esa web. Puede consumir créditos."))
 .child(button("keys","Abrir Command Code",false).on_click(|_,_,cx|cx.open_url("https://commandcode.ai/docs/provider"))));
                for (i, text) in self.review.iter().enumerate() {
                    list = list.child(
                        line()
                            .items_start()
                            .child(div().text_color(rgb(MINT)).child(format!("{:02}", i + 1)))
                            .child(div().flex_1().min_w_0().child(text.clone())),
                    );
                }
            }
            _ => {
                let hint = if let Some(q) = &self.seed {
                    format!(
                        "{} · {} · {} · {} ideas",
                        self.source,
                        q.domain,
                        q.market,
                        self.ideas.len()
                    )
                } else {
                    "Escribe un término y elige una fuente. Google no necesita clave.".into()
                };
                list = list.child(muted(hint).mb_2());
                for (i, idea) in self.ideas.iter().enumerate() {
                    let val = idea.clone();
                    let keyword = idea.clone();
                    let origin = self.seed.clone();
                    list = list.child(
                        line()
                            .child(div().min_w_0().flex_1().truncate().child(idea.clone()))
                            .child(button(("trackidea", i), "+ US y CA", false).on_click(
                                cx.listener(move |v, _, w, cx| {
                                    if let Some(mut q) = origin.clone() {
                                        q.term = keyword.clone();
                                        v.fill(&q, w, cx);
                                        v.editing = None;
                                        if let Err(e) = v.act(5, cx) {
                                            v.status = e
                                        }
                                    }
                                    cx.notify()
                                }),
                            ))
                            .child(button(("use", i), "Usar", false).on_click(cx.listener(
                                move |v, _, w, cx| {
                                    v.editing = None;
                                    if let Some(q) = v.seed.clone() {
                                        v.fill(&q, w, cx);
                                    }
                                    v.fields[1].update(cx, |f, cx| f.set_value(val.clone(), w, cx));
                                    v.tab = 0;
                                    cx.notify()
                                },
                            ))),
                    );
                }
            }
        }
        div()
            .flex()
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(WHITE))
            .text_size(px(14.))
            .child(side)
            .child(content.child(list))
    }
}
gpui_kit::actions!(serpvista, [Quit]);
fn main() {
    if std::env::args()
        .nth(1)
        .is_some_and(|s| s.starts_with("chrome-extension://"))
    {
        if std::env::args().nth(1).as_deref() != Some(chrome::ORIGIN) || chrome::run().is_err() {
            std::process::exit(1)
        }
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("--compare-due") {
        if let Err(e) = competition::automatic(&dir()) {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("--fast-hour") {
        if let Err(e) = edit(&dir(), |d| {
            d.set_fast(chrono::Local::now().timestamp(), true)
        }) {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("--report") {
        if let Err(e) = store::report(&dir()) {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("--tick") {
        if let Err(e) = tick(&dir()) {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return;
    }
    gpui_kit::application()
        .with_assets(assets::AllAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            cx.on_action(|_: &Quit, cx| cx.quit());
            cx.bind_keys([
                KeyBinding::new("cmd-q", Quit, None),
                KeyBinding::new("cmd-w", Quit, None),
            ]);
            cx.set_menus([
                Menu::new("SerpVista").items([MenuItem::action("Cerrar SerpVista", Quit)])
            ]);
            Theme::change(ThemeMode::Dark, None, cx);
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            let bounds = Bounds::centered(None, size(px(1170.), px(760.)), cx);
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(1130.), px(645.))),
                    titlebar: Some(TitlebarOptions {
                        title: Some("SerpVista".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                cx,
                |w, cx| {
                    cx.new(|cx| {
                        let fields = [
                            ("example.com", ""),
                            ("Buscar en Google", ""),
                            ("en-US", "en-US"),
                            ("Toronto", ""),
                        ]
                        .map(|(p, s)| {
                            cx.new(|cx| InputState::new(w, cx).placeholder(p).default_value(s))
                        });
                        let mut v = View {
                            fields,
                            data: Data::default(),
                            tab: 4,
                            mobile: false,
                            status: String::new(),
                            busy: false,
                            selected: None,
                            ideas: vec![],
                            filter: 0,
                            market: 0,
                            site: None,
                            editing: None,
                            key: assistant::configured(),
                            report: None,
                            review: vec![],
                            source: String::new(),
                            seed: None,
                        };
                        v.reload();
                        if let Some(t) = v.data.tracks.first() {
                            v.site = Some(t.query.domain.clone());
                            v.fill(&t.query.clone(), w, cx)
                        } else if let Some(name) = v.data.domains.first().cloned() {
                            v.site = Some(name.clone());
                            v.fields[0].update(cx, |f, cx| f.set_value(name, w, cx));
                        }
                        let window = w.window_handle();
                        cx.spawn(async move |this, cx| {
                            let mut last = None;
                            let mut elapsed = 0;
                            loop {
                                cx.background_executor()
                                    .timer(std::time::Duration::from_secs(1))
                                    .await;
                                elapsed += 1;
                                let stamp = std::fs::metadata(dir().join("monitor.json"))
                                    .and_then(|m| m.modified())
                                    .ok();
                                let changed = stamp != last;
                                last = stamp;
                                if this
                                    .update(cx, |v, cx| {
                                        if changed {
                                            v.reload();
                                        }
                                        if changed
                                            || v.busy
                                            || v.data
                                                .scanning(chrono::Local::now().timestamp())
                                                .is_some()
                                            || cx.active_window() == Some(window)
                                            || elapsed % 30 == 0
                                        {
                                            cx.notify()
                                        }
                                    })
                                    .is_err()
                                {
                                    break;
                                }
                            }
                        })
                        .detach();
                        v
                    })
                },
            )
            .unwrap();
            cx.activate(true);
        });
}
