//! Video generation with the learner's own Gemini API key, through Google's Interactions
//! API. A clip is a background job: [`start`] it, [`poll`] it every few seconds, then
//! [`download`] the MP4. Everything here is blocking; run it on a worker thread.
//!
//! - Start: `POST {base}/v1beta/interactions` with the `x-goog-api-key` header and
//!   `{"model","input","background":true,"response_modalities":["video"],
//!   "response_format":{"type":"video","aspect_ratio","resolution","duration","delivery"},
//!   "generation_config":{"video_config":{"task":"text_to_video"}}}`. The answer's `id` is
//!   the job.
//! - Poll: `GET {base}/v1beta/interactions/{id}` until `status` is `completed` (or
//!   `failed`, `cancelled`, `incomplete`, `budget_exceeded`). The clip is the last content
//!   item with `type: "video"` in the last `model_output` step: base64 `data` when
//!   delivered inline, else a `uri` downloaded with the same key.
//! - Cancel: `POST {base}/v1beta/interactions/{id}/cancel` stops a job still running.
//! - Requests that fail for a passing reason (HTTP 429, 5xx, a dropped connection) are
//!   tried again after a growing, slightly random wait (2, 4, 8, 16 s by default, or what the
//!   API's `Retry-After` asks), up to [`Retry::tries`] times, and the wait ends early when
//!   the learner cancels. Starting a clip is repeated only when the API can't have begun it
//!   (429, 503, or no connection made), so a clip is never paid for twice.
//! - Base URL `https://generativelanguage.googleapis.com` unless `GOOGLE_GEMINI_BASE_URL`
//!   is set.
//!
//! The shapes come from Google's Python SDK (`google-genai`, its generated Interactions
//! types), because Google's documentation pages couldn't be reached when this was written.
//! Google retired the older `predictLongRunning` video endpoint (Veo) in October 2026, and
//! OpenAI shut down its Videos API (Sora) in September 2026, so neither is offered.

use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::keys::Service;

/// The video models the learner can choose from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum VideoAi {
    /// Gemini Omni 1.2 Flash: Google's current video model in the Gemini API.
    #[default]
    OmniFlash,
}

/// When [`VideoAi::price_per_second`] was last checked, and where.
pub const PRICE_CHECKED: &str = "December 2026";
pub const PRICE_SOURCE: &str =
    "news coverage of Google's price list (Google's own pricing page couldn't be reached)";

impl VideoAi {
    pub const ALL: [VideoAi; 1] = [VideoAi::OmniFlash];

    pub fn label(self) -> &'static str {
        match self {
            VideoAi::OmniFlash => "Gemini · Omni 1.2 Flash",
        }
    }

    pub fn model_id(self) -> &'static str {
        match self {
            VideoAi::OmniFlash => "gemini-omni-1.2-flash",
        }
    }

    /// Whose API key it needs.
    pub fn service(self) -> Service {
        Service::Gemini
    }

    /// Stable name for settings files.
    pub fn key(self) -> &'static str {
        self.model_id()
    }

    /// The model saved in the settings. Models that are no longer offered (Veo, Sora) fall
    /// back to the default, so old settings keep working.
    pub fn from_key(key: &str) -> Option<VideoAi> {
        Self::ALL.into_iter().find(|v| v.key() == key)
    }

    /// Where its API key is made, for the connect form.
    pub fn key_page(self) -> &'static str {
        "https://aistudio.google.com/apikey"
    }

    /// Who bills for it.
    pub fn provider(self) -> &'static str {
        "Gemini"
    }

    /// What one second of 720p video with sound costs, in US dollars. An estimate: see
    /// [`PRICE_CHECKED`] and [`PRICE_SOURCE`].
    pub fn price_per_second(self) -> f64 {
        match self {
            VideoAi::OmniFlash => 0.07,
        }
    }

    /// The estimated cost of `seconds` of video, in US dollars.
    pub fn estimate(self, seconds: u32) -> f64 {
        self.price_per_second() * f64::from(seconds)
    }

    fn base_url(self) -> String {
        std::env::var("GOOGLE_GEMINI_BASE_URL")
            .ok()
            .filter(|u| !u.trim().is_empty())
            .unwrap_or_else(|| "https://generativelanguage.googleapis.com".to_string())
            .trim_end_matches('/')
            .to_string()
    }
}

