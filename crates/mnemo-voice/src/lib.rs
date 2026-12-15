//! Voice input that stays on this computer: the learner speaks, and Whisper (OpenAI's
//! open speech-to-text model, run here through whisper.cpp) writes it down. Nothing spoken
//! leaves the machine.
//!
//! The engine is compiled into the app; the only thing to set up is the model file, which
//! [`download`] fetches once (75 to 466 MiB) into `~/Mnemo/Models/whisper` and checks
//! against its published SHA-1. [`to_whisper_input`] turns what the microphone gave into
//! what Whisper wants (16 kHz mono), and [`transcribe`] runs the model.
//!
//! For a spoken conversation, [`speech`] holds Mnemo's speaking voices (one download each,
//! like the model), [`listen`] hears when the learner stops talking or talks over the
//! voice, and [`sentences`] cuts a streaming reply into sentences to say.

pub mod listen;
pub mod sentences;
pub mod speech;

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

/// Whisper's sample rate.
pub const RATE: u32 = 16_000;

/// Where the model files come from (whisper.cpp's own model repository). `MNEMO_WHISPER_URL`
/// replaces it, for tests and mirrors.
pub const MODELS_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main";

/// The Whisper models Mnemo offers: all multilingual, so the learner can speak any of
/// Whisper's languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Model {
    Tiny,
    #[default]
    Base,
    Small,
}

impl Model {
    pub const ALL: [Model; 3] = [Model::Tiny, Model::Base, Model::Small];

    /// The key in `voice.json` and in the file name.
    pub fn key(self) -> &'static str {
        match self {
            Model::Tiny => "tiny",
            Model::Base => "base",
            Model::Small => "small",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Model::Tiny => "Tiny",
            Model::Base => "Base",
            Model::Small => "Small",
        }
    }

    /// The download's size in MiB, as whisper.cpp lists it.
    pub fn mib(self) -> u64 {
        match self {
            Model::Tiny => 75,
            Model::Base => 142,
            Model::Small => 466,
        }
    }

    /// What the learner trades: speed against accuracy.
    pub fn note(self) -> &'static str {
        match self {
            Model::Tiny => "fastest, more mistakes",
            Model::Base => "quick and accurate enough for most speech",
            Model::Small => "most accurate, slower",
        }
    }

    /// The file's SHA-1, from whisper.cpp's `models/README.md`.
    pub fn sha1(self) -> &'static str {
        match self {
            Model::Tiny => "bd577a113a864445d4c299885e0cb97d4ba92b5f",
            Model::Base => "465707469ff3a37a2b9b8d8f89f2f99de7299dac",
            Model::Small => "55356645c2b361a969dfd0ef2c5a50d530afd8d5",
        }
    }

    pub fn file_name(self) -> String {
        format!("ggml-{}.bin", self.key())
    }

    /// Where this model's file sits in `dir`.
    pub fn path(self, dir: &Path) -> PathBuf {
        dir.join(self.file_name())
    }

    pub fn installed(self, dir: &Path) -> bool {
        self.path(dir).is_file()
    }
}

impl std::fmt::Display for Model {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} · {} MB · {}", self.name(), self.mib(), self.note())
    }
}

/// A language Whisper can be told to expect, or [`Language::AUTO`] to let it guess from
/// the speech. Telling it helps most with short clips, where a guess can go wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Language {
    /// Whisper's code (`en`, `pt`), or `auto`.
    pub code: &'static str,
    /// The language's name in its own words, so the learner finds theirs.
    pub name: &'static str,
}

impl Language {
    pub const AUTO: Language = Language {
        code: "auto",
        name: "Detect the language",
    };

    /// The languages offered, most spoken first after the automatic choice. All are among
    /// Whisper's; the multilingual models (every model Mnemo offers) know them all.
    pub const ALL: [Language; 17] = [
        Language::AUTO,
        Language::of("en", "English"),
        Language::of("pt", "Português"),
        Language::of("es", "Español"),
        Language::of("fr", "Français"),
        Language::of("de", "Deutsch"),
        Language::of("it", "Italiano"),
        Language::of("nl", "Nederlands"),
        Language::of("pl", "Polski"),
        Language::of("ru", "Русский"),
        Language::of("uk", "Українська"),
        Language::of("tr", "Türkçe"),
        Language::of("ar", "العربية"),
        Language::of("hi", "हिन्दी"),
        Language::of("ja", "日本語"),
        Language::of("ko", "한국어"),
        Language::of("zh", "中文"),
    ];

