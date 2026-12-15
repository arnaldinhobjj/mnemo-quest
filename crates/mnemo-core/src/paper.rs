//! Research papers: what a research agent writes about a subject before it is taught.
//!
//! With **Research first** on, a lesson starts in three steps. A research agent searches
//! the web and writes a short paper in the shape of a scientific review, every claim tied
//! to a numbered source. A second, separate reviewer marks it against a rubric (accuracy,
//! sources, clarity) and sends it back with notes until it passes, at most
//! [`MAX_REVISIONS`] times. Only a paper that passed is handed to the tutor, which then
//! teaches from it.
//!
//! This module holds the parts that need no AI: reading the researcher's and the
//! reviewer's replies, checking the citations against what the search really returned,
//! deciding whether a review passes, storing papers, and wording the paper for the tutor.
//! The requests themselves are in `mnemo-app`'s `research.rs`.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// How many times a paper may go back to the researcher before the app gives up.
pub const MAX_REVISIONS: u32 = 2;
/// The lowest mark (out of [`TOP_MARK`]) every rubric line needs for a pass.
pub const PASS_MARK: u8 = 4;
pub const TOP_MARK: u8 = 5;
/// A paper needs at least this many sources the search returned.
pub const MIN_SOURCES: usize = 3;
/// The file every paper is kept in, beside the learner's other folders.
pub const FILE: &str = "papers.json";
/// How the tutor's context names the paper (the system prompt and the mock quote it).
pub const CONTEXT_HEADING: &str = "Research paper for this chat";

/// One reference of a paper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    /// Its number in the text: `[1]`.
    pub n: u32,
    pub title: String,
    pub url: String,
}

/// A paper as the researcher wrote it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Paper {
    pub title: String,
    /// The text in Markdown, without its `sources` block.
    pub body: String,
    pub sources: Vec<Source>,
}

/// Takes the last fenced block with the language `lang` out of `reply`: the text without
/// it, and what the block held.
fn take_block(reply: &str, lang: &str) -> Option<(String, String)> {
    let open = format!("```{lang}");
    let start = reply.rfind(&open)?;
    let inner_start = start + reply[start..].find('\n')? + 1;
    let close = reply[inner_start..].find("```")?;
    let inner = reply[inner_start..inner_start + close].trim().to_string();
    let after = &reply[inner_start + close + 3..];
    let rest = format!("{}{}", &reply[..start], after).trim().to_string();
    Some((rest, inner))
}

impl Paper {
    /// Reads the researcher's reply: Markdown that opens with a `# Title`, and ends with a
    /// fenced `sources` block of JSON (`[{"n": 1, "title": "…", "url": "…"}]`).
    pub fn parse(reply: &str) -> Result<Paper, String> {
        let (body, block) = take_block(reply, "sources")
            .ok_or_else(|| "The paper has no list of sources.".to_string())?;
        let mut sources: Vec<Source> = serde_json::from_str(&block)
            .map_err(|_| "The paper's list of sources could not be read.".to_string())?;
        for s in &mut sources {
            s.title = s.title.trim().to_string();
            s.url = s.url.trim().to_string();
        }
        sources.retain(|s| !s.url.is_empty());
        sources.sort_by_key(|s| s.n);
        sources.dedup_by_key(|s| s.n);
        let title = body
            .lines()
            .find_map(|l| l.trim().strip_prefix("# "))
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .ok_or_else(|| "The paper has no title.".to_string())?;
        if body.split_whitespace().count() < 80 {
            return Err("The paper is too short to teach from.".into());
        }
        Ok(Paper {
            title,
            body,
            sources,
        })
    }

    /// The source numbers cited in the text (`[2]`, `[1, 3]`, `[1][4]`), in order.
    pub fn cited(&self) -> BTreeSet<u32> {
        let mut out = BTreeSet::new();
        let mut rest = self.body.as_str();
        while let Some(open) = rest.find('[') {
            rest = &rest[open + 1..];
            let Some(close) = rest.find(']') else { break };
            let inside = &rest[..close];
            // A Markdown link's text is not a citation.
            let link = rest[close + 1..].starts_with('(');
            let numbers: Vec<Option<u32>> = inside
                .split([',', ';'])
                .map(|p| p.trim().parse::<u32>().ok())
                .collect();
            if !link && !inside.is_empty() && numbers.iter().all(Option::is_some) {
                out.extend(numbers.into_iter().flatten());
                rest = &rest[close + 1..];
            }
        }
        out
    }