impl std::fmt::Display for VideoAi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// One clip to make.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub prompt: String,
    /// What must not appear (added to the prompt: the model has no separate field for it).
    pub negative: String,
    /// Length in seconds (the model makes up to 15).
    pub seconds: u32,
    /// A still (PNG) whose character and colours the clip should match, sent with the
    /// `reference_to_video` task; `None` for plain text-to-video.
    pub reference: Option<Vec<u8>>,
}

/// Where a job stands.
#[derive(Debug, Clone, PartialEq)]
pub enum Poll {
    /// Still working, with a percentage when the API gives one.
    Running(Option<u8>),
    /// Finished: what to download.
    Ready(Output),
    /// The provider's safety filter refused the clip.
    Blocked(String),
    Failed(String),
}

/// A finished clip.
#[derive(Debug, Clone, PartialEq)]
pub enum Output {
    /// The MP4, base64-encoded in the answer.
    Inline(String),
    /// A link to fetch with the same key.
    Uri(String),
}

/// Why a request failed.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoError {
    /// Plain words for the learner.
    pub message: String,
    /// The reason may pass (busy, rate limited, server trouble, no connection): trying
    /// again later can work.
    pub transient: bool,
    /// The request certainly wasn't acted on (429, 503, or no connection made), so even a
    /// request that starts paid work can be repeated.
    pub unprocessed: bool,
    /// How long the API asked to wait (`Retry-After`).
    pub retry_after: Option<Duration>,
    /// The HTTP status, when the API answered with one.
    pub status: Option<u16>,
}

impl VideoError {
    /// A failure that trying again won't fix.
    pub fn fatal(message: impl Into<String>) -> Self {
        VideoError {
            message: message.into(),
            transient: false,
            unprocessed: false,
            retry_after: None,
            status: None,
        }
    }

    /// Whether the API refused the request itself (HTTP 400): nothing was started, and a
    /// simpler request may be accepted.
    pub fn bad_request(&self) -> bool {
        self.status == Some(400)
    }
}

impl std::fmt::Display for VideoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl From<VideoError> for String {
    fn from(e: VideoError) -> String {
        e.message
    }
}

/// How often and how patiently to try a request again.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Retry {
    /// Tries in all, the first included.
    pub tries: u32,
    /// The wait before the first retry; each later wait doubles.
    pub first: Duration,
    /// No wait is longer than this (a `Retry-After` may ask for up to twice this).
    pub longest: Duration,
}

impl Retry {
    /// One try, no retries.
    pub const ONCE: Retry = Retry {
        tries: 1,
        first: Duration::ZERO,
        longest: Duration::ZERO,
    };

    /// Five tries, waiting 2, 4, 8 and 16 s between them (`MNEMO_VIDEO_RETRY_MS` sets the
    /// first wait, for tests).
    pub fn standard() -> Retry {
        let first = std::env::var("MNEMO_VIDEO_RETRY_MS")
            .ok()
            .and_then(|v| v.parse().ok())
            .map_or(Duration::from_secs(2), Duration::from_millis);
        Retry {
            tries: 5,
            first,
            longest: (first * 15).max(Duration::from_millis(1)),
        }
    }

    /// The wait before retry number `n` (0 for the first), before jitter: what the API
    /// asked for if it did (within twice [`Retry::longest`]), else `first` doubled `n`
    /// times, at most [`Retry::longest`].
    pub fn delay(&self, n: u32, asked: Option<Duration>) -> Duration {
        if let Some(asked) = asked {
            return asked.min(self.longest * 2);
        }
        self.first
            .saturating_mul(1u32.checked_shl(n).unwrap_or(u32::MAX))
            .min(self.longest)
    }
}

/// How a request deals with passing failures: the retry policy, the flag that ends a wait
/// early (the learner cancelled), and who to tell about each wait.
pub struct Patience<'a> {
    pub retry: Retry,
    pub stop: &'a AtomicBool,
    /// Told before each wait: how long, and the failure that caused it.
    pub on_wait: &'a mut dyn FnMut(Duration, &VideoError),
}

