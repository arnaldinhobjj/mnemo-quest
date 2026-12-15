//! Mnemo's speaking voice, on this computer: Supertonic 3, a free open voice for 31
//! languages run through sherpa-onnx, or the Mac's own voice. Like Whisper, the voice is
//! one download, kept in `~/Mnemo/Models/voices`, together with the small Silero model
//! that hears when the learner stops talking ([`crate::listen`]).
//!
//! The files come from sherpa-onnx's GitHub releases as one `.tar.bz2`. [`download`]
//! fetches it, checks its SHA-1 and unpacks it. Supertonic reads plain text, so nothing
//! else (no espeak-ng, which is GPL) is needed to turn words into sounds. Its code is MIT
//! and its weights are under the OpenRAIL-M licence (free to use and pass on, with a list
//! of harmful uses it forbids).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use serde::{Deserialize, Serialize};

use crate::{download_from, DownloadError, Progress};

/// Where the voices come from (sherpa-onnx's releases). `MNEMO_VOICES_URL` replaces it,
/// for tests and mirrors: that folder then holds `<archive>.tar.bz2` and
/// `silero_vad.onnx` side by side.
pub const RELEASES_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download";

/// The voice activity detector's file and its SHA-1.
pub const VAD_FILE: &str = "silero_vad.onnx";
const VAD_SHA1: &str = "f7b6152f842c088fa7cc858594b5d0c1dcc1d6c9";

/// Supertonic 3's release archive (without `.tar.bz2`; also the folder it unpacks to),
/// its SHA-1 and size (worked out from the release file on 2026-12-11).
pub const SUPERTONIC: &str = "sherpa-onnx-supertonic-3-tts-int8-2026-05-11";
const SUPERTONIC_SHA1: &str = "4c08a9b8e4f62938af72fbfd9e204058940d1e8a";
const SUPERTONIC_MIB: u64 = 123;
/// A file every whole Supertonic folder has.
const SUPERTONIC_MARK: &str = "voice.bin";

/// The languages Supertonic 3 speaks, as Whisper codes (from its README).
pub const LANGUAGES: [&str; 31] = [
    "en", "ko", "ja", "ar", "bg", "cs", "da", "de", "el", "es", "et", "fi", "fr", "hi", "hr", "hu",
    "id", "it", "lt", "lv", "nl", "pl", "pt", "ro", "ru", "sk", "sl", "sv", "tr", "uk", "vi",
];

/// Whether Supertonic speaks `language` (a Whisper code).
pub fn speaks(language: &str) -> bool {
    LANGUAGES.contains(&language)
}

/// The voices Mnemo offers: Supertonic's ten speakers, all in the one download, or the
/// Mac's own voice. Which speakers sound female or male is a guess from their pitch
/// (speakers 0 to 4 sit near 160 to 215 Hz, 5 to 9 near 90 to 135 Hz).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SpeechVoice {
    #[default]
    Female1,
    Female2,
    Female3,
    Female4,
    Female5,
    Male1,
    Male2,
    Male3,
    Male4,
    Male5,
    /// The voice set in the Mac's System Settings, through `say`.
    Mac,
}

impl SpeechVoice {
    pub const ALL: [SpeechVoice; 11] = [
        SpeechVoice::Female1,
        SpeechVoice::Female2,
        SpeechVoice::Female3,
        SpeechVoice::Female4,
        SpeechVoice::Female5,
        SpeechVoice::Male1,
        SpeechVoice::Male2,
        SpeechVoice::Male3,
        SpeechVoice::Male4,
        SpeechVoice::Male5,
        SpeechVoice::Mac,
    ];

    /// Supertonic's speaker number, or `None` for the Mac's voice.
    pub fn speaker(self) -> Option<i32> {
        SpeechVoice::ALL[..10]
            .iter()
            .position(|v| *v == self)
            .map(|i| i as i32)
    }

