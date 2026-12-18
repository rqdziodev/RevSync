use super::{Mode, Point, Settings};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::io::Read;

// Keep the portable format independent of machine-specific Settings fields.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    revsync_profile: u8,
    mode: Mode,
    roi: [f32; 4],
    center: Point,
    start: Point,
    end: Point,
    reverse: bool,
    color: [u8; 3],
    tolerance: f32,
    adaptive: bool,
    sensitivity: f32,
    guard: bool,
    min_rpm: f32,
    max_rpm: f32,
    reference_rpm: f32,
    min_speed: f32,
    max_speed: f32,
    smoothing_ms: f32,
    shift_hold_ms: f32,
    hud: Option<Vec<i8>>,
}

impl Profile {
    pub fn export(s: &Settings) -> Result<String> {
        let p = Self {
            revsync_profile: 1,
            mode: s.mode,
            roi: s
                .roi
                .context("Najpierw zaznacz obszar licznika w zakładce Kalibracja.")?,
            center: s.center,
            start: s.start,
            end: s.end,
            reverse: s.reverse,
            color: s.color,
            tolerance: s.tolerance,
            adaptive: s.adaptive,
            sensitivity: s.sensitivity,
            guard: s.guard,
            min_rpm: s.min,
            max_rpm: s.max,
            reference_rpm: s.reference,
            min_speed: s.low,
            max_speed: s.high,
            smoothing_ms: s.smooth,
            shift_hold_ms: s.hold_ms,
            hud: s.hud.clone(),
        };
        p.validate()?;
        Ok(serde_json::to_string_pretty(&p)?)
    }

    pub fn read(reader: impl Read) -> Result<Self> {
        const LIMIT: u64 = 32768;
        let mut text = String::new();
        reader
            .take(LIMIT + 1)
            .read_to_string(&mut text)
            .context("Wymagany plik tekstowy UTF-8.")?;
        ensure!(text.len() <= LIMIT as usize, "Plik przekracza 32 KB.");
        let p: Self = serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .context("Nieprawidłowy format profilu RevSync.")?;
        p.validate()?;
        Ok(p)
    }

    fn validate(&self) -> Result<()> {
        ensure!(self.revsync_profile == 1, "Nieobsługiwana wersja profilu.");
        let mut s = Settings::default();
        self.apply(&mut s);
        ensure!(
            s.valid()
                && s.min <= 4000.
                && (1000.0..=20000.).contains(&s.max)
                && s.max - s.min >= 100.
                && (200.0..=15000.).contains(&s.reference)
                && s.low <= 2.
                && (1.0..=6.).contains(&s.high)
                && s.tolerance <= 200.,
            "Sprawdź zakresy RPM, parametry odczytu i obszar licznika."
        );
        let valid_scale = match s.mode {
            Mode::Horizontal => s.start[0] != s.end[0],
            Mode::Vertical => s.start[1] != s.end[1],
            Mode::Needle | Mode::Arc => {
                let angle = |p: Point| (p[1] - s.center[1]).atan2(p[0] - s.center[0]);
                s.center != s.start && s.center != s.end && angle(s.start) != angle(s.end)
            }
        };
        ensure!(valid_scale, "Ustaw różne punkty początku i końca skali.");
        Ok(())
    }

    pub fn summary(&self) -> String {
        let mode = match self.mode {
            Mode::Horizontal => "Pasek poziomy",
            Mode::Vertical => "Pasek pionowy",
            Mode::Needle => "Tarcza ze wskazówką",
            Mode::Arc => "Łuk",
        };
        format!(
            "{mode} · {}–{} RPM\nRPM próbki: {} · szybkość: {}–{}×\nWygładzanie: {} ms · zmiana biegu: {} ms",
            self.min_rpm,
            self.max_rpm,
            self.reference_rpm,
            self.min_speed,
            self.max_speed,
            self.smoothing_ms,
            self.shift_hold_ms
        )
    }

    pub fn apply(&self, s: &mut Settings) {
        s.mode = self.mode;
        s.roi = Some(self.roi);
        s.center = self.center;
        s.start = self.start;
        s.end = self.end;
        s.reverse = self.reverse;
        s.color = self.color;
        s.tolerance = self.tolerance;
        s.adaptive = self.adaptive;
        s.sensitivity = self.sensitivity;
        s.guard = self.guard;
        s.hud.clone_from(&self.hud);
        s.min = self.min_rpm;
        s.max = self.max_rpm;
        s.reference = self.reference_rpm;
        s.low = self.min_speed;
        s.high = self.max_speed;
        s.smooth = self.smoothing_ms;
        s.hold_ms = self.shift_hold_ms;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn portable_calibration() {
        let s = Settings {
            roi: Some([0.6, 0.5, 0.92, 0.96]),
            mode: Mode::Needle,
            reverse: true,
            start: [0.2, 0.8],
            end: [0.8, 0.8],
            min: 800.,
            max: 9000.,
            reference: 4500.,
            hud: Some(vec![1; 768]),
            audio: Some("private.wav".into()),
            source: "private window".into(),
            ..Default::default()
        };
        let text = Profile::export(&s).unwrap();
        assert!(!text.contains("private"));
        let mut local = Settings {
            volume: 15.,
            fps: 60.,
            source: "local".into(),
            audio: Some("local.wav".into()),
            ..Default::default()
        };
        Profile::read(format!("\u{feff}{text}").as_bytes())
            .unwrap()
            .apply(&mut local);
        assert_eq!(Profile::export(&local).unwrap(), text);
        assert_eq!((local.volume, local.fps), (15., 60.));
        assert_eq!(local.source, "local");
        assert_eq!(local.audio.as_deref(), Some("local.wav"));
    }
    #[test]
    fn rejects_invalid_profiles() {
        let mut s = Settings::default();
        assert!(Profile::export(&s).is_err());
        s.roi = Some([0., 0., 1., 1.]);
        let text = Profile::export(&s).unwrap();
        for bad in [
            text.replace("8000.0", "-1"),
            text.replace("profile\": 1", "profile\": 2"),
            text.replacen('{', "{\"audio\":\"oops\",", 1),
            format!("{text}{}", " ".repeat(32768)),
        ] {
            assert!(Profile::read(bad.as_bytes()).is_err());
        }
        s.end = s.start;
        assert!(Profile::export(&s).is_err());
    }
}
