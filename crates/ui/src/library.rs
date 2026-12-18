use super::*;
use engine_core::Job;
use gpui_component::input::Input;

const PAGE: usize = 6;

fn cycle(names: &[String], active: Option<&str>, forward: bool) -> Option<String> {
    let len = names.len();
    if len == 0 {
        return None;
    }
    let current = active.and_then(|n| names.iter().position(|x| x == n));
    let next = match (current, forward) {
        (Some(i), true) => (i + 1) % len,
        (Some(i), false) => (i + len - 1) % len,
        (None, true) => 0,
        (None, false) => len - 1,
    };
    Some(names[next].clone())
}

impl View {
    pub(super) fn pick_sounds(&mut self) {
        if let Some(paths) = rfd::FileDialog::new()
            .add_filter("Dźwięki silnika", &["wav", "ogg", "mp3"])
            .pick_files()
        {
            self.add_sounds(paths);
        }
    }
    pub(super) fn add_sounds(&mut self, paths: Vec<std::path::PathBuf>) {
        if !paths.is_empty() {
            self.page = 0;
            self.engine.settings.lock().tab = 5;
            self.engine.library.send(Job::Import(paths));
        }
    }
    fn step(&mut self, forward: bool) {
        let names = self.engine.library.catalog().names;
        let active = self.engine.stats.lock().audio.clone();
        if let Some(name) = cycle(&names, active.as_deref(), forward) {
            self.engine.library.send(Job::Select(name));
        }
    }
    pub(super) fn quick_sounds(&self, cx: &Context<Self>) -> Div {
        let mut d = h_flex().gap_2();
        let count = self.engine.library.catalog().names.len();
        if count > 1 || (count == 1 && self.engine.stats.lock().audio.is_none()) {
            d = d
                .child(Self::button(cx, "◀", false, |v| v.step(false)))
                .child(Self::button(cx, "▶", false, |v| v.step(true)));
        }
        d.child(Self::button(cx, "Moje dźwięki", false, |v| {
            v.engine.settings.lock().tab = 5
        }))
    }
    pub(super) fn sounds(&self, s: &Settings, st: &Stats, cx: &Context<Self>) -> Div {
        let catalog = self.engine.library.catalog();
        let query = self.search.read(cx).value().trim().to_lowercase();
        let items: Vec<_> = catalog
            .names
            .iter()
            .filter(|name| query.is_empty() || name.to_lowercase().contains(&query))
            .collect();
        let pages = items.len().div_ceil(PAGE).max(1);
        let page = self.page.min(pages - 1);
        let active = st.audio.as_deref().unwrap_or("Wybierz lub dodaj nagranie");
        let mut d = panel()
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        v_flex()
                            .gap_1()
                            .flex_1()
                            .min_w_0()
                            .child(label("AKTYWNY DŹWIĘK"))
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(active.to_owned()),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .when(st.audio.is_some(), |d| {
                                d.child(Self::button(
                                    cx,
                                    if st.listen {
                                        "Zakończ odsłuch"
                                    } else {
                                        "Odsłuch"
                                    },
                                    st.listen,
                                    |v| {
                                        let listen = v.engine.stats.lock().listen;
                                        v.engine.send(if listen {
                                            Command::Stop
                                        } else {
                                            Command::Listen
                                        })
                                    },
                                ))
                            })
                            .child(Self::button(cx, "Dodaj pliki", true, |v| v.pick_sounds())),
                    ),
            )
            .child(
                h_flex()
                    .gap_4()
                    .child(div().flex_1().child(Input::new(&self.search)))
                    .child(Self::slider(
                        cx,
                        "Próbka · RPM",
                        s.reference,
                        (200., 15000., 50.),
                        |s, n| s.reference = n,
                    )),
            );
        if catalog.message.is_empty() {
            d=d.child(label("Upuść pliki WAV, MP3 lub OGG. Kliknij nazwę, żeby przełączyć dźwięk podczas jazdy lub odsłuchu."));
        } else {
            d = d.child(label(catalog.message));
        }
        let mut list = v_flex().gap_1();
        for (index, item) in items
            .iter()
            .copied()
            .enumerate()
            .skip(page * PAGE)
            .take(PAGE)
        {
            let name = item.as_str();
            let selected = st.audio.as_ref() == Some(item);
            let rpm = if selected {
                s.reference
            } else {
                s.references.get(name).copied().unwrap_or(3000.)
            };
            let choose = item.clone();
            let select = h_flex()
                .id(("sound", index))
                .gap_3()
                .flex_1()
                .min_w_0()
                .cursor_pointer()
                .py_2()
                .px_3()
                .rounded_md()
                .bg(rgb(if selected { 0x16372f } else { 0x20262e }))
                .hover(|x| x.bg(rgb(0x293740)))
                .child(
                    div()
                        .w(px(20.))
                        .text_color(rgb(if selected { MINT } else { DIM }))
                        .child(if selected { "✓" } else { "♪" }),
                )
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_sm()
                        .text_color(rgb(if selected { MINT } else { 0xeaf0f6 }))
                        .child(name.to_owned()),
                )
                .child(label(format!("{rpm:.0} RPM")))
                .on_click(cx.listener(move |v, _, _, _| {
                    if !selected {
                        v.engine.library.send(Job::Select(choose.clone()));
                    }
                }));
            let mut line = h_flex().gap_2().child(select);
            {
                let name = item.clone();
                line=line.child(div().id(("remove",index)).w(px(80.)).py_2().text_center().text_sm().text_color(rgb(DIM)).rounded_md().cursor_pointer().hover(|d|d.bg(rgb(0x472529)).text_color(rgb(0xffaaaa))).child("Usuń")
                    .on_click(cx.listener(move|v,_,_,_|{
                        if rfd::MessageDialog::new().set_title("RevSync").set_description(format!("Usunąć „{name}” z biblioteki? Oryginalny plik pozostanie na dysku.")).set_buttons(rfd::MessageButtons::YesNo).show()==rfd::MessageDialogResult::Yes{
                            v.engine.library.send(Job::Remove(name.clone()));
                        }
                    })));
            }
            list = list.child(line);
        }
        if items.is_empty() {
            list = list.child(label(if catalog.names.is_empty() {
                "Biblioteka jest pusta. Kliknij „Dodaj pliki”, aby wybrać pierwsze nagranie."
            } else {
                "Brak wyników. Zmień wpisaną nazwę."
            }));
        }
        let mut footer = h_flex().justify_between().child(label(format!(
            "Własne dźwięki   {}    ·    Strona {} z {pages}",
            catalog.names.len(),
            page + 1
        )));
        let mut paging = h_flex().gap_2();
        if page > 0 {
            paging = paging.child(Self::button(cx, "Poprzednia", false, move |v| {
                v.page = page - 1
            }));
        }
        if page + 1 < pages {
            paging = paging.child(Self::button(cx, "Następna", false, move |v| {
                v.page = page + 1
            }));
        }
        footer = footer.child(paging);
        d.child(list).child(footer)
    }
}
#[::core::prelude::v1::test]
fn cycling_uses_only_imported_sounds() {
    let names = vec!["A.wav".to_owned(), "B.wav".to_owned()];
    assert_eq!(cycle(&names, None, true), Some(names[0].clone()));
    assert_eq!(cycle(&names, None, false), Some(names[1].clone()));
    assert_eq!(cycle(&names, Some("B.wav"), true), Some(names[0].clone()));
    assert_eq!(cycle(&names, Some("A.wav"), false), Some(names[1].clone()));
    assert_eq!(cycle(&[], None, true), None);
}
