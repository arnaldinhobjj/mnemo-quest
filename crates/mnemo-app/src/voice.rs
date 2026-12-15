//! Speaking instead of typing: the microphone, the one-time Whisper setup and the
//! background transcription, as one small state machine the composer draws.
//!
//! Recording, downloading and transcribing all run on their own threads; [`Voice::poll`]
//! (called on a short timer only while one of them is under way) collects what happened as
//! [`Event`]s for `main.rs` to act on. What was said is put into the composer, not sent, so
//! the learner can fix a misheard word first.
//!
//! `MNEMO_VOICE_MOCK="some text"` stands in for the microphone and the model (a container
//! has neither): recording captures nothing and "transcribing" returns that text after a
//! moment. Only for checking the screens headless.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use mnemo_voice::speech::SpeechVoice;
use mnemo_voice::{DownloadError, Engine, Language, Model, Progress, VoiceSettings};

/// The longest one recording may run before it stops by itself.
pub const MAX_RECORDING: Duration = Duration::from_secs(120);

/// How often the words so far are written down while the learner speaks.
const PARTIAL_EVERY: Duration = Duration::from_millis(1500);

/// The most recent sound written down for the words so far: older words are already on
/// screen, and Whisper works through 30 s at a time.
const PARTIAL_WINDOW: Duration = Duration::from_secs(20);

/// Where what was said goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Target {
    /// The chat's message box.
    #[default]
    Composer,
    /// The answer box at a stop of a memory palace walk.
    Walk,
    /// The open fill-in-the-blank check, in a lesson or a review.
    Blank,
}

/// What the microphone thread shares with the app.
#[derive(Default)]
struct Shared {
    /// Interleaved samples as the device gives them.
    samples: Mutex<Vec<f32>>,
    /// `(channels, rate)` once the stream is open.
    format: Mutex<Option<(u16, u32)>>,
    /// Why the microphone couldn't be opened or stopped working.
    error: Mutex<Option<String>>,
    stop: AtomicBool,
    /// The loudest recent sample, as `f32` bits (for the level dots).
    level: AtomicU32,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A recording under way.
pub struct Recording {
    shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
    started: Instant,
    mock: Option<String>,
    /// The words so far, written down every [`PARTIAL_EVERY`] while the learner speaks.
    partial: Arc<Mutex<String>>,
    /// A writing-down of the words so far is under way.
    partial_busy: Arc<AtomicBool>,
    last_partial: Instant,
}

impl Recording {
    pub(crate) fn start(mock: Option<String>) -> Recording {
        let shared = Arc::new(Shared::default());
        let thread = if mock.is_some() {
            None
        } else {
            let mic = shared.clone();
            std::thread::Builder::new()
                .name("voice-mic".into())
                .spawn(move || match open_mic(mic.clone()) {
                    // The stream lives on this thread until the recording ends.
                    Ok(_stream) => {
                        while !mic.stop.load(Ordering::Relaxed) {
                            std::thread::sleep(Duration::from_millis(20));
                        }
                    }
                    Err(e) => *lock(&mic.error) = Some(e),
                })
                .map_err(|e| *lock(&shared.error) = Some(e.to_string()))
                .ok()
        };
        Recording {
            shared,
            thread,
            started: Instant::now(),
            mock,
            partial: Arc::default(),
            partial_busy: Arc::default(),
            last_partial: Instant::now(),
        }
    }

    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    /// How loud the microphone is right now, 0 to 1.
    pub fn level(&self) -> f32 {
        if self.mock.is_some() {
            // A gentle wobble so the mock's dots move.
            return 0.35 + 0.3 * (self.started.elapsed().as_secs_f32() * 5.0).sin().abs();
        }
        f32::from_bits(self.shared.level.load(Ordering::Relaxed))
    }

    /// The words heard so far (a rough draft: the final writing-down can differ).
    pub fn partial(&self) -> String {
        if let Some(text) = &self.mock {
            // The mock "hears" a word every 0.4 s.
            let n = (self.started.elapsed().as_millis() / 400) as usize;
            return text
                .split_whitespace()
                .take(n)
                .collect::<Vec<_>>()
                .join(" ");
        }
        lock(&self.partial).clone()
    }