    const fn of(code: &'static str, name: &'static str) -> Language {
        Language { code, name }
    }

    /// The language with this code; an unknown or empty code means [`Language::AUTO`].
    pub fn from_code(code: &str) -> Language {
        Language::ALL
            .into_iter()
            .find(|l| l.code.eq_ignore_ascii_case(code.trim()))
            .unwrap_or(Language::AUTO)
    }
}

impl std::fmt::Display for Language {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name)
    }
}

/// The learner's voice choices, kept in `voice.json` in the settings folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceSettings {
    /// The model to set up and to transcribe with.
    #[serde(default)]
    pub model: Model,
    /// Mnemo's speaking voice in a spoken conversation.
    #[serde(default)]
    pub speech: speech::SpeechVoice,
    /// The language spoken: a [`Language`] code, `auto` (the default) to detect it.
    #[serde(default = "auto")]
    pub language: String,
}

fn auto() -> String {
    Language::AUTO.code.to_string()
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            model: Model::default(),
            speech: speech::SpeechVoice::default(),
            language: auto(),
        }
    }
}

impl VoiceSettings {
    const FILE: &'static str = "voice.json";

    pub fn language(&self) -> Language {
        Language::from_code(&self.language)
    }

    /// The saved settings, or the defaults when there are none (or they can't be read).
    pub fn load(settings_dir: &Path) -> Self {
        fs::read_to_string(settings_dir.join(Self::FILE))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, settings_dir: &Path) -> Result<(), String> {
        fs::create_dir_all(settings_dir).map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(settings_dir.join(Self::FILE), json).map_err(|e| e.to_string())
    }
}

/// How a download is going, shared with whoever shows it.
#[derive(Debug, Default)]
pub struct Progress {
    /// Bytes written so far.
    pub done: AtomicU64,
    /// The file's size in bytes, once the server has said (0 until then).
    pub total: AtomicU64,
    /// Set to stop the download; the half-written file is removed.
    pub cancel: AtomicBool,
    /// The download is done and is being unpacked (voices only).
    pub unpacking: AtomicBool,
}

/// Why a download ended without a model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadError {
    Cancelled,
    Failed(String),
}

/// The folder the models come from: `MNEMO_WHISPER_URL` if set, else [`MODELS_URL`].
/// The second value says whether it is the real source (whose files have known SHA-1s).
pub fn models_url() -> (String, bool) {
    match std::env::var("MNEMO_WHISPER_URL") {
        Ok(url) if !url.trim().is_empty() => (url.trim().trim_end_matches('/').to_string(), false),
        _ => (MODELS_URL.to_string(), true),
    }
}

/// Downloads `model` into `dir`, from the real source (checked against its SHA-1) or from
/// `MNEMO_WHISPER_URL` (unchecked: a test server's file is not the real model).
pub fn download(model: Model, dir: &Path, progress: &Progress) -> Result<PathBuf, DownloadError> {
    let (base, real) = models_url();
    let url = format!("{base}/{}", model.file_name());
    download_from(&url, &model.path(dir), real.then(|| model.sha1()), progress)
}

/// Downloads `url` to `dest` through a `.part` file beside it, so a half-finished download
/// is never mistaken for a model. With `sha1`, a file that doesn't match is thrown away.
pub fn download_from(
    url: &str,
    dest: &Path,
    sha1: Option<&str>,
    progress: &Progress,
) -> Result<PathBuf, DownloadError> {
    let fail = |e: String| DownloadError::Failed(e);
    let dir = dest.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir).map_err(|e| fail(format!("Couldn't make {}: {e}", dir.display())))?;
    let part = dest.with_extension("part");
    let result = fetch(url, &part, sha1, progress);
    match result {
        Ok(()) => {
            fs::rename(&part, dest).map_err(|e| fail(format!("Couldn't save the model: {e}")))?;
            Ok(dest.to_path_buf())
        }
        Err(e) => {
            let _ = fs::remove_file(&part);
            Err(e)
        }
    }
}

