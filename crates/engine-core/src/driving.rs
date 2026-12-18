use image::RgbaImage;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

/// Use a short window of actual readings. Only the sound follows this
/// envelope. The tachometer still reports the current image measurement.
#[derive(Default)]
pub struct Shift {
    history: VecDeque<(Instant, f32)>,
    event: Option<(Instant, f32)>,
    pub count: u32,
}
impl Shift {
    pub fn push(&mut self, now: Instant, rpm: f32, max: f32, hold: f32) {
        if hold == 0. {
            self.history.clear();
            self.event = None;
            return;
        }
        if self
            .history
            .back()
            .is_some_and(|(t, _)| now.duration_since(*t) > Duration::from_millis(95))
        {
            self.history.clear();
        }
        while self
            .history
            .front()
            .is_some_and(|(t, _)| now.duration_since(*t) > Duration::from_millis(115))
        {
            self.history.pop_front();
        }
        if let Some(&(_, peak)) = self.history.iter().max_by(|a, b| a.1.total_cmp(&b.1))
            && peak >= 0.62 * max
            && (0.42..=0.81).contains(&(rpm / peak))
            && peak - rpm >= max * 0.17
            && self
                .history
                .iter()
                .filter(|(_, r)| *r >= peak * 0.945)
                .count()
                >= 2
            && self
                .event
                .is_none_or(|(t, _)| now.duration_since(t) > Duration::from_millis(450))
        {
            self.event = Some((now, peak));
            self.count += 1;
            self.history.clear();
        }
        self.history.push_back((now, rpm));
    }
    pub fn sound(&self, now: Instant, rpm: f32, hold: f32) -> (f32, bool) {
        let Some((at, peak)) = self.event else {
            return (rpm, false);
        };
        let ms = now.saturating_duration_since(at).as_secs_f32() * 1000.;
        if hold <= 0. || ms >= hold + 70. {
            return (rpm, false);
        }
        let t = ((ms - hold) / 70.).clamp(0., 1.);
        (peak + (rpm - peak) * t * t * (3. - 2. * t), true)
    }
}

// Only coarse luminance and colour differences survive calibration.
pub fn features(image: &RgbaImage) -> Vec<f32> {
    let mut cells = [[0f32; 3]; 32];
    for (x, y, p) in image.enumerate_pixels() {
        let index = ((y * 4 / image.height()) * 8 + x * 8 / image.width()) as usize;
        for (c, v) in cells[index].iter_mut().zip(p.0) {
            *c += v as f32;
        }
    }
    let area = (image.width() * image.height()) as f32 / 32.;
    let mut mean = 0.;
    for c in &mut cells {
        let [r, g, b] = c.map(|x| x / area);
        *c = [(r + 2. * g + b) * 0.25, (r - g) * 0.65, (b - g) * 0.65];
        mean += c[0] / 32.;
    }
    cells
        .into_iter()
        .flat_map(|[y, r, b]| [y - 0.88 * mean, r, b])
        .collect()
}
pub fn distance(a: &[f32], b: &[f32]) -> f32 {
    (a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f32>() / 32.).sqrt()
}
#[derive(Default)]
pub struct Camera {
    pub cabin: bool,
    pub score: Option<f32>,
    votes: i8,
    last: Option<Instant>,
}
impl Camera {
    pub fn update(&mut self, now: Instant, scene: &[f32], outside: &[f32], inside: &[f32]) {
        let sep = distance(outside, inside);
        if sep < 10. {
            *self = Self::default();
            return;
        }
        let a = distance(scene, outside);
        let b = distance(scene, inside);
        let score = (a - b) / (a + b).max(1.);
        self.score = Some(score);
        if a.min(b) > sep * 1.25 || score.abs() < 0.12 {
            self.votes = 0;
            return;
        }
        self.last = Some(now);
        let vote = if score > 0. { 1 } else { -1 };
        if self.votes.signum() != vote {
            self.votes = 0;
        }
        self.votes = (self.votes + vote).clamp(-3, 3);
        if self.votes.abs() == 3 {
            self.cabin = self.votes > 0;
        }
    }
    pub fn expire(&mut self, now: Instant) {
        if self
            .last
            .is_some_and(|t| now.saturating_duration_since(t) > Duration::from_secs(2))
        {
            *self = Self::default()
        }
    }
}

