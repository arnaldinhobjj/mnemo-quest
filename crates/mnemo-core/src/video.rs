//! Explainer videos for lessons. When Claude teaches a school subject (any on
//! [`SUBJECTS`] except English Language and English Literature), its reply ends with a
//! fenced ```` ```video ```` block: a short storyboard of scenes, each with what is seen and
//! what the narrator says. The app sends each scene to the learner's chosen video AI in one
//! fixed look ([`STYLE`]): flat, bold, rounded vector motion graphics like a modern science
//! explainer channel.
//!
//! The style is described in words rather than by naming any studio, so clips get the look
//! without copying anyone's characters, logos or branding.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The school subjects that get videos (English Language and English Literature are left
/// out on purpose; see [`video_subject`]).
pub const SUBJECTS: &[&str] = &[
    "Mathematics",
    "Science",
    "Biology",
    "Chemistry",
    "Physics",
    "History",
    "Geography",
    "Physical Education",
    "Art and Design",
    "Music",
    "Computing",
    "Computer Science",
    "Information Technology",
    "Religious Education",
    "Modern Foreign Languages",
    "Design and Technology",
    "Drama",
    "Philosophy",
    "Sociology",
    "Psychology",
    "Economics",
    "Business Studies",
    "Politics",
    "Food Technology",
    "Media Studies",
    "Citizenship",
    "Environmental Science",
    "Statistics",
    "Accounting",
    "Photography",
    "Health and Social Care",
    "Personal, Social, Health and Economic Education",
];

/// Short names and spellings people use, mapped to the subject they stand for.
const ALIASES: &[(&str, &str)] = &[
    ("maths", "Mathematics"),
    ("math", "Mathematics"),
    ("pe", "Physical Education"),
    ("art", "Art and Design"),
    ("it", "Information Technology"),
    ("ict", "Information Technology"),
    ("cs", "Computer Science"),
    ("re", "Religious Education"),
    ("religious studies", "Religious Education"),
    ("mfl", "Modern Foreign Languages"),
    ("foreign languages", "Modern Foreign Languages"),
    ("languages", "Modern Foreign Languages"),
    ("french", "Modern Foreign Languages"),
    ("spanish", "Modern Foreign Languages"),
    ("german", "Modern Foreign Languages"),
    ("dt", "Design and Technology"),
    ("d&t", "Design and Technology"),
    ("business", "Business Studies"),
    ("food tech", "Food Technology"),
    ("food preparation and nutrition", "Food Technology"),
    ("media", "Media Studies"),
    ("pshe", "Personal, Social, Health and Economic Education"),
    ("stats", "Statistics"),
    ("environmental studies", "Environmental Science"),
];

fn norm(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .replace(" & ", " and ")
}

/// The subject a lesson's subject name stands for, if it gets a video. English (language
/// or literature) never does.
pub fn video_subject(name: &str) -> Option<&'static str> {
    if norm(name).starts_with("english") {
        return None;
    }
    school_subject(name)
}

/// The listed school subject a name stands for ("maths", "Physical Education (PE)",
/// "Art & Design"), if it is one of [`SUBJECTS`] or a known short form of one.
pub fn school_subject(name: &str) -> Option<&'static str> {
    let n = norm(name);
    // Drop a bracketed short form: "Physical Education (PE)".
    let n = match n.find(" (") {
        Some(i) => n[..i].to_string(),
        None => n,
    };
    SUBJECTS
        .iter()
        .find(|s| norm(s) == n)
        .copied()
        .or_else(|| ALIASES.iter().find(|(a, _)| *a == n).map(|(_, s)| *s))
}

/// The look every clip is made in, added to each scene's prompt.
pub const STYLE: &str = "Visual style: flat 2D vector motion graphics in the manner of a \
modern animated science explainer. Bold, saturated colours on deep navy, indigo or purple \
backgrounds, with bright teal, orange, coral, pink and yellow accents. Simple rounded \
geometric shapes with no outlines, soft gradients, a gentle glow on light sources and a \
fine grain texture. Cute minimal characters and creatures with round heads and small dot \
eyes. Clean, uncluttered compositions with a clear focal point, smooth parallax camera \
moves and playful, precise motion. Bright, optimistic and scientifically accurate.";

/// What must not appear in a clip.
pub const NEGATIVE: &str = "photorealism, live action, real people, 3D render, on-screen \
text, captions, subtitles, letters, numbers written on screen, logos, watermarks, brand \
names";

/// Most scenes one lesson's video has (each is one clip, so this caps the cost).
pub const MAX_SCENES: usize = 3;
/// Length of each clip in seconds.
pub const SCENE_SECONDS: u32 = 8;

/// One scene: what is seen and what the narrator says over it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scene {
    pub visual: String,
    #[serde(default)]
    pub narration: String,
}