    /// The last `window` of sound so far, as 16 kHz mono, without stopping.
    fn snapshot(&self, window: Duration) -> Vec<f32> {
        let (channels, rate) = lock(&self.shared.format).unwrap_or((1, mnemo_voice::RATE));
        let keep = (window.as_secs_f64() * rate as f64) as usize * channels.max(1) as usize;
        let samples = lock(&self.shared.samples);
        let from = samples.len().saturating_sub(keep);
        // Start on a whole frame so the channels don't swap.
        let from = from - from % channels.max(1) as usize;
        mnemo_voice::to_whisper_input(&samples[from..], channels, rate)
    }

    pub(crate) fn error(&self) -> Option<String> {
        lock(&self.shared.error).clone()
    }

    /// What the microphone heard since the last call, as 16 kHz mono, for listening as
    /// it goes (a spoken conversation): the samples are handed over, not kept.
    pub(crate) fn drain(&self) -> Vec<f32> {
        let (channels, rate) = lock(&self.shared.format).unwrap_or((1, mnemo_voice::RATE));
        let channels = channels.max(1) as usize;
        let mut samples = lock(&self.shared.samples);
        // Whole frames only, so the channels don't swap.
        let whole = samples.len() - samples.len() % channels;
        let taken: Vec<f32> = samples.drain(..whole).collect();
        drop(samples);
        mnemo_voice::to_whisper_input(&taken, channels as u16, rate)
    }