fn fetch(
    url: &str,
    part: &Path,
    sha1: Option<&str>,
    progress: &Progress,
) -> Result<(), DownloadError> {
    let fail = |e: String| DownloadError::Failed(e);
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(60))
        .build();
    let response = agent.get(url).call().map_err(|e| {
        fail(match e {
            ureq::Error::Status(code, _) => format!("The download server answered {code}."),
            ureq::Error::Transport(t) => {
                format!("Couldn't reach the download server. Check your connection. ({t})")
            }
        })
    })?;
    let total = response
        .header("Content-Length")
        .and_then(|l| l.parse::<u64>().ok())
        .unwrap_or(0);
    progress.total.store(total, Ordering::Relaxed);
    progress.done.store(0, Ordering::Relaxed);
    let mut file =
        fs::File::create(part).map_err(|e| fail(format!("Couldn't write the model: {e}")))?;
    let mut reader = response.into_reader();
    let mut hasher = Sha1::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut done = 0u64;
    loop {
        if progress.cancel.load(Ordering::Relaxed) {
            return Err(DownloadError::Cancelled);
        }
        let n = reader
            .read(&mut buf)
            .map_err(|e| fail(format!("The download stopped part-way: {e}")))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])
            .map_err(|e| fail(format!("Couldn't write the model (is the disk full?): {e}")))?;
        hasher.update(&buf[..n]);
        done += n as u64;
        progress.done.store(done, Ordering::Relaxed);
    }
    file.flush()
        .map_err(|e| fail(format!("Couldn't write the model: {e}")))?;
    if total > 0 && done != total {
        return Err(fail("The download stopped part-way. Try again.".into()));
    }
    if let Some(expected) = sha1 {
        let got: String = hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if !got.eq_ignore_ascii_case(expected) {
            return Err(fail(
                "The downloaded file isn't the expected Whisper model, so it was thrown away. \
                 Try again."
                    .into(),
            ));
        }
    }
    Ok(())
}

/// Removes a model's file (and any half-finished download of it).
pub fn remove(model: Model, dir: &Path) -> Result<(), String> {
    let path = model.path(dir);
    let _ = fs::remove_file(path.with_extension("part"));
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Couldn't remove {}: {e}", path.display())),
    }
}

/// Microphone samples (interleaved, `channels` per frame, at `rate` Hz) as Whisper wants
/// them: mono at 16 kHz. Averages the channels, then averages over each output sample's
/// span when slowing down (a simple low-pass) or interpolates when speeding up.
pub fn to_whisper_input(samples: &[f32], channels: u16, rate: u32) -> Vec<f32> {
    let channels = channels.max(1) as usize;
    let mono: Vec<f32> = samples
        .chunks_exact(channels)
        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
        .collect();
    if rate == RATE || rate == 0 || mono.is_empty() {
        return mono;
    }
    let step = rate as f64 / RATE as f64;
    let out_len = (mono.len() as f64 / step).floor() as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let start = i as f64 * step;
        if step > 1.0 {
            let a = start.floor() as usize;
            let b = (((i + 1) as f64 * step).ceil() as usize).clamp(a + 1, mono.len());
            out.push(mono[a..b].iter().sum::<f32>() / (b - a) as f32);
        } else {
            let a = start.floor() as usize;
            let b = (a + 1).min(mono.len() - 1);
            let t = (start - a as f64) as f32;
            out.push(mono[a] * (1.0 - t) + mono[b] * t);
        }
    }
    out
}

/// The loudest sample (0 to 1): near zero means the microphone heard nothing.
pub fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0f32, |m, s| m.max(s.abs()))
}

