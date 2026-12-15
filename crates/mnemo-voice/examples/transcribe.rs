//! Transcribes a WAV file with a Whisper model, to try the engine without the app:
//!
//! ```bash
//! cargo run --release -p mnemo-voice --example transcribe -- \
//!     ~/Mnemo/Models/whisper/ggml-base.bin speech.wav [en]
//! ```
//!
//! The WAV must be 16-bit PCM (any rate, mono or stereo).

use std::path::Path;

/// `(samples, channels, rate)` of a 16-bit PCM WAV file.
fn read_wav(bytes: &[u8]) -> Result<(Vec<f32>, u16, u32), String> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a WAV file".into());
    }
    let u16_at = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
    let u32_at =
        |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    let (mut at, mut format) = (12, None);
    while at + 8 <= bytes.len() {
        let size = u32_at(at + 4) as usize;
        let body = at + 8;
        let end = (body + size).min(bytes.len());
        match &bytes[at..at + 4] {
            b"fmt " if size >= 16 => {
                if u16_at(body) != 1 || u16_at(body + 14) != 16 {
                    return Err("only 16-bit PCM WAV files are read".into());
                }
                format = Some((u16_at(body + 2), u32_at(body + 4)));
            }
            b"data" => {
                let (channels, rate) = format.ok_or("the WAV has no format before its data")?;
                let samples = bytes[body..end]
                    .chunks_exact(2)
                    .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32_768.0)
                    .collect();
                return Ok((samples, channels, rate));
            }
            _ => {}
        }
        at = body + size + (size & 1);
    }
    Err("the WAV has no data".into())
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(model), Some(wav)) = (args.next(), args.next()) else {
        eprintln!("usage: transcribe <ggml model file> <16-bit PCM WAV file> [language code]");
        std::process::exit(2);
    };
    let language = mnemo_voice::Language::from_code(&args.next().unwrap_or_default());
    let result = std::fs::read(&wav)
        .map_err(|e| e.to_string())
        .and_then(|bytes| read_wav(&bytes))
        .and_then(|(samples, channels, rate)| {
            let audio = mnemo_voice::to_whisper_input(&samples, channels, rate);
            eprintln!(
                "{:.1} s of sound",
                audio.len() as f32 / mnemo_voice::RATE as f32
            );
            let started = std::time::Instant::now();
            let text = mnemo_voice::transcribe(Path::new(&model), &audio, language)?;
            eprintln!("transcribed in {:.1} s", started.elapsed().as_secs_f32());
            Ok(text)
        });
    match result {
        Ok(text) => println!("{text}"),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
