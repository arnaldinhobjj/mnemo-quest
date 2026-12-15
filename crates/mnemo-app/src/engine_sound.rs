//! Engine sound, synthesised from the same mechanism the 3D model runs.
//!
//! Every time a cylinder fires, the exhaust lets out a short pulse of hot gas, heard as a
//! "pop": a fast attack, a low thud and a burst of noise, dying away in a few hundredths of
//! a second. An inline-four fires twice per crank turn, so at 3000 rpm the pops come 100
//! times a second and blur into a 100 Hz hum: the engine note. Pitch follows the firing
//! frequency (rpm × cylinders / 120), and opening the throttle makes each pop stronger and
//! brighter (more burnt gas, less muffled).
//!
//! Two modes:
//! - [`SoundMode::Engine`] plays the engine at its real speed, whatever the slow-motion
//!   setting, so the note sounds like a real engine.
//! - [`SoundMode::InStep`] follows the crank on screen: in slow motion each pop is heard at
//!   the moment its cylinder glows.
//!
//! The synthesiser ([`Synth`]) is plain code with tests; [`EngineSound`] plays it on the
//! default output device in a thread of its own, and reports when there is none.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What the sound follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SoundMode {
    #[default]
    Off,
    /// The engine at its real speed.
    Engine,
    /// In step with the (slowed) animation: one pop per firing on screen.
    InStep,
}

impl SoundMode {
    pub const ALL: [SoundMode; 3] = [SoundMode::Off, SoundMode::Engine, SoundMode::InStep];
}

impl std::fmt::Display for SoundMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            SoundMode::Off => "Sound off",
            SoundMode::Engine => "Engine sound",
            SoundMode::InStep => "Sound in step",
        })
    }
}

/// Everything the synthesiser needs, copied from the app on every change.
#[derive(Debug, Clone)]
pub struct Params {
    pub mode: SoundMode,
    pub running: bool,
    pub rpm: f32,
    pub redline_rpm: f32,
    pub throttle: f32,
    /// Firing angles (crank degrees) and cycle length.
    pub firing_deg: Vec<f32>,
    pub cycle_deg: f32,
    /// The crank on screen, when it was there, and how fast it turns on screen (deg/s).
    pub crank_deg: f32,
    pub crank_at: Instant,
    pub crank_rate: f32,
    /// Master volume 0..1.
    pub volume: f32,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            mode: SoundMode::Off,
            running: false,
            rpm: 800.0,
            redline_rpm: 8000.0,
            throttle: 0.0,
            firing_deg: Vec::new(),
            cycle_deg: 720.0,
            crank_deg: 0.0,
            crank_at: Instant::now(),
            crank_rate: 0.0,
            volume: 0.7,
        }
    }
}

impl Params {
    fn audible(&self) -> bool {
        self.mode != SoundMode::Off && !self.firing_deg.is_empty() && self.rpm > 0.0
    }
}

/// One exhaust pulse.
#[derive(Debug, Clone, Copy)]
struct Pulse {
    age: f32,
    amp: f32,
    /// Decay time in seconds and pitch of the thud, set by how fast pulses come.
    decay: f32,
    thud_hz: f32,
}

/// Decay time of a lone pulse (idle, slow motion), in seconds.
const PULSE_DECAY: f32 = 0.018;
/// Pitch of a lone pulse's "thud".
const THUD_HZ: f32 = 72.0;
/// If the crank on screen and the sound's crank disagree by more than this, jump.
const RESYNC_DEG: f32 = 90.0;

/// The engine-sound synthesiser: renders mono samples from [`Params`].
pub struct Synth {
    sample_rate: f32,
    crank: f32,
    pulses: Vec<Pulse>,
    noise: u32,
    lp1: f32,
    lp2: f32,
    hiss: f32,
    /// Smoothed master level, so starting and stopping never clicks.
    level: f32,
}

