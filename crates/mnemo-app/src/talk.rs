//! Talking with Mnemo out loud: the microphone stays open, Silero hears when the learner
//! stops, Whisper writes down what they said (sent as their message), and the reply is
//! read aloud sentence by sentence while Claude is still writing it. Talking over the
//! voice stops it.
//!
//! Three threads do the work, so nothing waits on the window:
//! - **listen**: drains the microphone every [`STEP`], runs the voice activity detector
//!   and the talking-over rule ([`BargeIn`]), and transcribes each turn;
//! - **speak**: loads the voice once, then turns each sentence into sound;
//! - **play**: the speakers ([`Player`]), fed from a queue that an interruption empties.
//!
//! [`Talk::poll`] hands what happened to `main.rs` as [`Event`]s; `main.rs` feeds the
//! streaming reply in with [`Talk::follow`].
//!
//! `MNEMO_VOICE_MOCK="some text"` stands in for the microphone (a container has none): the
//! learner "says" that text once, a few seconds after the conversation starts. The voice
//! is real when it is set up; when it can't load (a stand-in file), each sentence is
//! silence as long as it would take to say.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use mnemo_voice::listen::{self, BargeIn, Turns, PAUSE};
use mnemo_voice::sentences::Sentences;
use mnemo_voice::speech::{Audio, Speaker, SpeechVoice, VAD_FILE};
use mnemo_voice::{Engine, Language};

use crate::voice::Recording;

/// How often the listener takes what the microphone heard.
const STEP: Duration = Duration::from_millis(30);

/// The shortest turn worth writing down: shorter is a click or a breath.
const SHORTEST: usize = mnemo_voice::RATE as usize * 3 / 10;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the conversation is doing, for the line above the composer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// The voice is loading.
    Starting,
    /// Waiting for the learner to speak.
    Listening,
    /// The learner is speaking.
    Hearing,
    /// Whisper is writing down what they said.
    WritingDown,
    /// Their words were sent; the reply hasn't started being spoken.
    Thinking,
    /// Mnemo is speaking.
    Speaking,
}

/// Something that happened, for `main.rs`.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The learner finished a turn: what they said, roughly when they stopped and how long
    /// Whisper took.
    Said {
        text: String,
        stopped: Instant,
        whisper: Duration,
    },
    /// The learner talked over Mnemo, which stopped.
    Interrupted,
    /// Mnemo's voice started (first sound of a reply).
    Spoke(Instant),
    /// Something went wrong; the conversation goes on if it can.
    Problem(String),
    /// The microphone or the voice can't work: the conversation is over.
    Ended(String),
}

/// What the threads share with the app.
struct Shared {
    stop: AtomicBool,
    /// The learner is speaking (the detector hears speech).
    hearing: AtomicBool,
    writing_down: AtomicBool,
    /// The voice is loaded.
    ready: AtomicBool,
    /// The microphone's level, 0 to 1, as `f32` bits.
    level: AtomicU32,
    /// Bumped by an interruption: sentences of an older generation are dropped.
    generation: AtomicU64,
    /// Sentences sent to the speaker and not yet played or dropped.
    queued: AtomicUsize,
    player: Player,
    /// The language Mnemo speaks in (a Whisper code): the one set for voice input, or the
    /// one Whisper last heard the learner use when it is left to detect.
    spoken: Mutex<&'static str>,
}

impl Shared {
    /// Mnemo has something to say, playing or about to.
    fn speaking(&self) -> bool {
        self.player.busy() || self.queued.load(Ordering::Relaxed) > 0
    }
}

/// A spoken conversation under way.
pub struct Talk {
    shared: Arc<Shared>,
    events: mpsc::Receiver<Event>,
    say: mpsc::Sender<(u64, String)>,
    sentences: Sentences,
    /// The reply being read aloud: its place in the conversation and how much of its text
    /// has been taken.
    following: Option<(usize, usize)>,
    /// The learner's words were sent and the reply hasn't finished being spoken.
    pub awaiting: bool,
    /// The voice speaking.
    pub voice: SpeechVoice,
    /// When the learner's last turn ended and Whisper finished, for the latency note.
    pub turn: Option<(Instant, Duration)>,
}