    /// The whole paper as Markdown, references included.
    pub fn markdown(&self) -> String {
        let mut out = self.body.trim_end().to_string();
        out.push_str("\n\n## References\n");
        for s in &self.sources {
            out.push_str(&format!("\n{}. [{}]({})", s.n, s.title, s.url));
        }
        out.push('\n');
        out
    }

    /// Checks the citations against `seen`, the pages the web search really returned
    /// while this paper was researched.
    pub fn check(&self, seen: &[String]) -> Citations {
        let seen: BTreeSet<String> = seen.iter().map(|u| same_page(u)).collect();
        let cited = self.cited();
        let listed: BTreeSet<u32> = self.sources.iter().map(|s| s.n).collect();
        Citations {
            missing: cited.difference(&listed).copied().collect(),
            unseen: self
                .sources
                .iter()
                .filter(|s| !seen.contains(&same_page(&s.url)))
                .map(|s| s.n)
                .collect(),
            unused: listed.difference(&cited).copied().collect(),
            found: self
                .sources
                .iter()
                .filter(|s| seen.contains(&same_page(&s.url)) && cited.contains(&s.n))
                .count(),
            paragraphs_without: self.uncited_paragraphs(),
        }
    }

    /// How many paragraphs of findings make a claim with no citation. Headings, lists of
    /// ideas for the tutor and the abstract are left out: they repeat what is cited below.
    fn uncited_paragraphs(&self) -> usize {
        let mut section = String::new();
        let mut count = 0;
        for block in self.body.split("\n\n") {
            let block = block.trim();
            if let Some(h) = block.strip_prefix('#') {
                section = h.trim_start_matches('#').trim().to_lowercase();
                continue;
            }
            let skip = section.is_empty()
                || ["abstract", "summary", "teach", "question", "uncertain"]
                    .iter()
                    .any(|s| section.contains(s));
            if skip || block.split_whitespace().count() < 25 {
                continue;
            }
            let one = Paper {
                body: block.to_string(),
                ..Paper::default()
            };
            if one.cited().is_empty() {
                count += 1;
            }
        }
        count
    }
}

/// A page's address without what does not change the page: the scheme, `www.`, a
/// fragment and a trailing slash. Case is ignored.
fn same_page(url: &str) -> String {
    let u = url.trim().to_lowercase();
    let u = u
        .strip_prefix("https://")
        .or_else(|| u.strip_prefix("http://"))
        .unwrap_or(&u);
    let u = u.strip_prefix("www.").unwrap_or(u);
    let u = u.split('#').next().unwrap_or(u);
    u.trim_end_matches('/').to_string()
}

/// What the app found when it compared a paper's citations with the search results. The
/// reviewer is told, and a paper with a made-up source can never pass.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Citations {
    /// Numbers cited in the text with no entry in the list of sources.
    pub missing: Vec<u32>,
    /// Sources whose page the search never returned: they may be invented.
    pub unseen: Vec<u32>,
    /// Sources listed but never cited.
    pub unused: Vec<u32>,
    /// Sources that are both cited and were returned by the search.
    pub found: usize,
    /// Paragraphs of findings with no citation at all.
    pub paragraphs_without: usize,
}

impl Citations {
    /// Nothing that would stop a pass.
    pub fn sound(&self) -> bool {
        self.problems().is_empty()
    }

    /// What is wrong, one line each, in words the reviewer, the researcher and the
    /// learner can all read.
    pub fn problems(&self) -> Vec<String> {
        let list = |ns: &[u32]| {
            ns.iter()
                .map(|n| format!("[{n}]"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut out = Vec::new();
        if !self.unseen.is_empty() {
            out.push(format!(
                "The web search never returned the page given for {}. Use only pages the \
search returned, with their exact addresses.",
                list(&self.unseen)
            ));
        }
        if !self.missing.is_empty() {
            out.push(format!(
                "The text cites {}, which the list of sources does not have.",
                list(&self.missing)
            ));
        }
        if self.found < MIN_SOURCES {
            out.push(format!(
                "Only {} cited source{} came from the search; a paper needs at least \
{MIN_SOURCES}.",
                self.found,
                if self.found == 1 { "" } else { "s" }
            ));
        }
        if self.paragraphs_without > 0 {
            out.push(format!(
                "{} paragraph{} of findings cite{} no source.",
                self.paragraphs_without,
                if self.paragraphs_without == 1 {
                    ""
                } else {
                    "s"
                },
                if self.paragraphs_without == 1 {
                    "s"
                } else {
                    ""
                },
            ));
        }
        out
    }
}

/// The reviewer's decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Pass,
    #[default]
    Revise,
}

/// One thing the reviewer wants changed.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Issue {
    /// Where in the paper (a section, or a quoted phrase).
    #[serde(default)]
    pub place: String,
    pub problem: String,
    /// What to do about it.
    #[serde(default)]
    pub fix: String,
}

/// A review against the rubric. Each line is marked 1 to [`TOP_MARK`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Review {
    /// Are the claims right, and do the sources say what the paper says they do?
    pub accuracy: u8,
    /// Are the sources reliable, enough, and is every claim tied to one?
    pub sources: u8,
    /// Could a tutor teach from it: structure, plain words, terms defined?
    pub clarity: u8,
    pub verdict: Verdict,
    #[serde(default)]
    pub issues: Vec<Issue>,
    /// One or two sentences on the paper as a whole.
    #[serde(default)]
    pub summary: String,
}

