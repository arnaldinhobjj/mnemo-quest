//! Renders the engine sound to a WAV file, to hear it without the app: two seconds at idle,
//! a run up to 7000 rpm at full throttle, back to idle, then a few seconds in step with the
//! animation at 1/50 speed (one pop per firing).
//! Usage: cargo run -p mnemo-app --example engine_sound -- out.wav

use std::io::Write;
use std::time::{Duration, Instant};

use mnemo_app::engine_sound::{Params, SoundMode, Synth};

const SR: u32 = 48_000;
const BUFFER: usize = 480;

fn main() -> std::io::Result<()> {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "engine.wav".into());
    let mut synth = Synth::new(SR as f32);
    let start = Instant::now();
    let base = Params {
        mode: SoundMode::Engine,
        running: true,
        firing_deg: vec![0.0, 540.0, 180.0, 360.0],
        ..Params::default()
    };
    let mut samples: Vec<f32> = Vec::new();
    let mut t = 0.0f32;
    let mut screen_crank = 0.0f32;
    let total = 12.0;
    while t < total {
        let p = if t < 2.0 {
            Params {
                rpm: 800.0,
                throttle: 0.0,
                ..base.clone()
            }
        } else if t < 5.5 {
            let u = (t - 2.0) / 3.5;
            Params {
                rpm: 800.0 + 6200.0 * u,
                throttle: 1.0,
                ..base.clone()
            }
        } else if t < 7.0 {
            Params {
                rpm: 7000.0 - 6200.0 * ((t - 5.5) / 1.5).min(1.0),
                throttle: 0.05,
                ..base.clone()
            }
        } else {
            // In step at 1/50 speed and 3000 rpm: 360°/s on screen, one pop every 0.5 s.
            let rate = 3000.0 * 6.0 * 0.02;
            screen_crank += rate * BUFFER as f32 / SR as f32;
            Params {
                mode: SoundMode::InStep,
                rpm: 3000.0,
                throttle: 0.6,
                crank_deg: screen_crank,
                crank_at: start + Duration::from_secs_f32(t),
                crank_rate: rate,
                ..base.clone()
            }
        };
        let mut buf = [0.0f32; BUFFER];
        synth.render(&mut buf, &p, start + Duration::from_secs_f32(t));
        samples.extend_from_slice(&buf);
        t += BUFFER as f32 / SR as f32;
    }

    let mut f = std::io::BufWriter::new(std::fs::File::create(&path)?);
    let data_len = (samples.len() * 2) as u32;
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + data_len).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?;
    f.write_all(&1u16.to_le_bytes())?; // PCM
    f.write_all(&1u16.to_le_bytes())?; // mono
    f.write_all(&SR.to_le_bytes())?;
    f.write_all(&(SR * 2).to_le_bytes())?;
    f.write_all(&2u16.to_le_bytes())?;
    f.write_all(&16u16.to_le_bytes())?;
    f.write_all(b"data")?;
    f.write_all(&data_len.to_le_bytes())?;
    for s in &samples {
        f.write_all(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())?;
    }
    let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    println!(
        "wrote {path}: {:.1} s, peak {peak:.2}",
        samples.len() as f32 / SR as f32
    );
    Ok(())
}
