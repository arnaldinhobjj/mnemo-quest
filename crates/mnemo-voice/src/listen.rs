//! Hearing when the learner starts and stops talking, for a spoken conversation.
//!
//! [`Turns`] runs Silero's voice activity detector (through sherpa-onnx) over the
//! microphone, 16 kHz mono, and hands back each stretch of speech once the learner has
//! been quiet for [`PAUSE`]: that is their turn, ready for Whisper.
//!
//! [`BargeIn`] decides when the learner talks over Mnemo. The microphone also hears
//! Mnemo's own voice from the speakers (no echo cancellation here), so speech alone is not
//! enough: it must be clearly louder than the echo the playback level predicts.

use std::path::Path;

/// How long a pause ends the learner's turn. Shorter answers sooner but cuts in when
/// someone stops to think; 0.7 s is a guess to try on a real Mac.
pub const PAUSE: f32 = 0.7;

/// Silero's window at 16 kHz.
const WINDOW: usize = 512;

/// A stretch of speech, ended by a pause.
#[derive(Debug, Clone, PartialEq)]
pub struct Utterance {
    /// Where it starts, counted in samples since the detector began.
    pub start: u64,
    pub samples: Vec<f32>,
}

impl Utterance {
    pub fn end(&self) -> u64 {
        self.start + self.samples.len() as u64
    }
}

/// The voice activity detector over a running microphone.
pub struct Turns {
    #[cfg(feature = "speech")]
    vad: sherpa_onnx::VoiceActivityDetector,
    /// Samples waiting to fill a window.
    pending: Vec<f32>,
    /// Samples given to the detector so far.
    fed: u64,
}

impl Turns {
    /// Loads Silero from `model` (`silero_vad.onnx`).
    pub fn new(model: &Path) -> Result<Turns, String> {
        #[cfg(feature = "speech")]
        {
            use sherpa_onnx::{SileroVadModelConfig, VadModelConfig, VoiceActivityDetector};
            if !model.is_file() {
                return Err("The voice isn't set up yet.".into());
            }
            let config = VadModelConfig {
                silero_vad: SileroVadModelConfig {
                    model: Some(model.to_string_lossy().into_owned()),
                    threshold: 0.5,
                    min_silence_duration: PAUSE,
                    min_speech_duration: 0.25,
                    window_size: WINDOW as i32,
                    max_speech_duration: 60.0,
                },
                sample_rate: crate::RATE as i32,
                num_threads: 1,
                ..Default::default()
            };
            let vad = VoiceActivityDetector::create(&config, 90.0)
                .ok_or("Couldn't load the voice activity detector. Set the voice up again.")?;
            Ok(Turns {
                vad,
                pending: Vec::new(),
                fed: 0,
            })
        }
        #[cfg(not(feature = "speech"))]
        {
            let _ = model;
            Err("This build of Mnemo was made without voices.".into())
        }
    }

    /// Takes more of the microphone (16 kHz mono) and returns any turns it ended.
    pub fn accept(&mut self, samples: &[f32]) -> Vec<Utterance> {
        self.pending.extend_from_slice(samples);
        let whole = self.pending.len() - self.pending.len() % WINDOW;
        let mut out = Vec::new();
        #[cfg(feature = "speech")]
        {
            for window in self.pending[..whole].chunks_exact(WINDOW) {
                self.vad.accept_waveform(window);
                self.fed += WINDOW as u64;
                while let Some(segment) = self.vad.front() {
                    out.push(Utterance {
                        start: segment.start().max(0) as u64,
                        samples: segment.samples().to_vec(),
                    });
                    self.vad.pop();
                }
            }
        }
        self.pending.drain(..whole);
        out
    }

    /// Someone is speaking right now.
    pub fn speaking(&self) -> bool {
        #[cfg(feature = "speech")]
        {
            self.vad.detected()
        }
        #[cfg(not(feature = "speech"))]
        false
    }

    /// Samples given to the detector so far: "now", in [`Utterance::start`]'s terms.
    pub fn now(&self) -> u64 {
        self.fed
    }
}

/// The rule for talking over Mnemo: speech that stays clearly louder than the echo of the
/// playback, for [`BargeIn::HOLD`].
#[derive(Debug, Clone)]
pub struct BargeIn {
    /// How loud the microphone hears the speakers: microphone level over playback level,
    /// learnt while Mnemo speaks and the learner doesn't. It starts high (loud speakers,
    /// close microphone) and falls quickly with headphones.
    pub coupling: f32,
    /// How long the learner has been talking over the voice, in seconds.
    held: f32,
}

impl Default for BargeIn {
    fn default() -> Self {
        BargeIn {
            coupling: 0.5,
            held: 0.0,
        }
    }
}

impl BargeIn {
    /// Talking over the voice for this long interrupts it.
    pub const HOLD: f32 = 0.3;
    /// How much louder than the predicted echo the learner must be.
    pub const MARGIN: f32 = 2.5;
    /// Below this the microphone hears nothing worth acting on.
    pub const QUIET: f32 = 0.02;