    pub fn name(self) -> &'static str {
        match self {
            SpeechVoice::Female1 => "Female voice 1",
            SpeechVoice::Female2 => "Female voice 2",
            SpeechVoice::Female3 => "Female voice 3",
            SpeechVoice::Female4 => "Female voice 4",
            SpeechVoice::Female5 => "Female voice 5",
            SpeechVoice::Male1 => "Male voice 1",
            SpeechVoice::Male2 => "Male voice 2",
            SpeechVoice::Male3 => "Male voice 3",
            SpeechVoice::Male4 => "Male voice 4",
            SpeechVoice::Male5 => "Male voice 5",
            SpeechVoice::Mac => "The Mac's own voice",
        }
    }

    /// The release archive's name without `.tar.bz2`, which is also the folder it unpacks
    /// to. `None` for the Mac's voice, which needs no download.
    pub fn archive(self) -> Option<&'static str> {
        self.speaker().map(|_| SUPERTONIC)
    }

    fn sha1(self) -> Option<&'static str> {
        self.speaker().map(|_| SUPERTONIC_SHA1)
    }

    /// The download's size in MiB (0 for the Mac's voice).
    pub fn mib(self) -> u64 {
        if self.speaker().is_some() {
            SUPERTONIC_MIB
        } else {
            0
        }
    }

    /// Whether it can speak `language` (a Whisper code; the Mac's voice speaks whatever
    /// the Mac is set to).
    pub fn speaks(self, language: &str) -> bool {
        self == SpeechVoice::Mac || speaks(language)
    }

    /// Where its unpacked folder sits in `dir`.
    pub fn folder(self, dir: &Path) -> Option<PathBuf> {
        self.archive().map(|a| dir.join(a))
    }

    /// Its files are on disk (always, for the Mac's voice), with the detector's.
    pub fn installed(self, dir: &Path) -> bool {
        let voice = match self.folder(dir) {
            Some(folder) => folder.join(SUPERTONIC_MARK).is_file(),
            None => true,
        };
        voice && dir.join(VAD_FILE).is_file()
    }
}

impl std::fmt::Display for SpeechVoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SpeechVoice::Mac => write!(f, "{} · no download, more robotic", self.name()),
            _ => write!(f, "{} · Supertonic", self.name()),
        }
    }
}

/// The folder the files come from, and whether it is the real one (whose files have
/// known SHA-1s).
fn source() -> (String, bool) {
    match std::env::var("MNEMO_VOICES_URL") {
        Ok(url) if !url.trim().is_empty() => (url.trim().trim_end_matches('/').to_string(), false),
        _ => (RELEASES_URL.to_string(), true),
    }
}

/// Downloads `voice` (and the voice activity detector, if missing) into `dir` and unpacks
/// it. `progress.unpacking` is set while the archive is unpacked.
pub fn download(voice: SpeechVoice, dir: &Path, progress: &Progress) -> Result<(), DownloadError> {
    let fail = DownloadError::Failed;
    let (base, real) = source();
    fs::create_dir_all(dir).map_err(|e| fail(format!("Couldn't make {}: {e}", dir.display())))?;
    if !dir.join(VAD_FILE).is_file() {
        let url = if real {
            format!("{base}/asr-models/{VAD_FILE}")
        } else {
            format!("{base}/{VAD_FILE}")
        };
        download_from(
            &url,
            &dir.join(VAD_FILE),
            real.then_some(VAD_SHA1),
            progress,
        )?;
    }
    let Some(archive) = voice.archive() else {
        return Ok(());
    };
    let file = format!("{archive}.tar.bz2");
    let url = if real {
        format!("{base}/tts-models/{file}")
    } else {
        format!("{base}/{file}")
    };
    let packed = dir.join(&file);
    download_from(&url, &packed, voice.sha1().filter(|_| real), progress)?;
    if progress.cancel.load(Ordering::Relaxed) {
        let _ = fs::remove_file(&packed);
        return Err(DownloadError::Cancelled);
    }
    progress.unpacking.store(true, Ordering::Relaxed);
    let unpacked = unpack(&packed, dir, archive);
    let _ = fs::remove_file(&packed);
    unpacked.map_err(fail)
}

