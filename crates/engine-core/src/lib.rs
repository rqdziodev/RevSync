mod driving;
use anyhow::Result;
use audio_engine::{Clip, Meter, Output};
pub use capture::sources;
use capture::{Feed, Slot};
use config::{Settings, dir};
use driving::{Camera, Shift, Visibility};
pub use driving::{distance, edges, features, usable};
use parking_lot::Mutex;
use rpm_detector::{Filter, Reading};
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, atomic::Ordering::Relaxed, mpsc},
    thread,
    time::{Duration, Instant},
};
#[derive(Default, Clone)]
pub struct Stats {
    pub active: bool,
    pub shifting: bool,
    pub shifts: u32,
    pub cabin: bool,
    pub camera_score: Option<f32>,
    pub scene: Option<(f32, Arc<image::RgbaImage>)>,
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
    Import(PathBuf),
    ResetAudio,
    Quit,
}
pub struct Engine {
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
        let handle = thread::spawn(move || worker(cfg, state, rx));
        Self {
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
fn install(path: PathBuf) -> Result<(Clip, String)> {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let clip = audio_engine::decode(&path)?;
    fs::create_dir_all(dir())?;
    let tmp = dir().join("import.tmp");
    fs::copy(path, &tmp)?;
    fs::rename(tmp, dir().join("sample.bin"))?;
    Ok((clip, name))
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
fn worker(settings: Arc<Mutex<Settings>>, stats: Arc<Mutex<Stats>>, rx: mpsc::Receiver<Command>) {
    let mut saved = settings.lock().clone();
    let mut clip = Arc::new(audio_engine::stock());
    if let Some(name) = &saved.audio {
        match audio_engine::restore(&dir().join("sample.bin"), std::path::Path::new(name)) {
            Ok(c) => clip = Arc::new(c),
            Err(e) => {
                settings.lock().audio = None;
                report(&stats, format!("Przywrócono dźwięk domyślny. {e}"))
            }
        }
    }
    stats.lock().audio = settings.lock().audio.clone();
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
    let mut camera = Camera::default();
    let mut seen_scene = None;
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
            camera = Camera::default();
            seen_scene = None;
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
                Command::Listen => listen = true,
                Command::Import(path) => match install(path) {
                    Ok((new, name)) => {
                        clip = Arc::new(new);
                        settings.lock().audio = Some(name.clone());
                        stats.lock().audio = Some(name)
                    }
                    Err(e) => report(&stats, format!("Nie udało się zaimportować dźwięku. {e}")),
                },
                Command::ResetAudio => {
                    clip = Arc::new(audio_engine::stock());
                    settings.lock().audio = None;
                    stats.lock().audio = None;
                    let _ = fs::remove_file(dir().join("sample.bin"));
                }
            }
            if listen || cap.is_some() {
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
        if s.camera_y != previous.camera_y
            || s.inside != previous.inside
            || s.outside != previous.outside
            || s.cabin_mix == 0. && previous.cabin_mix > 0.
        {
            camera = Camera::default();
            seen_scene = None;
            stats.lock().scene = None;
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
            if let Some((y, scene)) = frame.scene
                && y == s.camera_y
            {
                seen_scene = Some(frame.time);
                if s.cabin_mix > 0.
                    && let (Some(ext), Some(int)) = (&s.outside, &s.inside)
                {
                    camera.update(frame.time, &features(&scene), ext, int);
                }
                if s.tab == 4 {
                    stats.lock().scene = Some((y, Arc::new(scene)));
                }
            }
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
        camera.expire(now);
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
                if camera.cabin && !listen {
                    s.cabin_mix / 100.
                } else {
                    0.
                },
            );
        }
        let mut st = stats.lock();
        st.shifting = shifting && !hidden;
        st.shifts = shift.count;
        st.cabin = camera.cabin;
        st.camera_score = camera.score;
        st.visible = if seen_hud.is_some_and(|t| t.elapsed() < Duration::from_millis(600)) {
            visibility.visible
        } else {
            None
        };
        st.hud_score = st.visible.and(visibility.score);
        if s.tab != 4 || seen_scene.is_none_or(|t| t.elapsed() > Duration::from_millis(600)) {
            st.scene = None;
        }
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
