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
const BG: u32 = 0x101419;
const PANEL: u32 = 0x191f27;
const DIM: u32 = 0x9caabd;
const MINT: u32 = 0x60e6c1;
const WHITE: u32 = 0xf2f6fb;
const BORDER: u32 = 0x2a333f;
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
        .bg(rgb(if on { MINT } else { 0x293342 }))
        .text_color(rgb(if on { BG } else { WHITE }))
        .hover(move |d| d.bg(rgb(if on { 0x90f4d0 } else { 0x394659 })))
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
}
impl View {
    fn reload(&mut self) {
        match load(&dir()) {
            Ok(d) => self.data = d,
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
    fn act(&mut self, id: usize, cx: &mut Context<Self>) -> store::Result<()> {
        let q = self.query(cx)?;
        match id {
            0 => {
                if self.data.tracks.iter().any(|t| t.query == q) {
                    return Err("Ya estás siguiendo esta consulta".into());
                }
                self.change(|d| {
                    d.tracks.push(Track {
                        query: q,
                        last: 0,
                        error: String::new(),
                    })
                });
                self.tab = 0;
                self.site = None;
                self.filter = 0;
                self.market = 0;
            }
            1 => show(&q)?,
            2 => {
                let s = cx
                    .read_from_clipboard()
                    .and_then(|i| i.text())
                    .unwrap_or_default();
                self.save(q, pasted(&s)?, true);
            }
            _ => {
                if self.busy {
                    return Err("Ya hay una consulta en curso".into());
                }
                self.busy = true;
                self.status = "Consultando Google…".into();
                cx.spawn(async move |this, cx| {
                    let (q, result) = cx
                        .background_spawn(async move {
                            let r = if id == 3 {
                                search(&q).map(|h| (h, vec![]))
                            } else {
                                suggest(&q).map(|s| (vec![], s))
                            };
                            (q, r)
                        })
                        .await;
                    let _ = this.update(cx, |v, cx| {
                        v.busy = false;
                        v.status.clear();
                        match result {
                            Ok((hits, _)) if id == 3 => v.save(q, hits, false),
                            Ok((_, ideas)) => {
                                v.ideas = ideas;
                                v.tab = 3;
                            }
                            Err(e) => {
                                if e == VERIFY {
                                    v.change(|d| {
                                        d.paused = true;
                                        if let Some(t) = d.tracks.iter_mut().find(|t| t.query == q)
                                        {
                                            t.error = VERIFY.into();
                                        }
                                    })
                                }
                                v.status = e
                            }
                        }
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
        let active = chrono::Local::now().timestamp() - d.heartbeat < 660;
        let names = [
            "Seguimiento",
            "Resultados",
            "Historial",
            "Ideas de palabras",
        ];
        let mut side = col()
            .w(px(208.))
            .flex_shrink_0()
            .h_full()
            .bg(rgb(0x151a21))
            .p_4()
            .child(
                row()
                    .my_4()
                    .text_size(px(23.))
                    .font_weight(FontWeight::BOLD)
                    .child(div().text_color(rgb(MINT)).child(I::Radar))
                    .child("SerpVista"),
            )
            .child(muted("ESPACIO LOCAL").my_2());
        for (i, icon) in [
            I::ChartColumnIncreasing,
            I::ScanSearch,
            I::Clock,
            I::Lightbulb,
        ]
        .into_iter()
        .enumerate()
        {
            side = side.child(
                row()
                    .id(("nav", i))
                    .px_3()
                    .h(px(40.))
                    .rounded_lg()
                    .cursor_pointer()
                    .bg(rgb(if self.tab == i { 0x1c3c39 } else { 0x151a21 }))
                    .text_color(rgb(if self.tab == i { MINT } else { DIM }))
                    .hover(|s| s.bg(rgb(BORDER)))
                    .child(icon)
                    .child(names[i])
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.tab = i;
                        v.reload();
                        cx.notify()
                    })),
            );
        }
        side = side
            .child(div().flex_1())
            .child(muted("AUTOMATIZACIÓN"))
            .child(
                row()
                    .text_color(rgb(if d.paused || !active { 0xffbf79 } else { MINT }))
                    .child(I::Activity)
                    .child(if d.paused {
                        "En pausa"
                    } else if active {
                        "Monitor activo"
                    } else {
                        "Sin señal"
                    }),
            )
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
                        d.paused = !d.paused;
                        if !d.paused {
                            for t in &mut d.tracks {
                                if t.error == VERIFY {
                                    t.last = 0;
                                    t.error.clear()
                                }
                            }
                        }
                    });
                    v.status.clear();
                    cx.notify()
                })),
            )
            .child(muted("Google · WebKit").mt_3())
            .child(muted("Datos en este Mac"));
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
            "+ Seguir",
            "Abrir sesión",
            "Pegar URLs",
            "Buscar ahora",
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
        let mut content=col().flex_1().min_w_0().p_6().gap_4().child(row().justify_between().child(div().text_size(px(26.)).font_weight(FontWeight::SEMIBOLD).child(names[self.tab])).child(button("export","Exportar CSV",false).on_click(cx.listener(|v,_,_,cx|{match export(&v.data){Ok(p)=>cx.reveal_path(&p),Err(e)=>v.status=e}cx.notify()}))))
 .child(card().gap_3().child(form).child(controls).child(muted("País solicitado a Google · IP local · La ciudad se añade a la consulta · Dispositivo simulado")));
        if !self.status.is_empty() {
            content = content.child(div().text_color(rgb(0xffc288)).child(self.status.clone()));
        }
        if let Some(t) = d.tracks.iter().find(|t| t.error == VERIFY) {
            let q = t.query.clone();
            content = content.child(
                row()
                    .child(
                        button("verify", "Abrir verificación", true).on_click(cx.listener(
                            move |v, _, w, cx| {
                                v.fill(&q, w, cx);
                                if let Err(e) = show(&q) {
                                    v.status = e
                                }
                                cx.notify()
                            },
                        )),
                    )
                    .child("Completa la verificación, cierra la ventana y pulsa Reanudar."),
            );
        }
        let mut list = col()
            .gap_0()
            .min_h_0()
            .flex_1()
            .id(("body", self.tab))
            .overflow_y_scroll();
        match self.tab {
            0 => {
                let sites = d
                    .tracks
                    .iter()
                    .map(|t| t.query.domain.clone())
                    .collect::<std::collections::BTreeSet<_>>();
                let mut filters = row().gap_2().child(
                    button(
                        "sites",
                        self.site
                            .clone()
                            .unwrap_or_else(|| format!("{} dominios ↻", sites.len())),
                        self.site.is_some(),
                    )
                    .on_click(cx.listener(|v, _, _, cx| {
                        let set = v
                            .data
                            .tracks
                            .iter()
                            .map(|t| t.query.domain.clone())
                            .collect::<std::collections::BTreeSet<_>>();
                        v.site = set
                            .into_iter()
                            .find(|s| v.site.as_ref().is_none_or(|cur| s > cur));
                        cx.notify()
                    })),
                );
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
                    let mut scans = d.scans(q);
                    let latest = scans.next();
                    let prior = scans.next();
                    if latest.is_some() {
                        measured += 1
                    }
                    if latest.and_then(Scan::rank).is_some_and(|n| n <= 10) {
                        top += 1
                    }
                    let position = if !t.error.is_empty() {
                        "Revisar".into()
                    } else {
                        latest.map(Scan::label).unwrap_or_else(|| "En cola".into())
                    };
                    let previous = prior.map(Scan::label).unwrap_or_else(|| "—".into());
                    let query = q.clone();
                    let remove = q.clone();
                    list = list.child(
                        line()
                            .child(
                                col()
                                    .gap_0()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().truncate().child(q.term.clone()))
                                    .child(muted(q.domain.clone()).truncate()),
                            )
                            .child(cell(q.place(), 98.))
                            .child(cell(q.device(), 80.))
                            .child(cell(position, 62.).text_color(rgb(if t.error.is_empty() {
                                MINT
                            } else {
                                0xffc288
                            })))
                            .child(cell(previous, 55.))
                            .child(button(("view", i), "Ver", false).on_click(cx.listener(
                                move |v, _, w, cx| {
                                    v.fill(&query, w, cx);
                                    v.selected = v.data.scans(&query).next().cloned();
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
                            .child(cell("Actual", 62.))
                            .child(cell("Antes", 55.))
                            .child(div().w(px(132.))),
                    );
                if count == 0 {
                    list = list.child(muted(
                        "Sin seguimientos en esta vista. Completa los campos y pulsa + Seguir.",
                    ));
                }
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
                                .child(format!("{:02}", i + 1))
                                .child(
                                    col()
                                        .gap_0()
                                        .min_w_0()
                                        .child(div().truncate().child(h.title.clone()))
                                        .child(muted(link.clone()).truncate()),
                                )
                                .on_click(move |_, _, cx| cx.open_url(&link)),
                        );
                    }
                } else {
                    list = list.child(muted(
                        "Pulsa Buscar ahora o copia una URL por línea en orden y pulsa Pegar URLs.",
                    ));
                }
            }
            2 => {
                for (i, s) in d.history.iter().rev().take(200).enumerate() {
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
                if d.history.is_empty() {
                    list = list.child(muted("Aquí aparecerán las mediciones válidas."));
                }
            }
            _ => {
                list = list.child(muted(
                    "Escribe una consulta y pulsa Ideas para consultar las sugerencias de Google.",
                ));
                for (i, idea) in self.ideas.iter().enumerate() {
                    let val = idea.clone();
                    list = list.child(line().justify_between().child(idea.clone()).child(
                        button(("use", i), "Usar", false).on_click(cx.listener(
                            move |v, _, w, cx| {
                                v.fields[1].update(cx, |f, cx| f.set_value(val.clone(), w, cx));
                                v.tab = 0;
                                cx.notify()
                            },
                        )),
                    ));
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
                    window_min_size: Some(size(px(1040.), px(645.))),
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
                            tab: 0,
                            mobile: false,
                            status: String::new(),
                            busy: false,
                            selected: None,
                            ideas: vec![],
                            filter: 0,
                            market: 0,
                            site: None,
                        };
                        v.reload();
                        if let Some(t) = v.data.tracks.first() {
                            v.fill(&t.query.clone(), w, cx)
                        }
                        cx.spawn(async move |this, cx| {
                            loop {
                                cx.background_executor()
                                    .timer(std::time::Duration::from_secs(30))
                                    .await;
                                if this
                                    .update(cx, |v, cx| {
                                        v.reload();
                                        cx.notify()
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