/// Unpacks `packed` (a `.tar.bz2` holding the folder `name`) into `dir/name`, through a
/// scratch folder so a half-unpacked voice is never taken for a whole one.
fn unpack(packed: &Path, dir: &Path, name: &str) -> Result<(), String> {
    let scratch = dir.join(format!(".unpack-{name}"));
    let _ = fs::remove_dir_all(&scratch);
    let file = fs::File::open(packed).map_err(|e| format!("Couldn't open the download: {e}"))?;
    let mut archive = tar::Archive::new(bzip2::read::BzDecoder::new(std::io::BufReader::new(file)));
    // `unpack` refuses entries that would land outside the folder.
    let result = archive
        .unpack(&scratch)
        .map_err(|e| format!("Couldn't unpack the voice (is the disk full?): {e}"))
        .and_then(|()| {
            let inner = scratch.join(name);
            let from = if inner.is_dir() {
                inner
            } else {
                scratch.clone()
            };
            if !from.join(SUPERTONIC_MARK).is_file() {
                return Err("The download isn't a voice Mnemo knows. Try again.".to_string());
            }
            let dest = dir.join(name);
            let _ = fs::remove_dir_all(&dest);
            fs::rename(&from, &dest).map_err(|e| format!("Couldn't save the voice: {e}"))
        });
    let _ = fs::remove_dir_all(&scratch);
    result
}

/// Removes a voice's files. The detector stays: other voices use it.
pub fn remove(voice: SpeechVoice, dir: &Path) -> Result<(), String> {
    let Some(folder) = voice.folder(dir) else {
        return Ok(());
    };
    if let Some(a) = voice.archive() {
        let _ = fs::remove_file(dir.join(format!("{a}.tar.part")));
        let _ = fs::remove_file(dir.join(format!("{a}.tar.bz2")));
    }
    match fs::remove_dir_all(&folder) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Couldn't remove {}: {e}", folder.display())),
    }
}

/// Sound to play: mono samples at `rate` Hz.
#[derive(Debug, Clone, PartialEq)]
pub struct Audio {
    pub samples: Vec<f32>,
    pub rate: u32,
}

impl Audio {
    pub fn seconds(&self) -> f32 {
        self.samples.len() as f32 / self.rate.max(1) as f32
    }
}

/// A loaded voice. Loading takes about a second, so it is done once per conversation.
pub struct Speaker {
    engine: Engine,
}

enum Engine {
    #[cfg(feature = "speech")]
    Sherpa {
        tts: sherpa_onnx::OfflineTts,
        speaker: i32,
    },
    Mac,
}

impl Speaker {
    /// Loads `voice` from `dir`. Slow: call it off the UI thread.
    pub fn load(voice: SpeechVoice, dir: &Path) -> Result<Speaker, String> {
        let engine = match voice.speaker() {
            None => {
                if !cfg!(target_os = "macos") {
                    return Err("The Mac's own voice works only on a Mac.".into());
                }
                Engine::Mac
            }
            #[cfg(feature = "speech")]
            Some(speaker) => load_sherpa(voice, speaker, dir)?,
            #[cfg(not(feature = "speech"))]
            Some(_) => {
                let _ = dir;
                return Err("This build of Mnemo was made without voices.".into());
            }
        };
        Ok(Speaker { engine })
    }

    /// Says `text`, in `language` (a Whisper code; the Mac's voice ignores it), into
    /// sound. Takes about a quarter of the sound's own length on a 4-core computer; call
    /// it off the UI thread.
    pub fn say(&self, text: &str, language: &str) -> Result<Audio, String> {
        match &self.engine {
            #[cfg(feature = "speech")]
            Engine::Sherpa { tts, speaker } => {
                let lang = if speaks(language) { language } else { "en" };
                let extra = std::collections::HashMap::from([(
                    "lang".to_string(),
                    serde_json::Value::from(lang),
                )]);
                let config = sherpa_onnx::GenerationConfig {
                    sid: *speaker,
                    // Fewer steps than the 8 of sherpa-onnx's example: about twice as quick
                    // to start speaking, for a voice that still sounds whole (a guess,
                    // judged by numbers, not by ear).
                    num_steps: STEPS,
                    speed: SPEED,
                    extra: Some(extra),
                    ..Default::default()
                };
                let audio = tts
                    .generate_with_config(text, &config, None::<fn(&[f32], f32) -> bool>)
                    .ok_or("The voice couldn't say that.")?;
                Ok(Audio {
                    samples: audio.samples().to_vec(),
                    rate: audio.sample_rate().max(1) as u32,
                })
            }
            Engine::Mac => {
                let _ = language;
                mac_say(text)
            }
        }
    }
}