impl Review {
    /// Reads the reviewer's reply: a fenced `review` block of JSON.
    pub fn parse(reply: &str) -> Result<Review, String> {
        let (_, block) = take_block(reply, "review")
            .ok_or_else(|| "The reviewer's answer had no review in it.".to_string())?;
        let mut r: Review = serde_json::from_str(&block)
            .map_err(|_| "The reviewer's review could not be read.".to_string())?;
        for mark in [r.accuracy, r.sources, r.clarity] {
            if !(1..=TOP_MARK).contains(&mark) {
                return Err("The reviewer's marks were not between 1 and 5.".into());
            }
        }
        r.issues.retain(|i| !i.problem.trim().is_empty());
        r.issues.truncate(8);
        r.summary = r.summary.trim().to_string();
        Ok(r)
    }

    /// The lowest of the three marks.
    pub fn lowest(&self) -> u8 {
        self.accuracy.min(self.sources).min(self.clarity)
    }

    /// Whether the paper may go to the tutor: the reviewer said pass, every line of the
    /// rubric reached [`PASS_MARK`], and the app's own check of the citations is clean.
    /// The reviewer alone cannot pass a paper whose sources the search never returned.
    pub fn passes(&self, citations: &Citations) -> bool {
        self.verdict == Verdict::Pass && self.lowest() >= PASS_MARK && citations.sound()
    }

    /// What the researcher is asked to fix: the reviewer's issues and the citation
    /// problems the app found.
    pub fn notes(&self, citations: &Citations) -> String {
        let mut out = format!(
            "Marks out of {TOP_MARK}: accuracy {}, sources {}, clarity {}.",
            self.accuracy, self.sources, self.clarity
        );
        if !self.summary.is_empty() {
            out.push_str(&format!("\n{}", self.summary));
        }
        for (i, issue) in self.issues.iter().enumerate() {
            out.push_str(&format!("\n{}. ", i + 1));
            if !issue.place.trim().is_empty() {
                out.push_str(&format!("{}: ", issue.place.trim()));
            }
            out.push_str(issue.problem.trim());
            if !issue.fix.trim().is_empty() {
                out.push_str(&format!(" Fix: {}", issue.fix.trim()));
            }
        }
        for p in citations.problems() {
            out.push_str(&format!("\n- {p}"));
        }
        out
    }
}

/// A paper with its last review, as kept on disk.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Stored {
    pub id: String,
    /// What the learner asked.
    pub question: String,
    pub paper: Paper,
    pub review: Review,
    pub citations: Citations,
    /// How many times it went back to the researcher.
    pub revisions: u32,
    /// Whether it passed; only then is it given to the tutor.
    pub passed: bool,
    /// When it was finished (seconds since 1970).
    pub at: u64,
    /// The chat it was written for, once that chat is saved.
    #[serde(default)]
    pub chat: Option<String>,
}

impl Stored {
    /// What the tutor is told: the paper, and how to use it.
    pub fn context(&self) -> String {
        if !self.passed {
            return String::new();
        }
        format!(
            "{CONTEXT_HEADING} (written by a research agent from a web search and passed by \
a separate reviewer: accuracy {}/{TOP_MARK}, sources {}/{TOP_MARK}, clarity \
{}/{TOP_MARK}). Teach this subject from it.\n<paper>\n{}</paper>",
            self.review.accuracy,
            self.review.sources,
            self.review.clarity,
            self.paper.markdown()
        )
    }