    /// One step of `dt` seconds: the microphone's level, the playback's level (both 0 to
    /// 1, the playback's held over the last fraction of a second so the echo's delay is
    /// covered) and whether the detector hears speech. True when the learner interrupts.
    pub fn step(&mut self, mic: f32, playback: f32, speech: bool, dt: f32) -> bool {
        if playback <= 0.0 {
            self.held = 0.0;
            return false;
        }
        let echo = self.coupling * playback;
        let over = speech && mic > Self::QUIET && mic > Self::MARGIN * echo;
        if over {
            self.held += dt;
        } else {
            self.held = (self.held - dt).max(0.0);
            // Learn the echo from moments that aren't the learner talking over it.
            if playback > 0.01 {
                let seen = (mic / playback).min(4.0);
                let rate = if seen < self.coupling { 0.15 } else { 0.05 };
                self.coupling += (seen - self.coupling) * rate;
            }
        }
        if self.held >= Self::HOLD {
            self.held = 0.0;
            return true;
        }
        false
    }
}

/// The level of a stretch of sound: its root mean square.
pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 0.032;

    #[test]
    fn echo_alone_never_interrupts() {
        let mut b = BargeIn::default();
        // Laptop speakers: the microphone hears the voice at 60% of its level, and the
        // detector takes it for speech.
        for i in 0..300 {
            let play = 0.2 + 0.1 * ((i as f32) * 0.3).sin();
            assert!(!b.step(0.6 * play, play, true, DT), "step {i}");
        }
        assert!((b.coupling - 0.6).abs() < 0.1, "{}", b.coupling);
    }

    #[test]
    fn talking_over_the_voice_interrupts_after_a_moment() {
        let mut b = BargeIn::default();
        for _ in 0..60 {
            b.step(0.05, 0.2, false, DT);
        }
        // The learner speaks, much louder than the echo (0.05).
        let steps = (0..30).take_while(|_| !b.step(0.4, 0.2, true, DT)).count();
        let took = (steps + 1) as f32 * DT;
        assert!(
            (BargeIn::HOLD..BargeIn::HOLD + 2.0 * DT).contains(&took),
            "{took}"
        );
    }

    #[test]
    fn with_headphones_a_normal_voice_interrupts() {
        let mut b = BargeIn::default();
        for _ in 0..60 {
            assert!(!b.step(0.003, 0.3, false, DT));
        }
        assert!(b.coupling < 0.05, "{}", b.coupling);
        assert!((0..20).any(|_| b.step(0.08, 0.3, true, DT)));
    }

    #[test]
    fn a_cough_or_a_quiet_room_does_not_interrupt() {
        let mut b = BargeIn::default();
        for _ in 0..60 {
            b.step(0.01, 0.2, false, DT);
        }
        // Loud for a tenth of a second only.
        for _ in 0..3 {
            assert!(!b.step(0.5, 0.2, true, DT));
        }
        for _ in 0..20 {
            assert!(!b.step(0.01, 0.2, false, DT));
        }
        // Speech too quiet to be anything but noise.
        for _ in 0..40 {
            assert!(!b.step(0.015, 0.2, true, DT));
        }
        // Nothing playing: nothing to interrupt.
        assert!(!(0..40).any(|_| b.step(0.5, 0.0, true, DT)));
    }

    #[test]
    fn levels_are_root_mean_square() {
        assert_eq!(rms(&[]), 0.0);
        assert!((rms(&[0.5, -0.5]) - 0.5).abs() < 1e-6);
    }

    /// With the real detector in `MNEMO_TEST_VOICES`: a voice saying a sentence, then
    /// silence, is one turn that ends about [`PAUSE`] after the words.
    #[cfg(feature = "speech")]
    #[test]
    fn the_real_detector_hears_a_turn_end() {
        let Ok(dir) = std::env::var("MNEMO_TEST_VOICES") else {
            return;
        };
        let dir = Path::new(&dir);
        let speaker =
            crate::speech::Speaker::load(crate::speech::SpeechVoice::Female1, dir).unwrap();
        let audio = speaker
            .say("How does the camshaft know when to open the valve?", "en")
            .unwrap();
        let speech = crate::to_whisper_input(&audio.samples, 1, audio.rate);
        let mut sound = vec![0.0f32; 8_000];
        sound.extend(&speech);
        sound.extend(vec![0.0f32; 32_000]);
        let mut turns = Turns::new(&dir.join(crate::speech::VAD_FILE)).unwrap();
        let mut heard = Vec::new();
        let mut ended_at = None;
        for chunk in sound.chunks(480) {
            let got = turns.accept(chunk);
            if !got.is_empty() && ended_at.is_none() {
                ended_at = Some(turns.now());
            }
            heard.extend(got);
        }
        assert_eq!(
            heard.len(),
            1,
            "{:?}",
            heard.iter().map(|u| u.samples.len()).collect::<Vec<_>>()
        );
        let u = &heard[0];
        // Voices lead and trail with a little silence of their own.
        let loud = |x: &&f32| x.abs() > 0.02;
        let lead = speech.iter().position(|x| loud(&x)).unwrap_or(0) as u64;
        let trail = speech.iter().rev().position(|x| loud(&x)).unwrap_or(0) as u64;
        let words_end = 8_000 + speech.len() as u64 - trail;
        assert!(
            u.start < 8_000 + lead + 4_000,
            "starts near the words: {}",
            u.start
        );
        let delay = (ended_at.unwrap() - words_end) as f32 / 16_000.0;
        assert!(
            (PAUSE - 0.2..PAUSE + 0.5).contains(&delay),
            "turn ended {delay} s after"
        );
    }
}