/// Supertonic's denoising steps per sentence (5 took 0.6 s for a 2-second sentence on a
/// 4-core container, 8 took 0.7 s, and the gap grows with longer sentences).
#[cfg(feature = "speech")]
const STEPS: i32 = 5;
/// A little quicker than Supertonic's own pace, which runs near 2.6 words a second.
#[cfg(feature = "speech")]
const SPEED: f32 = 1.1;

#[cfg(feature = "speech")]
fn load_sherpa(voice: SpeechVoice, speaker: i32, dir: &Path) -> Result<Engine, String> {
    use sherpa_onnx::{OfflineTts, OfflineTtsConfig, OfflineTtsSupertonicModelConfig};
    let folder = voice
        .folder(dir)
        .filter(|f| f.join(SUPERTONIC_MARK).is_file())
        .ok_or("The voice isn't set up yet.")?;
    let path = |name: &str| Some(folder.join(name).to_string_lossy().into_owned());
    let mut config = OfflineTtsConfig::default();
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 4));
    config.model.num_threads = threads as i32;
    config.max_num_sentences = 1;
    config.model.supertonic = OfflineTtsSupertonicModelConfig {
        duration_predictor: path("duration_predictor.int8.onnx"),
        text_encoder: path("text_encoder.int8.onnx"),
        vector_estimator: path("vector_estimator.int8.onnx"),
        vocoder: path("vocoder.int8.onnx"),
        tts_json: path("tts.json"),
        unicode_indexer: path("unicode_indexer.bin"),
        voice_style: path(SUPERTONIC_MARK),
    };
    let tts = OfflineTts::create(&config)
        .ok_or("Couldn't load the voice. Remove it and set it up again.")?;
    Ok(Engine::Sherpa { tts, speaker })
}

/// The Mac's own voice: `say` writes the sentence to a WAV file, which is read back so it
/// plays (and can be interrupted) like the others.
fn mac_say(text: &str) -> Result<Audio, String> {
    let dir = std::env::temp_dir().join(format!("mnemo-say-{}", std::process::id()));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let input = dir.join(format!("{n}.txt"));
    let output = dir.join(format!("{n}.wav"));
    fs::write(&input, text).map_err(|e| e.to_string())?;
    let status = std::process::Command::new("say")
        .arg("-f")
        .arg(&input)
        .arg("-o")
        .arg(&output)
        .arg("--file-format=WAVE")
        .arg("--data-format=LEI16@22050")
        .status();
    let _ = fs::remove_file(&input);
    let result = match status {
        Ok(s) if s.success() => fs::read(&output)
            .map_err(|e| e.to_string())
            .and_then(|bytes| read_wav(&bytes)),
        Ok(s) => Err(format!("The Mac's voice stopped ({s}).")),
        Err(e) => Err(format!("Couldn't start the Mac's voice: {e}")),
    };
    let _ = fs::remove_file(&output);
    result
}

