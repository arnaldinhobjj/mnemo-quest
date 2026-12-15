//! Plays an MP4 inside the app, with ffmpeg doing the decoding (the same ffmpeg that joins
//! the scenes of a lesson's video). One ffmpeg process pipes RGBA frames, scaled to
//! [`FRAME_W`] × [`FRAME_H`] at [`FPS`]; another pipes the sound as 32-bit float PCM at the
//! output device's rate, which a cpal stream plays. A wall clock is the master: it starts
//! when the first frame arrives, frames are shown as the clock reaches them (late ones are
//! skipped), and the sound starts at the same moment. Seeking opens a new [`Player`] at the
//! new time.
//!
//! No iced in here: the app turns [`Player::frame`] into an image.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Size of the decoded frames (16:9; other shapes are letterboxed).
pub const FRAME_W: u32 = 640;
pub const FRAME_H: u32 = 360;
/// Frames per second decoded.
pub const FPS: f64 = 24.0;

/// A clock that runs while playing.
#[derive(Debug, Clone, Copy)]
struct Clock {
    /// Seconds into the video when last paused or started.
    base: f64,
    /// When it started running, if it is running.
    since: Option<Instant>,
}

impl Clock {
    fn at(&self, now: Instant) -> f64 {
        self.base + self.since.map_or(0.0, |s| (now - s).as_secs_f64())
    }

    fn run(&mut self, now: Instant) {
        if self.since.is_none() {
            self.since = Some(now);
        }
    }

    fn stop(&mut self, now: Instant) {
        self.base = self.at(now);
        self.since = None;
    }
}

/// One video being played.
pub struct Player {
    path: PathBuf,
    /// Where decoding started (seconds).
    start: f64,
    clock: Clock,
    /// The learner wants it playing (it may still be waiting for its first frame).
    wants_play: bool,
    frames: Receiver<Vec<u8>>,
    /// Frames taken from the decoder so far.
    taken: u64,
    current: Option<Vec<u8>>,
    /// Bumped whenever `current` changes, so the app knows to make a new image.
    pub generation: u64,
    decoder_done: bool,
    ended: bool,
    duration: Arc<Mutex<Option<f64>>>,
    children: Arc<Mutex<Vec<Child>>>,
    audio: Audio,
}

impl Player {
    /// Starts decoding `path` from `at` seconds. Nothing is shown until the first frame
    /// arrives (a fraction of a second).
    pub fn open(ffmpeg: &Path, path: &Path, at: f64, playing: bool) -> Result<Player, String> {
        let at = at.max(0.0);
        let children = Arc::new(Mutex::new(Vec::new()));
        let duration = Arc::new(Mutex::new(None));

        let mut video = Command::new(ffmpeg)
            .args(["-hide_banner", "-nostdin", "-ss", &format!("{at:.3}"), "-i"])
            .arg(path)
            .args([
                "-an",
                "-vf",
                &video_filter(),
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "-",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Couldn't run ffmpeg to play the video ({e})."))?;
        let mut out = video.stdout.take().ok_or("ffmpeg gave no output")?;
        let err = video.stderr.take().ok_or("ffmpeg gave no messages")?;
        children
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(video);

        // The input's length, from ffmpeg's "Duration: 00:00:06.02" line.
        let d = duration.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                if let Some(secs) = parse_duration(&line) {
                    *d.lock().unwrap_or_else(|e| e.into_inner()) = Some(secs);
                }
            }
        });

        // A few frames ahead at most: the decoder waits when the queue is full.
        let (tx, frames) = mpsc::sync_channel::<Vec<u8>>(6);
        std::thread::spawn(move || {
            let size = (FRAME_W * FRAME_H * 4) as usize;
            loop {
                let mut buf = vec![0u8; size];
                if out.read_exact(&mut buf).is_err() || tx.send(buf).is_err() {
                    break;
                }
            }
        });