impl Synth {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            crank: 0.0,
            pulses: Vec::new(),
            noise: 0x1234_5678,
            lp1: 0.0,
            lp2: 0.0,
            hiss: 0.0,
            level: 0.0,
        }
    }

    fn white(&mut self) -> f32 {
        // xorshift32: cheap, allocation-free noise for the audio thread.
        let mut x = self.noise;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.noise = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    /// Fills `out` with mono samples. `now` is when the first sample will be heard.
    pub fn render(&mut self, out: &mut [f32], p: &Params, now: Instant) {
        let dt = 1.0 / self.sample_rate;
        let duration = out.len() as f32 * dt;
        let on = p.audible() && p.running;
        let target_level = if on { p.volume.clamp(0.0, 1.0) } else { 0.0 };

        // Crank speed for this buffer, in degrees per second.
        let rate = match p.mode {
            SoundMode::Engine => p.rpm * 6.0,
            SoundMode::InStep => {
                // Where the crank on screen will be at the end of this buffer.
                let ahead = now.saturating_duration_since(p.crank_at).as_secs_f32() + duration;
                let target = p.crank_deg + p.crank_rate * ahead;
                let end = self.crank + p.crank_rate * duration;
                let error = wrap(target - end, p.cycle_deg);
                if error.abs() > RESYNC_DEG {
                    // Too far apart (a step, a pause): jump there without firing pops.
                    self.crank = wrap(target - p.crank_rate * duration, p.cycle_deg);
                    p.crank_rate
                } else {
                    p.crank_rate + error / duration.max(1e-4)
                }
            }
            SoundMode::Off => 0.0,
        };

        let speed = (p.rpm / p.redline_rpm.max(1.0)).clamp(0.0, 1.0);
        let throttle = p.throttle.clamp(0.0, 1.0);
        let amp = 0.35 + 0.65 * throttle;
        // Pops per second. When they come faster than a pulse dies away, shorten each pulse
        // and raise its thud so neighbours reinforce into a clean note instead of cancelling.
        let pops = rate.abs() / p.cycle_deg * p.firing_deg.len() as f32;
        let decay = (0.7 / pops.max(1.0)).clamp(0.003, PULSE_DECAY);
        let thud_hz = THUD_HZ.max(pops);
        // A wider throttle sounds brighter: open up the low-pass filter.
        let cutoff = 450.0 + 2600.0 * throttle + 900.0 * speed;
        let a = 1.0 - (-std::f32::consts::TAU * cutoff * dt).exp();
        let hiss_gain = if p.mode == SoundMode::Engine {
            (0.015 + 0.05 * throttle) * speed
        } else {
            0.0
        };

        for sample in out.iter_mut() {
            // Advance the crank and fire a pulse for every firing angle it passes.
            let before = self.crank;
            self.crank += rate * dt;
            if on {
                for &fire in &p.firing_deg {
                    if crossed(before, self.crank, fire, p.cycle_deg) {
                        self.pulses.push(Pulse {
                            age: 0.0,
                            amp,
                            decay,
                            thud_hz,
                        });
                    }
                }
            }
            self.crank = self.crank.rem_euclid(p.cycle_deg);

            let mut x = 0.0;
            for i in 0..self.pulses.len() {
                let Pulse {
                    age,
                    amp,
                    decay,
                    thud_hz,
                } = self.pulses[i];
                let attack = (age / 0.0012).min(1.0);
                let env = attack * (-age / decay).exp();
                let thud = (std::f32::consts::TAU * thud_hz * age).sin();
                let n = self.white();
                x += amp * env * (0.6 * thud + 0.4 * n);
                self.pulses[i].age += dt;
            }
            self.pulses.retain(|q| q.age < q.decay * 7.0);

            // Intake and mechanical hiss under the note at real speed.
            let w = self.white();
            self.hiss += 0.08 * (w - self.hiss);
            x += self.hiss * hiss_gain;

            self.lp1 += a * (x - self.lp1);
            self.lp2 += a * (self.lp1 - self.lp2);
            self.level += (target_level - self.level) * (dt / 0.04).min(1.0);
            *sample = (self.lp2 * 1.8).tanh() * self.level;
        }
    }
}

/// `x` wrapped into (-cycle/2, cycle/2].
fn wrap(x: f32, cycle: f32) -> f32 {
    let w = x.rem_euclid(cycle);
    if w > cycle * 0.5 {
        w - cycle
    } else {
        w
    }
}

