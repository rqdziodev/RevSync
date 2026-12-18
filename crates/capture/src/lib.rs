use image::RgbaImage;
use parking_lot::Mutex;
use std::{
    sync::{Arc, mpsc::SyncSender},
    time::{Duration, Instant},
};
use windows_capture::{
    capture::{CaptureControl, Context, GraphicsCaptureApiHandler},
    frame::Frame,
    graphics_capture_api::InternalCaptureControl,
    monitor::Monitor,
    settings::*,
    window::Window,
};
enum Source {
    Display(Monitor),
    App(Window),
}
fn list() -> Vec<(String, Source)> {
    let mut v = vec![];
    for (i, m) in Monitor::enumerate()
        .unwrap_or_default()
        .into_iter()
        .enumerate()
    {
        v.push((
            format!("Monitor {} · {}", i + 1, m.name().unwrap_or_default()),
            Source::Display(m),
        ))
    }
    for w in Window::enumerate().unwrap_or_default() {
        if let Ok(name) = w.title()
            && !name.is_empty()
            && name != "RevSync"
        {
            let base = format!("Okno · {name}");
            let mut label = base.clone();
            let mut i = 1;
            while v.iter().any(|(l, _)| l == &label) {
                i += 1;
                label = format!("{base} ({i})")
            }
            v.push((label, Source::App(w)));
        }
    }
    v.sort_by_key(|(name, _)| !name.to_lowercase().contains("roblox"));
    v
}
pub fn sources() -> Vec<String> {
    list().into_iter().map(|x| x.0).collect()
}
pub struct Shot {
    pub image: RgbaImage,
    pub scene: Option<(f32, RgbaImage)>,
    pub time: Instant,
    pub size: (u32, u32),
    pub roi: Option<[f32; 4]>,
}
#[derive(Default)]
pub struct Slot {
    pub latest: Option<Shot>,
    pub spare: Vec<u8>,
}
pub struct Feed {
    pub slot: Arc<Mutex<Slot>>,
    pub wake: SyncSender<()>,
    pub settings: Arc<Mutex<config::Settings>>,
}
pub struct Handler {
    feed: Feed,
    deadline: Option<Instant>,
    scene_time: Option<Instant>,
}
impl GraphicsCaptureApiHandler for Handler {
    type Flags = Feed;
    type Error = anyhow::Error;
    fn new(ctx: Context<Feed>) -> anyhow::Result<Self> {
        Ok(Self {
            feed: ctx.flags,
            deadline: None,
            scene_time: None,
        })
    }
    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        _: InternalCaptureControl,
    ) -> anyhow::Result<()> {
        let now = Instant::now();
        let (roi, fps, camera_y, sample_view) = {
            let s = self.feed.settings.lock();
            (
                s.roi,
                s.fps,
                s.camera_y,
                s.tab == 4 || (s.inside.is_some() && s.outside.is_some() && s.cabin_mix > 0.),
            )
        };
        let interval = Duration::from_secs_f32(1.0 / if roi.is_some() { fps } else { 12. });
        let deadline = self.deadline.unwrap_or(now);
        if now + Duration::from_micros(450) < deadline
            && deadline < now + interval + Duration::from_millis(1)
        {
            return Ok(());
        }
        self.deadline = Some(if now > deadline + interval || deadline > now + interval {
            now + interval
        } else {
            deadline + interval
        });
        let (w, h) = (frame.width(), frame.height());
        let [x, y, a, b] = roi.unwrap_or([0., 0., 1., 1.]);
        let (x, y, a, b) = (
            (x * w as f32) as u32,
            (y * h as f32) as u32,
            (a * w as f32) as u32,
            (b * h as f32) as u32,
        );
        if a <= x || b <= y {
            return Ok(());
        }
        // A separate low-frequency crop keeps camera recognition off the RPM path
        // on most frames. Failure here must not interrupt the tachometer.
        let scene = if sample_view
            && roi.is_some()
            && self
                .scene_time
                .is_none_or(|t| now - t >= Duration::from_millis(150))
        {
            self.scene_time = Some(now);
            scene_crop(frame, w, h, camera_y).map(|p| (camera_y, p))
        } else {
            None
        };
        let mut buf = frame.buffer_crop(x, y, a, b)?;
        let pitch = buf.row_pitch() as usize;
        let width = (a - x) as usize * 4;
        let mut bytes = std::mem::take(&mut self.feed.slot.lock().spare);
        bytes.clear();
        bytes.reserve(width * (b - y) as usize);
        for row in buf
            .as_raw_buffer()
            .chunks_exact(pitch)
            .take((b - y) as usize)
        {
            bytes.extend_from_slice(&row[..width]);
        }
        if let Some(image) = RgbaImage::from_raw(a - x, b - y, bytes) {
            let mut slot = self.feed.slot.lock();
            if let Some(old) = slot.latest.replace(Shot {
                image,
                time: now,
                scene,
                size: (w, h),
                roi,
            }) {
                slot.spare = old.image.into_raw();
            }
            drop(slot);
            let _ = self.feed.wake.try_send(());
        }
        Ok(())
    }
}
fn scene_crop(frame: &mut Frame, w: u32, h: u32, percent: f32) -> Option<RgbaImage> {
    let y = (h as f32 * percent / 100.) as u32;
    let (left, right, top, bottom) = (w * 28 / 100, w * 72 / 100, y - h / 10, y + h / 10);
    if right - left < 128 || bottom - top < 48 {
        return None;
    }
    let mut buffer = frame.buffer_crop(left, top, right, bottom).ok()?;
    let pitch = buffer.row_pitch() as usize;
    let bytes = buffer.as_raw_buffer();
    Some(RgbaImage::from_fn(128, 48, |x, y| {
        let i = ((2 * y + 1) * (bottom - top) / 96) as usize * pitch
            + ((2 * x + 1) * (right - left) / 256) as usize * 4;
        image::Rgba([bytes[i], bytes[i + 1], bytes[i + 2], 255])
    }))
}
pub type Control = CaptureControl<Handler, anyhow::Error>;
pub fn open(name: &str, feed: Feed) -> anyhow::Result<Control> {
    let (_, src) = list().into_iter().find(|x| x.0 == name).ok_or_else(|| {
        anyhow::anyhow!("Źródło niedostępne. Otwórz grę i wybierz okno ponownie.")
    })?;
    macro_rules! start {
        ($src:expr) => {
            Handler::start_free_threaded(Settings::new(
                $src,
                CursorCaptureSettings::Default,
                DrawBorderSettings::Default,
                SecondaryWindowSettings::Default,
                MinimumUpdateIntervalSettings::Default,
                DirtyRegionSettings::Default,
                ColorFormat::Rgba8,
                feed,
            ))
            .map_err(|e| {
                anyhow::anyhow!("Przechwytywanie niedostępne. Sprawdź uprawnienia Windows. {e:?}")
            })
        };
    }
    match src {
        Source::Display(m) => start!(m),
        Source::App(w) => start!(w),
    }
}
#[test]
#[ignore = "Wymaga uruchomionego okna RevSync"]
fn live_window() {
    let window = Window::enumerate()
        .unwrap()
        .into_iter()
        .find(|w| w.title().unwrap_or_default() == "RevSync")
        .unwrap();
    let (wake, frames) = std::sync::mpsc::sync_channel(1);
    let slot = Arc::new(Mutex::new(Slot::default()));
    let feed = Feed {
        slot: slot.clone(),
        wake,
        settings: Arc::new(Mutex::new(config::Settings {
            roi: Some([0.1, 0.1, 0.9, 0.9]),
            tab: 4,
            ..Default::default()
        })),
    };
    let c = Handler::start_free_threaded(Settings::new(
        window,
        CursorCaptureSettings::Default,
        DrawBorderSettings::Default,
        SecondaryWindowSettings::Default,
        MinimumUpdateIntervalSettings::Default,
        DirtyRegionSettings::Default,
        ColorFormat::Rgba8,
        feed,
    ))
    .unwrap();
    let result = frames.recv_timeout(Duration::from_secs(8));
    c.stop().unwrap();
    result.unwrap();
    let frame = slot.lock().latest.take().unwrap();
    println!("WGC {:?} -> {:?}", frame.size, frame.image.dimensions());
    assert!(frame.image.width() < frame.size.0);
    assert_eq!(frame.scene.unwrap().1.dimensions(), (128, 48));
    assert!(frame.image.pixels().any(|p| p[1] > 100));
}