        let audio = Audio::start(ffmpeg, path, at, children.clone());
        Ok(Player {
            path: path.to_path_buf(),
            start: at,
            clock: Clock {
                base: at,
                since: None,
            },
            wants_play: playing,
            frames,
            taken: 0,
            current: None,
            generation: 0,
            decoder_done: false,
            ended: false,
            duration,
            children,
            audio,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Seconds into the video now.
    pub fn position(&self) -> f64 {
        self.position_at(Instant::now())
    }

    fn position_at(&self, now: Instant) -> f64 {
        let t = self.clock.at(now);
        self.duration().map_or(t, |d| t.min(d))
    }

    /// The video's length, once ffmpeg has said it.
    pub fn duration(&self) -> Option<f64> {
        *self.duration.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn is_playing(&self) -> bool {
        self.wants_play && !self.ended
    }

    /// Reached the end.
    pub fn ended(&self) -> bool {
        self.ended
    }

    /// Waiting for the first frame.
    pub fn loading(&self) -> bool {
        self.current.is_none() && !self.decoder_done
    }

    /// The frame to show now: RGBA, [`FRAME_W`] × [`FRAME_H`].
    pub fn frame(&self) -> Option<&[u8]> {
        self.current.as_deref()
    }

    pub fn play(&mut self) {
        self.wants_play = true;
        if self.current.is_some() {
            self.clock.run(Instant::now());
            self.audio.set_playing(true);
        }
    }

    pub fn pause(&mut self) {
        self.wants_play = false;
        self.clock.stop(Instant::now());
        self.audio.set_playing(false);
    }

    /// Takes the frames the clock has reached; true when the shown frame changed.
    pub fn tick(&mut self) -> bool {
        self.tick_at(Instant::now())
    }

    fn tick_at(&mut self, now: Instant) -> bool {
        let mut changed = false;
        // The first frame is shown at once, and starts the clock (and the sound).
        while self.current.is_none() || self.frame_time(self.taken) <= self.clock.at(now) {
            match self.frames.try_recv() {
                Ok(f) => {
                    self.current = Some(f);
                    self.taken += 1;
                    changed = true;
                    if self.taken == 1 && self.wants_play {
                        self.clock.run(now);
                        self.audio.set_playing(true);
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.decoder_done = true;
                    break;
                }
            }
            if !self.wants_play && self.taken > 0 {
                break;
            }
        }
        // Past the last frame: stop at the end.
        if self.decoder_done && !self.ended && self.clock.at(now) >= self.frame_time(self.taken) {
            self.ended = true;
            self.clock.stop(now);
            self.audio.set_playing(false);
        }
        if changed {
            self.generation += 1;
        }
        changed
    }

    /// When frame `n` (counted from where decoding started) is due.
    fn frame_time(&self, n: u64) -> f64 {
        self.start + n as f64 / FPS
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.audio.stop();
        for c in self
            .children
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter_mut()
        {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

fn video_filter() -> String {
    format!(
        "fps={FPS},scale={FRAME_W}:{FRAME_H}:force_original_aspect_ratio=decrease,\
         pad={FRAME_W}:{FRAME_H}:(ow-iw)/2:(oh-ih)/2:color=black"
    )
}

/// Seconds from an ffmpeg line like `  Duration: 00:01:02.50, start: …`.
pub fn parse_duration(line: &str) -> Option<f64> {
    let rest = line.trim().strip_prefix("Duration: ")?;
    let stamp = rest.split(',').next()?.trim();
    let mut parts = stamp.split(':');
    let h: f64 = parts.next()?.parse().ok()?;
    let m: f64 = parts.next()?.parse().ok()?;
    let s: f64 = parts.next()?.parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + s)
}

/// `m:ss` for a time in seconds.
pub fn clock_text(secs: f64) -> String {
    let s = secs.max(0.0).floor() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// The sound: an audio thread owns the output stream (streams can't move between threads
/// on every platform) and plays samples an ffmpeg process decodes at the device's rate.
/// Without an output device it stays silent and the video still plays.
struct Audio {
    playing: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl Audio {
    fn start(ffmpeg: &Path, path: &Path, at: f64, children: Arc<Mutex<Vec<Child>>>) -> Audio {
        let playing = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let (ffmpeg, path) = (ffmpeg.to_path_buf(), path.to_path_buf());
        let (p, s) = (playing.clone(), stop.clone());
        std::thread::spawn(move || {
            if let Err(e) = run_audio(&ffmpeg, &path, at, children, p, s) {
                eprintln!("video sound unavailable: {e}");
            }
        });
        Audio { playing, stop }
    }

    fn set_playing(&self, on: bool) {
        self.playing.store(on, Ordering::Relaxed);
    }

    fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// ffmpeg arguments that write `path`'s sound from `at` seconds to stdout as interleaved
/// little-endian f32 samples.
fn pcm_args(path: &Path, at: f64, channels: u16, rate: u32) -> Vec<std::ffi::OsString> {
    let mut a: Vec<std::ffi::OsString> = Vec::new();
    for x in ["-hide_banner", "-loglevel", "error", "-nostdin", "-ss"] {
        a.push(x.into());
    }
    a.push(format!("{at:.3}").into());
    a.push("-i".into());
    a.push(path.into());
    for x in ["-vn", "-f", "f32le", "-ac"] {
        a.push(x.into());
    }
    a.push(channels.to_string().into());
    a.push("-ar".into());
    a.push(rate.to_string().into());
    a.push("-".into());
    a
}

fn run_audio(
    ffmpeg: &Path,
    path: &Path,
    at: f64,
    children: Arc<Mutex<Vec<Child>>>,
    playing: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
) -> Result<(), String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("no audio output device")?;
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    if supported.sample_format() != cpal::SampleFormat::F32 {
        return Err(format!(
            "unsupported sample format {}",
            supported.sample_format()
        ));
    }
    let config: cpal::StreamConfig = supported.into();
    let channels = config.channels.max(1);
    let rate = config.sample_rate.0;

    let mut child = Command::new(ffmpeg)
        .args(pcm_args(path, at, channels, rate))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut out = child.stdout.take().ok_or("no audio output")?;
    children
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(child);

    // Up to about a second of sound decoded ahead.
    let buffer: Arc<Mutex<VecDeque<f32>>> = Arc::new(Mutex::new(VecDeque::new()));
    let ahead = rate as usize * channels as usize;
    let (b, s) = (buffer.clone(), stop.clone());
    std::thread::spawn(move || {
        let mut bytes = [0u8; 4096];
        while !s.load(Ordering::Relaxed) {
            if b.lock().map_or(0, |q| q.len()) > ahead {
                std::thread::sleep(Duration::from_millis(20));
                continue;
            }
            match out.read(&mut bytes) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let mut q = b.lock().unwrap_or_else(|e| e.into_inner());
                    q.extend(
                        bytes[..n - n % 4]
                            .chunks_exact(4)
                            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])),
                    );
                }
            }
        }
    });

    let stream = device
        .build_output_stream(
            &config,
            move |data: &mut [f32], _| {
                let on = playing.load(Ordering::Relaxed);
                // Never wait on the decoder: silence if it holds the lock.
                let mut q = match buffer.try_lock() {
                    Ok(q) if on => q,
                    _ => {
                        data.fill(0.0);
                        return;
                    }
                };
                for d in data.iter_mut() {
                    *d = q.pop_front().unwrap_or(0.0);
                }
            },
            |e| eprintln!("video sound: {e}"),
            None,
        )
        .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

/// The player's keyboard shortcuts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlayerKey {
    /// Space: play or pause.
    Toggle,
    /// Left / Right arrows: back or forward [`SKIP_SECONDS`].
    Back,
    Forward,
    /// F: full window on or off.
    Full,
    /// Escape: leave the full window.
    Leave,
}

/// How far the arrow keys jump in a video.
pub const SKIP_SECONDS: f64 = 5.0;

impl PlayerKey {
    /// The shortcut for a key press, if it is one (no Cmd, Ctrl or Alt held).
    pub fn from_press(
        key: &iced::keyboard::Key,
        modifiers: iced::keyboard::Modifiers,
    ) -> Option<Self> {
        use iced::keyboard::{key::Named, Key};
        if modifiers.command() || modifiers.control() || modifiers.alt() {
            return None;
        }
        match key {
            Key::Named(Named::Space) => Some(PlayerKey::Toggle),
            Key::Named(Named::ArrowLeft) => Some(PlayerKey::Back),
            Key::Named(Named::ArrowRight) => Some(PlayerKey::Forward),
            Key::Named(Named::Escape) => Some(PlayerKey::Leave),
            Key::Character(c) if c.eq_ignore_ascii_case("f") => Some(PlayerKey::Full),
            _ => None,
        }
    }
}

/// Where a jump of `by` seconds from `at` lands in a video `end` seconds long: never
/// before the start, and a little before the end so there's a frame to show.
pub fn skip_target(at: f64, by: f64, end: f64) -> f64 {
    (at + by).min(end - 0.1).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_and_jumps() {
        use iced::keyboard::{key::Named, Key, Modifiers};
        let none = Modifiers::empty();
        let key = |k| PlayerKey::from_press(&k, none);
        assert_eq!(key(Key::Named(Named::Space)), Some(PlayerKey::Toggle));
        assert_eq!(key(Key::Named(Named::ArrowLeft)), Some(PlayerKey::Back));
        assert_eq!(key(Key::Named(Named::ArrowRight)), Some(PlayerKey::Forward));
        assert_eq!(key(Key::Named(Named::Escape)), Some(PlayerKey::Leave));
        assert_eq!(key(Key::Character("F".into())), Some(PlayerKey::Full));
        assert_eq!(key(Key::Character("g".into())), None);
        // Cmd+F stays the app's, not the player's.
        assert_eq!(
            PlayerKey::from_press(&Key::Character("f".into()), Modifiers::COMMAND),
            None
        );
        assert_eq!(skip_target(3.0, -5.0, 24.0), 0.0);
        assert_eq!(skip_target(10.0, 5.0, 24.0), 15.0);
        assert!((skip_target(22.0, 5.0, 24.0) - 23.9).abs() < 1e-9);
    }
    use crate::video_jobs::ffmpeg;

    #[test]
    fn reads_ffmpeg_durations_and_formats_times() {
        assert_eq!(
            parse_duration("  Duration: 00:01:02.50, start: 0.000000, bitrate: 98 kb/s"),
            Some(62.5)
        );
        assert_eq!(parse_duration("Stream #0:0: Video: h264"), None);
        assert_eq!(parse_duration("  Duration: N/A, bitrate: N/A"), None);
        assert_eq!(clock_text(0.4), "0:00");
        assert_eq!(clock_text(83.9), "1:23");
    }

    #[test]
    fn the_clock_runs_only_while_playing() {
        let t0 = Instant::now();
        let mut c = Clock {
            base: 2.0,
            since: None,
        };
        assert_eq!(c.at(t0 + Duration::from_secs(5)), 2.0);
        c.run(t0);
        assert!((c.at(t0 + Duration::from_millis(1500)) - 3.5).abs() < 1e-9);
        c.stop(t0 + Duration::from_millis(1500));
        assert!((c.at(t0 + Duration::from_secs(9)) - 3.5).abs() < 1e-9);
    }

    /// A 2 s clip: the left half red for the first second, blue for the next.
    fn clip(ff: &Path, dir: &Path) -> PathBuf {
        let path = dir.join("clip.mp4");
        let ok = Command::new(ff)
            .args(["-loglevel", "error", "-y", "-f", "lavfi", "-i"])
            .arg("color=red:size=320x180:rate=24:duration=1[a];color=blue:size=320x180:rate=24:duration=1[b];[a][b]concat=n=2:v=1:a=0")
            .args(["-f", "lavfi", "-i", "sine=duration=2", "-pix_fmt", "yuv420p"])
            .args(["-c:v", "libx264", "-c:a", "aac", "-shortest"])
            .arg(&path)
            .status()
            .unwrap()
            .success();
        assert!(ok);
        path
    }

    fn wait_for_frame(p: &mut Player) {
        let t = Instant::now();
        while p.frame().is_none() && t.elapsed() < Duration::from_secs(10) {
            p.tick();
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn centre(p: &Player) -> [u8; 3] {
        let f = p.frame().unwrap();
        let i = ((FRAME_H / 2 * FRAME_W + FRAME_W / 2) * 4) as usize;
        [f[i], f[i + 1], f[i + 2]]
    }

    #[test]
    fn plays_seeks_pauses_and_ends() {
        let Some(ff) = ffmpeg() else {
            eprintln!("ffmpeg not installed; skipping");
            return;
        };
        let dir = std::env::temp_dir().join(format!("mnemo-player-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = clip(&ff, &dir);

        // From the start: the first frame is red, full size, and the clock starts with it.
        let mut p = Player::open(&ff, &path, 0.0, true).unwrap();
        assert!(p.loading());
        wait_for_frame(&mut p);
        assert_eq!(p.frame().unwrap().len(), (FRAME_W * FRAME_H * 4) as usize);
        let [r, _, b] = centre(&p);
        assert!(r > 200 && b < 60, "red first, got {:?}", centre(&p));
        assert!(p.is_playing());
        // Played through: ends near 2 s, stopped.
        let t = Instant::now();
        while !p.ended() && t.elapsed() < Duration::from_secs(10) {
            p.tick();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(p.ended() && !p.is_playing());
        assert!(
            (p.position() - 2.0).abs() < 0.15,
            "ended at {}",
            p.position()
        );
        assert_eq!(p.duration().map(|d| d.round()), Some(2.0));
        let [r, _, b] = centre(&p);
        assert!(b > 200 && r < 60, "blue last, got {:?}", centre(&p));

        // Opened paused at 1.5 s: shows a blue frame and the clock stays put.
        let mut p = Player::open(&ff, &path, 1.5, false).unwrap();
        wait_for_frame(&mut p);
        assert!(centre(&p)[2] > 200);
        std::thread::sleep(Duration::from_millis(200));
        p.tick();
        assert!((p.position() - 1.5).abs() < 1e-6);
        assert!(!p.is_playing());
        drop(p);

        // The sound decodes to the expected amount of f32 PCM (no device needed).
        let out = Command::new(&ff)
            .args(pcm_args(&path, 0.5, 2, 48_000))
            .output()
            .unwrap();
        let samples = out.stdout.len() / 4;
        assert!(
            (samples as f64 - 1.5 * 48_000.0 * 2.0).abs() < 4_000.0,
            "{samples} samples"
        );
        let peak = out
            .stdout
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]).abs())
            .fold(0.0, f32::max);
        assert!(peak > 0.05 && peak <= 1.0, "peak {peak}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
