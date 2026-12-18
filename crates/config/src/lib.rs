use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};
pub type Point = [f32; 2];
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub enum Mode {
    Horizontal,
    Vertical,
    Needle,
    Arc,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub source: String,
    pub roi: Option<[f32; 4]>,
    pub mode: Mode,
    pub center: Point,
    pub start: Point,
    pub end: Point,
    pub reverse: bool,
    pub color: [u8; 3],
    pub tolerance: f32,
    pub adaptive: bool,
    pub sensitivity: f32,
    pub smooth: f32,
    pub min: f32,
    pub max: f32,
    pub reference: f32,
    pub low: f32,
    pub high: f32,
    pub volume: f32,
    pub fps: f32,
    pub audio: Option<String>,
    pub tab: usize,
    pub hold_ms: f32,
    pub cabin_mix: f32,
    pub camera_y: f32,
    pub outside: Option<Vec<f32>>,
    pub inside: Option<Vec<f32>>,
    pub hud: Option<Vec<i8>>,
    pub guard: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            source: String::new(),
            roi: None,
            mode: Mode::Horizontal,
            center: [0.5, 0.5],
            start: [0., 0.5],
            end: [1., 0.5],
            reverse: false,
            color: [245, 45, 36],
            tolerance: 45.,
            adaptive: true,
            sensitivity: 65.,
            smooth: 28.,
            min: 0.,
            max: 8000.,
            reference: 3000.,
            low: 0.28,
            high: 3.,
            volume: 35.,
            fps: 90.,
            audio: None,
            tab: 0,
            hold_ms: 95.,
            cabin_mix: 80.,
            camera_y: 74.,
            outside: None,
            inside: None,
            hud: None,
            guard: true,
        }
    }
}
pub fn dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("RevSync")
}
impl Settings {
    pub fn valid(&self) -> bool {
        let unit = |x: &f32| (0.0..=1.).contains(x);
        self.roi
            .is_none_or(|r| r.iter().all(unit) && r[2] > r[0] && r[3] > r[1])
            && self
                .center
                .iter()
                .chain(&self.start)
                .chain(&self.end)
                .all(unit)
            && self.min >= 0.
            && self.max > self.min
            && self.max <= 50000.
            && self.reference >= 100.
            && self.low >= 0.05
            && self.high >= self.low
            && self.high <= 8.
            && self.tab < 5
            && (0.0..=220.).contains(&self.hold_ms)
            && (0.0..=100.).contains(&self.cabin_mix)
            && (15.0..=89.).contains(&self.camera_y)
            && self
                .hud
                .as_ref()
                .is_none_or(|v| v.len() == 768 && v.iter().all(|x| (-1..=1).contains(x)))
            && [&self.outside, &self.inside]
                .into_iter()
                .flatten()
                .all(|v| v.len() == 96 && v.iter().all(|x| x.abs() < 512.))
            && (1.0..=240.).contains(&self.fps)
            && [self.volume, self.sensitivity, self.smooth]
                .iter()
                .all(|v| (0.0..=100.).contains(v))
            && (1.0..=255.).contains(&self.tolerance)
    }
    pub fn load() -> anyhow::Result<Self> {
        let p = dir().join("settings.json");
        if !p.try_exists()? {
            return Ok(Self::default());
        }
        let s: Self = serde_json::from_slice(&fs::read(p)?)?;
        anyhow::ensure!(s.valid(), "Błędne wartości");
        Ok(s)
    }
    pub fn save(&self) -> anyhow::Result<()> {
        anyhow::ensure!(self.valid(), "Sprawdź zakresy");
        fs::create_dir_all(dir())?;
        let p = dir().join("settings.tmp");
        fs::write(&p, serde_json::to_vec_pretty(self)?)?;
        fs::rename(p, dir().join("settings.json"))?;
        Ok(())
    }
}
#[test]
fn config_roundtrip() {
    let s = Settings::default();
    assert_eq!(
        s,
        serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap()
    );
    assert!(!Settings { reference: 0., ..s }.valid());
}