impl Scene {
    /// The full prompt for this scene's clip: the picture, the recurring character (`cast`,
    /// the same words in every scene), the look and the sound (the voice-over when
    /// `narrated`, else music only).
    pub fn prompt(&self, narrated: bool, cast: &str) -> String {
        let mut p = self.visual.trim().to_string();
        if !cast.trim().is_empty() {
            p.push_str(&format!(
                "\n\nRecurring character and colours, identical in every scene of this video: {}",
                cast.trim()
            ));
        }
        p.push_str(&format!("\n\n{STYLE}"));
        if !narrated {
            p.push_str(
                "\n\nAudio: soft ambient electronic music only; no narrator, no voice, no \
                 speech or singing of any kind.",
            );
        } else if !self.narration.trim().is_empty() {
            p.push_str(&format!(
                "\n\nAudio: a calm, warm, curious narrator says: \"{}\" Soft ambient \
                 electronic music underneath; no other speech.",
                self.narration.trim().replace('"', "'")
            ));
        }
        p
    }
}

/// A lesson's video plan, from a ```` ```video ```` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Storyboard {
    /// One of [`SUBJECTS`].
    pub subject: &'static str,
    pub title: String,
    pub scenes: Vec<Scene>,
    /// The one recurring character and the main colours, described the same way for every
    /// scene so the clips match (empty when the block has none).
    pub cast: String,
    /// Whether the clips speak the narration (the learner can turn it off). Parsed boards
    /// start narrated; the app applies the learner's setting.
    pub narrated: bool,
}

#[derive(Deserialize)]
struct RawBoard {
    #[serde(default)]
    subject: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    scenes: Vec<Scene>,
    #[serde(default)]
    cast: String,
}

/// Longest `cast` kept, in characters.
pub const MAX_CAST: usize = 300;

/// Reads the JSON inside a ```` ```video ```` block:
/// `{"subject": "Biology", "title": "...", "scenes": [{"visual": "...", "narration": "..."}]}`.
/// `None` when it isn't valid, has no scenes, or its subject doesn't get videos (English, or
/// anything not on the list). Keeps at most [`MAX_SCENES`] scenes.
pub fn parse_block(json: &str) -> Option<Storyboard> {
    let raw: RawBoard = serde_json::from_str(json.trim()).ok()?;
    let subject = video_subject(&raw.subject)?;
    let scenes: Vec<Scene> = raw
        .scenes
        .into_iter()
        .filter(|s| !s.visual.trim().is_empty())
        .take(MAX_SCENES)
        .collect();
    (!scenes.is_empty()).then(|| Storyboard {
        subject,
        title: if raw.title.trim().is_empty() {
            subject.to_string()
        } else {
            raw.title.trim().to_string()
        },
        scenes,
        cast: raw.cast.trim().chars().take(MAX_CAST).collect(),
        narrated: true,
    })
}

/// Which video AI to use, whether to make videos without asking, the prices the learner
/// has agreed to and an estimate of what was spent, kept in `video.json` in the settings
/// folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoSettings {
    /// The chosen model's id (e.g. `gemini-omni-1.2-flash`); empty or retired means the
    /// default.
    #[serde(default)]
    pub model: String,
    /// Start making a lesson's video as soon as the reply ends (on), or wait for "Make
    /// video" (off). Only once the learner has agreed to the model's price.
    #[serde(default = "yes")]
    pub automatic: bool,
    /// Whether the clips speak the narration (on) or have music only (off).
    #[serde(default = "yes")]
    pub narration: bool,
    /// Model id → the price per second (US dollars) the learner agreed to by making a video
    /// with it. A higher price later needs agreeing to again.
    #[serde(default)]
    pub approved: BTreeMap<String, f64>,
    /// Month (`YYYY-MM`, UTC) → estimated dollars of video started that month.
    #[serde(default)]
    pub spent: BTreeMap<String, f64>,
    /// The most to spend on videos in one month, in US dollars (by the estimate); `None`
    /// means no limit.
    #[serde(default)]
    pub monthly_cap: Option<f64>,
}

fn yes() -> bool {
    true
}

impl Default for VideoSettings {
    fn default() -> Self {
        Self {
            model: String::new(),
            automatic: true,
            narration: true,
            approved: BTreeMap::new(),
            spent: BTreeMap::new(),
            monthly_cap: None,
        }
    }
}

/// The month `t` falls in, as `YYYY-MM` (UTC).
pub fn month_of(t: SystemTime) -> String {
    let days = t
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400) as i64;
    // Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}")
}

impl VideoSettings {
    /// Whether the learner agreed to `model` at this price (or a higher one).
    pub fn is_approved(&self, model: &str, price: f64) -> bool {
        self.approved.get(model).is_some_and(|p| *p + 1e-9 >= price)
    }

    pub fn approve(&mut self, model: &str, price: f64) {
        self.approved.insert(model.to_string(), price);
    }