/// True if going from `a` to `b` (b ≥ a, unwrapped) passes the angle `fire` (mod cycle).
fn crossed(a: f32, b: f32, fire: f32, cycle: f32) -> bool {
    if b <= a {
        return false;
    }
    let k = ((a - fire) / cycle).floor() + 1.0;
    let next = fire + k * cycle;
    next > a && next <= b
}

/// What happened when sound was switched on.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Status {
    #[default]
    Idle,
    Playing,
    /// No output device, or it refused the stream.
    Unavailable(String),
}

/// Plays the synthesiser on the default output device. The device is opened the first
/// time sound is switched on, in a thread that owns the stream (streams can't move between
/// threads on every platform).
pub struct EngineSound {
    params: Arc<Mutex<Params>>,
    status: Arc<Mutex<Status>>,
    started: bool,
}

impl Default for EngineSound {
    fn default() -> Self {
        Self::new()
    }
}

impl EngineSound {
    pub fn new() -> Self {
        Self {
            params: Arc::new(Mutex::new(Params::default())),
            status: Arc::new(Mutex::new(Status::Idle)),
            started: false,
        }
    }

    pub fn status(&self) -> Status {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Hands the audio thread new parameters, opening the device the first time sound is on.
    pub fn update(&mut self, p: Params) {
        let wants = p.mode != SoundMode::Off;
        if let Ok(mut shared) = self.params.lock() {
            *shared = p;
        }
        if wants && !self.started {
            self.started = true;
            self.start();
        }
    }

    fn start(&self) {
        let params = self.params.clone();
        let status = self.status.clone();
        let spawned = std::thread::Builder::new()
            .name("engine-sound".into())
            .spawn(move || {
                let result = play(params);
                let mut s = status.lock().unwrap_or_else(|e| e.into_inner());
                match result {
                    Ok(stream) => {
                        *s = Status::Playing;
                        drop(s);
                        // Keep the stream alive for the rest of the app's life.
                        let _stream = stream;
                        loop {
                            std::thread::park_timeout(Duration::from_secs(3600));
                        }
                    }
                    Err(e) => {
                        eprintln!("engine sound unavailable: {e}");
                        *s = Status::Unavailable(e);
                    }
                }
            });
        if let Err(e) = spawned {
            if let Ok(mut s) = self.status.lock() {
                *s = Status::Unavailable(e.to_string());
            }
        }
    }
}

fn play(params: Arc<Mutex<Params>>) -> Result<cpal::Stream, String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or("no audio output device")?;
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let stream = match format {
        cpal::SampleFormat::F32 => build::<f32>(&device, &config, params),
        cpal::SampleFormat::I16 => build::<i16>(&device, &config, params),
        cpal::SampleFormat::U16 => build::<u16>(&device, &config, params),
        cpal::SampleFormat::I32 => build::<i32>(&device, &config, params),
        other => return Err(format!("unsupported sample format {other}")),
    }?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

fn build<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    params: Arc<Mutex<Params>>,
) -> Result<cpal::Stream, String>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    use cpal::traits::DeviceTrait;
    let channels = config.channels.max(1) as usize;
    let mut synth = Synth::new(config.sample_rate.0 as f32);
    let mut local = Params::default();
    let mut mono = Vec::new();
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                // Never block the audio thread: keep the last parameters if the app holds
                // the lock right now.
                if let Ok(p) = params.try_lock() {
                    local.clone_from(&p);
                }
                mono.resize(data.len() / channels, 0.0);
                synth.render(&mut mono, &local, Instant::now());
                for (frame, &s) in data.chunks_mut(channels).zip(&mono) {
                    for out in frame {
                        *out = T::from_sample(s);
                    }
                }
            },
            |e| eprintln!("engine sound: {e}"),
            None,
        )
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn params(mode: SoundMode, rpm: f32) -> Params {
        Params {
            mode,
            running: true,
            rpm,
            throttle: 0.5,
            firing_deg: vec![0.0, 540.0, 180.0, 360.0],
            ..Params::default()
        }
    }

    fn render(p: &Params, seconds: f32) -> Vec<f32> {
        let mut synth = Synth::new(SR);
        let mut out = vec![0.0; (SR * seconds) as usize];
        // Render in small buffers, like an audio device.
        let start = p.crank_at;
        for (k, chunk) in out.chunks_mut(480).enumerate() {
            synth.render(chunk, p, start + Duration::from_millis(10 * k as u64));
        }
        out
    }

    /// Lag (in samples) with the strongest autocorrelation between `min` and `max`.
    fn period(x: &[f32], min: usize, max: usize) -> usize {
        (min..=max)
            .max_by(|&a, &b| {
                let c = |lag: usize| -> f32 { x.iter().zip(&x[lag..]).map(|(p, q)| p * q).sum() };
                c(a).total_cmp(&c(b))
            })
            .unwrap()
    }

    #[test]
    fn pitch_follows_the_firing_frequency() {
        // 3000 rpm, four cylinders: 100 pops a second.
        let x = render(&params(SoundMode::Engine, 3000.0), 1.0);
        let x = &x[4800..];
        let lag = period(x, 240, 900);
        assert!((lag as f32 - 480.0).abs() < 8.0, "period {lag} samples");
        // Twice the speed, twice the pitch.
        let y = render(&params(SoundMode::Engine, 6000.0), 1.0);
        let lag = period(&y[4800..], 120, 900);
        assert!((lag as f32 - 240.0).abs() < 6.0, "period {lag} samples");
        // Near the redline: 233 pops a second.
        let z = render(&params(SoundMode::Engine, 7000.0), 1.0);
        let lag = period(&z[4800..], 100, 900);
        assert!((lag as f32 - 205.7).abs() < 6.0, "period {lag} samples");
    }

    /// Pulses overlapping at high speed must not cancel each other out.
    #[test]
    fn high_revs_are_not_quieter_than_mid_revs() {
        let rms = |rpm: f32| {
            let x = render(&params(SoundMode::Engine, rpm), 0.5);
            (x[4800..].iter().map(|s| s * s).sum::<f32>() / (x.len() - 4800) as f32).sqrt()
        };
        assert!(
            rms(7000.0) > rms(3000.0) * 0.8,
            "{} vs {}",
            rms(7000.0),
            rms(3000.0)
        );
    }

    #[test]
    fn silent_when_off_or_stopped() {
        for p in [
            params(SoundMode::Off, 3000.0),
            Params {
                running: false,
                ..params(SoundMode::Engine, 3000.0)
            },
        ] {
            assert!(render(&p, 0.3).iter().all(|s| s.abs() < 1e-6));
        }
    }

    #[test]
    fn throttle_makes_it_louder_and_output_stays_in_range() {
        let energy = |t: f32| {
            let p = Params {
                throttle: t,
                ..params(SoundMode::Engine, 4000.0)
            };
            let x = render(&p, 0.5);
            assert!(x.iter().all(|s| s.abs() <= 1.0));
            x[2400..].iter().map(|s| s * s).sum::<f32>()
        };
        assert!(energy(1.0) > energy(0.0) * 1.5);
    }

    /// In step with a slow animation, a pop is heard when the crank on screen passes a
    /// firing angle, and not before.
    #[test]
    fn in_step_pops_when_the_screen_crank_fires() {
        // Screen crank at 160° turning 100°/s: cylinder 3 fires at 180° after 0.2 s.
        let p = Params {
            crank_deg: 160.0,
            crank_rate: 100.0,
            ..params(SoundMode::InStep, 800.0)
        };
        let x = render(&p, 0.4);
        let loud = |from: f32, to: f32| {
            x[(from * SR) as usize..(to * SR) as usize]
                .iter()
                .fold(0.0f32, |m, s| m.max(s.abs()))
        };
        assert!(loud(0.05, 0.18) < 0.01, "pop before the firing");
        assert!(loud(0.2, 0.26) > 0.05, "no pop at the firing");
    }

    #[test]
    fn crossings_wrap_around_the_cycle() {
        assert!(crossed(710.0, 725.0, 0.0, 720.0));
        assert!(crossed(170.0, 181.0, 180.0, 720.0));
        assert!(!crossed(181.0, 200.0, 180.0, 720.0));
        assert!((wrap(700.0, 720.0) + 20.0).abs() < 1e-4);
    }
}