    /// Stops the microphone and hands back what it heard as 16 kHz mono.
    fn finish(mut self) -> Vec<f32> {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        let samples = std::mem::take(&mut *lock(&self.shared.samples));
        let (channels, rate) = lock(&self.shared.format).unwrap_or((1, mnemo_voice::RATE));
        mnemo_voice::to_whisper_input(&samples, channels, rate)
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

/// Opens the default microphone and starts filling `shared.samples`.
fn open_mic(shared: Arc<Shared>) -> Result<cpal::Stream, String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    const NO_MIC: &str = "No microphone was found. Plug one in, or allow Mnemo to use the \
                          microphone in System Settings › Privacy & Security › Microphone.";
    let device = cpal::default_host()
        .default_input_device()
        .ok_or(NO_MIC.to_string())?;
    let supported = device
        .default_input_config()
        .map_err(|e| format!("{NO_MIC} ({e})"))?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    *lock(&shared.format) = Some((config.channels, config.sample_rate.0));
    let on_error = {
        let shared = shared.clone();
        move |e: cpal::StreamError| {
            *lock(&shared.error) = Some(format!("The microphone stopped: {e}"));
        }
    };
    fn push(shared: &Shared, data: impl Iterator<Item = f32>) {
        let mut samples = lock(&shared.samples);
        let before = samples.len();
        samples.extend(data);
        let peak = mnemo_voice::peak(&samples[before..]);
        shared.level.store(peak.to_bits(), Ordering::Relaxed);
    }
    let stream = match format {
        cpal::SampleFormat::F32 => device.build_input_stream(
            &config,
            move |d: &[f32], _: &cpal::InputCallbackInfo| push(&shared, d.iter().copied()),
            on_error,
            None,
        ),
        cpal::SampleFormat::I16 => device.build_input_stream(
            &config,
            move |d: &[i16], _: &cpal::InputCallbackInfo| {
                push(&shared, d.iter().map(|s| *s as f32 / 32_768.0))
            },
            on_error,
            None,
        ),
        cpal::SampleFormat::U16 => device.build_input_stream(
            &config,
            move |d: &[u16], _: &cpal::InputCallbackInfo| {
                push(&shared, d.iter().map(|s| (*s as f32 - 32_768.0) / 32_768.0))
            },
            on_error,
            None,
        ),
        cpal::SampleFormat::I32 => device.build_input_stream(
            &config,
            move |d: &[i32], _: &cpal::InputCallbackInfo| {
                push(&shared, d.iter().map(|s| *s as f32 / 2_147_483_648.0))
            },
            on_error,
            None,
        ),
        other => {
            return Err(format!(
                "The microphone's format ({other:?}) isn't supported."
            ))
        }
    }
    .map_err(|e| format!("{NO_MIC} ({e})"))?;
    stream.play().map_err(|e| format!("{NO_MIC} ({e})"))?;
    Ok(stream)
}

/// What the microphone button is doing.
pub enum State {
    Idle,
    Recording(Recording),
    Transcribing(mpsc::Receiver<Result<String, String>>),
}

/// Where the one-time setup stands (the model file being there is what "ready" means).
pub enum Setup {
    Idle,
    Downloading {
        model: Model,
        progress: Arc<Progress>,
        rx: mpsc::Receiver<Result<PathBuf, DownloadError>>,
    },
    Failed(String),
}

/// Where the speaking voice's one-time setup stands.
pub enum SpeechSetup {
    Idle,
    Downloading {
        voice: SpeechVoice,
        progress: Arc<Progress>,
        rx: mpsc::Receiver<Result<(), DownloadError>>,
    },
    Failed(String),
}

/// Something that finished, for `main.rs` to act on and log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// What the learner said, for the box they spoke into.
    Heard(Target, String),
    /// Nothing usable came of the recording (silence, no microphone, a Whisper error).
    NotHeard(String),
    SetupDone(Model),
    SetupFailed(String),
    SetupCancelled,
    SpeechSetupDone(SpeechVoice),
    SpeechSetupFailed(String),
    SpeechSetupCancelled,
}

/// Voice input as the app holds it.
pub struct Voice {
    pub settings: VoiceSettings,
    settings_dir: PathBuf,
    models_dir: PathBuf,
    pub state: State,
    pub setup: Setup,
    /// The speaking voice's download, for a spoken conversation.
    pub speech_setup: SpeechSetup,
    /// Where the speaking voices live (`~/Mnemo/Models/voices`).
    voices_dir: PathBuf,
    /// The settings card is showing above the composer.
    pub open: bool,
    /// Why the last recording gave nothing, shown by the box it was for until the next try.
    pub note: Option<String>,
    /// The box the current or last recording is for.
    pub target: Target,
    /// Whisper, with its model kept loaded between recordings.
    engine: Arc<Engine>,
    mock: Option<String>,
}

impl Voice {
    /// `models_dir` is where the Whisper models live (`~/Mnemo/Models/whisper`).
    pub fn load(settings_dir: &Path, models_dir: &Path) -> Voice {
        Voice {
            settings: VoiceSettings::load(settings_dir),
            settings_dir: settings_dir.to_path_buf(),
            models_dir: models_dir.to_path_buf(),
            voices_dir: models_dir.parent().unwrap_or(models_dir).join("voices"),
            state: State::Idle,
            setup: Setup::Idle,
            speech_setup: SpeechSetup::Idle,
            open: false,
            note: None,
            target: Target::Composer,
            engine: Arc::new(Engine::new()),
            mock: std::env::var("MNEMO_VOICE_MOCK")
                .ok()
                .filter(|s| !s.is_empty()),
        }
    }

    pub fn models_dir(&self) -> &Path {
        &self.models_dir
    }

    pub fn voices_dir(&self) -> &Path {
        &self.voices_dir
    }

    /// Whisper, shared with a spoken conversation so the model loads once.
    pub fn engine(&self) -> Arc<Engine> {
        self.engine.clone()
    }

    /// The chosen Whisper model's file.
    pub fn model_path(&self) -> PathBuf {
        self.settings.model.path(&self.models_dir)
    }

    /// The chosen speaking voice (and the detector) is on disk.
    pub fn speech_ready(&self) -> bool {
        self.settings.speech.installed(&self.voices_dir)
    }

    /// `(bytes done, bytes in all, unpacking)` while the speaking voice downloads.
    pub fn speech_downloading(&self) -> Option<(u64, u64, bool)> {
        match &self.speech_setup {
            SpeechSetup::Downloading { progress, .. } => Some((
                progress.done.load(Ordering::Relaxed),
                progress.total.load(Ordering::Relaxed),
                progress.unpacking.load(Ordering::Relaxed),
            )),
            _ => None,
        }
    }