    /// Adds `dollars` to the estimate for `month`.
    pub fn add_spend(&mut self, month: &str, dollars: f64) {
        *self.spent.entry(month.to_string()).or_insert(0.0) += dollars;
    }

    /// The estimate for `month`.
    /// Whether `dollars` more fits under the monthly limit in `month`.
    pub fn fits_cap(&self, month: &str, dollars: f64) -> bool {
        self.monthly_cap
            .is_none_or(|cap| self.spent_in(month) + dollars <= cap + 1e-9)
    }

    pub fn spent_in(&self, month: &str) -> f64 {
        self.spent.get(month).copied().unwrap_or(0.0)
    }

    pub fn path(dir: &Path) -> PathBuf {
        dir.join("video.json")
    }

    pub fn load(dir: &Path) -> VideoSettings {
        std::fs::read_to_string(Self::path(dir))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        let tmp = dir.join(".video.json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, Self::path(dir))
    }
}

impl Storyboard {
    /// The full prompt for scene `i`'s clip (see [`Scene::prompt`]).
    pub fn scene_prompt(&self, i: usize) -> Option<String> {
        self.scenes
            .get(i)
            .map(|s| s.prompt(self.narrated, &self.cast))
    }

    /// A short id from the storyboard's content (stable across runs and Rust versions), so
    /// a changed storyboard never reuses an old clip.
    pub fn id(&self) -> String {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut eat = |s: &str| {
            for b in s.bytes().chain([0]) {
                h ^= u64::from(b);
                h = h.wrapping_mul(0x0100_0000_01b3);
            }
        };
        eat(self.subject);
        eat(&self.title);
        for s in &self.scenes {
            eat(&s.visual);
            eat(&s.narration);
        }
        // Only a cast or the silent version changes the id, so clips made before narration became
        // optional keep theirs.
        if !self.cast.is_empty() {
            eat(&self.cast);
        }
        if !self.narrated {
            eat("no narration");
        }
        format!("{:08x}", h as u32 ^ (h >> 32) as u32)
    }
}

/// The folder a chat's clips go in: `<videos_dir>/<chat>`, with the chat id made safe.
fn chat_dir(videos_dir: &Path, chat: &str) -> PathBuf {
    let safe: String = chat
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    videos_dir.join(if safe.is_empty() { "chat".into() } else { safe })
}

/// Where scene `scene` of a storyboard from chat `chat` is saved:
/// `<videos_dir>/<chat>/<storyboard id>-scene<n>.mp4`.
pub fn clip_path(videos_dir: &Path, chat: &str, board: &Storyboard, scene: usize) -> PathBuf {
    chat_dir(videos_dir, chat).join(format!("{}-scene{}.mp4", board.id(), scene + 1))
}

/// Where the whole video (every scene joined, in order) is saved:
/// `<videos_dir>/<chat>/<storyboard id>.mp4`.
pub fn video_path(videos_dir: &Path, chat: &str, board: &Storyboard) -> PathBuf {
    chat_dir(videos_dir, chat).join(format!("{}.mp4", board.id()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_subject_but_english_gets_videos() {
        for s in SUBJECTS {
            assert_eq!(video_subject(s), Some(*s));
        }
        assert_eq!(video_subject("  maths "), Some("Mathematics"));
        assert_eq!(
            video_subject("Physical Education (PE)"),
            Some("Physical Education")
        );
        assert_eq!(video_subject("PSHE"), Some(SUBJECTS[31]));
        assert_eq!(video_subject("Art & Design"), Some("Art and Design"));
        assert_eq!(video_subject("French"), Some("Modern Foreign Languages"));
        assert_eq!(video_subject("English Language"), None);
        assert_eq!(video_subject("English Literature"), None);
        assert_eq!(video_subject("english"), None);
        assert_eq!(video_subject("Cooking with cats"), None);
    }

    #[test]
    fn parses_storyboards() {
        let b = parse_block(
            r#"{"subject": "Biology", "title": "How cells divide", "scenes": [
                {"visual": "A round cell copies its DNA", "narration": "Every cell starts as one."},
                {"visual": "  ", "narration": "dropped"},
                {"visual": "Two cells", "narration": "Then there are two."},
                {"visual": "Four", "narration": ""},
                {"visual": "Eight", "narration": ""}
            ]}"#,
        )
        .unwrap();
        assert_eq!(b.subject, "Biology");
        assert_eq!(b.scenes.len(), MAX_SCENES);
        assert_eq!(b.scenes[1].visual, "Two cells");
        assert!(
            parse_block(r#"{"subject":"English Literature","scenes":[{"visual":"x"}]}"#).is_none()
        );
        assert!(parse_block(r#"{"subject":"Physics","scenes":[]}"#).is_none());
        assert!(parse_block("nope").is_none());
        assert_eq!(b.cast, "", "cast is optional");
        let long = "x".repeat(500);
        let c = parse_block(&format!(
            r#"{{"subject":"Physics","cast":"  {long} ","scenes":[{{"visual":"y"}}]}}"#
        ))
        .unwrap();
        assert_eq!(c.cast.len(), MAX_CAST);
        assert!(c.scene_prompt(0).unwrap().contains("Recurring character"));
        assert!(c.scene_prompt(1).is_none());
    }

    #[test]
    fn prompts_carry_the_style_and_the_voice_over() {
        let s = Scene {
            visual: "A comet swings past the Sun".into(),
            narration: "Comets are \"dirty snowballs\".".into(),
        };
        let quiet = s.prompt(false, "");
        assert!(quiet.contains("music only") && !quiet.contains("dirty snowballs"));
        let cast = s.prompt(true, "a small teal comet with dot eyes; navy and orange");
        let at = |needle: &str| cast.find(needle).unwrap();
        assert!(
            at("A comet swings") < at("Recurring character")
                && at("small teal comet") < at("Visual style")
        );
        let p = s.prompt(true, "");
        assert!(!p.contains("Recurring character"));
        assert!(p.starts_with("A comet swings past the Sun"));
        assert!(p.contains("flat 2D vector motion graphics"));
        assert!(p.contains("narrator says: \"Comets are 'dirty snowballs'.\""));
        assert!(
            !p.to_lowercase().contains("kurzgesagt"),
            "no studio is named"
        );
    }

    #[test]
    fn months_are_utc_calendar_months() {
        use std::time::Duration;
        let at = |secs: u64| month_of(SystemTime::UNIX_EPOCH + Duration::from_secs(secs));
        assert_eq!(at(0), "1970-01");
        assert_eq!(at(951_782_400), "2000-02"); // 2000-02-29
        assert_eq!(at(1_798_761_599), "2026-12"); // 2026-12-31 23:59:59
        assert_eq!(at(1_798_761_600), "2027-01");
    }

    #[test]
    fn settings_and_paths() {
        let dir = std::env::temp_dir().join(format!("mnemo-video-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(VideoSettings::load(&dir).automatic);
        let mut s = VideoSettings {
            model: "gemini-omni-1.2-flash".into(),
            automatic: false,
            ..VideoSettings::default()
        };
        assert!(!s.is_approved("gemini-omni-1.2-flash", 0.07));
        s.approve("gemini-omni-1.2-flash", 0.07);
        assert!(s.is_approved("gemini-omni-1.2-flash", 0.07));
        assert!(
            s.is_approved("gemini-omni-1.2-flash", 0.05),
            "cheaper is fine"
        );
        assert!(
            !s.is_approved("gemini-omni-1.2-flash", 0.10),
            "dearer asks again"
        );
        s.add_spend("2026-12", 1.68);
        s.add_spend("2026-12", 0.56);
        assert!((s.spent_in("2026-12") - 2.24).abs() < 1e-9);
        assert_eq!(s.spent_in("2026-11"), 0.0);
        assert!(s.fits_cap("2026-12", 100.0), "no limit by default");
        s.monthly_cap = Some(5.0);
        assert!(
            s.fits_cap("2026-12", 2.76),
            "2.24 + 2.76 = 5.00 is at the limit"
        );
        assert!(!s.fits_cap("2026-12", 2.77));
        assert!(s.fits_cap("2027-01", 5.0), "a new month starts again");
        s.save(&dir).unwrap();
        assert_eq!(VideoSettings::load(&dir), s);
        // Settings saved before prices were tracked still load.
        std::fs::write(
            VideoSettings::path(&dir),
            r#"{"model":"veo-3.1-fast-generate-preview","automatic":true}"#,
        )
        .unwrap();
        assert!(VideoSettings::load(&dir).approved.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
        let mut b = parse_block(r#"{"subject":"Physics","scenes":[{"visual":"x"}]}"#).unwrap();
        let id = b.id();
        assert_eq!(id.len(), 8);
        assert_eq!(
            clip_path(Path::new("/v"), "chat 1/../x", &b, 2),
            Path::new(&format!("/v/chat_1____x/{id}-scene3.mp4"))
        );
        assert_eq!(
            video_path(Path::new("/v"), "c", &b),
            Path::new(&format!("/v/c/{id}.mp4"))
        );
        b.scenes[0].narration = "changed".into();
        assert_ne!(b.id(), id, "a changed storyboard gets new files");
        let narrated = b.id();
        // Ids of narrated storyboards are what they were before narration was optional,
        // so clips already on disk are still found.
        assert_eq!(narrated, "7cfb324c");
        b.narrated = false;
        assert_ne!(b.id(), narrated, "the silent version has its own files");
        assert!(VideoSettings::default().narration);
    }
}
