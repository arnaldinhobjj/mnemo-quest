//! Activity log (PLAN.md §5.7): a running record of what Mnemo is doing — model calls,
//! tool calls, file writes, 3D builds, Brain updates — shown in the Activity panel so the
//! user can see each step, how long it took and whether it failed.

use std::time::{Duration, Instant};

/// Oldest entries are dropped past this many, so a long session stays cheap.
const MAX_ENTRIES: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityKind {
    /// The model is reasoning or writing a reply.
    Thinking,
    /// A tool or MCP call (Blender, web search, video render…).
    Tool,
    /// A file was created, opened or changed in the project.
    File,
    /// A 3D model was generated or loaded.
    Model,
    /// The Brain (knowledge graph) was updated.
    Brain,
    /// Voice: wake word, transcription, speech.
    Voice,
}

impl ActivityKind {
    /// Every kind, in the order the Activity panel lists them.
    pub const ALL: [ActivityKind; 6] = [
        ActivityKind::File,
        ActivityKind::Model,
        ActivityKind::Thinking,
        ActivityKind::Tool,
        ActivityKind::Brain,
        ActivityKind::Voice,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ActivityKind::Thinking => "Thinking",
            ActivityKind::Tool => "Tool",
            ActivityKind::File => "File",
            ActivityKind::Model => "3D",
            ActivityKind::Brain => "Brain",
            ActivityKind::Voice => "Voice",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Running,
    Done,
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct Activity {
    pub id: u64,
    pub kind: ActivityKind,
    pub title: String,
    /// Step-by-step detail lines, shown when the entry is expanded.
    pub details: Vec<String>,
    pub status: Status,
    pub started: Instant,
    pub finished: Option<Instant>,
}

impl Activity {
    /// Time taken so far (running) or in total (finished).
    pub fn elapsed(&self, now: Instant) -> Duration {
        self.finished
            .unwrap_or(now)
            .saturating_duration_since(self.started)
    }
}

#[derive(Debug, Default)]
pub struct ActivityLog {
    entries: Vec<Activity>,
    next_id: u64,
}

impl ActivityLog {
    pub fn start(&mut self, kind: ActivityKind, title: impl Into<String>) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.entries.push(Activity {
            id,
            kind,
            title: title.into(),
            details: Vec::new(),
            status: Status::Running,
            started: Instant::now(),
            finished: None,
        });
        if self.entries.len() > MAX_ENTRIES {
            let excess = self.entries.len() - MAX_ENTRIES;
            self.entries.drain(..excess);
        }
        id
    }

    /// Records something that happened instantly, already finished.
    pub fn record(
        &mut self,
        kind: ActivityKind,
        title: impl Into<String>,
        details: Vec<String>,
    ) -> u64 {
        let id = self.start(kind, title);
        if let Some(a) = self.get_mut(id) {
            a.details = details;
        }
        self.finish(id);
        id
    }

    pub fn note(&mut self, id: u64, line: impl Into<String>) {
        if let Some(a) = self.get_mut(id) {
            a.details.push(line.into());
        }
    }

    pub fn finish(&mut self, id: u64) {
        self.end(id, Status::Done);
    }

    pub fn fail(&mut self, id: u64, error: impl Into<String>) {
        self.end(id, Status::Failed(error.into()));
    }

    fn end(&mut self, id: u64, status: Status) {
        if let Some(a) = self.get_mut(id) {
            if a.status == Status::Running {
                a.status = status;
                a.finished = Some(Instant::now());
            }
        }
    }

    fn get_mut(&mut self, id: u64) -> Option<&mut Activity> {
        self.entries.iter_mut().rev().find(|a| a.id == id)
    }

    pub fn get(&self, id: u64) -> Option<&Activity> {
        self.entries.iter().rev().find(|a| a.id == id)
    }

    /// Newest first, as the panel shows them.
    pub fn newest_first(&self) -> impl Iterator<Item = &Activity> {
        self.entries.iter().rev()
    }

    pub fn running(&self) -> usize {
        self.entries
            .iter()
            .filter(|a| a.status == Status::Running)
            .count()
    }

    pub fn failed(&self) -> usize {
        self.entries
            .iter()
            .filter(|a| matches!(a.status, Status::Failed(_)))
            .count()
    }

    /// How many steps of each kind, in [`ActivityKind::ALL`] order.
    pub fn count_by_kind(&self) -> [(ActivityKind, usize); 6] {
        ActivityKind::ALL.map(|k| (k, self.entries.iter().filter(|a| a.kind == k).count()))
    }

    /// The most recent step.
    pub fn latest(&self) -> Option<&Activity> {
        self.entries.last()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// "0.4 s", "12 s", "3 min 5 s".
pub fn format_elapsed(d: Duration) -> String {
    let s = d.as_secs_f32();
    if s < 10.0 {
        format!("{s:.1} s")
    } else if s < 60.0 {
        format!("{s:.0} s")
    } else {
        format!("{} min {} s", d.as_secs() / 60, d.as_secs() % 60)
    }
}

/// "just now", "12 seconds ago", "6 minutes ago", "2 hours ago".
pub fn format_ago(d: Duration) -> String {
    let s = d.as_secs();
    let plural = |n: u64, unit: &str| {
        if n == 1 {
            format!("1 {unit} ago")
        } else {
            format!("{n} {unit}s ago")
        }
    };
    match s {
        0..=4 => "just now".into(),
        5..=59 => plural(s, "second"),
        60..=3599 => plural(s / 60, "minute"),
        _ => plural(s / 3600, "hour"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifecycle() {
        let mut log = ActivityLog::default();
        let a = log.start(ActivityKind::Tool, "Blender: build piston");
        log.note(a, "created 3 objects");
        assert_eq!(log.running(), 1);
        log.finish(a);
        // A finished entry cannot be failed afterwards.
        log.fail(a, "late error");
        let entry = log.get(a).unwrap();
        assert_eq!(entry.status, Status::Done);
        assert_eq!(entry.details, ["created 3 objects"]);
        let b = log.record(ActivityKind::File, "Saved notes.md", vec![]);
        assert_eq!(log.newest_first().next().unwrap().id, b);
        assert_eq!(log.running(), 0);
    }

    #[test]
    fn caps_entries() {
        let mut log = ActivityLog::default();
        for i in 0..(MAX_ENTRIES + 20) {
            log.record(ActivityKind::Thinking, format!("step {i}"), vec![]);
        }
        assert_eq!(log.len(), MAX_ENTRIES);
        assert_eq!(log.newest_first().last().unwrap().title, "step 20");
    }

    #[test]
    fn elapsed_format() {
        assert_eq!(format_elapsed(Duration::from_millis(400)), "0.4 s");
        assert_eq!(format_elapsed(Duration::from_secs(185)), "3 min 5 s");
        assert_eq!(format_ago(Duration::from_secs(2)), "just now");
        assert_eq!(format_ago(Duration::from_secs(61)), "1 minute ago");
        assert_eq!(format_ago(Duration::from_secs(400)), "6 minutes ago");
        assert_eq!(format_ago(Duration::from_secs(7300)), "2 hours ago");
    }

    #[test]
    fn counts_by_kind_and_status() {
        let mut log = ActivityLog::default();
        log.record(ActivityKind::File, "a", vec![]);
        log.record(ActivityKind::File, "b", vec![]);
        let m = log.start(ActivityKind::Model, "c");
        log.fail(m, "bad file");
        let counts = log.count_by_kind();
        assert_eq!(counts[0], (ActivityKind::File, 2));
        assert_eq!(counts[1], (ActivityKind::Model, 1));
        assert_eq!(counts.iter().map(|c| c.1).sum::<usize>(), 3);
        assert_eq!(log.failed(), 1);
        assert_eq!(log.latest().unwrap().title, "c");
    }
}