/// Spreads waits by ±20% so many clips don't all retry at the same moment.
pub(crate) fn jitter(d: Duration) -> Duration {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |t| t.subsec_nanos());
    d.mul_f64(0.8 + 0.4 * f64::from(nanos % 1000) / 1000.0)
}

/// Sleeps for `d`; false if `stop` was set first.
pub(crate) fn nap(d: Duration, stop: &AtomicBool) -> bool {
    let end = Instant::now() + d;
    while !stop.load(Ordering::Relaxed) {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return true;
        }
        std::thread::sleep(left.min(Duration::from_millis(100)));
    }
    false
}

/// Runs `call`, trying again after passing failures. `repeatable`: whether a request that
/// may have been acted on can be sent again (true for reads and cancels, false for starting
/// a paid clip).
fn patiently<T>(
    p: &mut Patience<'_>,
    repeatable: bool,
    mut call: impl FnMut() -> Result<T, VideoError>,
) -> Result<T, VideoError> {
    let mut n = 0;
    loop {
        match call() {
            Ok(v) => return Ok(v),
            Err(e) => {
                let again = e.transient && (repeatable || e.unprocessed);
                if !again || n + 1 >= p.retry.tries || p.stop.load(Ordering::Relaxed) {
                    return Err(e);
                }
                let wait = match e.retry_after {
                    Some(_) => p.retry.delay(n, e.retry_after),
                    None => jitter(p.retry.delay(n, None)),
                };
                (p.on_wait)(wait, &e);
                if !nap(wait, p.stop) {
                    return Err(e);
                }
                n += 1;
            }
        }
    }
}

fn agent(url: &str) -> ureq::Agent {
    let local = url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost");
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(120))
        .try_proxy_from_env(!local)
        .build()
}

/// The request body that starts a clip.
pub fn start_body(ai: VideoAi, clip: &Clip) -> Value {
    let seconds = clip.seconds.clamp(1, 15);
    let prompt = if clip.negative.trim().is_empty() {
        clip.prompt.clone()
    } else {
        format!("{}\nAvoid: {}.", clip.prompt, clip.negative)
    };
    let (input, task) = match &clip.reference {
        Some(png) => (
            json!([
                { "type": "text", "text": format!(
                    "{prompt}\nKeep the character, its proportions and the colours exactly as \
                     in the reference image." ) },
                { "type": "image", "mime_type": "image/png", "data": encode_base64(png) },
            ]),
            "reference_to_video",
        ),
        None => (json!(prompt), "text_to_video"),
    };
    json!({
        "model": ai.model_id(),
        "input": input,
        "background": true,
        "response_modalities": ["video"],
        "response_format": {
            "type": "video",
            "aspect_ratio": "16:9",
            "resolution": "720p",
            "duration": format!("{seconds}s"),
            "delivery": "inline",
        },
        "generation_config": { "video_config": { "task": task } },
    })
}

/// Starts a clip; returns the interaction id to poll. Repeated after a failure only when
/// the API can't have begun the clip.
pub fn start(
    ai: VideoAi,
    key: &str,
    clip: &Clip,
    p: &mut Patience<'_>,
) -> Result<String, VideoError> {
    let url = format!("{}/v1beta/interactions", ai.base_url());
    let body = start_body(ai, clip).to_string();
    let v = patiently(p, false, || {
        let req = agent(&url)
            .post(&url)
            .set("x-goog-api-key", key)
            .set("content-type", "application/json");
        send(ai, req.send_string(&body))
    })?;
    if let Some(Poll::Blocked(m) | Poll::Failed(m)) = finished_badly(ai, &v) {
        return Err(VideoError::fatal(m));
    }
    v["id"].as_str().map(str::to_string).ok_or_else(|| {
        VideoError::fatal(format!("{} didn't return a job to follow.", ai.provider()))
    })
}

/// Asks how job `id` is going.
pub fn poll(ai: VideoAi, key: &str, id: &str, p: &mut Patience<'_>) -> Result<Poll, VideoError> {
    let url = format!("{}/v1beta/interactions/{id}", ai.base_url());
    let v = patiently(p, true, || {
        send(ai, agent(&url).get(&url).set("x-goog-api-key", key).call())
    })?;
    Ok(parse(ai, &v))
}