// Signed gradients describe stationary scale and bezel details without
// retaining screenshot pixels. Compare only edges in the reference.
pub fn edges(image: &RgbaImage) -> Vec<i8> {
    let (w, h) = image.dimensions();
    let lum = |x: u32, y: u32| {
        let p = image.get_pixel(x.min(w - 1), y.min(h - 1));
        (p[0] as i32 + 2 * p[1] as i32 + p[2] as i32) / 4
    };
    let mut v = Vec::with_capacity(768);
    for j in 0..16 {
        for i in 0..24 {
            let (x, y) = ((2 * i + 1) * w / 48, (2 * j + 1) * h / 32);
            let (dx, dy) = ((w / 64).max(1), (h / 48).max(1));
            for diff in [
                lum(x + dx, y) - lum(x.saturating_sub(dx), y),
                lum(x, y + dy) - lum(x, y.saturating_sub(dy)),
            ] {
                v.push(if diff.abs() < 26 {
                    0
                } else {
                    diff.signum() as i8
                });
            }
        }
    }
    v
}
pub fn usable(v: &[i8]) -> bool {
    v.iter().filter(|&&e| e != 0).count() >= 18
}
#[derive(Default)]
pub struct Visibility {
    auto: Option<Vec<i8>>,
    candidate: Option<Vec<i8>>,
    pub visible: Option<bool>,
    pub score: Option<f32>,
    votes: i8,
}
fn similarity(a: &[i8], b: &[i8]) -> f32 {
    let mut n = 0;
    let mut total = 0;
    for (&x, &y) in a.iter().zip(b) {
        if x != 0 {
            n += 1;
            total += i32::from(x * y);
        }
    }
    total as f32 / n.max(1) as f32
}
impl Visibility {
    pub fn check(&mut self, frame: Vec<i8>, saved: Option<&[i8]>, has_rpm: bool) {
        if let Some(reference) = saved.or(self.auto.as_deref()) {
            let score = similarity(reference, &frame);
            self.score = Some(score);
            let vote = if score > 0.29 {
                1
            } else if score < 0.18 {
                -1
            } else {
                0
            };
            if self.votes.signum() != vote {
                self.votes = 0
            }
            self.votes = (self.votes + vote).clamp(-3, 3);
            if self.votes.abs() == 3 {
                self.visible = Some(self.votes > 0)
            }
        } else if has_rpm && usable(&frame) {
            if let Some(mut seed) = self.candidate.take() {
                for (a, b) in seed.iter_mut().zip(&frame) {
                    if a != b {
                        *a = 0
                    }
                }
                if usable(&seed) {
                    self.auto = Some(seed);
                    self.visible = Some(true);
                    return;
                }
            }
            self.candidate = Some(frame);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shift_holds_then_releases() {
        for low in [4000., 5000.] {
            let mut shift = Shift::default();
            let t = Instant::now();
            for (i, r) in [6850., 7000., low].into_iter().enumerate() {
                shift.push(t + Duration::from_millis(i as u64 * 16), r, 8000., 95.)
            }
            assert_eq!(
                shift.sound(t + Duration::from_millis(70), low, 95.),
                (7000., true)
            );
            assert_eq!(
                shift.sound(t + Duration::from_millis(220), low, 95.),
                (low, false)
            );
            assert_eq!(shift.count, 1);
        }
    }
    #[test]
    fn braking_and_lost_frames() {
        let mut shift = Shift::default();
        let t = Instant::now();
        for i in 0..=20 {
            shift.push(
                t + Duration::from_millis(i * 30),
                7000. - i as f32 * 100.,
                8000.,
                95.,
            )
        }
        shift.push(t + Duration::from_secs(1), 3100., 8000., 95.);
        assert_eq!(shift.count, 0)
    }
    #[test]
    fn camera_needs_consistent_votes() {
        let mut c = Camera::default();
        let t = Instant::now();
        let outside = features(&RgbaImage::from_fn(128, 48, |x, _| {
            image::Rgba([if x < 64 { 40 } else { 140 }; 4])
        }));
        let inside = features(&RgbaImage::from_fn(128, 48, |_, y| {
            image::Rgba([if y < 24 { 155 } else { 25 }; 4])
        }));
        c.update(t, &inside, &outside, &inside);
        assert!(!c.cabin);
        for _ in 0..3 {
            c.update(t, &inside, &outside, &inside)
        }
        assert!(c.cabin);
        for _ in 0..3 {
            c.update(t, &outside, &outside, &inside)
        }
        assert!(!c.cabin);
    }
    #[test]
    fn disappearance_and_return() {
        let mut v = Visibility::default();
        let face = edges(&RgbaImage::from_fn(240, 160, |x, y| {
            image::Rgba([if (x / 5 + y / 8) % 2 == 0 { 220 } else { 50 }; 4])
        }));
        assert!(usable(&face));
        for _ in 0..3 {
            v.check(face.clone(), None, true)
        }
        for _ in 0..3 {
            v.check(vec![0; 768], None, true)
        }
        assert_eq!(v.visible, Some(false));
        for _ in 0..3 {
            v.check(face.clone(), None, false)
        }
        assert_eq!(v.visible, Some(true));
    }
}