/// Whisper's text as the learner would have typed it: one line, without the markers
/// Whisper writes for silence and noises (`[BLANK_AUDIO]`, `(music)`, `*sighs*`).
pub fn clean(text: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    let mut star = false;
    for c in text.chars() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' => depth = depth.saturating_sub(1),
            '*' => star = !star,
            _ if depth == 0 && !star => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whisper with its model kept loaded between recordings: loading Base takes about a
/// second, so only the first recording (or the first after a change of model) pays it.
/// Shared between threads; one transcription runs at a time.
#[derive(Default)]
pub struct Engine {
    #[cfg(feature = "whisper")]
    loaded: std::sync::Mutex<Option<(PathBuf, whisper_rs::WhisperContext)>>,
}

impl Engine {
    pub fn new() -> Engine {
        Engine::default()
    }

    /// Loads the model at `model_path` now, if it isn't already, so the next
    /// [`Engine::transcribe`] starts straight away. Slow: call it off the UI thread.
    pub fn warm(&self, model_path: &Path) -> Result<(), String> {
        self.with_model(model_path, |_| Ok(()))
    }

    /// Frees the loaded model's memory (after it is removed, for example).
    pub fn unload(&self) {
        #[cfg(feature = "whisper")]
        {
            *self.loaded.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
    }

    /// Which model file is loaded, if any.
    pub fn loaded(&self) -> Option<PathBuf> {
        #[cfg(feature = "whisper")]
        {
            self.loaded
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
                .map(|(p, _)| p.clone())
        }
        #[cfg(not(feature = "whisper"))]
        None
    }

    /// Writes down what was said in `samples` (16 kHz mono, see [`to_whisper_input`]) with
    /// the model file at `model_path`, expecting `language`. Slow (seconds): call it off the
    /// UI thread.
    pub fn transcribe(
        &self,
        model_path: &Path,
        samples: &[f32],
        language: Language,
    ) -> Result<String, String> {
        self.hear(model_path, samples, language)
            .map(|(text, _)| text)
    }

    /// Like [`Engine::transcribe`], also giving the language the words were in: `language`
    /// itself, or Whisper's guess with [`Language::AUTO`].
    pub fn hear(
        &self,
        model_path: &Path,
        samples: &[f32],
        language: Language,
    ) -> Result<(String, Option<&'static str>), String> {
        self.with_model(model_path, |ctx| run(ctx, samples, language))
    }

    #[cfg(feature = "whisper")]
    fn with_model<T>(
        &self,
        model_path: &Path,
        f: impl FnOnce(&whisper_rs::WhisperContext) -> Result<T, String>,
    ) -> Result<T, String> {
        use whisper_rs::{WhisperContext, WhisperContextParameters};
        // whisper.cpp prints its loading notes to stderr unless told not to.
        static QUIET: std::sync::Once = std::sync::Once::new();
        QUIET.call_once(whisper_rs::install_logging_hooks);

        let mut loaded = self.loaded.lock().unwrap_or_else(|e| e.into_inner());
        if loaded.as_ref().is_none_or(|(p, _)| p != model_path) {
            // Drop the old model before loading the new one, so both never sit in memory.
            *loaded = None;
            let path = model_path
                .to_str()
                .ok_or("The model's path isn't valid text.")?;
            let ctx = WhisperContext::new_with_params(path, WhisperContextParameters::default())
                .map_err(|e| format!("Couldn't load the Whisper model. Set it up again. ({e})"))?;
            *loaded = Some((model_path.to_path_buf(), ctx));
        }
        let (_, ctx) = loaded.as_ref().expect("loaded above");
        f(ctx)
    }

    #[cfg(not(feature = "whisper"))]
    fn with_model<T>(
        &self,
        _: &Path,
        _: impl FnOnce(&()) -> Result<T, String>,
    ) -> Result<T, String> {
        Err("This build of Mnemo was made without Whisper.".into())
    }
}

#[cfg(feature = "whisper")]
fn run(
    ctx: &whisper_rs::WhisperContext,
    samples: &[f32],
    language: Language,
) -> Result<(String, Option<&'static str>), String> {
    use whisper_rs::{FullParams, SamplingStrategy};
    let mut state = ctx
        .create_state()
        .map_err(|e| format!("Couldn't start Whisper: {e}"))?;
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_language(Some(language.code));
    params.set_translate(false);
    params.set_no_context(true);
    params.set_suppress_blank(true);
    params.set_suppress_nst(true);
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
    params.set_n_threads(threads as i32);
    // Whisper refuses less than a second of sound: pad short clips with silence.
    let mut padded;
    let audio = if samples.len() < RATE as usize * 11 / 10 {
        padded = samples.to_vec();
        padded.resize(RATE as usize * 11 / 10, 0.0);
        &padded[..]
    } else {
        samples
    };
    state
        .full(params, audio)
        .map_err(|e| format!("Whisper couldn't transcribe that: {e}"))?;
    let mut text = String::new();
    for segment in state.as_iter() {
        text.push_str(&segment.to_string());
        text.push(' ');
    }
    let spoken = if language == Language::AUTO {
        whisper_rs::get_lang_str(state.full_lang_id_from_state())
    } else {
        Language::ALL
            .into_iter()
            .find(|l| l == &language)
            .map(|l| l.code)
    };
    Ok((clean(&text), spoken))
}

#[cfg(not(feature = "whisper"))]
fn run(_: &(), _: &[f32], _: Language) -> Result<(String, Option<&'static str>), String> {
    Err("This build of Mnemo was made without Whisper.".into())
}

/// One transcription with a model loaded just for it (see [`Engine`] to keep it loaded).
pub fn transcribe(
    model_path: &Path,
    samples: &[f32],
    language: Language,
) -> Result<String, String> {
    Engine::new().transcribe(model_path, samples, language)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mnemo-voice-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Serves `body` once (claiming `claimed` bytes) and returns its URL.
    fn serve(body: &'static [u8], claimed: usize, status: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            while reader.read_line(&mut line).is_ok() && line.trim() != "" {
                line.clear();
            }
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {claimed}\r\nConnection: close\r\n\r\n"
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body);
        });
        format!("http://127.0.0.1:{port}/ggml-base.bin")
    }

    #[test]
    fn models_have_distinct_files_and_real_checksums() {
        for m in Model::ALL {
            assert_eq!(m.sha1().len(), 40);
            assert!(m.file_name().starts_with("ggml-") && m.file_name().ends_with(".bin"));
        }
        assert_eq!(Model::default(), Model::Base);
        assert_eq!(Model::Base.file_name(), "ggml-base.bin");
        assert_eq!(
            Model::Base.to_string(),
            "Base · 142 MB · quick and accurate enough for most speech"
        );
    }

    #[test]
    fn settings_round_trip_and_default_when_missing_or_broken() {
        let dir = scratch("settings");
        assert_eq!(VoiceSettings::load(&dir), VoiceSettings::default());
        let s = VoiceSettings {
            model: Model::Small,
            speech: speech::SpeechVoice::Male2,
            language: "pt".into(),
        };
        s.save(&dir).unwrap();
        assert_eq!(VoiceSettings::load(&dir), s);
        assert_eq!(VoiceSettings::load(&dir).language().name, "Português");
        // Settings saved before the language existed load with automatic detection.
        fs::write(dir.join("voice.json"), r#"{"model": "tiny"}"#).unwrap();
        assert_eq!(VoiceSettings::load(&dir).language(), Language::AUTO);
        fs::write(dir.join("voice.json"), "{nonsense").unwrap();
        assert_eq!(VoiceSettings::load(&dir), VoiceSettings::default());
    }

    #[test]
    fn a_good_download_is_saved_and_reports_progress() {
        let dir = scratch("good");
        let dest = dir.join("models").join("ggml-base.bin");
        // SHA-1 of "hello whisper".
        let mut h = Sha1::new();
        h.update(b"hello whisper");
        let sha: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
        let progress = Progress::default();
        let url = serve(b"hello whisper", 13, "200 OK");
        let got = download_from(&url, &dest, Some(&sha), &progress).unwrap();
        assert_eq!(got, dest);
        assert_eq!(fs::read(&dest).unwrap(), b"hello whisper");
        assert_eq!(progress.done.load(Ordering::Relaxed), 13);
        assert_eq!(progress.total.load(Ordering::Relaxed), 13);
        assert!(!dest.with_extension("part").exists());
    }

    #[test]
    fn a_wrong_or_cut_off_file_is_thrown_away() {
        let dir = scratch("bad");
        let dest = dir.join("ggml-base.bin");
        let progress = Progress::default();
        let url = serve(b"not the model", 13, "200 OK");
        let err = download_from(&url, &dest, Some(Model::Base.sha1()), &progress).unwrap_err();
        assert!(matches!(err, DownloadError::Failed(e) if e.contains("isn't the expected")));
        assert!(!dest.exists() && !dest.with_extension("part").exists());

        // The server promised 100 bytes and sent 5.
        let url = serve(b"short", 100, "200 OK");
        let err = download_from(&url, &dest, None, &progress).unwrap_err();
        assert!(matches!(err, DownloadError::Failed(_)));
        assert!(!dest.exists() && !dest.with_extension("part").exists());

        let url = serve(b"", 0, "404 Not Found");
        let err = download_from(&url, &dest, None, &progress).unwrap_err();
        assert_eq!(
            err,
            DownloadError::Failed("The download server answered 404.".into())
        );
    }

    #[test]
    fn cancelling_stops_and_leaves_nothing() {
        let dir = scratch("cancel");
        let dest = dir.join("ggml-base.bin");
        let progress = Progress::default();
        progress.cancel.store(true, Ordering::Relaxed);
        let url = serve(b"hello whisper", 13, "200 OK");
        assert_eq!(
            download_from(&url, &dest, None, &progress),
            Err(DownloadError::Cancelled)
        );
        assert!(!dest.exists() && !dest.with_extension("part").exists());
    }

    #[test]
    fn remove_deletes_the_model_and_is_fine_when_absent() {
        let dir = scratch("remove");
        fs::write(Model::Tiny.path(&dir), b"x").unwrap();
        assert!(Model::Tiny.installed(&dir));
        remove(Model::Tiny, &dir).unwrap();
        assert!(!Model::Tiny.installed(&dir));
        remove(Model::Tiny, &dir).unwrap();
    }

    #[test]
    fn microphone_audio_becomes_16k_mono() {
        // Stereo at 48 kHz: one second of a 440 Hz tone, the same in both channels.
        let tone: Vec<f32> = (0..48_000)
            .flat_map(|i| {
                let s = (i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin();
                [s, s]
            })
            .collect();
        let out = to_whisper_input(&tone, 2, 48_000);
        assert_eq!(out.len(), 16_000);
        // Still a 440 Hz tone: 880 zero crossings in the second, and nearly as loud.
        let crossings = out.windows(2).filter(|w| w[0] * w[1] < 0.0).count();
        assert!((870..=890).contains(&crossings), "{crossings}");
        assert!(peak(&out) > 0.9);

        // Opposite channels cancel; 16 kHz mono passes through; 8 kHz doubles.
        assert!(peak(&to_whisper_input(&[0.5, -0.5, 0.2, -0.2], 2, 16_000)) < 1e-6);
        assert_eq!(to_whisper_input(&[0.1, 0.2], 1, 16_000), vec![0.1, 0.2]);
        assert_eq!(to_whisper_input(&[0.0; 800], 1, 8_000).len(), 1600);
        assert!(to_whisper_input(&[], 2, 44_100).is_empty());
    }

    #[test]
    fn whisper_markers_are_cleaned_out() {
        assert_eq!(
            clean(" How does  a camshaft work?\n"),
            "How does a camshaft work?"
        );
        assert_eq!(clean("[BLANK_AUDIO]"), "");
        assert_eq!(
            clean("(music) So the valve *sighs* opens [noise]"),
            "So the valve opens"
        );
    }

    #[cfg(feature = "whisper")]
    #[test]
    fn a_file_that_is_not_a_model_is_refused_kindly() {
        let dir = scratch("notmodel");
        let path = dir.join("ggml-base.bin");
        fs::write(&path, b"this is not a model").unwrap();
        let engine = Engine::new();
        let err = engine
            .transcribe(&path, &[0.0; 16_000], Language::AUTO)
            .unwrap_err();
        assert!(err.starts_with("Couldn't load the Whisper model"), "{err}");
        assert_eq!(engine.loaded(), None);
    }

    #[test]
    fn languages_are_known_and_unknown_codes_mean_detect() {
        assert_eq!(Language::from_code("PT").name, "Português");
        assert_eq!(Language::from_code(""), Language::AUTO);
        assert_eq!(Language::from_code("xx"), Language::AUTO);
        let mut codes: Vec<&str> = Language::ALL.iter().map(|l| l.code).collect();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), Language::ALL.len());
        #[cfg(feature = "whisper")]
        for l in &Language::ALL[1..] {
            assert!(whisper_rs::get_lang_id(l.code).is_some(), "{}", l.code);
        }
    }
}