    /// Starts downloading the chosen speaking voice.
    pub fn set_up_speech(&mut self) {
        if matches!(self.speech_setup, SpeechSetup::Downloading { .. }) || self.speech_ready() {
            return;
        }
        let voice = self.settings.speech;
        let progress = Arc::new(Progress::default());
        let (tx, rx) = mpsc::channel();
        let dir = self.voices_dir.clone();
        let shared = progress.clone();
        let spawned = std::thread::Builder::new()
            .name("voice-speech-setup".into())
            .spawn(move || {
                let _ = tx.send(mnemo_voice::speech::download(voice, &dir, &shared));
            });
        self.speech_setup = match spawned {
            Ok(_) => SpeechSetup::Downloading {
                voice,
                progress,
                rx,
            },
            Err(e) => SpeechSetup::Failed(e.to_string()),
        };
    }

    pub fn cancel_speech_setup(&mut self) {
        if let SpeechSetup::Downloading { progress, .. } = &self.speech_setup {
            progress.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub fn pick_speech(&mut self, voice: SpeechVoice) -> Result<(), String> {
        if matches!(self.speech_setup, SpeechSetup::Downloading { .. }) {
            return Ok(());
        }
        self.settings.speech = voice;
        self.speech_setup = SpeechSetup::Idle;
        self.settings.save(&self.settings_dir)
    }

    /// Deletes the chosen speaking voice's files.
    pub fn remove_speech(&mut self) -> Result<(), String> {
        mnemo_voice::speech::remove(self.settings.speech, &self.voices_dir)
    }

    /// The chosen model is on disk.
    pub fn ready(&self) -> bool {
        self.settings.model.installed(&self.models_dir)
    }

    pub fn recording(&self) -> Option<&Recording> {
        match &self.state {
            State::Recording(r) => Some(r),
            _ => None,
        }
    }

    pub fn transcribing(&self) -> bool {
        matches!(self.state, State::Transcribing(_))
    }

    /// `(bytes done, bytes in all)` while the model downloads.
    pub fn downloading(&self) -> Option<(u64, u64)> {
        match &self.setup {
            Setup::Downloading { progress, .. } => Some((
                progress.done.load(Ordering::Relaxed),
                progress.total.load(Ordering::Relaxed),
            )),
            _ => None,
        }
    }

    /// Something runs in the background, so [`Voice::poll`] should be called.
    pub fn busy(&self) -> bool {
        !matches!(self.state, State::Idle)
            || matches!(self.setup, Setup::Downloading { .. })
            || matches!(self.speech_setup, SpeechSetup::Downloading { .. })
    }

    /// A microphone button: start listening for `target`, or stop and write it down. Not
    /// set up yet, it opens the settings card instead.
    pub fn mic(&mut self, target: Target) {
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Idle => {
                if self.ready() {
                    self.note = None;
                    self.target = target;
                    self.state = State::Recording(Recording::start(self.mock.clone()));
                    self.warm();
                } else {
                    self.open = true;
                }
            }
            State::Recording(r) => self.state = self.transcribe(r),
            busy @ State::Transcribing(_) => self.state = busy,
        }
    }

    /// Loads the model while the learner speaks, so writing it down starts at once (only
    /// the first recording after starting Mnemo, or after a change of model, waits for it).
    fn warm(&self) {
        if self.mock.is_some() {
            return;
        }
        let engine = self.engine.clone();
        let model = self.settings.model.path(&self.models_dir);
        let _ = std::thread::Builder::new()
            .name("voice-warm".into())
            .spawn(move || {
                // A failure here shows when transcribing, which tries again.
                let _ = engine.warm(&model);
            });
    }

    /// Throws the recording away.
    pub fn discard(&mut self) {
        if matches!(self.state, State::Recording(_)) {
            self.state = State::Idle;
        }
    }

    fn transcribe(&mut self, recording: Recording) -> State {
        let (tx, rx) = mpsc::channel();
        let model = self.settings.model.path(&self.models_dir);
        let language = self.settings.language();
        let engine = self.engine.clone();
        let mock = recording.mock.clone();
        let spawned = std::thread::Builder::new()
            .name("voice-whisper".into())
            .spawn(move || {
                let result = match mock {
                    Some(text) => {
                        std::thread::sleep(Duration::from_millis(1500));
                        Ok(text)
                    }
                    None => {
                        let samples = recording.finish();
                        if samples.len() < mnemo_voice::RATE as usize / 4
                            || mnemo_voice::peak(&samples) < 0.01
                        {
                            Err(
                                "I didn't hear anything. Check the microphone and try again."
                                    .to_string(),
                            )
                        } else {
                            engine.transcribe(&model, &samples, language)
                        }
                    }
                };
                let _ = tx.send(result);
            });
        if let Err(e) = spawned {
            self.note = Some(e.to_string());
            return State::Idle;
        }
        State::Transcribing(rx)
    }

    /// Every [`PARTIAL_EVERY`], writes down the last [`PARTIAL_WINDOW`] of speech in the
    /// background, so the learner sees their words appear while speaking. Skipped while
    /// the last one is still running, so a slow computer just updates less often.
    fn write_down_so_far(&self, r: &mut Recording) {
        if r.mock.is_some()
            || r.last_partial.elapsed() < PARTIAL_EVERY
            || r.partial_busy.load(Ordering::Relaxed)
        {
            return;
        }
        r.last_partial = Instant::now();
        let audio = r.snapshot(PARTIAL_WINDOW);
        if audio.len() < mnemo_voice::RATE as usize || mnemo_voice::peak(&audio) < 0.01 {
            return;
        }
        r.partial_busy.store(true, Ordering::Relaxed);
        let (busy, partial) = (r.partial_busy.clone(), r.partial.clone());
        let (engine, language) = (self.engine.clone(), self.settings.language());
        let model = self.settings.model.path(&self.models_dir);
        let spawned = std::thread::Builder::new()
            .name("voice-partial".into())
            .spawn(move || {
                if let Ok(text) = engine.transcribe(&model, &audio, language) {
                    *lock(&partial) = text;
                }
                busy.store(false, Ordering::Relaxed);
            });
        if spawned.is_err() {
            r.partial_busy.store(false, Ordering::Relaxed);
        }
    }

    pub fn pick_model(&mut self, model: Model) -> Result<(), String> {
        if matches!(self.setup, Setup::Downloading { .. }) {
            return Ok(());
        }
        if self.settings.model != model {
            self.engine.unload();
        }
        self.settings.model = model;
        self.setup = Setup::Idle;
        self.settings.save(&self.settings_dir)
    }

    pub fn pick_language(&mut self, language: Language) -> Result<(), String> {
        self.settings.language = language.code.to_string();
        self.settings.save(&self.settings_dir)
    }

    /// Starts downloading the chosen model.
    pub fn set_up(&mut self) {
        if matches!(self.setup, Setup::Downloading { .. }) || self.ready() {
            return;
        }
        let model = self.settings.model;
        let progress = Arc::new(Progress::default());
        let (tx, rx) = mpsc::channel();
        let dir = self.models_dir.clone();
        let shared = progress.clone();
        let spawned = std::thread::Builder::new()
            .name("voice-setup".into())
            .spawn(move || {
                let _ = tx.send(mnemo_voice::download(model, &dir, &shared));
            });
        self.setup = match spawned {
            Ok(_) => Setup::Downloading {
                model,
                progress,
                rx,
            },
            Err(e) => Setup::Failed(e.to_string()),
        };
    }

    pub fn cancel_setup(&mut self) {
        if let Setup::Downloading { progress, .. } = &self.setup {
            progress.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Deletes the chosen model's file.
    pub fn remove(&mut self) -> Result<(), String> {
        self.discard();
        self.engine.unload();
        mnemo_voice::remove(self.settings.model, &self.models_dir)
    }

    /// Collects what the background work finished since the last call.
    pub fn poll(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Idle => {}
            State::Recording(mut r) => {
                if let Some(e) = r.error() {
                    self.note = Some(e.clone());
                    events.push(Event::NotHeard(e));
                } else if r.elapsed() >= MAX_RECORDING {
                    self.state = self.transcribe(r);
                } else {
                    self.write_down_so_far(&mut r);
                    self.state = State::Recording(r);
                }
            }
            State::Transcribing(rx) => match rx.try_recv() {
                Ok(Ok(text)) if !text.trim().is_empty() => {
                    events.push(Event::Heard(self.target, text))
                }
                Ok(Ok(_)) => {
                    let e = "I couldn't make out any words. Try again, a little closer to the \
                             microphone."
                        .to_string();
                    self.note = Some(e.clone());
                    events.push(Event::NotHeard(e));
                }
                Ok(Err(e)) => {
                    self.note = Some(e.clone());
                    events.push(Event::NotHeard(e));
                }
                Err(mpsc::TryRecvError::Empty) => self.state = State::Transcribing(rx),
                Err(mpsc::TryRecvError::Disconnected) => {
                    let e = "Whisper stopped unexpectedly. Try again.".to_string();
                    self.note = Some(e.clone());
                    events.push(Event::NotHeard(e));
                }
            },
        }
        if let Setup::Downloading { model, rx, .. } = &self.setup {
            let model = *model;
            let done = match rx.try_recv() {
                Ok(r) => Some(r),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(Err(DownloadError::Failed(
                    "The download stopped unexpectedly. Try again.".into(),
                ))),
            };
            match done {
                None => {}
                Some(Ok(_)) => {
                    self.setup = Setup::Idle;
                    events.push(Event::SetupDone(model));
                }
                Some(Err(DownloadError::Cancelled)) => {
                    self.setup = Setup::Idle;
                    events.push(Event::SetupCancelled);
                }
                Some(Err(DownloadError::Failed(e))) => {
                    self.setup = Setup::Failed(e.clone());
                    events.push(Event::SetupFailed(e));
                }
            }
        }
        if let SpeechSetup::Downloading { voice, rx, .. } = &self.speech_setup {
            let voice = *voice;
            let done = match rx.try_recv() {
                Ok(r) => Some(r),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(Err(DownloadError::Failed(
                    "The download stopped unexpectedly. Try again.".into(),
                ))),
            };
            match done {
                None => {}
                Some(Ok(())) => {
                    self.speech_setup = SpeechSetup::Idle;
                    events.push(Event::SpeechSetupDone(voice));
                }
                Some(Err(DownloadError::Cancelled)) => {
                    self.speech_setup = SpeechSetup::Idle;
                    events.push(Event::SpeechSetupCancelled);
                }
                Some(Err(DownloadError::Failed(e))) => {
                    self.speech_setup = SpeechSetup::Failed(e.clone());
                    events.push(Event::SpeechSetupFailed(e));
                }
            }
        }
        events
    }
}

/// "0:07" for a recording's clock.
pub fn clock(d: Duration) -> String {
    let s = d.as_secs();
    format!("{}:{:02}", s / 60, s % 60)
}

/// "34 of 142 MB" while downloading (the total may not be known yet).
pub fn progress_text(done: u64, total: u64) -> String {
    const MB: u64 = 1024 * 1024;
    if total == 0 {
        format!("{} MB", done / MB)
    } else {
        format!("{} of {} MB", done / MB, total.div_ceil(MB))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("mnemo-voice-app-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn voice(name: &str, mock: Option<&str>) -> Voice {
        let dir = scratch(name);
        let mut v = Voice::load(&dir.join("Settings"), &dir.join("Models"));
        v.mock = mock.map(String::from);
        v
    }

    fn wait(v: &mut Voice) -> Vec<Event> {
        for _ in 0..400 {
            let events = v.poll();
            if !events.is_empty() {
                return events;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("nothing happened");
    }

    #[test]
    fn the_mic_opens_setup_until_whisper_is_ready() {
        let mut v = voice("unready", Some("hello"));
        assert!(!v.ready() && !v.open);
        v.mic(Target::Composer);
        assert!(v.open && v.recording().is_none() && !v.busy());
    }

    #[test]
    fn speaking_goes_record_then_transcribe_then_heard() {
        let mut v = voice("speak", Some("How does a cam work?"));
        std::fs::create_dir_all(v.models_dir()).unwrap();
        std::fs::write(v.settings.model.path(v.models_dir()), b"model").unwrap();
        assert!(v.ready());
        v.mic(Target::Composer);
        assert!(v.recording().is_some() && v.busy());
        assert!(v.poll().is_empty());
        v.mic(Target::Composer);
        assert!(v.transcribing());
        // The button does nothing while Whisper works.
        v.mic(Target::Composer);
        assert!(v.transcribing());
        assert_eq!(
            wait(&mut v),
            vec![Event::Heard(
                Target::Composer,
                "How does a cam work?".into()
            )]
        );
        assert!(!v.busy() && v.note.is_none());
    }

    #[test]
    fn words_show_while_speaking_and_go_where_they_were_spoken() {
        let mut v = voice("partial", Some("the valve opens once in two turns"));
        std::fs::create_dir_all(v.models_dir()).unwrap();
        std::fs::write(v.settings.model.path(v.models_dir()), b"model").unwrap();
        v.mic(Target::Walk);
        assert_eq!(v.target, Target::Walk);
        assert_eq!(v.recording().unwrap().partial(), "");
        std::thread::sleep(Duration::from_millis(1250));
        assert_eq!(v.recording().unwrap().partial(), "the valve opens");
        // Any microphone stops the recording; the words still go to the walk.
        v.mic(Target::Composer);
        assert_eq!(
            wait(&mut v),
            vec![Event::Heard(
                Target::Walk,
                "the valve opens once in two turns".into()
            )]
        );
    }

    #[test]
    fn a_snapshot_is_the_recent_sound_as_16k_mono() {
        let r = Recording::start(Some("x".into()));
        *lock(&r.shared.format) = Some((2, 48_000));
        // Three seconds of stereo: the first two silent, the last loud.
        let mut samples = vec![0.0f32; 48_000 * 2 * 2];
        samples.extend(std::iter::repeat_n(0.5, 48_000 * 2));
        *lock(&r.shared.samples) = samples;
        let last = r.snapshot(Duration::from_secs(1));
        assert_eq!(last.len(), 16_000);
        assert!(last.iter().all(|s| (*s - 0.5).abs() < 1e-6));
        assert_eq!(r.snapshot(Duration::from_secs(20)).len(), 48_000);
    }

    #[test]
    fn a_discarded_recording_is_not_transcribed() {
        let mut v = voice("discard", Some("x"));
        std::fs::create_dir_all(v.models_dir()).unwrap();
        std::fs::write(v.settings.model.path(v.models_dir()), b"model").unwrap();
        v.mic(Target::Composer);
        v.discard();
        assert!(!v.busy() && v.poll().is_empty());
    }

    #[test]
    fn picking_a_model_is_saved_and_changes_what_ready_means() {
        let mut v = voice("pick", None);
        std::fs::create_dir_all(v.models_dir()).unwrap();
        std::fs::write(Model::Base.path(v.models_dir()), b"model").unwrap();
        assert!(v.ready());
        v.pick_model(Model::Small).unwrap();
        assert!(!v.ready());
        let again = Voice::load(&v.settings_dir, &v.models_dir);
        assert_eq!(again.settings.model, Model::Small);
        v.pick_language(Language::from_code("pt")).unwrap();
        let again = Voice::load(&v.settings_dir, &v.models_dir);
        assert_eq!(again.settings.language().name, "Português");
        assert_eq!(again.settings.model, Model::Small);
        v.pick_model(Model::Base).unwrap();
        v.remove().unwrap();
        assert!(!v.ready());
    }

    #[test]
    fn clocks_and_progress_read_plainly() {
        assert_eq!(clock(Duration::from_secs(7)), "0:07");
        assert_eq!(clock(Duration::from_secs(83)), "1:23");
        assert_eq!(
            progress_text(36 * 1024 * 1024, 148 * 1024 * 1024),
            "36 of 148 MB"
        );
        assert_eq!(progress_text(3 * 1024 * 1024, 0), "3 MB");
    }
}
