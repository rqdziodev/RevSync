use config::{Mode, Settings};
use image::RgbaImage;
use std::{f32::consts::TAU, time::Instant};
#[derive(Clone, Copy, Debug)]
pub struct Reading {
    pub pos: f32,
    pub confidence: f32,
    pub raw: f32,
    pub rpm: f32,
}
// WGC delivers the composited scene. Removing common luminance makes the
// direction of the chroma vector stable across changes in neutral backgrounds.
#[inline]
fn chroma([r, g, b]: [f32; 3]) -> [f32; 3] {
    [r - g, g - b, b - r]
}
#[inline]
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline]
fn aligned(v: [f32; 3], axis: [f32; 3], cos2: f32, min: f32) -> bool {
    let mag = dot(v, v);
    let proj = dot(v, axis);
    mag >= min * min && proj > 0. && proj * proj >= cos2 * mag
}
#[inline]
fn rgb(p: &image::Rgba<u8>) -> [f32; 3] {
    [p[0] as f32, p[1] as f32, p[2] as f32]
}
pub fn detect(img: &RgbaImage, s: &Settings) -> Option<Reading> {
    let (w, h) = img.dimensions();
    if w < 4 || h < 4 {
        return None;
    }
    let (w, h) = ((w - 1) as f32, (h - 1) as f32);
    let base = s.color.map(f32::from);
    let hue = chroma(base);
    let strength = dot(hue, hue).sqrt();
    let axis = hue.map(|x| x / strength.max(1.));
    let colored = strength > 42.;
    let cos2 = (0.91 - s.tolerance * 0.0016).max(0.65);
    let at = |x: f32, y: f32| {
        img.get_pixel(x.round().clamp(0., w) as u32, y.round().clamp(0., h) as u32)
    };
    let matches = |x: f32, y: f32| -> f32 {
        if x < 0. || y < 0. || x > w || y > h {
            return 0.;
        }
        let p = at(x, y);
        if s.adaptive && colored {
            return f32::from(aligned(
                chroma(rgb(p)),
                axis,
                cos2,
                (strength * 0.14).clamp(21., 45.),
            ));
        }
        let tolerance = if s.adaptive {
            s.tolerance.max(26.)
        } else {
            s.tolerance
        };
        f32::from(
            p.0.iter()
                .zip(s.color)
                .all(|(&a, b)| a.abs_diff(b) <= tolerance as u8),
        )
    };
    let [cx, cy] = [s.center[0] * w, s.center[1] * h];
    let polar = |[x, y]: [f32; 2]| {
        let (x, y) = (x * w - cx, y * h - cy);
        (y.atan2(x), x.hypot(y))
    };
    let (a, r) = polar(s.start);
    let (b, q) = polar(s.end);
    let sign = if s.reverse { -1. } else { 1. };
    let sweep = ((b - a) * sign).rem_euclid(TAU);
    let radius = (r + q) * 0.5;
    // For a translucent hand, compare with both flanks of the same ray.
    // Reject one-sided edges. A local estimate also works for white/grey hands.
    let side = (radius * 0.062).clamp(3., 11.);
    let contrast = |x: f32, y: f32, dx: f32, dy: f32| {
        if x < 0. || y < 0. || x > w || y > h {
            return false;
        }
        let p = rgb(at(x, y));
        let a = rgb(at(x + dx, y + dy));
        let b = rgb(at(x - dx, y - dy));
        let bg = std::array::from_fn::<_, 3, _>(|i| 0.5 * (a[i] + b[i]));
        let diff = std::array::from_fn(|i| p[i] - bg[i]);
        let edge = std::array::from_fn(|i| a[i] - b[i]);
        let energy = dot(diff, diff);
        if energy < 420. || energy < 0.42 * dot(edge, edge) {
            return false;
        }
        let expected = std::array::from_fn(|i| base[i] - bg[i]);
        if colored {
            aligned(chroma(diff), axis, 0.78, 24.)
                || (dot(expected, expected) > 2500.
                    && aligned(
                        diff,
                        expected.map(|v| v / dot(expected, expected).sqrt()),
                        0.92,
                        27.,
                    ))
        } else {
            let lum = diff.iter().sum::<f32>() / 3.;
            let direction = if base[0] + base[1] + base[2] > 382. {
                1.
            } else {
                -1.
            };
            lum * direction > 14. && dot(chroma(diff), chroma(diff)) < energy * 0.8
        }
    };
    let length = match s.mode {
        Mode::Horizontal => (s.end[0] - s.start[0]).abs() * w,
        Mode::Vertical => (s.end[1] - s.start[1]).abs() * h,
        _ => radius * sweep,
    };
    if length < 3. {
        return None;
    }
    let n = (length.round() as usize).clamp(4, 720);
    let mut scores = [0f32; 721];
    let threshold = (0.56 - 0.005 * s.sensitivity).max(if s.adaptive && s.mode == Mode::Needle {
        0.16
    } else {
        0.06
    });
    for (i, score) in scores[..=n].iter_mut().enumerate() {
        let t = i as f32 / n as f32;
        let u = if s.reverse { 1. - t } else { t };
        let (sin, cos) = (a + sign * sweep * t).sin_cos();
        let mut inner_hits = 0;
        for k in 0..21 {
            let f = k as f32 / 20.;
            let rad = radius
                * if s.mode == Mode::Needle {
                    0.18 + 0.82 * f
                } else {
                    0.92 + 0.16 * f
                };
            let hit = match s.mode {
                Mode::Horizontal => matches(w * (s.start[0] + u * (s.end[0] - s.start[0])), f * h),
                Mode::Vertical => matches(f * w, h * (s.start[1] + u * (s.end[1] - s.start[1]))),
                Mode::Needle => {
                    let (x, y) = (cx + cos * rad, cy + sin * rad);
                    // Give a thin needle a one-pixel margin for axis alignment and antialiasing.
                    if s.adaptive && contrast(x, y, -sin * side, cos * side) {
                        1.
                    } else if matches(x, y) > 0. && s.adaptive {
                        0.65
                    } else if matches(x, y) > 0. {
                        1.
                    } else {
                        0.56 * matches(x - sin, y + cos).max(matches(x + sin, y - cos))
                    }
                }
                Mode::Arc => matches(cx + cos * rad, cy + sin * rad),
            };
            *score += hit / 21.;
            if k < 13 && hit > 0. {
                inner_hits += 1;
            }
        }
        // A tick on the outer rim alone cannot identify a needle.
        if s.mode == Mode::Needle && inner_hits < 2 {
            *score = 0.;
        }
    }
    let (pos, confidence) = if s.mode == Mode::Needle {
        let (idx, &peak) = scores[..=n]
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))?;
        if peak < threshold {
            return None;
        }
        let mut mass = 0.;
        let mut sum = 0.;
        for (i, &v) in scores[..=n].iter().enumerate() {
            if i.abs_diff(idx) > n / 15 + 2 {
                if v >= peak * 0.88 {
                    return None;
                }
            } else if v > peak * 0.55 {
                mass += v;
                sum += v * i as f32;
            }
        }
        (sum / mass / n as f32, peak)
    } else {
        let (mut last, mut hits, mut mass) = (0, 0, 0.);
        for (i, &v) in scores[..=n].iter().enumerate() {
            if i > last + 2 + n / 50 {
                break;
            }
            if v >= threshold {
                hits += 1;
                last = i;
                mass += v
            }
        }
        if hits < 2 || hits * 4 < (last + 1) * 3 {
            return None;
        }
        (last as f32 / n as f32, mass / (last + 1) as f32)
    };
    let raw = s.min + pos * (s.max - s.min);
    Some(Reading {
        pos,
        confidence: confidence.min(1.),
        raw,
        rpm: raw,
    })
}
#[derive(Default)]
pub struct Filter {
    prev: Option<(Instant, f32)>,
    candidate: Option<f32>,
}
impl Filter {
    pub fn update(&mut self, mut r: Reading, s: &Settings, now: Instant) -> Option<Reading> {
        if let Some((then, prev)) = self.prev {
            let dt = now.duration_since(then).as_secs_f32();
            if dt < 0.34 {
                let delta = (r.raw - prev) / (s.max - s.min);
                if delta.abs() > 0.38 && self.candidate.is_none_or(|v| (v - r.pos).abs() > 0.09) {
                    self.candidate = Some(r.pos);
                    return None;
                }
                let tau = if delta.abs() < 0.012 {
                    s.smooth * 1.6
                } else if delta < -0.10 {
                    s.smooth.min(10.)
                } else {
                    s.smooth
                };
                r.rpm = prev + (r.raw - prev) * (1. - (-1000. * dt / tau.max(0.01)).exp());
            }
        }
        self.candidate = None;
        self.prev = Some((now, r.rpm));
        Some(r)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bars() {
        for mode in [Mode::Horizontal, Mode::Vertical] {
            let mut s = Settings {
                mode,
                start: [0., 0.],
                end: [1., 1.],
                ..Default::default()
            };
            let mut im = RgbaImage::new(101, 101);
            assert!(detect(&im, &s).is_none());
            s.color = [255, 0, 0];
            for (x, y, p) in im.enumerate_pixels_mut() {
                if (if mode == Mode::Horizontal { x } else { y }) <= 40 {
                    *p = image::Rgba([255, 0, 0, 255]);
                }
            }
            assert_eq!(detect(&im, &s).unwrap().raw, 3200.);
        }
    }
    #[test]
    fn dials() {
        for mode in [Mode::Needle, Mode::Arc] {
            let s = Settings {
                mode,
                start: [0., 0.5],
                end: [1., 0.5],
                ..Default::default()
            };
            let mut im = RgbaImage::new(201, 201);
            for (x, y, p) in im.enumerate_pixels_mut() {
                let (x, y) = (x as f32 - 100., y as f32 - 100.);
                if y < 0.
                    && if mode == Mode::Needle {
                        x.abs() < 2.
                    } else {
                        x <= 0. && x.hypot(y) > 95.
                    }
                {
                    *p = image::Rgba([245, 45, 36, 255]);
                }
            }
            assert!((detect(&im, &s).unwrap().pos - 0.5).abs() < 0.02);
        }
    }
}
#[test]
fn shift_and_outlier() {
    let s = Settings::default();
    let mut filter = Filter::default();
    let time = Instant::now();
    let input = |pos: f32| Reading {
        pos,
        confidence: 1.,
        raw: pos * s.max,
        rpm: pos * s.max,
    };
    let tick = |ms| time + std::time::Duration::from_millis(ms);
    assert_eq!(filter.update(input(0.9), &s, time).unwrap().rpm, 7200.);
    assert!(filter.update(input(0.2), &s, tick(10)).is_none());
    assert_eq!(filter.update(input(0.9), &s, tick(20)).unwrap().rpm, 7200.);
    assert!(filter.update(input(0.4), &s, tick(30)).is_none());
    let shift = filter.update(input(0.41), &s, tick(40)).unwrap();
    assert!(shift.rpm > shift.raw && shift.rpm < 4000.);
    assert_eq!(filter.update(input(0.1), &s, tick(500)).unwrap().rpm, 800.);
}

#[test]
fn analog_dial_with_matching_ticks() {
    let mut cfg = Settings {
        mode: Mode::Needle,
        center: [0.5, 0.5],
        start: [0.2, 0.8],
        end: [0.8, 0.8],
        sensitivity: 98.,
        ..Default::default()
    };
    let mut face = RgbaImage::new(201, 201);
    let red = image::Rgba([245, 45, 36, 255]);
    for (x, y, p) in face.enumerate_pixels_mut() {
        let (dx, dy) = (x as f32 - 100., y as f32 - 100.);
        if (63.0..=86.).contains(&dx.hypot(dy)) && (dy.atan2(dx) * 12.).sin().abs() < 0.17 {
            *p = red;
        }
    }
    assert!(detect(&face, &cfg).is_none());
    for reverse in [false, true] {
        if reverse {
            std::mem::swap(&mut cfg.start, &mut cfg.end);
        }
        cfg.reverse = reverse;
        for pos in [0.0, 0.2, 0.5, 0.78, 1.0] {
            let angle = std::f32::consts::PI
                * if reverse {
                    0.25 - 1.5 * pos
                } else {
                    0.75 + 1.5 * pos
                };
            let mut dial = face.clone();
            for (x, y, p) in dial.enumerate_pixels_mut() {
                let (dx, dy) = (x as f32 - 100., y as f32 - 100.);
                if (10.0..=76.).contains(&(dx * angle.cos() + dy * angle.sin()))
                    && (dy * angle.cos() - dx * angle.sin()).abs() < 1.8
                {
                    *p = red;
                }
            }
            let r = detect(&dial, &cfg).unwrap();
            assert!((r.raw - pos * cfg.max).abs() < 80., "{r:?} for {pos}");
        }
    }
}

#[test]
fn translucent_needle_on_changing_background() {
    let s = Settings {
        mode: Mode::Needle,
        start: [0., 0.5],
        end: [1., 0.5],
        color: [241, 54, 80],
        tolerance: 1.,
        sensitivity: 100.,
        ..Default::default()
    };
    for bg in [
        [14, 14, 14],
        [185, 185, 185],
        [38, 99, 148],
        [60, 128, 64],
        [245, 241, 235],
    ] {
        let mut im = RgbaImage::from_pixel(201, 201, image::Rgba([bg[0], bg[1], bg[2], 255]));
        assert!(detect(&im, &s).is_none());
        for (x, y, p) in im.enumerate_pixels_mut() {
            if (99..=101).contains(&x) && (9..90).contains(&y) {
                for i in 0..3 {
                    p[i] = (0.45 * s.color[i] as f32 + 0.55 * bg[i] as f32) as u8;
                }
            }
        }
        let r = detect(&im, &s).expect("translucent hand");
        assert!((r.pos - 0.5).abs() < 0.015, "{r:?}");
    }
}
#[test]
fn translucent_white_hand() {
    let s = Settings {
        mode: Mode::Needle,
        start: [0., 0.5],
        end: [1., 0.5],
        color: [240; 3],
        ..Default::default()
    };
    let mut im = RgbaImage::from_pixel(161, 161, image::Rgba([91, 91, 91, 255]));
    for y in 8..71 {
        im.put_pixel(80, y, image::Rgba([157, 157, 157, 255]));
    }
    assert!((detect(&im, &s).unwrap().pos - 0.5).abs() < 0.015);
}