/// Asks the provider to stop job `id`. Only a job still running can be stopped; one that
/// already finished is left as it is.
pub fn cancel(ai: VideoAi, key: &str, id: &str, p: &mut Patience<'_>) -> Result<(), VideoError> {
    let url = format!("{}/v1beta/interactions/{id}/cancel", ai.base_url());
    patiently(p, true, || {
        let req = agent(&url)
            .post(&url)
            .set("x-goog-api-key", key)
            .set("content-type", "application/json");
        send(ai, req.send_string("{}"))
    })
    .map(|_| ())
}

/// The errors an interaction reports, joined.
fn errors(v: &Value) -> String {
    let mut out: Vec<String> = v["errors"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|e| e["message"].as_str().or(e["code"].as_str()))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    for step in v["steps"].as_array().into_iter().flatten() {
        if let Some(m) = step["error"]["message"].as_str() {
            out.push(m.to_string());
        }
    }
    out.join(" ")
}

fn is_safety(text: &str) -> bool {
    let t = text.to_lowercase();
    [
        "safety",
        "policy",
        "blocked",
        "prohibited",
        "responsible ai",
    ]
    .iter()
    .any(|w| t.contains(w))
}

fn finished_badly(ai: VideoAi, v: &Value) -> Option<Poll> {
    let why = errors(v);
    let status = v["status"].as_str().unwrap_or("");
    let failed = matches!(
        status,
        "failed" | "cancelled" | "incomplete" | "budget_exceeded"
    );
    if !failed {
        return None;
    }
    if is_safety(&why) {
        return Some(Poll::Blocked(format!(
            "{}'s safety filter held this clip back: {why}",
            ai.provider()
        )));
    }
    let what = match status {
        "budget_exceeded" => "the spending limit on this key was reached".to_string(),
        "cancelled" => "the job was cancelled".to_string(),
        _ if why.is_empty() => "no reason given".to_string(),
        _ => why,
    };
    Some(Poll::Failed(format!(
        "{} couldn't make this clip: {what}",
        ai.provider()
    )))
}

/// Reads an interaction.
pub fn parse(ai: VideoAi, v: &Value) -> Poll {
    if let Some(p) = finished_badly(ai, v) {
        return p;
    }
    if v["status"].as_str() != Some("completed") {
        return Poll::Running(None);
    }
    // The last video in the model's output, like the SDK's `output_video`.
    let video = v["steps"]
        .as_array()
        .into_iter()
        .flatten()
        .rev()
        .filter(|s| s["type"] == "model_output")
        .flat_map(|s| s["content"].as_array().into_iter().flatten().rev())
        .find(|c| c["type"] == "video")
        .or_else(|| Some(&v["output_video"]).filter(|o| o["type"] == "video"));
    if let Some(video) = video {
        if let Some(data) = video["data"].as_str().filter(|d| !d.is_empty()) {
            return Poll::Ready(Output::Inline(data.to_string()));
        }
        if let Some(uri) = video["uri"].as_str().filter(|u| !u.is_empty()) {
            return Poll::Ready(Output::Uri(uri.to_string()));
        }
    }
    let why = errors(v);
    if is_safety(&why) {
        return Poll::Blocked(format!(
            "{}'s safety filter held this clip back: {why}",
            ai.provider()
        ));
    }
    Poll::Failed(format!("{} finished without a clip.", ai.provider()))
}

/// Saves a finished clip (from [`Poll::Ready`]) to `path`, via a temporary file.
pub fn download(
    ai: VideoAi,
    key: &str,
    what: &Output,
    path: &Path,
    p: &mut Patience<'_>,
) -> Result<(), VideoError> {
    let bytes = match what {
        Output::Inline(data) => decode_base64(data)
            .ok_or_else(|| VideoError::fatal(format!("{} sent a damaged clip.", ai.provider())))?,
        Output::Uri(url) => patiently(p, true, || {
            let r = send_raw(ai, agent(url).get(url).set("x-goog-api-key", key).call())?;
            let mut bytes = Vec::new();
            r.into_reader()
                .take(500 * 1024 * 1024)
                .read_to_end(&mut bytes)
                .map_err(|e| VideoError {
                    message: format!("The download was cut off ({e})."),
                    transient: true,
                    unprocessed: false,
                    retry_after: None,
                    status: None,
                })?;
            Ok(bytes)
        })?,
    };
    if bytes.is_empty() {
        return Err(VideoError::fatal(format!(
            "{} sent an empty file.",
            ai.provider()
        )));
    }
    let io = |e: std::io::Error| VideoError::fatal(e.to_string());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, &bytes).map_err(io)?;
    std::fs::rename(&tmp, path).map_err(io)
}

