mod library;
mod profile;
use gpui_component::input::{InputEvent, InputState};
mod hotkey;
use config::{Mode, Settings};
use engine_core::{Command, Engine, Stats};
use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_component::{Root, h_flex, v_flex};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{cell::Cell, rc::Rc, sync::Arc, time::Duration};
use tray_icon::{TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IsIconic, IsWindowVisible, SW_HIDE, SW_RESTORE, SetForegroundWindow, ShowWindow,
};
const MINT: u32 = 0x45e7ae;
const DIM: u32 = 0x9ca8b6;
const PANEL: u32 = 0x181d24;
const LINE: u32 = 0x2a333f;
fn label(t: impl Into<SharedString>) -> Div {
    div().text_sm().text_color(rgb(DIM)).child(t.into())
}
fn waveform() -> Div {
    h_flex().gap(px(3.)).h(px(30.)).children(
        [9., 18., 28., 14., 21., 10.]
            .into_iter()
            .map(|h| div().w(px(3.)).h(px(h)).rounded_full().bg(rgb(MINT))),
    )
}
fn panel() -> Div {
    v_flex()
        .p_5()
        .gap_4()
        .rounded_xl()
        .border_1()
        .border_color(rgb(LINE))
        .bg(rgb(PANEL))
}
fn row() -> Div {
    h_flex().gap_3().flex_wrap()
}
fn tray() -> Option<TrayIcon> {
    let mut bytes = Vec::new();
    for y in (-16i32..16).rev() {
        for x in -16i32..16 {
            let r = x * x + y * y;
            bytes.extend(if r > 245 {
                [0, 0, 0, 0]
            } else if ((100..=180).contains(&r) && y > -5)
                || (r < 92 && x >= -2 && (x - y).abs() < 3)
                || r < 8
            {
                [69, 231, 174, 255]
            } else {
                [21, 26, 31, 255]
            });
        }
    }
    TrayIconBuilder::new()
        .with_tooltip("RevSync")
        .with_icon(tray_icon::Icon::from_rgba(bytes, 32, 32).ok()?)
        .build()
        .ok()
}
fn selection(a: [f32; 2], b: [f32; 2]) -> Option<[f32; 4]> {
    let r = [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[0].max(b[0]),
        a[1].max(b[1]),
    ];
    (r[2] - r[0] > 0.003 && r[3] - r[1] > 0.003).then_some(r)
}
fn draw_guides(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    s: &Settings,
    corner: Option<[f32; 2]>,
    hover: Option<[f32; 2]>,
) {
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    let mut draw = |x: f32, y: f32, width: f32, height: f32, color: u32| {
        window.paint_quad(fill(
            Bounds::new(
                bounds.origin + point(px(x), px(y)),
                size(px(width), px(height)),
            ),
            rgba(color),
        ));
    };
    if s.roi.is_none() {
        if let (Some(a), Some(b)) = (corner, hover)
            && let Some([x, y, r, d]) = selection(a, b)
        {
            let (x, y, r, d) = (x * w, y * h, r * w, d * h);
            draw(0., 0., w, y, 0x04060899);
            draw(0., d, w, h - d, 0x04060899);
            draw(0., y, x, d - y, 0x04060899);
            draw(r, y, w - r, d - y, 0x04060899);
            for i in [x, r] {
                draw(i, y, 2., d - y, 0x45e7aeff)
            }
            for i in [y, d] {
                draw(x, i, r - x, 2., 0x45e7aeff)
            }
        }
        return;
    }
    if !matches!(s.mode, Mode::Needle | Mode::Arc) {
        return;
    }
    let (x, y) = (w * s.center[0], h * s.center[1]);
    let polar = |p: [f32; 2]| {
        let (dx, dy) = (w * p[0] - x, h * p[1] - y);
        (dy.atan2(dx), dx.hypot(dy))
    };
    let (a, r) = polar(s.start);
    let (b, q) = polar(s.end);
    let sign = if s.reverse { -1. } else { 1. };
    let sweep = ((b - a) * sign).rem_euclid(std::f32::consts::TAU);
    for (angle, radius, color) in [(a, r, 0x45e7aedd), (b, q, 0xffac60dd)] {
        for i in 1..=(radius / 7.) as usize {
            let d = i as f32 * 7.;
            draw(x + angle.cos() * d, y + angle.sin() * d, 2., 2., color)
        }
    }
    for i in 0..=80 {
        let t = i as f32 / 80.;
        let angle = a + sign * t * sweep;
        let radius = r * (1. - t) + q * t;
        let (u, v) = (x + radius * angle.cos(), y + radius * angle.sin());
        if (0.0..w).contains(&u) && (0.0..h).contains(&v) {
            draw(u, v, 2., 2., 0xffffffad)
        }
    }
}
#[::core::prelude::v1::test]
fn drag_in_both_directions() {
    let a = [0.8, 0.2];
    let b = [0.1, 0.9];
    assert_eq!(selection(a, b), Some([0.1, 0.2, 0.8, 0.9]));
    assert_eq!(selection(a, b), selection(b, a));
    assert_eq!(selection(a, a), None);
}
fn hud_status(s: &Settings, st: &Stats) -> &'static str {
    if !s.guard {
        "Kontrola wyłączona"
    } else if !st.active {
        "Nieaktywna"
    } else {
        match st.visible {
            Some(true) => "Licznik widoczny",
            Some(false) => "Licznik niewidoczny",
            None => "Brak potwierdzenia licznika",
        }
    }
}
fn sound_mode(st: &Stats) -> &'static str {
    if st.cabin { "Kabina" } else { "Na zewnątrz" }
}
struct View {
    search: Entity<InputState>,
    page: usize,
    hotkey: Option<hotkey::Hotkey>,
    expanded: bool,
    frozen: bool,
    waiting: bool,
    pressed: bool,
    hover: Option<[f32; 2]>,
    sample: Option<[f32; 2]>,
    engine: Engine,
    sources: Vec<String>,
    choose: bool,
    corner: Option<[f32; 2]>,
    tool: usize,
    preview: Option<(Arc<image::RgbaImage>, Arc<RenderImage>)>,
    tray: Option<TrayIcon>,
    status: String,
    drag: Option<&'static str>,
}
impl View {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (s, msg) = match Settings::load() {
            Ok(s) => (s, String::new()),
            Err(e) => (
                Settings::default(),
                format!("Nie udało się odczytać ustawień. Użyto domyślnych. {e}"),
            ),
        };
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Szukaj dźwięku…"));
        cx.subscribe(&search, |v, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                v.page = 0;
                cx.notify();
            }
        })
        .detach();
        let engine = Engine::new(s.clone(), msg);
        let hotkey = hotkey::Hotkey::register(engine.cabin_mode.clone());
        cx.spawn_in(window, async move |view, cx| {
            loop {
                Timer::after(Duration::from_millis(45)).await;
                if cx
                    .update(|window, cx| view.update(cx, |v, cx| v.tick(window, cx)))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        Self {
            tool: if matches!(s.mode, Mode::Needle | Mode::Arc) {
                1
            } else {
                0
            },
            search,
            page: 0,
            engine,
            hotkey,
            expanded: false,
            frozen: false,
            waiting: false,
            pressed: false,
            hover: None,
            sample: None,
            sources: engine_core::sources(),
            choose: false,
            corner: None,

            preview: None,
            tray: tray(),
            status: String::new(),
            drag: None,
        }
    }
    fn tick(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let st = self.engine.stats.lock().clone();
        if let Some(tray) = &self.tray {
            let status = if st.listen {
                "Odsłuch"
            } else if st.active && st.reading.is_some() {
                "Działa"
            } else if st.active {
                "Szukam wskaźnika"
            } else {
                "Zatrzymano"
            };
            let status = format!("{status} · {}", sound_mode(&st));
            if status != self.status {
                self.status.clone_from(&status);
                let _ = tray.set_tooltip(Some(format!("RevSync · {status}")));
            }
            if let Ok(handle) = HasWindowHandle::window_handle(w)
                && let RawWindowHandle::Win32(h) = handle.as_raw()
            {
                let hwnd = h.hwnd.get() as *mut std::ffi::c_void;
                // HWND belongs to the live GPUI window on this UI thread.
                unsafe {
                    if IsIconic(hwnd) != 0 && IsWindowVisible(hwnd) != 0 {
                        ShowWindow(hwnd, SW_HIDE);
                    }
                    while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
                        if matches!(
                            ev,
                            TrayIconEvent::Click { .. } | TrayIconEvent::DoubleClick { .. }
                        ) {
                            ShowWindow(hwnd, SW_RESTORE);
                            SetForegroundWindow(hwnd);
                        }
                    }
                    if IsWindowVisible(hwnd) == 0 {
                        return;
                    }
                }
            }
        }
        let tab = self.engine.settings.lock().tab;
        if !st.active || tab != 1 {
            self.expanded = false;
            self.frozen = false;
            self.pressed = false;
        }
        if self.frozen && self.preview.is_some() && !self.waiting {
            cx.notify();
            return;
        }
        let next = st.preview.filter(|_| matches!(tab, 1 | 3));
        if self
            .preview
            .as_ref()
            .is_some_and(|(p, _)| next.as_ref().is_none_or(|n| !Arc::ptr_eq(p, n)))
            && let Some((_, old)) = self.preview.take()
        {
            let _ = w.drop_image(old);
        }
        if self.preview.is_none()
            && let Some(p) = next
        {
            let mut buf = if p.width() > 1280 || p.height() > 720 {
                image::imageops::thumbnail(&*p, 1280.min(p.width()), 720.min(p.height()))
            } else {
                (*p).clone()
            };
            for pixel in buf.pixels_mut() {
                pixel.0.swap(0, 2);
                pixel.0[3] = 255;
            }
            self.waiting = false;
            self.preview = Some((p, Arc::new(RenderImage::new(vec![image::Frame::new(buf)]))));
        }
        cx.notify()
    }
    fn button(
        cx: &Context<Self>,
        name: impl Into<SharedString>,
        active: bool,
        action: impl Fn(&mut Self) + 'static,
    ) -> Stateful<Div> {
        let name = name.into();
        div()
            .id(name.clone())
            .px_4()
            .py_2()
            .rounded_md()
            .cursor_pointer()
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .bg(rgb(if active { MINT } else { 0x272d36 }))
            .text_color(rgb(if active { 0x0d231c } else { 0xe3e9ee }))
            .hover(move |d| d.bg(rgb(if active { 0x78f5cc } else { 0x39414e })))
            .child(name)
            .on_click(cx.listener(move |v, _, _, cx| {
                action(v);
                cx.notify()
            }))
    }
    fn slider(
        cx: &Context<Self>,
        key: &'static str,
        val: f32,
        range: (f32, f32, f32),
        set: fn(&mut Settings, f32),
    ) -> Div {
        let (lo, hi, step) = range;
        let t = ((val - lo) / (hi - lo)).clamp(0., 1.);
        let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let b = bounds.clone();
        let update = move |v: &mut Self, x: Pixels| {
            let b = bounds.get();
            if b.size.width > px(0.) {
                let t = ((x - b.origin.x) / b.size.width).clamp(0., 1.);
                let n = (((lo + t * (hi - lo)) / step).round() * step).clamp(lo, hi);
                set(&mut v.engine.settings.lock(), n)
            }
        };
        let press = update.clone();
        v_flex()
            .gap_1()
            .flex_1()
            .min_w(px(180.))
            .child(
                h_flex()
                    .justify_between()
                    .child(label(key))
                    .child(div().text_sm().child(if step < 1. {
                        format!("{val:.2}")
                    } else {
                        format!("{val:.0}")
                    })),
            )
            .child(
                div()
                    .id(key)
                    .relative()
                    .h(px(22.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .child(
                        canvas(move |bounds, _, _| b.set(bounds), |_, _, _, _| {})
                            .absolute()
                            .size_full(),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(5.))
                            .rounded_full()
                            .bg(rgb(LINE))
                            .child(div().h_full().w(relative(t)).rounded_full().bg(rgb(MINT))),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(relative(t))
                            .ml(px(-6.))
                            .size(px(12.))
                            .rounded_full()
                            .bg(rgb(0xeafff8)),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                            v.drag = Some(key);
                            press(v, e.position.x);
                            cx.notify()
                        }),
                    )
                    .on_mouse_move(cx.listener(move |v, e: &MouseMoveEvent, _, cx| {
                        if e.pressed_button == Some(MouseButton::Left) && v.drag == Some(key) {
                            update(v, e.position.x);
                            cx.notify()
                        }
                    })),
            )
    }
    fn source(&self, s: &Settings, cx: &Context<Self>) -> Div {
        let mut d = v_flex().gap_2().child(
            row()
                .child(Self::button(cx, "Źródło ▾", self.choose, |v| {
                    v.choose = !v.choose;
                    v.sources = engine_core::sources()
                }))
                .child(label(if s.source.is_empty() {
                    "Wybierz okno Roblox lub monitor".into()
                } else {
                    s.source.clone()
                })),
        );
        if self.choose {
            let mut list = v_flex()
                .id("sources")
                .max_h(px(185.))
                .overflow_y_scroll()
                .gap_1();
            for name in self.sources.clone() {
                list = list.child(Self::button(cx, name.clone(), name == s.source, move |v| {
                    let mut cfg = v.engine.settings.lock();
                    if cfg.source != name {
                        if !cfg.source.is_empty() {
                            cfg.roi = None;
                            cfg.hud = None;
                        }
                        cfg.source = name.clone();
                        v.corner = None;
                    }
                    cfg.tab = 1;
                    drop(cfg);
                    v.choose = false;
                    v.frozen = false;
                    v.sample = None;
                    v.engine.send(Command::Start)
                }));
            }
            if self.sources.is_empty() {
                list = list.child(label(
                    "Brak dostępnych źródeł. Sprawdź uprawnienia Windows.",
                ));
            }
            d = d.child(list);
        }
        d
    }
    fn select(&mut self, p: [f32; 2], finish: bool) {
        let mut s = self.engine.settings.lock();
        if s.roi.is_none() {
            if !finish {
                return;
            }
            if let Some(first) = self.corner {
                if let Some(rect) = selection(first, p) {
                    s.roi = Some(rect);
                    s.hud = None;
                    self.corner = None;
                    self.hover = None;
                    self.tool = if matches!(s.mode, Mode::Needle | Mode::Arc) {
                        1
                    } else {
                        0
                    };
                    self.frozen = false;
                    self.engine.stats.lock().preview = None;
                    self.waiting = true;
                }
            } else {
                self.corner = Some(p);
            }
            return;
        }
        let dial = matches!(s.mode, Mode::Arc | Mode::Needle);
        match self.tool {
            1 => s.center = p,
            2 => s.start = p,
            3 => s.end = p,
            _ => {
                if let Some((img, _)) = &self.preview {
                    let c = img.get_pixel(
                        (p[0] * (img.width() - 1) as f32).round() as u32,
                        (p[1] * (img.height() - 1) as f32).round() as u32,
                    );
                    s.color = [c[0], c[1], c[2]];
                    if s.tolerance < 12. {
                        s.tolerance = 45.;
                    }
                    self.sample = Some(p);
                }
            }
        }
        if finish && dial {
            self.tool = match self.tool {
                1 => 2,
                2 => 3,
                _ => 0,
            };
        }
    }
    fn picture(&self, s: &Settings, cx: &Context<Self>, window: &Window) -> Div {
        let mut area = div()
            .flex()
            .justify_center()
            .items_center()
            .rounded_lg()
            .bg(rgb(0x0b0e12))
            .min_h(px(160.))
            .py_2();
        let Some((data, render)) = self.preview.as_ref().filter(|_| !self.waiting) else {
            return area.child(label(
                "Oczekiwanie na obraz · wybierz źródło lub naciśnij Start",
            ));
        };
        let expanded = self.expanded && s.tab == 1;
        let width = f32::from(window.viewport_size().width) - if expanded { 52. } else { 125. };
        let height = if expanded {
            (f32::from(window.viewport_size().height) - 225.).max(230.)
        } else {
            340.
        };
        let scale = (width / data.width() as f32).min(height / data.height() as f32);
        let (w, h) = (scale * data.width() as f32, scale * data.height() as f32);
        let mut pic = div()
            .relative()
            .flex_none()
            .w(px(w))
            .h(px(h))
            .child(img(render.clone()).size_full().object_fit(ObjectFit::Fill));
        if s.tab != 1 {
            return area.child(pic);
        }
        let rect = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let b = rect.clone();
        let position = move |p: Point<Pixels>| {
            let bounds = rect.get();
            [
                ((p.x - bounds.origin.x) / bounds.size.width).clamp(0., 1.),
                ((p.y - bounds.origin.y) / bounds.size.height).clamp(0., 1.),
            ]
        };
        let down = position.clone();
        let motion = position.clone();
        let settings = s.clone();
        let corner = self.corner;
        let hover = self.hover;
        pic = pic.child(
            canvas(
                move |bounds, _, _| b.set(bounds),
                move |bounds, _, window, _| {
                    draw_guides(window, bounds, &settings, corner, hover);
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        );
        let marks = if s.roi.is_some() {
            let mut m = vec![(s.start, MINT, "MIN"), (s.end, 0xffac60, "MAX")];
            if matches!(s.mode, Mode::Arc | Mode::Needle) {
                m.push((s.center, 0xffffff, "OŚ"))
            }
            if let Some(p) = self.sample.filter(|_| self.frozen) {
                m.push((p, 0x82bdff, "RGB"))
            }
            m
        } else {
            corner.map(|p| vec![(p, MINT, "A")]).unwrap_or_default()
        };
        for (p, color, title) in marks {
            let x = w * p[0];
            let y = h * p[1];
            pic = pic
                .child(
                    div()
                        .absolute()
                        .left(px(x - 7.))
                        .top(px(y - 7.))
                        .size(px(14.))
                        .rounded_full()
                        .border_2()
                        .border_color(rgb(color)),
                )
                .child(
                    div()
                        .absolute()
                        .left(px((x + 9.).min(w - 39.).max(0.)))
                        .top(px(if y < 26. { y + 8. } else { y - 24. }))
                        .px_1()
                        .rounded_sm()
                        .bg(rgb(0x101318))
                        .text_xs()
                        .text_color(rgb(color))
                        .child(title),
                );
        }
        area = area.child(
            pic.cursor(CursorStyle::Crosshair)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                        let p = down(e.position);
                        v.pressed = true;
                        v.hover = Some(p);
                        if v.engine.settings.lock().roi.is_none() {
                            if v.corner.is_none() {
                                v.corner = Some(p)
                            }
                        } else {
                            v.select(p, false)
                        }
                        cx.notify()
                    }),
                )
                .on_mouse_move(cx.listener(move |v, e: &MouseMoveEvent, _, cx| {
                    let p = motion(e.position);
                    v.hover = Some(p);
                    if v.pressed && e.pressed_button == Some(MouseButton::Left) {
                        v.select(p, false)
                    }
                    cx.notify()
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(move |v, e: &MouseUpEvent, _, cx| {
                        if v.pressed {
                            v.pressed = false;
                            v.select(position(e.position), true);
                            cx.notify()
                        }
                    }),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|v, _, _, _| v.pressed = false),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|v, _, _, cx| {
                        v.corner = None;
                        v.pressed = false;
                        cx.notify()
                    }),
                ),
        );
        area
    }
    fn editor(&self, s: &Settings, st: &Stats, w: &Window, cx: &Context<Self>) -> Div {
        let mut d = v_flex().gap_3().p_4();
        let mut menu = row()
            .child(Self::button(cx, "Wróć", false, |v| {
                v.expanded = false;
                v.frozen = false;
            }))
            .child(Self::button(
                cx,
                if self.frozen {
                    "Wznów obraz"
                } else {
                    "Zamroź obraz"
                },
                self.frozen,
                |v| {
                    v.frozen = !v.frozen;
                },
            ));
        if s.roi.is_some() {
            menu = menu
                .child(Self::button(cx, "Zmień obszar", false, |v| v.clear_area()))
                .child(Self::button(cx, "Odwróć kierunek", s.reverse, |v| {
                    let mut s = v.engine.settings.lock();
                    s.reverse = !s.reverse;
                }))
                .child(Self::button(cx, "Gotowe", true, |v| {
                    v.frozen = false;
                    v.expanded = false;
                    v.engine.send(Command::Save)
                }));
        }
        d = d.child(menu);
        if s.roi.is_some() {
            let mut tools = row().child(Self::button(cx, "Tarcza", s.mode == Mode::Needle, |v| {
                let mut s = v.engine.settings.lock();
                if s.mode != Mode::Needle {
                    s.mode = Mode::Needle;
                    s.start = [0.16, 0.84];
                    s.end = [0.84, 0.84];
                    s.reverse = false;
                }
                v.tool = 1;
            }));
            for (i, title) in [
                (1, "1  Oś"),
                (2, "2  Początek"),
                (3, "3  Koniec"),
                (0, "4  Kolor"),
            ] {
                if i == 1 && !matches!(s.mode, Mode::Needle | Mode::Arc) {
                    continue;
                }
                tools = tools.child(Self::button(cx, title, self.tool == i, move |v| v.tool = i));
            }
            tools = tools.child(
                div()
                    .size(px(20.))
                    .rounded_full()
                    .bg(rgb(u32::from_be_bytes([
                        0, s.color[0], s.color[1], s.color[2],
                    ]))),
            );
            d=d.child(tools).child(label(["Pobierz kolor z ramienia wskazówki lub wypełnienia. Możesz powtórzyć kliknięcie.","Kliknij punkt, wokół którego obraca się wskazówka.","Kliknij pierwszą kreskę skali (MIN).","Kliknij ostatnią kreskę skali (MAX). Sprawdź przebieg białego łuku."][self.tool]));
        } else {
            d=d.child(label("Przeciągnij ramkę wokół całego obrotomierza lub kliknij dwa narożniki. Prawy przycisk anuluje."));
        }
        d = d.child(self.picture(s, cx, w));
        if s.roi.is_some() {
            d = d.child(label(st.reading.map_or(
                "Brak odczytu na żywo · sprawdź kolor i położenie osi".into(),
                |r| {
                    format!(
                        "Na żywo   {:.0} RPM    ·    Wiarygodność {:.0}%",
                        r.rpm,
                        100. * r.confidence
                    )
                },
            )));
        }
        d
    }
    fn clear_area(&mut self) {
        {
            let mut s = self.engine.settings.lock();
            s.roi = None;
            s.hud = None;
        }
        self.corner = None;
        self.hover = None;
        self.sample = None;
        self.frozen = false;
        self.waiting = true;
        self.pressed = false;
        self.engine.stats.lock().preview = None;
    }

    fn levels(s: &Settings, cx: &Context<Self>) -> Div {
        row()
            .child(Self::slider(
                cx,
                "Głośność · %",
                s.volume,
                (0., 100., 1.),
                |s, n| s.volume = n,
            ))
            .child(Self::slider(
                cx,
                "Wygładzanie · ms",
                s.smooth,
                (0., 100., 1.),
                |s, n| s.smooth = n,
            ))
    }
    fn range(s: &Settings, cx: &Context<Self>) -> Div {
        row()
            .child(Self::slider(
                cx,
                "Minimum · RPM",
                s.min,
                (0., 4000., 50.),
                |s, n| s.min = n.min(s.max - 100.),
            ))
            .child(Self::slider(
                cx,
                "Maksimum · RPM",
                s.max,
                (1000., 20000., 100.),
                |s, n| s.max = n.max(s.min + 100.),
            ))
    }
    fn detection(s: &Settings, cx: &Context<Self>) -> Div {
        v_flex()
            .gap_3()
            .child(
                row()
                    .child(Self::button(
                        cx,
                        if s.adaptive {
                            "✓  Półprzezroczysty HUD"
                        } else {
                            "Półprzezroczysty HUD"
                        },
                        s.adaptive,
                        |v| {
                            let mut s = v.engine.settings.lock();
                            s.adaptive = !s.adaptive;
                        },
                    ))
                    .child(label(if s.adaptive {
                        "Odcień i kontrast lokalny"
                    } else {
                        "Dokładne porównanie RGB"
                    })),
            )
            .child(
                row()
                    .child(Self::slider(
                        cx,
                        if s.adaptive {
                            "Tolerancja koloru"
                        } else {
                            "Tolerancja RGB"
                        },
                        s.tolerance,
                        (1., 200., 1.),
                        |s, n| s.tolerance = n,
                    ))
                    .child(Self::slider(
                        cx,
                        "Czułość · %",
                        s.sensitivity,
                        (0., 100., 1.),
                        |s, n| s.sensitivity = n,
                    )),
            )
    }
    fn calibration(&self, s: &Settings, st: &Stats, w: &Window, cx: &Context<Self>) -> Div {
        let mut d = panel()
            .child(self.source(s, cx))
            .child(Self::profile_buttons(cx));
        if s.roi.is_some() {
            let mut options = row().child(label(hud_status(s, st)));
            if st.active
                && !self.waiting
                && let Some((data, _)) = &self.preview
                && (self.frozen
                    || st
                        .preview
                        .as_ref()
                        .is_some_and(|p| p.dimensions() == data.dimensions()))
            {
                let template = engine_core::edges(data);
                if engine_core::usable(&template) {
                    options =
                        options.child(Self::button(cx, "Zapamiętaj licznik", false, move |v| {
                            let mut s = v.engine.settings.lock();
                            s.guard = true;
                            s.hud = Some(template.clone());
                        }));
                } else {
                    options = options.child(label("Za mało stałych krawędzi do zapisania wzorca."));
                }
            }
            if s.hud.is_some() {
                options = options.child(Self::button(cx, "Usuń wzorzec", false, |v| {
                    v.engine.settings.lock().hud = None
                }));
            }
            d = d.child(options);
        }
        if st.active && self.preview.is_some() {
            d = d.child(
                row()
                    .child(Self::button(cx, "Powiększ i zaznacz", true, |v| {
                        v.expanded = true;
                        v.tool =
                            if matches!(v.engine.settings.lock().mode, Mode::Needle | Mode::Arc) {
                                1
                            } else {
                                0
                            };
                    }))
                    .child(Self::button(
                        cx,
                        if self.frozen {
                            "Wznów obraz"
                        } else {
                            "Zamroź obraz"
                        },
                        self.frozen,
                        |v| v.frozen = !v.frozen,
                    )),
            );
        }
        if s.roi.is_some() {
            let mut modes = row();
            for (name, mode) in [
                ("Poziomy", Mode::Horizontal),
                ("Pionowy", Mode::Vertical),
                ("Tarcza ze wskazówką", Mode::Needle),
                ("Łuk", Mode::Arc),
            ] {
                modes = modes.child(Self::button(cx, name, s.mode == mode, move |v| {
                    let mut s = v.engine.settings.lock();
                    if s.mode == mode {
                        v.tool = if matches!(mode, Mode::Arc | Mode::Needle) {
                            1
                        } else {
                            0
                        };
                        return;
                    }
                    s.mode = mode;
                    s.reverse = false;
                    v.tool = if mode == Mode::Needle { 1 } else { 0 };
                    (s.start, s.end) = match mode {
                        Mode::Horizontal => ([0., 0.5], [1., 0.5]),
                        Mode::Vertical => ([0.5, 1.], [0.5, 0.]),
                        _ => ([0.16, 0.84], [0.84, 0.84]),
                    };
                }));
            }
            let mut tools = row().child(div().size(px(20.)).rounded_full().bg(rgb(
                u32::from_be_bytes([0, s.color[0], s.color[1], s.color[2]]),
            )));
            for (i, name) in ["Kolor", "Środek", "Minimum", "Maksimum"]
                .into_iter()
                .enumerate()
            {
                if i != 1 || matches!(s.mode, Mode::Arc | Mode::Needle) {
                    tools =
                        tools.child(Self::button(cx, name, self.tool == i, move |v| v.tool = i));
                }
            }
            d = d
                .child(
                    modes.child(Self::button(cx, "Odwróć kierunek", s.reverse, |v| {
                        let mut s = v.engine.settings.lock();
                        s.reverse = !s.reverse;
                    })),
                )
                .child(tools)
                .child(label(
                    [
                        if s.mode==Mode::Needle {"Kliknij kolor wskazówki w połowie jej długości. Odczyt bazuje na kącie wskazówki."}else{"Kliknij piksel wskaźnika lub wypełnienia."},
                        "Kliknij oś obrotu. Następnie ustaw minimum, maksimum i kolor.",
                        "Kliknij kreskę początku skali, np. 0 RPM, bez czekania na spadek obrotów.",
                        "Kliknij ostatnią kreskę skali i ustaw odpowiadające jej maksymalne RPM.",
                    ][self.tool],
                ));
        } else {
            d = d.child(label(if self.corner.is_some() {
                "Kliknij przeciwległy narożnik."
            } else {
                "Przeciągnij ramkę wokół obrotomierza lub kliknij dwa narożniki."
            }));
        }
        d = d.child(self.picture(s, cx, w));
        if s.roi.is_some() {
            d = d
                .child(label(st.reading.map_or(
                    "Brak odczytu · sprawdź kolor i pozycje".into(),
                    |r| {
                        format!(
                            "{:.0} RPM    ·    Wiarygodność {:.0}%",
                            r.rpm,
                            100. * r.confidence
                        )
                    },
                )))
                .child(Self::range(s, cx))
                .child(Self::detection(s, cx))
                .child(
                    row()
                        .child(Self::button(cx, "Zapisz i wróć", true, |v| {
                            let mut s = v.engine.settings.lock();
                            s.tab = 0;
                            drop(s);
                            v.engine.send(Command::Save);
                        }))
                        .child(Self::button(cx, "Zmień obszar", false, |v| {
                            v.clear_area();
                        })),
                );
        }
        d
    }
    fn driving(&self, s: &Settings, st: &Stats, cx: &Context<Self>) -> Div {
        let mut d = panel()
            .child(
                h_flex()
                    .justify_between()
                    .child("Brzmienie silnika")
                    .child(label(sound_mode(st))),
            )
            .child(
                row()
                    .child(Self::button(cx, "Na zewnątrz", !st.cabin, |v| {
                        v.engine
                            .cabin_mode
                            .store(false, std::sync::atomic::Ordering::Relaxed)
                    }))
                    .child(Self::button(cx, "Kabina", st.cabin, |v| {
                        v.engine
                            .cabin_mode
                            .store(true, std::sync::atomic::Ordering::Relaxed)
                    })),
            );
        if self.hotkey.is_some() {
            d = d.child(label(
                "F6 przełącza brzmienie także podczas gry i po zminimalizowaniu RevSync.",
            ));
        } else {
            d = d.child(
                row()
                    .child(label(
                        "F6 niedostępny. Sprawdź, czy skrótu nie używa inna aplikacja.",
                    ))
                    .child(Self::button(cx, "Spróbuj ponownie", false, |v| {
                        v.hotkey = hotkey::Hotkey::register(v.engine.cabin_mode.clone())
                    })),
            );
        }
        if s.cabin_mix == 0. {
            d = d.child(label(
                "Zwiększ tłumienie, aby usłyszeć różnicę między trybami.",
            ));
        }
        d.child(Self::slider(cx,"Tłumienie w kabinie · %",s.cabin_mix,(0.,100.,1.),|s,n|s.cabin_mix=n))
            .child(div().h(px(1.)).bg(rgb(LINE)))
            .child(h_flex().justify_between().child("Zmiana biegu").child(label(format!("Wykryte zmiany   {}",st.shifts))))
            .child(Self::slider(cx,"Przetrzymanie obrotów · ms",s.hold_ms,(0.,220.,5.),|s,n|s.hold_ms=n))
            .child(label("Przy szybkim spadku RPM dźwięk przez chwilę utrzymuje poprzednie obroty. Ustaw 0, aby wyłączyć."))
        .child(div().h(px(1.)).bg(rgb(LINE)))
        .child(row().child(Self::button(cx,if s.guard{"✓  Kontrola licznika"}else{"Kontrola licznika"},s.guard,|v|{let mut s=v.engine.settings.lock();s.guard = !s.guard;}))
        .child(label(hud_status(s,st))))
        .child(label("Stałe elementy tarczy są rozpoznawane automatycznie. W Kalibracji możesz zapisać wzorzec widocznego licznika."))
    }
    fn preferences(&self, s: &Settings, st: &Stats, cx: &Context<Self>) -> Div {
        panel()
            .child(self.source(s, cx))
            .child(Self::profile_buttons(cx))
            .child(label("DŹWIĘK SILNIKA"))
            .child(
                st.audio
                    .clone()
                    .unwrap_or_else(|| "Wybierz nagranie w bibliotece".into()),
            )
            .child(
                row()
                    .child(Self::button(cx, "Importuj dźwięk", true, |v| {
                        v.pick_sounds()
                    }))
                    .when(st.audio.is_some(), |d| {
                        d.child(Self::button(
                            cx,
                            if st.listen {
                                "Zakończ odsłuch"
                            } else {
                                "Odsłuch"
                            },
                            false,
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
                    .child(Self::button(cx, "Moje dźwięki", false, |v| {
                        v.engine.settings.lock().tab = 5
                    })),
            )
            .child(label(
                "Możesz też upuścić plik WAV, MP3 lub OGG Vorbis na okno.",
            ))
            .child(Self::levels(s, cx))
            .child(
                row()
                    .child(Self::slider(
                        cx,
                        "Próbka · RPM",
                        s.reference,
                        (200., 15000., 50.),
                        |s, n| s.reference = n,
                    ))
                    .child(Self::slider(
                        cx,
                        "Min. szybkość ×",
                        s.low,
                        (0.05, 2., 0.01),
                        |s, n| s.low = n.min(s.high),
                    ))
                    .child(Self::slider(
                        cx,
                        "Maks. szybkość ×",
                        s.high,
                        (1., 6., 0.05),
                        |s, n| s.high = n.max(s.low),
                    )),
            )
            .child(label("OBRAZ I DETEKCJA"))
            .child(Self::range(s, cx))
            .child(Self::detection(s, cx))
            .child(Self::slider(
                cx,
                "Limit przechwytywania · FPS",
                s.fps,
                (30., 120., 5.),
                |s, n| s.fps = n,
            ))
            .child(
                row()
                    .child(Self::button(cx, "Przywróć ustawienia", false, |v| {
                        v.engine.send(Command::Stop);
                        let mut s = v.engine.settings.lock();
                        *s = Settings {
                            audio: s.audio.clone(),
                            library_ready: s.library_ready,
                            references: s.references.clone(),
                            reference: s.reference,
                            ..Default::default()
                        };
                        v.corner = None;
                        v.choose = false;
                    }))
                    .child(label("Zachowuje własny dźwięk.")),
            )
    }
}
impl Render for View {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.engine.settings.lock().clone();
        let st = self.engine.stats.lock().clone();
        let running = st.active || st.listen;
        let rpm = st.reading.map_or("—".into(), |r| format!("{:.0}", r.rpm));
        let rate = if st.rate > 0. {
            format!("{:.2}×", st.rate)
        } else {
            "—".into()
        };
        let status = if st.listen {
            "Odsłuch"
        } else if !st.active {
            "Zatrzymano"
        } else if st.size.0 == 0 {
            "Oczekiwanie na obraz"
        } else if s.roi.is_none() {
            "Wybierz obszar"
        } else if st.visible == Some(false) {
            "Licznik niewidoczny"
        } else if st.shifting {
            "Zmiana biegu"
        } else if st.reading.is_none() {
            "Brak odczytu"
        } else if st.age_ms.is_some_and(|age| age > 320) {
            "Wyciszanie"
        } else if st.age_ms.is_some_and(|age| age > 95) {
            "Ostatni odczyt"
        } else {
            "Synchronizacja"
        };
        let header = h_flex()
            .justify_between()
            .child(
                h_flex()
                    .gap_0()
                    .font_weight(FontWeight::BOLD)
                    .text_2xl()
                    .child(div().mr_3().child(waveform()))
                    .child("Rev")
                    .child(div().text_color(rgb(MINT)).child("Sync")),
            )
            .child(
                row()
                    .child(
                        h_flex()
                            .gap_2()
                            .px_3()
                            .py_1()
                            .rounded_full()
                            .border_1()
                            .border_color(rgb(LINE))
                            .bg(rgb(PANEL))
                            .child(div().size(px(7.)).rounded_full().bg(rgb(if !running {
                                DIM
                            } else if !st.listen
                                && (st.reading.is_none() || st.age_ms.is_some_and(|age| age > 95))
                            {
                                0xffb763
                            } else {
                                MINT
                            })))
                            .child(label(status)),
                    )
                    .child(Self::button(
                        cx,
                        if running { "■   Stop" } else { "▶   Start" },
                        !running,
                        move |v| {
                            if running {
                                v.engine.send(Command::Stop)
                            } else {
                                let mut s = v.engine.settings.lock();
                                if s.source.is_empty() {
                                    s.tab = 1;
                                    v.choose = true;
                                    v.sources = engine_core::sources();
                                    return;
                                }
                                if s.roi.is_none() {
                                    s.tab = 1;
                                }
                                drop(s);
                                v.engine.send(Command::Start);
                            }
                        },
                    )),
            );
        let mut nav = h_flex().gap_2().border_b_1().border_color(rgb(LINE));
        for (i, name) in [
            "Pulpit",
            "Kalibracja",
            "Ustawienia",
            "Diagnostyka",
            "Jazda",
            "Biblioteka",
        ]
        .into_iter()
        .enumerate()
        {
            nav = nav.child(
                div()
                    .id(name)
                    .cursor_pointer()
                    .px_3()
                    .py_3()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .border_b_2()
                    .border_color(rgb(if s.tab == i { MINT } else { 0x0e1218 }))
                    .text_color(rgb(if s.tab == i { MINT } else { DIM }))
                    .hover(|d| d.text_color(rgb(0xffffff)))
                    .child(name)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.engine.settings.lock().tab = i;
                        v.choose = false;
                        v.frozen = false;
                        cx.notify()
                    })),
            );
        }
        let mut body = v_flex().gap_5().p_6().w_full().child(header).child(nav);
        if !st.error.is_empty() {
            body = body.child(
                div()
                    .text_color(rgb(0xffaf82))
                    .text_sm()
                    .child(st.error.clone()),
            );
        }
        let content = match s.tab {
            1 => self.calibration(&s, &st, w, cx),
            5 => self.sounds(&s, &st, cx),
            4 => self.driving(&s, &st, cx),
            2 => self.preferences(&s, &st, cx),
            3 => {
                let info=st.reading.map_or("Brak wiarygodnego pomiaru".into(),|r|format!("Pozycja {:.1}%    ·    Surowe {:.0} RPM    ·    Wygładzone {:.0} RPM    ·    Wiarygodność {:.1}%",r.pos*100.,r.raw,r.rpm,r.confidence*100.));
                let mut p = panel().child(label("ANALIZOWANY OBSZAR"));
                if s.roi.is_some() {
                    p = p.child(self.picture(&s, cx, w));
                } else {
                    p = p.child("Najpierw zaznacz obszar w kalibracji.");
                }
                p = p.child(info).child(label(format!(
                    "{}    ·    {}    ·    Zmiany biegów   {}",
                    hud_status(&s, &st),
                    sound_mode(&st),
                    st.shifts
                )));
                if let Some(score) = st.hud_score {
                    p = p.child(label(format!(
                        "Zgodność krawędzi licznika   {:.0}%",
                        100. * score.max(0.)
                    )))
                }
                if st.active {
                    p=p.child(label(format!("Od ostatniego odczytu   {}     ·     Zaniki sygnału   {}     ·     Spóźnione wywołania audio   {}",st.age_ms.map_or("—".into(),|ms|format!("{ms} ms")),st.losses,st.late_audio)));
                }
                if st.size.0 > 0 {
                    p=p.child(label(format!("{} × {} px    ·    {:.1} FPS    ·    Od odbioru klatki do analizy {:.2} ms",st.size.0,st.size.1,st.fps,st.ms)));
                }
                p
            }
            _ => {
                let mut bars = h_flex().items_end().gap(px(4.)).h(px(48.)).w_full();
                let pos = st
                    .reading
                    .map_or(0., |r| ((r.rpm - s.min) / (s.max - s.min)).clamp(0., 1.));
                for i in 0..52 {
                    bars = bars.child(
                        div()
                            .flex_1()
                            .h(px(20. + 28. * i as f32 / 51.))
                            .rounded_sm()
                            .bg(rgb(if (i as f32) < pos * 52. {
                                if i >= 46 { 0xffad6a } else { MINT }
                            } else if i >= 46 {
                                0x453531
                            } else {
                                LINE
                            })),
                    );
                }
                v_flex()
                    .gap_4()
                    .child(
                        panel()
                            .child(
                                h_flex()
                                    .justify_between()
                                    .child(label(if s.source.is_empty() {
                                        "Wybierz okno gry w zakładce Kalibracja".to_string()
                                    } else {
                                        s.source.clone()
                                    }))
                                    .child(Self::button(
                                        cx,
                                        format!(
                                            "{}  ·  {}",
                                            if self.hotkey.is_some() {
                                                "F6"
                                            } else {
                                                "Zmień tryb"
                                            },
                                            sound_mode(&st)
                                        ),
                                        st.cabin,
                                        |v| {
                                            v.engine.cabin_mode.fetch_xor(
                                                true,
                                                std::sync::atomic::Ordering::Relaxed,
                                            );
                                        },
                                    )),
                            )
                            .child(
                                h_flex()
                                    .justify_between()
                                    .child(
                                        h_flex()
                                            .gap_3()
                                            .child(
                                                div()
                                                    .text_size(px(76.))
                                                    .font_weight(FontWeight::BOLD)
                                                    .child(rpm),
                                            )
                                            .child(label("RPM")),
                                    )
                                    .child(
                                        v_flex().items_end().child(label("ODTWARZANIE")).child(
                                            div()
                                                .mt_1()
                                                .text_3xl()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(rgb(MINT))
                                                .child(rate),
                                        ),
                                    ),
                            )
                            .child(bars)
                            .child(h_flex().justify_between().children((0..=4).map(|i| {
                                label(format!("{:.0}", s.min + (s.max - s.min) * i as f32 / 4.))
                            }))),
                    )
                    .child(
                        panel()
                            .child(
                                h_flex()
                                    .justify_between()
                                    .child(
                                        v_flex()
                                            .gap_1()
                                            .flex_1()
                                            .min_w_0()
                                            .child(label("DŹWIĘK SILNIKA"))
                                            .child(
                                                div()
                                                    .truncate()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .child(st.audio.clone().unwrap_or_else(|| {
                                                        "Wybierz nagranie w bibliotece".into()
                                                    })),
                                            ),
                                    )
                                    .child(self.quick_sounds(cx)),
                            )
                            .child(div().h(px(1.)).bg(rgb(LINE)))
                            .child(Self::levels(&s, cx)),
                    )
            }
        };
        if self.expanded && s.tab == 1 && st.active {
            body = self.editor(&s, &st, w, cx);
        }
        div()
            .id("shell")
            .size_full()
            .overflow_y_scroll()
            .bg(rgb(0x0e1218))
            .text_color(rgb(0xf0f4f7))
            .font_family("Segoe UI")
            .child(if self.expanded && s.tab == 1 && st.active {
                body
            } else {
                body.child(content)
            })
            .on_drop(cx.listener(|v, paths: &ExternalPaths, _, _| {
                v.add_sounds(paths.paths().to_vec());
            }))
    }
}
pub fn run() {
    let _ = tracing_subscriber::fmt().try_init();
    Application::new().run(|cx| {
        gpui_component::init(cx);
        gpui_component::Theme::change(gpui_component::ThemeMode::Dark, None, cx);
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(920.), px(744.)), cx);
        if let Err(e) = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(650.), px(470.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("RevSync".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |w, cx| {
                let view = cx.new(|cx| View::new(w, cx));
                cx.new(|cx| Root::new(view, w, cx))
            },
        ) {
            rfd::MessageDialog::new()
                .set_title("RevSync")
                .set_description(format!("Nie udało się otworzyć okna. {e}"))
                .show();
            cx.quit();
        }
    });
}