/// What a conversation needs from voice input's settings.
pub struct Setup {
    pub voice: SpeechVoice,
    pub voices_dir: PathBuf,
    pub whisper: Arc<Engine>,
    pub whisper_model: PathBuf,
    pub language: Language,
    /// `MNEMO_VOICE_MOCK`'s text, standing in for the microphone.
    pub mock: Option<String>,
}

impl Talk {
    /// Opens the microphone and the speakers and starts loading the voice.
    pub fn start(setup: Setup) -> Result<Talk, String> {
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            hearing: AtomicBool::new(false),
            writing_down: AtomicBool::new(false),
            ready: AtomicBool::new(false),
            level: AtomicU32::new(0),
            generation: AtomicU64::new(0),
            queued: AtomicUsize::new(0),
            player: Player::start(),
            spoken: Mutex::new(if setup.language == Language::AUTO {
                "en"
            } else {
                setup.language.code
            }),
        });
        let (events_tx, events) = mpsc::channel();
        let (say, sentences_rx) = mpsc::channel();

        let turns = if setup.mock.is_some() {
            None
        } else {
            Some(Turns::new(&setup.voices_dir.join(VAD_FILE))?)
        };
        {
            let (shared, tx) = (shared.clone(), events_tx.clone());
            let Setup {
                whisper,
                whisper_model,
                language,
                mock,
                ..
            } = &setup;
            let (whisper, model, language, mock) = (
                whisper.clone(),
                whisper_model.clone(),
                *language,
                mock.clone(),
            );
            std::thread::Builder::new()
                .name("talk-listen".into())
                .spawn(move || match (mock, turns) {
                    (Some(text), _) => listen_mock(&shared, &tx, text),
                    (None, Some(turns)) => listen(&shared, &tx, turns, &whisper, &model, language),
                    (None, None) => {}
                })
                .map_err(|e| e.to_string())?;
        }
        {
            let shared = shared.clone();
            let (voice, dir, mock) = (setup.voice, setup.voices_dir.clone(), setup.mock.is_some());
            std::thread::Builder::new()
                .name("talk-speak".into())
                .spawn(move || speak(&shared, &events_tx, sentences_rx, voice, &dir, mock))
                .map_err(|e| e.to_string())?;
        }
        Ok(Talk {
            shared,
            events,
            say,
            sentences: Sentences::new(),
            following: None,
            awaiting: false,
            voice: setup.voice,
            turn: None,
        })
    }

    /// Ends the conversation: the microphone closes and the voice stops.
    pub fn stop(&self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.interrupt();
        self.shared.player.close();
    }

    /// Stops what Mnemo is saying (the learner pressed Skip, or talked over it).
    pub fn interrupt(&self) {
        self.shared.generation.fetch_add(1, Ordering::Relaxed);
        self.shared.player.clear();
    }

    pub fn phase(&self) -> Phase {
        let s = &self.shared;
        if !s.ready.load(Ordering::Relaxed) {
            Phase::Starting
        } else if s.writing_down.load(Ordering::Relaxed) {
            Phase::WritingDown
        } else if s.speaking() {
            Phase::Speaking
        } else if s.hearing.load(Ordering::Relaxed) {
            Phase::Hearing
        } else if self.awaiting {
            Phase::Thinking
        } else {
            Phase::Listening
        }
    }

    /// How loud the microphone is right now, 0 to 1.
    pub fn level(&self) -> f32 {
        f32::from_bits(self.shared.level.load(Ordering::Relaxed))
    }

    /// Read aloud the reply at `index` in the conversation, from its start.
    pub fn read_reply(&mut self, index: usize) {
        self.sentences = Sentences::new();
        self.following = Some((index, 0));
    }

    /// The reply being read aloud, if any.
    pub fn following(&self) -> Option<usize> {
        self.following.map(|(i, _)| i)
    }

    /// Stop reading the reply (it was stopped).
    pub fn forget_reply(&mut self) {
        self.following = None;
        self.sentences = Sentences::new();
    }

    /// Takes the reply's text so far (`text`, the whole of it; `done` once it is
    /// complete) and speaks the sentences it finished.
    pub fn follow(&mut self, text: &str, done: bool) {
        let Some((index, taken)) = self.following else {
            return;
        };
        let new = text.get(taken..).unwrap_or_default();
        let mut said = self.sentences.push(new);
        if done {
            said.extend(self.sentences.finish());
            self.following = None;
        } else {
            self.following = Some((index, text.len()));
        }
        let generation = self.shared.generation.load(Ordering::Relaxed);
        for sentence in said {
            self.shared.queued.fetch_add(1, Ordering::Relaxed);
            if self.say.send((generation, sentence)).is_err() {
                self.shared.queued.fetch_sub(1, Ordering::Relaxed);
            }
        }
    }

    /// Mnemo is saying something, or about to.
    pub fn speaking(&self) -> bool {
        self.shared.speaking()
    }

    /// What happened since the last call.
    pub fn poll(&mut self) -> Vec<Event> {
        let mut out: Vec<Event> = self.events.try_iter().collect();
        if let Some(at) = self.shared.player.take_started() {
            out.push(Event::Spoke(at));
        }
        if self.awaiting && self.following.is_none() && !self.shared.speaking() {
            self.awaiting = false;
        }
        out
    }
}