/// A WAV file's sound as mono samples: 16-bit or 32-bit float PCM, any channel count.
pub fn read_wav(bytes: &[u8]) -> Result<Audio, String> {
    let bad = || "The voice's sound file couldn't be read.".to_string();
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(bad());
    }
    let u16_at = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
    let u32_at =
        |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    let mut at = 12;
    let mut format = None;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let len = u32_at(at + 4) as usize;
        let body = at + 8;
        let end = (body + len).min(bytes.len());
        if id == b"fmt " && len >= 16 && body + 16 <= bytes.len() {
            // (encoding, channels, rate, bits)
            format = Some((
                u16_at(body),
                u16_at(body + 2),
                u32_at(body + 4),
                u16_at(body + 14),
            ));
        } else if id == b"data" {
            let (encoding, channels, rate, bits) = format.ok_or_else(bad)?;
            let channels = channels.max(1) as usize;
            let data = &bytes[body..end];
            let frames: Vec<f32> = match (encoding, bits) {
                (1, 16) => data
                    .chunks_exact(2)
                    .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32_768.0)
                    .collect(),
                (3, 32) => data
                    .chunks_exact(4)
                    .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    .collect(),
                _ => return Err(bad()),
            };
            let samples = frames
                .chunks_exact(channels)
                .map(|f| f.iter().sum::<f32>() / channels as f32)
                .collect();
            return Ok(Audio { samples, rate });
        }
        at = body + len + (len & 1);
    }
    Err(bad())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mnemo-speech-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn every_voice_has_what_it_needs() {
        for (i, v) in SpeechVoice::ALL.into_iter().enumerate() {
            assert!(!v.name().is_empty());
            match v.archive() {
                Some(a) => {
                    assert_eq!(a, SUPERTONIC);
                    assert_eq!(v.speaker(), Some(i as i32));
                    assert_eq!(v.sha1().unwrap().len(), 40);
                    assert!(v.mib() > 0);
                }
                None => {
                    assert_eq!(v, SpeechVoice::Mac);
                    assert_eq!(v.speaker(), None);
                }
            }
        }
        assert_eq!(SpeechVoice::default().speaker(), Some(0));
        assert!(SpeechVoice::Female1.speaks("pt"));
        assert!(!SpeechVoice::Female1.speaks("zh"));
        assert!(SpeechVoice::Mac.speaks("zh"));
        assert_eq!(SpeechVoice::Male2.to_string(), "Male voice 2 · Supertonic");
        // Every language the learner can pick but one (Chinese) has the voice.
        let missing: Vec<_> = crate::Language::ALL[1..]
            .iter()
            .filter(|l| !speaks(l.code))
            .map(|l| l.code)
            .collect();
        assert_eq!(missing, ["zh"]);
    }

    /// A `.tar.bz2` holding `name/` with the given files.
    fn archive(name: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let bz = bzip2::write::BzEncoder::new(&mut out, bzip2::Compression::fast());
            let mut tar = tar::Builder::new(bz);
            for (path, body) in files {
                let mut header = tar::Header::new_gnu();
                header.set_size(body.len() as u64);
                header.set_mode(0o644);
                header.set_cksum();
                tar.append_data(&mut header, format!("{name}/{path}"), *body)
                    .unwrap();
            }
            tar.into_inner().unwrap().finish().unwrap();
        }
        out
    }

    #[test]
    fn a_voice_archive_unpacks_into_its_folder() {
        let dir = scratch("unpack");
        let name = SUPERTONIC;
        let packed = dir.join(format!("{name}.tar.bz2"));
        fs::File::create(&packed)
            .unwrap()
            .write_all(&archive(
                name,
                &[("voice.bin", b"a 1"), ("tts.json", b"{}")],
            ))
            .unwrap();
        unpack(&packed, &dir, name).unwrap();
        assert_eq!(fs::read(dir.join(name).join("voice.bin")).unwrap(), b"a 1");
        assert!(dir.join(name).join("tts.json").is_file());
        assert!(!dir.join(format!(".unpack-{name}")).exists());
        // Not yet installed without the detector.
        assert!(!SpeechVoice::Female1.installed(&dir));
        fs::write(dir.join(VAD_FILE), b"vad").unwrap();
        assert!(SpeechVoice::Female1.installed(&dir));
        assert!(
            SpeechVoice::Male3.installed(&dir),
            "one download for every speaker"
        );
        assert!(SpeechVoice::Mac.installed(&dir));
        remove(SpeechVoice::Female1, &dir).unwrap();
        assert!(!SpeechVoice::Male3.installed(&dir));
        remove(SpeechVoice::Female1, &dir).unwrap();
        assert!(dir.join(VAD_FILE).is_file(), "the detector stays");
    }

    #[test]
    fn an_archive_without_a_voice_is_refused() {
        let dir = scratch("notvoice");
        let packed = dir.join("x.tar.bz2");
        fs::write(&packed, archive("x", &[("readme.txt", b"hi")])).unwrap();
        let err = unpack(&packed, &dir, "x").unwrap_err();
        assert!(err.contains("isn't a voice"), "{err}");
        assert!(!dir.join("x").exists());
        fs::write(&packed, b"not bzip2 at all").unwrap();
        assert!(unpack(&packed, &dir, "x").is_err());
    }

    #[test]
    fn wav_files_read_as_mono() {
        fn wav(encoding: u16, channels: u16, bits: u16, data: &[u8]) -> Vec<u8> {
            let mut b = Vec::new();
            b.extend(b"RIFF");
            b.extend(((36 + data.len()) as u32).to_le_bytes());
            b.extend(b"WAVEfmt ");
            b.extend(16u32.to_le_bytes());
            b.extend(encoding.to_le_bytes());
            b.extend(channels.to_le_bytes());
            b.extend(22_050u32.to_le_bytes());
            b.extend((22_050u32 * channels as u32 * bits as u32 / 8).to_le_bytes());
            b.extend((channels * bits / 8).to_le_bytes());
            b.extend(bits.to_le_bytes());
            // A chunk to skip, as `say` writes some.
            b.extend(b"FLLR");
            b.extend(3u32.to_le_bytes());
            b.extend([0, 0, 0, 0]);
            b.extend(b"data");
            b.extend((data.len() as u32).to_le_bytes());
            b.extend(data);
            b
        }
        let pcm: Vec<u8> = [16_384i16, -16_384]
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect();
        let a = read_wav(&wav(1, 1, 16, &pcm)).unwrap();
        assert_eq!(a.rate, 22_050);
        assert_eq!(a.samples, vec![0.5, -0.5]);
        let a = read_wav(&wav(1, 2, 16, &pcm)).unwrap();
        assert_eq!(a.samples, vec![0.0]);
        let float: Vec<u8> = [0.25f32].iter().flat_map(|s| s.to_le_bytes()).collect();
        assert_eq!(
            read_wav(&wav(3, 1, 32, &float)).unwrap().samples,
            vec![0.25]
        );
        assert!(read_wav(b"nonsense").is_err());
        assert!(read_wav(&wav(1, 1, 8, &[1, 2])).is_err());
    }

    #[test]
    fn the_macs_voice_is_refused_elsewhere() {
        if !cfg!(target_os = "macos") {
            assert!(Speaker::load(SpeechVoice::Mac, Path::new("/nowhere")).is_err());
        }
        assert!(Speaker::load(SpeechVoice::Female1, Path::new("/nowhere")).is_err());
    }

    /// With a real voice unpacked in `MNEMO_TEST_VOICES` (not in the repository: see the
    /// `headless-app-verification` skill), a sentence becomes a few seconds of sound,
    /// faster than it takes to say.
    #[cfg(feature = "speech")]
    #[test]
    fn a_real_voice_speaks() {
        let Ok(dir) = std::env::var("MNEMO_TEST_VOICES") else {
            return;
        };
        let speaker = Speaker::load(SpeechVoice::Female1, Path::new(&dir)).unwrap();
        for (language, sentence) in [
            (
                "en",
                "The camshaft turns once for every two turns of the crank.",
            ),
            ("pt", "A árvore cresce devagar, mas as raízes vão fundo."),
        ] {
            let t = std::time::Instant::now();
            let audio = speaker.say(sentence, language).unwrap();
            let took = t.elapsed().as_secs_f32();
            assert_eq!(audio.rate, 44_100);
            assert!((1.5..7.0).contains(&audio.seconds()), "{}", audio.seconds());
            assert!(crate::peak(&audio.samples) > 0.1);
            assert!(took < audio.seconds(), "{took} s for {} s", audio.seconds());
        }
    }
}