    /// One line for the card: "Passed review · 5 sources · 1 revision".
    pub fn line(&self) -> String {
        let n = self.paper.sources.len();
        let mut out = format!(
            "{} · {n} source{}",
            if self.passed {
                "Passed review"
            } else {
                "Did not pass review"
            },
            if n == 1 { "" } else { "s" }
        );
        match self.revisions {
            0 => {}
            1 => out.push_str(" · 1 revision"),
            r => out.push_str(&format!(" · {r} revisions")),
        }
        out
    }
}

/// Every paper the learner has, newest last.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Papers {
    #[serde(default)]
    pub papers: Vec<Stored>,
}

impl Papers {
    pub fn load(dir: &Path) -> Papers {
        crate::store::load_json(&dir.join(FILE))
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        std::fs::write(dir.join(FILE), json)
    }

    /// Adds a finished paper and writes it beside the file as Markdown, so it can be read
    /// and shared outside the app. Returns the Markdown file.
    pub fn add(&mut self, dir: &Path, mut stored: Stored) -> io::Result<PathBuf> {
        let mut id = slug(&stored.paper.title);
        let taken = |id: &str, all: &[Stored]| all.iter().any(|p| p.id == id);
        let mut n = 2;
        while taken(&id, &self.papers) {
            id = format!("{}-{n}", slug(&stored.paper.title));
            n += 1;
        }
        stored.id = id.clone();
        let file = dir.join(format!("{id}.md"));
        std::fs::create_dir_all(dir)?;
        std::fs::write(&file, stored.paper.markdown())?;
        self.papers.push(stored);
        self.save(dir)?;
        Ok(file)
    }

    pub fn get(&self, id: &str) -> Option<&Stored> {
        self.papers.iter().find(|p| p.id == id)
    }

    /// The paper written for a chat, newest first if a chat has more than one.
    pub fn for_chat(&self, chat: &str) -> Option<&Stored> {
        self.papers
            .iter()
            .rev()
            .find(|p| p.chat.as_deref() == Some(chat))
    }

    /// Ties a paper to the chat it was written for.
    pub fn set_chat(&mut self, id: &str, chat: &str) {
        if let Some(p) = self.papers.iter_mut().find(|p| p.id == id) {
            p.chat = Some(chat.to_string());
        }
    }
}