impl Drop for Talk {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The listening thread with a real microphone.
fn listen(
    shared: &Shared,
    tx: &mpsc::Sender<Event>,
    mut turns: Turns,
    whisper: &Engine,
    model: &Path,
    language: Language,
) {
    let mic = Recording::start(None);
    // Whisper loads while the learner thinks of what to say.
    let _ = whisper.warm(model);
    let mut barge = BargeIn::default();
    // Speech ending before this sample (counted as the detector counts) is Mnemo's own
    // voice coming back through the microphone, not the learner.
    let mut accept_from = 0u64;
    let mut talked_over = false;
    let dt = STEP.as_secs_f32();
    while !shared.stop.load(Ordering::Relaxed) {
        std::thread::sleep(STEP);
        if let Some(e) = mic.error() {
            let _ = tx.send(Event::Ended(e));
            return;
        }
        let heard = mic.drain();
        let level = listen::rms(&heard);
        shared.level.store(level.to_bits(), Ordering::Relaxed);
        let done = turns.accept(&heard);
        let speech = turns.speaking();
        shared.hearing.store(speech, Ordering::Relaxed);
        if talked_over && !speech && !shared.speaking() {
            // The interruption is over; its turn (from `accept_from`) is still taken.
            talked_over = false;
        }
        if shared.speaking() && !talked_over {
            if barge.step(level, shared.player.level(), speech, dt) {
                talked_over = true;
                shared.generation.fetch_add(1, Ordering::Relaxed);
                shared.player.clear();
                // Keep the half second before: the learner started before it was sure.
                accept_from = turns.now().saturating_sub(mnemo_voice::RATE as u64 / 2);
                let _ = tx.send(Event::Interrupted);
            } else {
                accept_from = turns.now() + mnemo_voice::RATE as u64 * 3 / 10;
            }
        }
        for turn in done {
            if turn.end() <= accept_from {
                continue;
            }
            talked_over = false;
            let skip = (accept_from.saturating_sub(turn.start) as usize).min(turn.samples.len());
            let samples = &turn.samples[skip..];
            if samples.len() < SHORTEST {
                continue;
            }
            shared.writing_down.store(true, Ordering::Relaxed);
            let started = Instant::now();
            let result = whisper.hear(model, samples, language);
            let took = started.elapsed();
            shared.writing_down.store(false, Ordering::Relaxed);
            match result {
                Ok((text, spoken)) if !text.trim().is_empty() => {
                    if let Some(code) = spoken {
                        *shared.spoken.lock().unwrap_or_else(|e| e.into_inner()) = code;
                    }
                    let stopped = started
                        .checked_sub(Duration::from_secs_f32(PAUSE))
                        .unwrap_or(started);
                    let _ = tx.send(Event::Said {
                        text,
                        stopped,
                        whisper: took,
                    });
                }
                Ok(_) => {}
                Err(e) => {
                    let _ = tx.send(Event::Problem(e));
                }
            }
        }
    }
}

/// The listening thread standing in for a microphone: the learner says `text` once.
fn listen_mock(shared: &Shared, tx: &mpsc::Sender<Event>, text: String) {
    let start = Instant::now();
    let mut said = false;
    while !shared.stop.load(Ordering::Relaxed) {
        std::thread::sleep(STEP);
        let t = start.elapsed().as_secs_f32();
        let hearing = !said && (1.5..3.0).contains(&t);
        shared.hearing.store(hearing, Ordering::Relaxed);
        let level = if hearing {
            0.2 + 0.15 * (t * 9.0).sin().abs()
        } else {
            0.01
        };
        shared.level.store(level.to_bits(), Ordering::Relaxed);
        shared
            .writing_down
            .store(!said && (3.0..3.6).contains(&t), Ordering::Relaxed);
        if !said && t >= 3.6 {
            said = true;
            shared.writing_down.store(false, Ordering::Relaxed);
            let _ = tx.send(Event::Said {
                text: text.clone(),
                stopped: start + Duration::from_secs_f32(3.0),
                whisper: Duration::from_millis(600),
            });
        }
    }
}

/// The speaking thread: loads the voice, then says each sentence of the current
/// generation.
fn speak(
    shared: &Shared,
    tx: &mpsc::Sender<Event>,
    sentences: mpsc::Receiver<(u64, String)>,
    voice: SpeechVoice,
    dir: &Path,
    mock: bool,
) {
    let speaker = match Speaker::load(voice, dir) {
        Ok(s) => Some(s),
        Err(_) if mock => None,
        Err(e) => {
            let _ = tx.send(Event::Ended(e));
            return;
        }
    };
    shared.ready.store(true, Ordering::Relaxed);
    for (generation, text) in sentences {
        if shared.stop.load(Ordering::Relaxed) {
            break;
        }
        if generation == shared.generation.load(Ordering::Relaxed) {
            let language = *shared.spoken.lock().unwrap_or_else(|e| e.into_inner());
            let audio = match &speaker {
                Some(s) => s.say(&text, language),
                None => Ok(silence_for(&text)),
            };
            match audio {
                Ok(audio) => {
                    if generation == shared.generation.load(Ordering::Relaxed) {
                        shared.player.push(&audio);
                    }
                }
                Err(e) => {
                    let _ = tx.send(Event::Problem(e));
                }
            }
        }
        shared.queued.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Stand-in sound for a sentence: silence as long as saying it would take (about
/// three words a second).
fn silence_for(text: &str) -> Audio {
    let words = text.split_whitespace().count().max(1);
    Audio {
        samples: vec![0.0; words * 22_050 / 3],
        rate: 22_050,
    }
}

/// The sound waiting to play, at the output's rate.
#[derive(Default)]
struct Queue {
    samples: VecDeque<f32>,
    /// The output's sample rate (0 until it is open).
    rate: u32,
    /// Recent levels of what played, with when, for the echo rule.
    levels: VecDeque<(Instant, f32)>,
    /// Sound started after silence, and when: taken by [`Player::take_started`].
    started: Option<Instant>,
    closed: bool,
}

/// The speakers: a queue of sound and the thread that plays it. Without an output device
/// (a container), a clock takes the sound away at the speed it would play, so everything
/// else behaves the same.
pub struct Player {
    queue: Arc<Mutex<Queue>>,
}

/// How long the playback level is held, to cover the echo's delay to the microphone.
const LEVEL_HOLD: Duration = Duration::from_millis(250);

impl Player {
    fn start() -> Player {
        let queue = Arc::new(Mutex::new(Queue::default()));
        let q = queue.clone();
        let _ =
            std::thread::Builder::new()
                .name("talk-play".into())
                .spawn(move || match open_output(q.clone()) {
                    Ok(_stream) => {
                        while !lock(&q).closed {
                            std::thread::sleep(Duration::from_millis(50));
                        }
                    }
                    Err(_) => play_by_clock(&q),
                });
        Player { queue }
    }

    /// Adds `audio` to what is to be played.
    fn push(&self, audio: &Audio) {
        let mut q = lock(&self.queue);
        // Wait for the output to say its rate (it opens at once; a clock uses 22.05 kHz).
        let rate = if q.rate == 0 { audio.rate } else { q.rate };
        let resampled = resample(&audio.samples, audio.rate, rate);
        q.samples.extend(resampled);
    }

    /// Stops at once and forgets everything queued.
    fn clear(&self) {
        let mut q = lock(&self.queue);
        q.samples.clear();
        q.levels.clear();
    }

    fn close(&self) {
        let mut q = lock(&self.queue);
        q.samples.clear();
        q.closed = true;
    }

    fn busy(&self) -> bool {
        !lock(&self.queue).samples.is_empty()
    }

    /// How loud the playback has been over the last [`LEVEL_HOLD`] (0 when silent).
    fn level(&self) -> f32 {
        let q = lock(&self.queue);
        let since = Instant::now() - LEVEL_HOLD;
        q.levels
            .iter()
            .filter(|(at, _)| *at >= since)
            .fold(0.0, |m, (_, l)| m.max(*l))
    }

    fn take_started(&self) -> Option<Instant> {
        lock(&self.queue).started.take()
    }
}

/// Takes `n` samples (or silence) off the queue, noting the level and a start after
/// silence.
fn take(q: &mut Queue, n: usize) -> impl Iterator<Item = f32> {
    let k = n.min(q.samples.len());
    let out: Vec<f32> = q.samples.drain(..k).collect();
    if k > 0 {
        let now = Instant::now();
        if q.levels.is_empty() {
            q.started = Some(now);
        }
        q.levels.push_back((now, listen::rms(&out)));
        while q
            .levels
            .front()
            .is_some_and(|(at, _)| now - *at > LEVEL_HOLD)
        {
            q.levels.pop_front();
        }
    } else {
        // Silence: the next sound is a new start.
        q.levels.clear();
    }
    out.into_iter().chain(std::iter::repeat_n(0.0, n - k))
}

/// Without speakers, takes sound away in real time.
fn play_by_clock(queue: &Mutex<Queue>) {
    lock(queue).rate = 22_050;
    let step = Duration::from_millis(20);
    loop {
        std::thread::sleep(step);
        let mut q = lock(queue);
        if q.closed {
            return;
        }
        let n = q.rate as usize / 50;
        let _ = take(&mut q, n).count();
    }
}

/// Opens the default output device, playing from `queue`.
fn open_output(queue: Arc<Mutex<Queue>>) -> Result<cpal::Stream, String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("No speakers were found.")?;
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    lock(&queue).rate = config.sample_rate.0;
    let channels = config.channels.max(1) as usize;
    fn build<T>(
        device: &cpal::Device,
        config: &cpal::StreamConfig,
        queue: Arc<Mutex<Queue>>,
        channels: usize,
    ) -> Result<cpal::Stream, cpal::BuildStreamError>
    where
        T: cpal::SizedSample + cpal::FromSample<f32>,
    {
        use cpal::traits::DeviceTrait;
        device.build_output_stream(
            config,
            move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
                let mut q = lock(&queue);
                let frames = out.len() / channels;
                for (frame, s) in out.chunks_mut(channels).zip(take(&mut q, frames)) {
                    for o in frame {
                        *o = T::from_sample(s.clamp(-1.0, 1.0));
                    }
                }
            },
            |_| {},
            None,
        )
    }
    let stream = match format {
        cpal::SampleFormat::F32 => build::<f32>(&device, &config, queue, channels),
        cpal::SampleFormat::I16 => build::<i16>(&device, &config, queue, channels),
        cpal::SampleFormat::U16 => build::<u16>(&device, &config, queue, channels),
        cpal::SampleFormat::I32 => build::<i32>(&device, &config, queue, channels),
        other => return Err(format!("The speakers' format ({other:?}) isn't supported.")),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

/// `samples` at `from` Hz as `to` Hz, by straight lines between samples (speech from the
/// voices is already smooth, so this is enough).
pub fn resample(samples: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || from == 0 || to == 0 || samples.is_empty() {
        return samples.to_vec();
    }
    let step = from as f64 / to as f64;
    let n = ((samples.len() as f64) / step).floor() as usize;
    (0..n)
        .map(|i| {
            let x = i as f64 * step;
            let a = x.floor() as usize;
            let b = (a + 1).min(samples.len() - 1);
            let t = (x - a as f64) as f32;
            samples[a] * (1.0 - t) + samples[b] * t
        })
        .collect()
}

/// "1.4 s" for the latency note.
pub fn seconds(d: Duration) -> String {
    format!("{:.1} s", d.as_secs_f32())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(name: &str, mock: &str) -> Setup {
        let dir = std::env::temp_dir().join(format!("mnemo-talk-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Setup {
            voice: SpeechVoice::Female1,
            voices_dir: dir.clone(),
            whisper: Arc::new(Engine::new()),
            whisper_model: dir.join("ggml-base.bin"),
            language: Language::AUTO,
            mock: Some(mock.to_string()),
        }
    }

    fn wait_for(talk: &mut Talk, what: impl Fn(&Event) -> bool) -> Vec<Event> {
        let mut seen = Vec::new();
        for _ in 0..600 {
            let events = talk.poll();
            let found = events.iter().any(&what);
            seen.extend(events);
            if found {
                return seen;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("never happened; saw {seen:?}");
    }

    #[test]
    fn a_turn_is_heard_then_the_reply_is_spoken_sentence_by_sentence() {
        let mut talk = Talk::start(setup("turn", "How does a cam work?")).unwrap();
        let events = wait_for(&mut talk, |e| matches!(e, Event::Said { .. }));
        let Some(Event::Said { text, .. }) =
            events.iter().find(|e| matches!(e, Event::Said { .. }))
        else {
            unreachable!()
        };
        assert_eq!(text, "How does a cam work?");
        assert_eq!(talk.phase(), Phase::Listening);
        talk.awaiting = true;
        assert_eq!(talk.phase(), Phase::Thinking);

        // The reply streams in; the first sentence is spoken before the rest arrives.
        talk.read_reply(1);
        talk.follow("A cam is an egg-shaped wheel. As it", false);
        wait_for(&mut talk, |e| matches!(e, Event::Spoke(_)));
        assert_eq!(talk.phase(), Phase::Speaking);
        talk.follow(
            "A cam is an egg-shaped wheel. As it turns, it pushes the valve.\n```quiz\n{}\n```",
            true,
        );
        assert_eq!(talk.following(), None);
        // Stand-in speech: silence as long as the words; then it listens again.
        for _ in 0..600 {
            talk.poll();
            if !talk.speaking() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!talk.speaking());
        talk.poll();
        assert!(!talk.awaiting);
        assert_eq!(talk.phase(), Phase::Listening);
    }

    #[test]
    fn an_interruption_drops_what_was_still_to_be_said() {
        let mut talk = Talk::start(setup("interrupt", "x")).unwrap();
        while talk.phase() == Phase::Starting {
            std::thread::sleep(Duration::from_millis(10));
        }
        talk.read_reply(1);
        talk.follow(
            "One sentence here. Two sentences here. Three here. Four. ",
            false,
        );
        wait_for(&mut talk, |e| matches!(e, Event::Spoke(_)));
        talk.interrupt();
        talk.forget_reply();
        // What was queued drains without playing.
        for _ in 0..300 {
            if !talk.speaking() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!talk.speaking());
        talk.follow("Five.", true);
        assert!(!talk.speaking(), "a forgotten reply isn't read");
    }

    #[test]
    fn resampling_keeps_length_and_shape() {
        let tone: Vec<f32> = (0..22_050)
            .map(|i| (i as f32 * 220.0 * std::f32::consts::TAU / 22_050.0).sin())
            .collect();
        let out = resample(&tone, 22_050, 48_000);
        assert_eq!(out.len(), 48_000);
        let crossings = out.windows(2).filter(|w| w[0] * w[1] < 0.0).count();
        assert!((430..=450).contains(&crossings), "{crossings}");
        assert_eq!(resample(&[0.1, 0.2], 16_000, 16_000), vec![0.1, 0.2]);
        assert!(resample(&[], 22_050, 48_000).is_empty());
    }

    #[test]
    fn the_queue_notes_levels_and_starts() {
        let mut q = Queue {
            rate: 100,
            ..Queue::default()
        };
        assert_eq!(take(&mut q, 4).collect::<Vec<_>>(), vec![0.0; 4]);
        q.samples.extend([0.5, -0.5, 0.5]);
        let out: Vec<f32> = take(&mut q, 4).collect();
        assert_eq!(out, vec![0.5, -0.5, 0.5, 0.0]);
        assert!(q.started.is_some());
        assert!((q.levels.back().unwrap().1 - 0.5).abs() < 1e-6);
    }
}
