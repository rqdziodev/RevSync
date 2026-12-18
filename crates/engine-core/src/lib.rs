mod library;
pub use library::{Catalog, Job, Library};
mod driving;

use audio_engine::{Clip, Meter, Output};
pub use capture::sources;
use capture::{Feed, Slot};
use config::{Settings, dir};
use driving::{Shift, Visibility};
pub use driving::{edges, usable};
use parking_lot::Mutex;
use rpm_detector::{Filter, Reading};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
#[derive(Default, Clone)]
pub struct Stats {
    pub active: bool,
    pub shifting: bool,
    pub shifts: u32,
    pub cabin: bool,
    pub visible: Option<bool>,
    pub hud_score: Option<f32>,
    pub listen: bool,
    pub reading: Option<Reading>,
    pub fps: f32,
    pub age_ms: Option<u64>,
    pub late_audio: u32,
    pub losses: u32,
    pub ms: f32,
    pub rate: f32,
    pub size: (u32, u32),
    pub preview: Option<Arc<image::RgbaImage>>,
    pub error: String,
    pub audio: Option<String>,
}
pub enum Command {
    Save,
    Start,
    Stop,
    Listen,
    Switch(Option<(String, Arc<Clip>)>),
    Forget(String),
    Quit,
}
pub struct Engine {
    pub library: Library,
    pub cabin_mode: Arc<AtomicBool>,
    pub settings: Arc<Mutex<Settings>>,
    pub stats: Arc<Mutex<Stats>>,
    tx: mpsc::Sender<Command>,
    handle: Option<thread::JoinHandle<()>>,
}
impl Engine {
    pub fn new(s: Settings, error: String) -> Self {
        let settings = Arc::new(Mutex::new(s));
        let stats = Arc::new(Mutex::new(Stats {
            error,
            ..Default::default()
        }));
        let (tx, rx) = mpsc::channel();
        let (cfg, state) = (settings.clone(), stats.clone());
        let cabin_mode = Arc::new(AtomicBool::new(false));
        let mode = cabin_mode.clone();
        let library = Library::new(dir(), settings.lock().clone(), tx.clone());
        let handle = thread::spawn(move || worker(cfg, state, rx, mode));
        Self {
            library,
            cabin_mode,
            settings,
            stats,
            tx,
            handle: Some(handle),
        }
    }
    pub fn send(&self, c: Command) {
        let _ = self.tx.send(c);
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        self.library.close();
        self.send(Command::Quit);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}
fn report(stats: &Mutex<Stats>, msg: String) {
    tracing::warn!("{msg}");
    stats.lock().error = msg
}
fn fade(out: &mut Option<Output>) {
    if let Some(mut o) = out.take() {
        o.set(1., 0.);
        thread::sleep(Duration::from_millis(150));
    }
}
fn signal_gain(age: Duration) -> f32 {
    let t = ((age.as_secs_f32() - 0.32) / 0.28).clamp(0., 1.);
    1. - t * t * (3. - 2. * t)
}
fn worker(
    settings: Arc<Mutex<Settings>>,
    stats: Arc<Mutex<Stats>>,
    rx: mpsc::Receiver<Command>,
    mode: Arc<AtomicBool>,
) {
    let mut saved = settings.lock().clone();
    let mut clip: Option<Arc<Clip>> = None;
    let slot = Arc::new(Mutex::new(Slot::default()));
    let (wake, frames) = mpsc::sync_channel(1);
    let mut cap: Option<capture::Control> = None;
    let mut output: Option<Output> = None;
    let mut meter = Arc::new(Meter::default());
    let mut filter = Filter::default();
    let mut last = None;
    let mut reading: Option<Reading> = None;
    let mut stamp = Instant::now();
    let mut count = 0;
    let mut preview = stamp;
    let mut save_time = stamp;
    let mut listen = false;
    let mut shift = Shift::default();
    let mut visibility = Visibility::default();
    let mut seen_hud = None;
    let mut previous = saved.clone();
    loop {
        let mut cmd = rx.try_recv().ok();
        if cap.as_ref().is_some_and(|c| c.is_finished()) && cmd.is_none() {
            report(
                &stats,
                "Utracono źródło. Otwórz okno i uruchom ponownie.".into(),
            );
            cmd = Some(Command::Stop)
        }
        if meter.failed.swap(false, Relaxed) && cmd.is_none() {
            report(
                &stats,
                "Odłączono urządzenie audio. Sprawdź wyjście i ponów próbę.".into(),
            );
            cmd = Some(Command::Stop)
        }
        // Sample selection is independent of the capture and preview lifecycle.
        let mut open_audio = false;
        cmd = match cmd {
            Some(Command::Switch(next)) => {
                let (name, next) = next.unzip();
                let mut s = settings.lock();
                if s.audio != name {
                    if let Some(key) = s.audio.clone() {
                        let rpm = s.reference;
                        Arc::make_mut(&mut s.references).insert(key, rpm);
                    }
                    if let Some(key) = &name {
                        s.reference =
                            s.references
                                .get(key)
                                .copied()
                                .unwrap_or(if s.audio.is_none() {
                                    s.reference
                                } else {
                                    3000.
                                });
                    }
                    s.audio = name.clone();
                }
                if s.references.contains_key("") {
                    Arc::make_mut(&mut s.references).remove("");
                }
                s.library_ready = true;
                drop(s);
                clip = next;
                match (&clip, output.as_mut()) {
                    (Some(c), Some(stream)) => stream.replace(c.clone()),
                    (Some(_), None) => open_audio = cap.is_some(),
                    (None, _) => {
                        fade(&mut output);
                        listen = false;
                        stats.lock().listen = false;
                    }
                }
                stats.lock().audio = name;
                None
            }
            Some(Command::Forget(name)) => {
                Arc::make_mut(&mut settings.lock().references).remove(&name);
                None
            }
            other => other,
        };
        if matches!(cmd, Some(Command::Save)) {
            save_time = Instant::now() - Duration::from_secs(1);
            cmd = None;
        }
        if let Some(c) = cmd {
            if !matches!(c, Command::Stop | Command::Quit) {
                stats.lock().error.clear()
            }
            fade(&mut output);
            listen = false;
            if let Some(c) = cap.take() {
                let _ = c.stop();
            }
            *slot.lock() = Slot::default();
            filter = Filter::default();
            shift = Shift::default();
            visibility = Visibility::default();
            seen_hud = None;
            last = None;
            reading = None;
            count = 0;
            stamp = Instant::now();
            {
                let mut st = stats.lock();
                *st = Stats {
                    error: st.error.clone(),
                    audio: st.audio.clone(),
                    ..Default::default()
                };
            }
            match c {
                Command::Quit => {
                    let s = settings.lock().clone();
                    if s != saved {
                        let _ = s.save();
                    }
                    break;
                }
                Command::Stop | Command::Save => (),
                Command::Start => {
                    let name = settings.lock().source.clone();
                    match capture::open(
                        &name,
                        Feed {
                            slot: slot.clone(),
                            wake: wake.clone(),
                            settings: settings.clone(),
                        },
                    ) {
                        Ok(c) => cap = Some(c),
                        Err(e) => report(&stats, e.to_string()),
                    }
                }
                Command::Listen => listen = clip.is_some(),
                Command::Switch(..) | Command::Forget(_) => unreachable!(),
            }
            open_audio = listen || cap.is_some();
        }
        if open_audio && let Some(clip) = &clip {
            meter = Arc::new(Meter::default());
            match Output::open(clip.clone(), meter.clone()) {
                Ok(o) => output = Some(o),
                Err(e) => {
                    listen = false;
                    report(
                        &stats,
                        format!("Sprawdź urządzenie audio i uruchom ponownie. {e}"),
                    )
                }
            }
        }
        {
            let mut st = stats.lock();
            st.active = cap.is_some();
            st.listen = listen;
        }
        let s = settings.lock().clone();
        if save_time.elapsed().as_millis() > 350 {
            save_time = Instant::now();
            if s != saved {
                match s.save() {
                    Ok(()) => saved = s.clone(),
                    Err(e) => report(&stats, format!("Błąd zapisu ustawień. {e}")),
                }
            }
        }
        if s.guard != previous.guard
            || s.hud != previous.hud
            || s.roi != previous.roi
            || s.source != previous.source
        {
            visibility = Visibility::default();
            seen_hud = None;
        }
        if s.roi != previous.roi
            || s.mode != previous.mode
            || s.start != previous.start
            || s.end != previous.end
            || s.reverse != previous.reverse
            || s.center != previous.center
            || s.color != previous.color
            || s.adaptive != previous.adaptive
            || s.min != previous.min
            || s.max != previous.max
        {
            filter = Filter::default();
            shift = Shift::default();
            reading = None;
            last = None;
            if s.roi != previous.roi {
                stats.lock().preview = None;
            }
        }
        previous.clone_from(&s);
        let _ = frames.recv_timeout(Duration::from_millis(if cap.is_some() { 6 } else { 20 }));
        let shot = slot.lock().latest.take();
        if let Some(frame) = shot
            && frame.roi == s.roi
            && frame.time.elapsed().as_millis() < 250
        {
            count += 1;
            if s.roi.is_some() {
                let raw = rpm_detector::detect(&frame.image, &s);
                if s.guard
                    && seen_hud.is_none_or(|t| {
                        frame.time.saturating_duration_since(t) >= Duration::from_millis(45)
                    })
                {
                    visibility.check(edges(&frame.image), s.hud.as_deref(), raw.is_some());
                    seen_hud = Some(frame.time);
                }
                if visibility.visible != Some(false)
                    && visibility.score.is_none_or(|score| score >= 0.18)
                    && let Some(r) = raw.and_then(|r| filter.update(r, &s, frame.time))
                {
                    shift.push(frame.time, r.raw, s.max, s.hold_ms);
                    reading = Some(r);
                    last = Some(frame.time);
                }
            }
            let ms = frame.time.elapsed().as_secs_f32() * 1000.;
            let show = matches!(s.tab, 1 | 3) && preview.elapsed().as_millis() >= 80;
            let mut st = stats.lock();
            st.ms = ms;
            st.size = frame.size;
            if show {
                preview = Instant::now();
                st.preview = Some(Arc::new(frame.image))
            } else {
                slot.lock().spare = frame.image.into_raw();
            }
        }
        let age = last.map(|t| t.elapsed());
        let now = Instant::now();
        let cabin = mode.load(Relaxed);
        let hidden = visibility.visible == Some(false);
        let envelope = age.map_or(0., |elapsed| {
            if hidden {
                signal_gain(elapsed + Duration::from_millis(280))
            } else {
                signal_gain(elapsed)
            }
        });
        let (sound_rpm, shifting) =
            reading.map_or((0., false), |r| shift.sound(now, r.rpm, s.hold_ms));
        if envelope <= 0. && reading.take().is_some() {
            stats.lock().losses += 1;
        }
        if let Some(o) = output.as_mut() {
            let rate = if listen {
                1.
            } else {
                reading.map_or(f32::from_bits(meter.rate.load(Relaxed)).max(s.low), |_| {
                    (sound_rpm / s.reference.max(1.)).clamp(s.low, s.high)
                })
            };
            o.drive(
                rate,
                s.volume / 100. * if listen { 1. } else { envelope },
                if cabin { s.cabin_mix / 100. } else { 0. },
            );
        }
        let mut st = stats.lock();
        st.shifting = shifting && !hidden;
        st.shifts = shift.count;
        st.cabin = cabin;
        st.visible = if seen_hud.is_some_and(|t| t.elapsed() < Duration::from_millis(600)) {
            visibility.visible
        } else {
            None
        };
        st.hud_score = st.visible.and(visibility.score);
        st.reading = if hidden { None } else { reading };
        st.age_ms = age.map(|v| v.as_millis() as u64);
        st.late_audio = meter.late.load(Relaxed);
        st.rate = if output.is_some() {
            f32::from_bits(meter.rate.load(Relaxed))
        } else {
            0.
        };
        if stamp.elapsed().as_secs_f32() >= 0.75 {
            st.fps = count as f32 / stamp.elapsed().as_secs_f32();
            count = 0;
            stamp = Instant::now();
            if st.fps == 0. {
                st.preview = None;
                st.size = (0, 0);
            }
        }
    }
}

#[test]
fn dropout_envelope() {
    let mut last = 1.;
    for ms in 0..=700 {
        let g = signal_gain(Duration::from_millis(ms));
        if ms <= 320 {
            assert_eq!(g, 1.);
        }
        assert!(g <= last && last - g < 0.006);
        last = g;
    }
    assert_eq!(last, 0.);
}