/// A file name from a title: lower case, words joined by "-", at most 60 characters.
fn slug(title: &str) -> String {
    let mut out = String::new();
    for c in title.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out: String = out.trim_matches('-').chars().take(60).collect();
    if out.is_empty() {
        "paper".into()
    } else {
        out.trim_matches('-').to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FINDING: &str = "Each cylinder's valves open once in every four-stroke cycle, and a \
cycle takes two full turns of the crankshaft, so the camshaft that opens them must turn \
once for every two turns of the crank, which is why it is geared at exactly half speed";

    fn reply() -> String {
        format!(
            "# Why the camshaft turns at half speed\n\n## Abstract\n\nA short review of \
valve timing in four-stroke engines and why the camshaft runs at half crankshaft speed in \
every such engine built.\n\n## Findings\n\n{FINDING} [1][2].\n\n{FINDING} [1, 3].\n\n## \
Key ideas for teaching\n\n1. The cycle takes two crank turns.\n\n```sources\n[{{\"n\": 1, \
\"title\": \"Four-stroke engine\", \"url\": \"https://example.org/four-stroke\"}}, \
{{\"n\": 2, \"title\": \"Camshaft\", \"url\": \"https://www.example.org/camshaft/\"}}, \
{{\"n\": 3, \"title\": \"Timing\", \"url\": \"https://example.org/timing\"}}]\n```"
        )
    }

    fn seen() -> Vec<String> {
        vec![
            "https://example.org/four-stroke".into(),
            "http://example.org/camshaft".into(),
            "https://example.org/timing#history".into(),
        ]
    }

    fn pass() -> Review {
        Review {
            accuracy: 5,
            sources: 4,
            clarity: 4,
            verdict: Verdict::Pass,
            ..Review::default()
        }
    }

    #[test]
    fn reads_a_paper_and_its_sources() {
        let p = Paper::parse(&reply()).unwrap();
        assert_eq!(p.title, "Why the camshaft turns at half speed");
        assert_eq!(p.sources.len(), 3);
        assert!(!p.body.contains("```"), "the block is taken out");
        assert_eq!(p.cited().into_iter().collect::<Vec<_>>(), [1, 2, 3]);
        assert!(p
            .markdown()
            .ends_with("3. [Timing](https://example.org/timing)\n"));
        assert!(Paper::parse("# Title\n\nNo sources here.").is_err());
        assert!(Paper::parse("# T\n\nshort\n\n```sources\n[]\n```").is_err());
    }

    #[test]
    fn links_and_words_in_brackets_are_not_citations() {
        let p = Paper {
            body: "See [this page](https://x.org) and [sic] and [2] and [3; 4] and [x, 5].".into(),
            ..Paper::default()
        };
        assert_eq!(p.cited().into_iter().collect::<Vec<_>>(), [2, 3, 4]);
    }

    #[test]
    fn sources_the_search_never_returned_stop_a_pass() {
        let p = Paper::parse(&reply()).unwrap();
        let ok = p.check(&seen());
        assert!(ok.sound(), "{:?}", ok.problems());
        assert_eq!(ok.found, 3);
        assert!(pass().passes(&ok));

        let invented = p.check(&seen()[..2]);
        assert_eq!(invented.unseen, [3]);
        assert!(!invented.sound());
        assert!(
            !pass().passes(&invented),
            "the reviewer alone cannot pass it"
        );
        assert!(pass()
            .notes(&invented)
            .contains("never returned the page given for [3]"));
    }

    #[test]
    fn uncited_findings_and_missing_numbers_are_found() {
        let mut p = Paper::parse(&reply()).unwrap();
        p.body = p.body.replace(" [1, 3].", " [7].");
        p.body.push_str(&format!("\n\n## Background\n\n{FINDING}."));
        let c = p.check(&seen());
        assert_eq!(c.missing, [7]);
        assert_eq!(c.unused, [3]);
        assert_eq!(c.paragraphs_without, 1);
        assert_eq!(c.problems().len(), 3, "{:?}", c.problems());
    }

    #[test]
    fn a_review_passes_only_with_every_mark_and_the_verdict() {
        let r = Review::parse(
            "Here it is.\n```review\n{\"accuracy\": 4, \"sources\": 3, \"clarity\": 5, \
\"verdict\": \"pass\", \"issues\": [{\"place\": \"Findings\", \"problem\": \"One source \
is a forum post.\", \"fix\": \"Use a textbook.\"}, {\"problem\": \" \"}], \"summary\": \
\"Close.\"}\n```",
        )
        .unwrap();
        assert_eq!(r.issues.len(), 1);
        let clean = Paper::parse(&reply()).unwrap().check(&seen());
        assert!(!r.passes(&clean), "sources below the pass mark");
        assert!(r
            .notes(&clean)
            .contains("1. Findings: One source is a forum post. Fix: Use a textbook."));
        let revise = Review {
            verdict: Verdict::Revise,
            ..pass()
        };
        assert!(!revise.passes(&clean));
        assert!(Review::parse(
            "```review\n{\"accuracy\": 9, \"sources\": 3, \"clarity\": 5, \
\"verdict\": \"pass\"}\n```"
        )
        .is_err());
        assert!(Review::parse("Looks good to me.").is_err());
    }

    #[test]
    fn papers_are_kept_and_found_by_chat() {
        let dir = std::env::temp_dir().join(format!("mnemo-papers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let paper = Paper::parse(&reply()).unwrap();
        let citations = paper.check(&seen());
        let stored = Stored {
            question: "Why half speed?".into(),
            paper,
            review: pass(),
            citations,
            passed: true,
            revisions: 1,
            at: 10,
            ..Stored::default()
        };
        let mut papers = Papers::default();
        let file = papers.add(&dir, stored.clone()).unwrap();
        assert!(file.ends_with("why-the-camshaft-turns-at-half-speed.md"));
        papers.add(&dir, stored).unwrap();
        assert_eq!(
            papers.papers[1].id,
            "why-the-camshaft-turns-at-half-speed-2"
        );
        papers.set_chat("why-the-camshaft-turns-at-half-speed-2", "chat-1");
        papers.save(&dir).unwrap();

        let loaded = Papers::load(&dir);
        let p = loaded.for_chat("chat-1").unwrap();
        assert_eq!(p.line(), "Passed review · 3 sources · 1 revision");
        assert!(p.context().starts_with(CONTEXT_HEADING));
        assert!(p.context().contains("## References"));
        assert!(loaded.for_chat("chat-2").is_none());
        let failed = Stored {
            passed: false,
            ..p.clone()
        };
        assert_eq!(
            failed.context(),
            "",
            "a paper that did not pass never reaches the tutor"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