/// Encodes bytes as standard base64 with padding.
pub fn encode_base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Decodes standard or URL-safe base64, with or without padding and line breaks.
pub fn decode_base64(text: &str) -> Option<Vec<u8>> {
    fn value(c: u8) -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        } as u32)
    }
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for &c in text.as_bytes() {
        if c == b'=' {
            break;
        }
        if c.is_ascii_whitespace() {
            continue;
        }
        acc = (acc << 6) | value(c)?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// A `Retry-After` header in seconds (an HTTP date is ignored).
fn retry_after(r: &ureq::Response) -> Option<Duration> {
    r.header("retry-after")
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(Duration::from_secs)
}

/// Sorts an HTTP status into passing or final, and whether the request was acted on.
pub fn status_error(ai: VideoAi, code: u16, body: &str, after: Option<Duration>) -> VideoError {
    VideoError {
        message: http_error(ai, code, body),
        transient: code == 429 || (500..=599).contains(&code),
        unprocessed: code == 429 || code == 503,
        retry_after: after,
        status: Some(code),
    }
}

fn send_raw(
    ai: VideoAi,
    r: Result<ureq::Response, ureq::Error>,
) -> Result<ureq::Response, VideoError> {
    match r {
        Ok(r) => Ok(r),
        Err(ureq::Error::Status(code, r)) => {
            let after = retry_after(&r);
            Err(status_error(
                ai,
                code,
                &r.into_string().unwrap_or_default(),
                after,
            ))
        }
        Err(ureq::Error::Transport(t)) => {
            // No connection made: the request never arrived.
            let unsent = matches!(
                t.kind(),
                ureq::ErrorKind::Dns
                    | ureq::ErrorKind::ConnectionFailed
                    | ureq::ErrorKind::ProxyConnect
            );
            Err(VideoError {
                message: format!(
                    "Couldn't reach {} ({}). Check your internet connection.",
                    ai.provider(),
                    t.to_string().chars().take(160).collect::<String>()
                ),
                transient: true,
                unprocessed: unsent,
                retry_after: None,
                status: None,
            })
        }
    }
}

fn send(ai: VideoAi, r: Result<ureq::Response, ureq::Error>) -> Result<Value, VideoError> {
    let r = send_raw(ai, r)?;
    let mut text = String::new();
    r.into_reader()
        .take(500 * 1024 * 1024)
        .read_to_string(&mut text)
        .map_err(|e| VideoError {
            message: format!("Couldn't read {}'s answer ({e}).", ai.provider()),
            transient: true,
            unprocessed: false,
            retry_after: None,
            status: None,
        })?;
    serde_json::from_str(&text)
        .map_err(|_| VideoError::fatal(format!("{} sent something unexpected.", ai.provider())))
}

/// A message for an HTTP error, using the API's own message when there is one.
pub fn http_error(ai: VideoAi, code: u16, body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(str::to_string))
        .unwrap_or_default();
    let who = ai.provider();
    let what = match code {
        400 if detail.to_lowercase().contains("api key") => {
            format!("{who} rejected the API key. Check it in the video settings.")
        }
        401 | 403 => format!(
            "{who} rejected the API key, or it can't use {}.",
            ai.label()
        ),
        404 => format!("{who} doesn't offer {} to this key.", ai.model_id()),
        429 => format!("Too many video requests to {who} right now, or the quota is used up."),
        402 => format!("{who} needs billing set up to make videos."),
        500..=599 => format!("{who} is having trouble right now (HTTP {code})."),
        _ => format!("{who} returned an error (HTTP {code})."),
    };
    if detail.is_empty() {
        what
    } else {
        format!(
            "{what} ({})",
            detail.chars().take(200).collect::<String>().trim()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AI: VideoAi = VideoAi::OmniFlash;

    fn clip() -> Clip {
        Clip {
            prompt: "A cell divides".into(),
            negative: "text, logos".into(),
            seconds: 8,
            reference: None,
        }
    }

    #[test]
    fn builds_the_interaction_request() {
        let v = start_body(AI, &clip());
        assert_eq!(v["model"], "gemini-omni-1.2-flash");
        assert_eq!(v["background"], true);
        assert!(v["input"]
            .as_str()
            .unwrap()
            .ends_with("Avoid: text, logos."));
        assert_eq!(v["response_format"]["type"], "video");
        assert_eq!(v["response_format"]["duration"], "8s");
        assert_eq!(v["response_format"]["aspect_ratio"], "16:9");
        assert_eq!(v["response_format"]["resolution"], "720p");
        assert_eq!(
            v["generation_config"]["video_config"]["task"],
            "text_to_video"
        );
        assert_eq!(VideoAi::default(), AI);
        // Retired models in old settings fall back to the default.
        assert_eq!(VideoAi::from_key("veo-3.1-fast-generate-preview"), None);
        assert_eq!(VideoAi::from_key("gemini-omni-1.2-flash"), Some(AI));
    }

    #[test]
    fn estimates_cost() {
        assert!((AI.estimate(24) - 1.68).abs() < 1e-9);
        assert_eq!(AI.estimate(0), 0.0);
    }

    #[test]
    fn reads_interactions() {
        assert_eq!(
            parse(AI, &json!({"id": "i1", "status": "in_progress"})),
            Poll::Running(None)
        );
        let inline = json!({"status": "completed", "steps": [
            {"type": "user_input", "content": [{"type": "text", "text": "hi"}]},
            {"type": "model_output", "content": [
                {"type": "text", "text": "Here it is"},
                {"type": "video", "data": "AAEC", "mime_type": "video/mp4"}]}]});
        assert_eq!(
            parse(AI, &inline),
            Poll::Ready(Output::Inline("AAEC".into()))
        );
        let uri = json!({"status": "completed", "steps": [{"type": "model_output",
            "content": [{"type": "video", "uri": "https://x/files/a"}]}]});
        assert_eq!(
            parse(AI, &uri),
            Poll::Ready(Output::Uri("https://x/files/a".into()))
        );
        let blocked = json!({"status": "failed",
            "errors": [{"code": "SAFETY", "message": "Blocked by the safety policy."}]});
        assert!(matches!(parse(AI, &blocked), Poll::Blocked(m) if m.contains("safety")));
        let failed = json!({"status": "failed", "errors": [{"message": "bad prompt"}]});
        assert!(matches!(parse(AI, &failed), Poll::Failed(m) if m.contains("bad prompt")));
        let budget = json!({"status": "budget_exceeded"});
        assert!(matches!(parse(AI, &budget), Poll::Failed(m) if m.contains("spending limit")));
        let empty = json!({"status": "completed", "steps": []});
        assert!(matches!(parse(AI, &empty), Poll::Failed(_)));
    }

    #[test]
    fn sends_a_reference_image_when_given() {
        let v = start_body(
            AI,
            &Clip {
                reference: Some(vec![0x89, b'P', b'N', b'G']),
                ..clip()
            },
        );
        assert_eq!(
            v["generation_config"]["video_config"]["task"],
            "reference_to_video"
        );
        assert_eq!(v["input"][0]["type"], "text");
        assert!(v["input"][0]["text"]
            .as_str()
            .unwrap()
            .contains("reference image"));
        assert_eq!(v["input"][1]["type"], "image");
        assert_eq!(v["input"][1]["mime_type"], "image/png");
        assert_eq!(v["input"][1]["data"], "iVBORw==");
        assert!(err(400).bad_request() && !err(429).bad_request());
    }

    #[test]
    fn encodes_base64() {
        for (raw, b64) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("hello", "aGVsbG8="),
        ] {
            assert_eq!(encode_base64(raw.as_bytes()), b64);
            assert_eq!(decode_base64(b64).unwrap(), raw.as_bytes());
        }
    }

    #[test]
    fn decodes_base64() {
        assert_eq!(decode_base64("AAEC").unwrap(), vec![0, 1, 2]);
        assert_eq!(decode_base64("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(decode_base64("aGVs\nbG8").unwrap(), b"hello");
        assert_eq!(decode_base64("_-8").unwrap(), vec![0xff, 0xef]);
        assert!(decode_base64("a*b").is_none());
    }

    fn err(code: u16) -> VideoError {
        status_error(AI, code, "", None)
    }

    /// Runs `patiently` over a list of results, returning the outcome, the tries made and
    /// the waits announced.
    fn run(
        results: Vec<Result<u8, VideoError>>,
        repeatable: bool,
        stop: bool,
    ) -> (Result<u8, VideoError>, usize, Vec<Duration>) {
        let stop = AtomicBool::new(stop);
        let mut waits = Vec::new();
        let mut on_wait = |d: Duration, _: &VideoError| waits.push(d);
        let mut p = Patience {
            retry: Retry {
                tries: 4,
                first: Duration::from_millis(1),
                longest: Duration::from_millis(4),
            },
            stop: &stop,
            on_wait: &mut on_wait,
        };
        let mut queue = results.into_iter();
        let mut tries = 0;
        let out = patiently(&mut p, repeatable, || {
            tries += 1;
            queue.next().unwrap_or(Ok(0))
        });
        (out, tries, waits)
    }

    #[test]
    fn sorts_errors_into_passing_and_final() {
        assert!(err(429).transient && err(429).unprocessed);
        assert!(err(503).transient && err(503).unprocessed);
        assert!(err(500).transient && !err(500).unprocessed);
        assert!(err(502).transient && !err(502).unprocessed);
        assert!(!err(400).transient && !err(401).transient && !err(404).transient);
        assert!(err(503).message.contains("having trouble"));
    }

    #[test]
    fn retries_passing_failures_with_growing_waits() {
        let (out, tries, waits) = run(vec![Err(err(500)), Err(err(429)), Ok(7)], true, false);
        assert_eq!((out, tries, waits.len()), (Ok(7), 3, 2));
        // 1 ms then 2 ms, each within ±20%.
        assert!(waits[0] <= Duration::from_micros(1200) && waits[1] >= Duration::from_micros(1600));
        // Gives up after `tries` and reports the last failure.
        let (out, tries, _) = run(vec![Err(err(500)); 9], true, false);
        assert_eq!((out.unwrap_err().transient, tries), (true, 4));
        // A final failure isn't repeated.
        let (out, tries, _) = run(vec![Err(err(401)), Ok(1)], true, false);
        assert_eq!((out.is_err(), tries), (true, 1));
    }

    #[test]
    fn never_repeats_a_start_that_may_have_begun() {
        // A 500 after sending a start might have begun a paid clip: not repeated.
        let (out, tries, _) = run(vec![Err(err(500)), Ok(1)], false, false);
        assert_eq!((out.is_err(), tries), (true, 1));
        // 429 and 503 mean it wasn't acted on: repeated.
        let (out, tries, _) = run(vec![Err(err(429)), Err(err(503)), Ok(1)], false, false);
        assert_eq!((out, tries), (Ok(1), 3));
    }

    #[test]
    fn a_cancel_ends_the_wait() {
        let (out, tries, waits) = run(vec![Err(err(503)), Ok(1)], true, true);
        assert_eq!((out.is_err(), tries, waits.len()), (true, 1, 0));
    }

    #[test]
    fn waits_follow_retry_after_within_limits() {
        let r = Retry {
            tries: 5,
            first: Duration::from_secs(2),
            longest: Duration::from_secs(30),
        };
        let secs = |n, asked| r.delay(n, asked).as_secs();
        assert_eq!(
            [secs(0, None), secs(1, None), secs(3, None), secs(9, None)],
            [2, 4, 16, 30]
        );
        assert_eq!(secs(0, Some(Duration::from_secs(7))), 7);
        assert_eq!(secs(0, Some(Duration::from_secs(600))), 60);
        assert_eq!(r.delay(40, None), Duration::from_secs(30), "no overflow");
        assert_eq!(Retry::ONCE.tries, 1);
    }

    #[test]
    fn explains_http_errors() {
        assert!(
            http_error(AI, 400, r#"{"error":{"message":"API key not valid."}}"#)
                .contains("rejected the API key")
        );
        assert!(http_error(AI, 429, "").contains("Too many"));
    }
}
