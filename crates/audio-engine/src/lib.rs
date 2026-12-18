use anyhow::{Context, Result, ensure};
use cpal::{
    FromSample, SampleFormat, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use ringbuf::{HeapCons, HeapProd, HeapRb, traits::*};
use std::{
    io::ErrorKind,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    },
};
use symphonia::core::{audio::SampleBuffer, errors::Error, io::MediaSourceStream, probe::Hint};
pub struct Clip {
    samples: Vec<f32>,
    hz: u32,
}
pub fn decode(path: &Path) -> Result<Clip> {
    restore(path, path)
}
pub fn restore(path: &Path, name: &Path) -> Result<Clip> {
    let ext = name
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    ensure!(
        matches!(ext.as_str(), "wav" | "mp3" | "ogg"),
        "Wybierz WAV, MP3 lub OGG Vorbis"
    );
    let file = std::fs::File::open(path)?;
    ensure!(
        file.metadata()?.len() < 100_000_000,
        "Plik przekracza 100 MB"
    );
    let mut hint = Hint::new();
    hint.with_extension(&ext);
    let mut format = symphonia::default::get_probe()
        .format(
            &hint,
            MediaSourceStream::new(Box::new(file), Default::default()),
            &Default::default(),
            &Default::default(),
        )?
        .format;
    let track = format.default_track().context("Brak ścieżki audio")?;
    let id = track.id;
    let mut decoder =
        symphonia::default::get_codecs().make(&track.codec_params, &Default::default())?;
    let mut samples = Vec::new();
    let mut hz = 0;
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.into()),
        };
        if packet.track_id() != id {
            continue;
        }
        let data = decoder.decode(&packet)?;
        let spec = *data.spec();
        ensure!(
            (hz == 0 || hz == spec.rate) && (8000..=192000).contains(&spec.rate),
            "Nieobsługiwane próbkowanie"
        );
        hz = spec.rate;
        let mut buffer = SampleBuffer::<f32>::new(data.capacity() as u64, spec);
        buffer.copy_interleaved_ref(data);
        for frame in buffer.samples().chunks_exact(spec.channels.count()) {
            let x = frame.iter().sum::<f32>() / frame.len() as f32;
            ensure!(x.is_finite(), "Uszkodzone próbki");
            samples.push(x.clamp(-1., 1.));
        }
        ensure!(
            samples.len() <= hz as usize * 120,
            "Maksymalna długość to 120 sekund"
        );
    }
    ensure!(
        hz > 0 && samples.len() >= hz as usize / 10 && samples.iter().any(|x| x.abs() > 0.00001),
        "Próbka jest pusta, niema lub krótsza niż 100 ms"
    );
    Ok(Clip { samples, hz })
}
// Choose overlap with a similar waveform before starting CPAL. A fixed
// crossfade can cancel the fundamental on each pass through a short loop.
fn overlap(clip: &Clip) -> usize {
    let samples = &clip.samples;
    let n = samples.len();
    let min = (clip.hz as usize / 100).max(2);
    let max = (clip.hz as usize / 25).min(n / 4);
    let mut best = (f32::INFINITY, min);
    for len in min..=max {
        let mut error = 0.;
        let mut energy = 0.;
        for k in 0..96 {
            let i = k * len / 96;
            let (a, b) = (samples[i], samples[n - len + i]);
            error += (a - b) * (a - b);
            energy += a * a + b * b;
        }
        let cost = error / energy.max(1e-8);
        if cost < best.0 {
            best = (cost, len);
        }
    }
    best.1
}
struct Player {
    clip: Arc<Clip>,
    pos: f64,
    fade: usize,
}
impl Player {
    fn new(clip: Arc<Clip>) -> Self {
        let fade = overlap(&clip);
        Self {
            clip,
            pos: fade as f64,
            fade,
        }
    }
    fn next(&mut self, step: f64) -> f32 {
        let data = &self.clip.samples;
        let n = data.len();
        let i = self.pos as usize;
        let frac = self.pos.fract() as f32;
        let read = |j: usize| data[j] + frac * (data[(j + 1).min(n - 1)] - data[j]);
        let mut x = read(i);
        if i >= n - self.fade {
            let j = i + self.fade - n;
            let t = (j as f32 + frac) / self.fade as f32;
            x += (read(j) - x) * t * t * (3. - 2. * t);
        }
        self.pos += step;
        if self.pos >= n as f64 {
            self.pos -= (n - self.fade) as f64
        }
        x
    }
}
#[derive(Default)]
pub struct Meter {
    pub rate: AtomicU32,
    pub failed: AtomicBool,
    pub late: AtomicU32,
}
// The audio thread owns both playheads during a transition. Return the
// retired player to the producer so the callback never frees sample memory.
struct Mixer {
    current: Player,
    old: Option<Player>,
    incoming: HeapCons<Player>,
    retired: HeapProd<Player>,
    mix: f32,
    hz: f32,
}
impl Mixer {
    fn begin_block(&mut self) {
        if self.mix >= 1.
            && let Some(old) = self.old.take()
        {
            self.old = self.retired.try_push(old).err();
        }
        if self.old.is_none()
            && let Some(next) = self.incoming.try_pop()
        {
            self.old = Some(std::mem::replace(&mut self.current, next));
            self.mix = 0.;
        }
    }
    fn sample(&mut self, rate: f32, gain: f32) -> f32 {
        let read = |player: &mut Player| {
            if gain > 0.00001 {
                player.next(rate as f64 * player.clip.hz as f64 / self.hz as f64)
            } else {
                0.
            }
        };
        let mut x = read(&mut self.current);
        if self.mix < 1.
            && let Some(old) = self.old.as_mut()
        {
            let previous = read(old);
            let weight = self.mix * self.mix * (3. - 2. * self.mix);
            x = previous + (x - previous) * weight;
            self.mix = (self.mix + 1. / (0.055 * self.hz)).min(1.);
        }
        x * gain * 0.94
    }
}
pub struct Output {
    incoming: HeapProd<Player>,
    retired: HeapCons<Player>,
    pending: Option<Player>,
    _stream: cpal::Stream,
    tx: HeapProd<(f32, f32, f32)>,
}
impl Output {
    pub fn replace(&mut self, clip: Arc<Clip>) {
        self.pending = Some(Player::new(clip));
    }
    pub fn set(&mut self, rate: f32, gain: f32) {
        self.drive(rate, gain, 0.);
    }
    pub fn drive(&mut self, rate: f32, gain: f32, cabin: f32) {
        while self.retired.try_pop().is_some() {}
        if let Some(player) = self.pending.take() {
            self.pending = self.incoming.try_push(player).err();
        }
        let _ = self.tx.try_push((rate, gain, cabin));
    }
    pub fn open(clip: Arc<Clip>, meter: Arc<Meter>) -> Result<Self> {
        let dev = cpal::default_host()
            .default_output_device()
            .context("Brak urządzenia audio")?;
        let default = dev.default_output_config()?;
        let config = dev
            .supported_output_configs()?
            .find(|c| {
                c.channels() == default.channels()
                    && c.sample_format() == default.sample_format()
                    && c.min_sample_rate().0 <= 48000
                    && c.max_sample_rate().0 >= 48000
            })
            .map(|c| c.with_sample_rate(cpal::SampleRate(48000)))
            .unwrap_or(default);
        let (tx, rx) = HeapRb::new(32).split();
        let cfg = config.config();
        let (incoming, reader) = HeapRb::new(1).split();
        let (writer, retired) = HeapRb::new(2).split();
        let mixer = Mixer {
            current: Player::new(clip),
            old: None,
            incoming: reader,
            retired: writer,
            mix: 1.,
            hz: cfg.sample_rate.0 as f32,
        };
        tracing::info!(
            hz = cfg.sample_rate.0,
            channels = cfg.channels,
            "Wyjście CPAL"
        );
        let stream = match config.sample_format() {
            SampleFormat::F32 => stream::<f32>(&dev, &cfg, mixer, rx, meter),
            SampleFormat::I16 => stream::<i16>(&dev, &cfg, mixer, rx, meter),
            SampleFormat::U16 => stream::<u16>(&dev, &cfg, mixer, rx, meter),
            SampleFormat::I32 => stream::<i32>(&dev, &cfg, mixer, rx, meter),
            _ => anyhow::bail!("Nieobsługiwane wyjście audio"),
        }?;
        stream.play()?;
        Ok(Self {
            _stream: stream,
            incoming,
            retired,
            pending: None,
            tx,
        })
    }
}
fn stream<T: SizedSample + FromSample<f32>>(
    dev: &cpal::Device,
    cfg: &cpal::StreamConfig,
    mut mixer: Mixer,
    mut rx: HeapCons<(f32, f32, f32)>,
    meter: Arc<Meter>,
) -> Result<cpal::Stream> {
    let hz = cfg.sample_rate.0 as f32;
    let channels = cfg.channels as usize;
    let (mut rate, mut gain) = (1f32, 0f32);
    let mut target = (1., 0., 0.);
    let mut interior = Interior::new(hz);
    let err = meter.clone();
    let mut age = 0usize;
    let mut previous: Option<(cpal::StreamInstant, f64)> = None;
    Ok(dev.build_output_stream(
        cfg,
        move |out: &mut [T], info| {
            mixer.begin_block();
            let time = info.timestamp().callback;
            if let Some((prev, duration)) = previous
                && time
                    .duration_since(&prev)
                    .is_some_and(|dt| dt.as_secs_f64() > duration * 2. + 0.005)
            {
                meter.late.fetch_add(1, Relaxed);
            }
            previous = Some((time, (out.len() / channels) as f64 / hz as f64));
            while let Some(v) = rx.try_pop() {
                target = v;
                age = 0;
            }
            age += out.len() / channels;
            if age > hz as usize * 3 / 4 {
                target.1 = 0.;
            }
            for frame in out.chunks_exact_mut(channels) {
                let delta = target.0 - rate;
                rate += delta * (if delta.abs() > 0.09 { 130. } else { 72. } / hz);
                gain += (target.1 - gain) * (if target.1 < gain { 52. } else { 85. } / hz);
                let value = mixer.sample(rate, gain);
                let value = interior.apply(value, target.2);
                frame.fill(T::from_sample(value.clamp(-1., 1.)));
            }
            meter
                .rate
                .store(if gain > 0.0001 { rate.to_bits() } else { 0 }, Relaxed);
        },
        move |_| err.failed.store(true, Relaxed),
        None,
    )?)
}
#[test]
fn loop_is_bounded() {
    let mut p = Player::new(Arc::new(Clip {
        samples: (0..48000).map(|i| (i as f32 * 0.02).sin()).collect(),
        hz: 48000,
    }));
    for _ in 0..200000 {
        assert!(p.next(3.21).abs() <= 1.);
    }
}
#[test]
#[ignore = "Wymaga urządzenia audio"]
fn live_device() {
    let meter = Arc::new(Meter::default());
    let mut out = Output::open(
        Arc::new(Clip {
            samples: vec![0.; 48000],
            hz: 48000,
        }),
        meter.clone(),
    )
    .unwrap();
    for _ in 0..15 {
        out.set(1., 0.1);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(!meter.failed.load(Relaxed));
    assert_eq!(f32::from_bits(meter.rate.load(Relaxed)), 1.);
}
#[test]
fn wav_validation() {
    let p = std::env::temp_dir().join(format!("revsync-{}.wav", std::process::id()));
    std::fs::write(&p, b"bad").unwrap();
    assert!(decode(&p).is_err());
    let mut data = b"RIFF".to_vec();
    data.extend(3236u32.to_le_bytes());
    data.extend(b"WAVEfmt ");
    data.extend(16u32.to_le_bytes());
    data.extend([1, 0, 1, 0]);
    data.extend(8000u32.to_le_bytes());
    data.extend(16000u32.to_le_bytes());
    data.extend([2, 0, 16, 0]);
    data.extend(b"data");
    data.extend(3200u32.to_le_bytes());
    for i in 0..1600 {
        data.extend(((i % 100) * 100i16).to_le_bytes());
    }
    std::fs::write(&p, data).unwrap();
    let c = decode(&p).unwrap();
    std::fs::remove_file(p).unwrap();
    assert_eq!(c.hz, 8000);
    assert_eq!(c.samples.len(), 1600);
}

#[test]
fn loop_preserves_tone() {
    let clip = Clip {
        hz: 48000,
        samples: (0..24000)
            .map(|i| (i as f32 * std::f32::consts::TAU * 125. / 48000.).sin())
            .collect(),
    };
    let mut p = Player::new(Arc::new(clip));
    let mut prev = p.next(1.);
    for _ in 0..50000 {
        let value = p.next(1.);
        assert!((value - prev).abs() < 0.025);
        prev = value;
    }
}

struct Interior {
    mix: f32,
    low: f32,
    body: f32,
    alpha: f32,
    ramp: f32,
}
impl Interior {
    fn new(hz: f32) -> Self {
        Self {
            mix: 0.,
            low: 0.,
            body: 0.,
            alpha: 1. - (-std::f32::consts::TAU * 1350. / hz).exp(),
            ramp: 14. / hz,
        }
    }
    fn apply(&mut self, x: f32, target: f32) -> f32 {
        self.mix += (target - self.mix) * self.ramp;
        self.low += (x - self.low) * self.alpha;
        self.body += (self.low - self.body) * self.alpha;
        x + (self.body * 0.79 - x) * self.mix
    }
}
#[test]
fn cabin_attenuates_highs_and_bypasses_cleanly() {
    let mut filter = Interior::new(48000.);
    assert_eq!(filter.apply(0.7, 0.), 0.7);
    for _ in 0..48000 {
        filter.apply(1., 1.);
    }
    assert!((filter.body - 1.).abs() < 0.001);
    for _ in 0..500 {
        filter.apply(-1., 1.);
        filter.apply(1., 1.);
    }
    assert!(filter.apply(-1., 1.).abs() < 0.03);
}

#[test]
fn switching_is_continuous() {
    let (mut tx, rx) = HeapRb::new(1).split();
    let (writer, mut retired) = HeapRb::new(2).split();
    let constant = |x, hz| {
        Player::new(Arc::new(Clip {
            samples: vec![x; 8000],
            hz,
        }))
    };
    let mut m = Mixer {
        current: constant(0.5, 48000),
        old: None,
        incoming: rx,
        retired: writer,
        mix: 1.,
        hz: 48000.,
    };
    let mut prev = m.sample(1., 1.);
    assert!(tx.try_push(constant(-0.5, 44100)).is_ok());
    m.begin_block();
    for _ in 0..3000 {
        let next = m.sample(1., 1.);
        assert!((next - prev).abs() < 0.001);
        prev = next;
    }
    m.begin_block();
    assert!(prev < -0.46 && retired.try_pop().is_some());
}
