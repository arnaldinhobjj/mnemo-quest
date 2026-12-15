//! A reply as it can be read aloud: whole sentences, one at a time, as soon as each is
//! complete, so speaking can start long before Claude has finished writing.
//!
//! The reply is Markdown with fenced blocks the app reads (the teaching notes, quick
//! checks, memory cards, code). Those are never spoken, and the Markdown marks around the
//! words (`**`, links, list bullets, headings) are taken off.

/// Splits streamed reply text into sentences to speak.
#[derive(Debug, Default)]
pub struct Sentences {
    /// The line still being written (no newline yet), not yet taken.
    line: String,
    /// The start of `line` was already taken, so it is the middle of a line, not the
    /// start of one (no heading or bullet to look for).
    mid_line: bool,
    /// Inside a fenced block (```), whose lines are skipped.
    fenced: bool,
    /// Cleaned words of a sentence not finished yet.
    prose: String,
    /// Finished sentences, not yet handed out.
    ready: Vec<String>,
}

/// Past this many characters without a sentence end, a long run is spoken from its last
/// comma, so one sentence never holds the voice back for long.
const LONGEST: usize = 220;

impl Sentences {
    pub fn new() -> Sentences {
        Sentences::default()
    }

    /// Takes the next piece of the reply and returns the sentences it completed.
    pub fn push(&mut self, text: &str) -> Vec<String> {
        self.line.push_str(text);
        while let Some(end) = self.line.find('\n') {
            let line: String = self.line[..end].to_string();
            self.line.drain(..=end);
            let mid = std::mem::take(&mut self.mid_line);
            self.take_line(&line, mid);
        }
        // Whole sentences already in the line being written can go now, unless the line
        // may be the start of a block that is not spoken.
        if !self.fenced {
            let prefix = if self.mid_line {
                Some(0)
            } else {
                line_prefix(&self.line)
            };
            if let Some(prefix) = prefix {
                if let Some(cut) = last_sentence_end(&self.line[prefix..]) {
                    let cut = prefix + cut;
                    let done: String = self.line[..cut].to_string();
                    self.line.drain(..cut);
                    let mid = std::mem::replace(&mut self.mid_line, true);
                    let cleaned = clean_line(&done, mid);
                    self.add(&cleaned.text, cleaned.own_sentence);
                    self.end_sentence();
                }
            }
        }
        std::mem::take(&mut self.ready)
    }

    /// The reply is complete: whatever is left, as the last sentences.
    pub fn finish(&mut self) -> Vec<String> {
        if !self.line.is_empty() {
            let line = std::mem::take(&mut self.line);
            let mid = std::mem::take(&mut self.mid_line);
            self.take_line(&line, mid);
        }
        self.fenced = false;
        self.end_sentence();
        std::mem::take(&mut self.ready)
    }

    fn take_line(&mut self, line: &str, mid: bool) {
        let t = line.trim();
        if !mid && (t.starts_with("```") || t.starts_with("~~~")) {
            self.fenced = !self.fenced;
            self.end_sentence();
            return;
        }
        if self.fenced {
            return;
        }
        if t.is_empty() {
            // A paragraph ends.
            self.end_sentence();
            return;
        }
        if !mid && (t.starts_with('|') || is_rule(t) || t.starts_with('<')) {
            return;
        }
        let cleaned = clean_line(line, mid);
        self.add(&cleaned.text, cleaned.own_sentence);
    }

    fn add(&mut self, words: &str, own_sentence: bool) {
        if own_sentence {
            self.end_sentence();
        }
        if !words.is_empty() {
            if !self.prose.is_empty() && !self.prose.ends_with(' ') {
                self.prose.push(' ');
            }
            self.prose.push_str(words);
        }
        if own_sentence {
            self.end_sentence();
        } else {
            self.flush(false);
        }
    }

    /// What is gathered so far is whole (a heading, a list item, a paragraph's end), even
    /// without a full stop.
    fn end_sentence(&mut self) {
        self.flush(true);
    }

    /// Moves the finished sentences in `prose` to `ready`; with `all`, the rest too.
    fn flush(&mut self, all: bool) {
        loop {
            let cut = first_sentence_end(&self.prose)
                .or_else(|| (self.prose.chars().count() > LONGEST).then(|| long_cut(&self.prose)));
            let Some(cut) = cut else { break };
            let s: String = self.prose[..cut].trim().to_string();
            self.prose = self.prose[cut..].trim_start().to_string();
            if speakable(&s) {
                self.ready.push(s);
            }
        }
        if all {
            let mut s = std::mem::take(&mut self.prose).trim().to_string();
            if speakable(&s) {
                if !s.ends_with(['.', '!', '?', '…', ':', ';', '"', '”', ')']) {
                    s.push('.');
                }
                self.ready.push(s);
            }
        }
    }
}

/// How much of the start of a line being written is a Markdown mark (a bullet, a number,
/// a heading's hashes, a quote's `>`), or `None` while that can't be told yet or the line
/// starts a block that is never spoken (a fence, a table, a tag).
fn line_prefix(line: &str) -> Option<usize> {
    let lead = line.len() - line.trim_start().len();
    let t = &line[lead..];
    if t.is_empty() || t.starts_with(['`', '~', '|', '<']) {
        return None;
    }
    let mut at = 0;
    while let Some(rest) = t[at..].strip_prefix('>') {
        at = t.len() - rest.trim_start().len();
    }
    let rest = &t[at..];
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    let mark = if digits > 0 {
        let after = &rest[digits..];
        if after.is_empty() || after == "." || after == ")" {
            return None;
        }
        if after.starts_with(". ") || after.starts_with(") ") {
            digits + 2
        } else {
            0
        }
    } else if rest.starts_with('#') {
        let hashes = rest.chars().take_while(|c| *c == '#').count();
        match rest[hashes..].chars().next() {
            None => return None,
            Some(' ') => hashes + 1,
            _ => 0,
        }
    } else if rest.starts_with(['-', '*', '+']) {
        match rest[1..].chars().next() {
            None => return None,
            Some(' ') => 2,
            _ => 0,
        }
    } else {
        0
    };
    Some(lead + at + mark)
}

/// Worth saying: has a letter or digit in it.
fn speakable(s: &str) -> bool {
    s.chars().any(char::is_alphanumeric)
}

fn is_rule(t: &str) -> bool {
    let c: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    c.len() >= 3 && (c.chars().all(|c| c == '-') || c.chars().all(|c| c == '*'))
}

/// Words that end in a full stop without ending the sentence.
const ABBREVIATIONS: [&str; 12] = [
    "e.g", "i.e", "etc", "vs", "mr", "mrs", "ms", "dr", "st", "approx", "cf", "fig",
];

/// Where the first sentence in `s` ends (after its punctuation), if one does: `.`, `!`,
/// `?` or `…` followed by a space, not after an abbreviation, an initial or inside a
/// number.
fn first_sentence_end(s: &str) -> Option<usize> {
    sentence_ends(s).next()
}

fn last_sentence_end(s: &str) -> Option<usize> {
    sentence_ends(s).last()
}

fn sentence_ends(s: &str) -> impl Iterator<Item = usize> + '_ {
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut ends = Vec::new();
    let mut depth = 0i32;
    for (k, &(i, c)) in chars.iter().enumerate() {
        match c {
            // Inside a link's text or address nothing ends.
            '[' | '(' => depth += 1,
            ']' | ')' => depth = (depth - 1).max(0),
            _ => {}
        }
        if depth > 0 || !matches!(c, '.' | '!' | '?' | '…') {
            continue;
        }
        // Several marks together ("?!", "...") end once, after the last.
        if chars
            .get(k + 1)
            .is_some_and(|&(_, n)| matches!(n, '.' | '!' | '?' | '…'))
        {
            continue;
        }
        let run_start = (0..=k)
            .rev()
            .take_while(|&j| matches!(chars[j].1, '.' | '!' | '?' | '…'))
            .last()
            .unwrap_or(k);
        // Closing quotes and emphasis marks go with the sentence.
        let mut m = k + 1;
        while chars
            .get(m)
            .is_some_and(|&(_, n)| matches!(n, '"' | '\'' | '”' | '’' | '*' | '_' | ')'))
        {
            m += 1;
        }
        let Some(&(after, next)) = chars.get(m) else {
            continue;
        };
        if !next.is_whitespace() {
            continue;
        }
        if c == '.' && run_start == k {
            let word: String = s[..i]
                .chars()
                .rev()
                .take_while(|c| !c.is_whitespace() && *c != '(')
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            let w = word.trim_start_matches(['*', '_', '"', '“']).to_lowercase();
            let initial = w.chars().count() == 1 && w.chars().all(char::is_alphabetic);
            if initial || ABBREVIATIONS.contains(&w.as_str()) {
                continue;
            }
        }
        ends.push(after);
    }
    ends.into_iter()
}

/// Where to break a long run with no sentence end: after its last comma, semicolon or
/// dash, or else its last space.
fn long_cut(s: &str) -> usize {
    let head: String = s.chars().take(LONGEST).collect();
    head.rfind([',', ';', '—'])
        .map(|i| i + head[i..].chars().next().map_or(1, char::len_utf8))
        .or_else(|| head.rfind(' '))
        .filter(|&i| i > 0)
        .unwrap_or(head.len())
}

struct Cleaned {
    text: String,
    /// A heading or a list item: a sentence of its own.
    own_sentence: bool,
}

/// One line of Markdown as words: without the heading marks, bullets, quote marks,
/// emphasis, code ticks, images and link addresses. `mid` says the line's start was
/// already taken, so there is no bullet or heading to look for.
fn clean_line(line: &str, mid: bool) -> Cleaned {
    let mut t = line.trim();
    let mut own_sentence = false;
    if !mid {
        while let Some(rest) = t.strip_prefix('>') {
            t = rest.trim_start();
        }
        let hashes = t.chars().take_while(|c| *c == '#').count();
        if hashes > 0 && t[hashes..].starts_with(' ') {
            t = t[hashes..].trim_start();
            own_sentence = true;
        } else if let Some(rest) = t
            .strip_prefix("- ")
            .or_else(|| t.strip_prefix("* "))
            .or_else(|| t.strip_prefix("+ "))
        {
            t = rest.trim_start();
            own_sentence = true;
        } else {
            let digits = t.chars().take_while(char::is_ascii_digit).count();
            if digits > 0 && (t[digits..].starts_with(". ") || t[digits..].starts_with(") ")) {
                t = t[digits + 2..].trim_start();
                own_sentence = true;
            }
        }
        // A task box.
        for b in ["[ ] ", "[x] ", "[X] "] {
            if let Some(rest) = t.strip_prefix(b) {
                t = rest;
            }
        }
    }
    Cleaned {
        text: clean_inline(t),
        own_sentence,
    }
}

/// Inline Markdown as words.
fn clean_inline(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            // An image says nothing aloud.
            '!' if chars.get(i + 1) == Some(&'[') => {
                if let Some(end) = link_end(&chars, i + 1) {
                    i = end;
                    continue;
                }
                out.push(c);
            }
            '[' => {
                if let Some(close) = chars[i + 1..].iter().position(|&c| c == ']') {
                    let close = i + 1 + close;
                    if chars.get(close + 1) == Some(&'(') {
                        if let Some(end) = link_end(&chars, i) {
                            let label: String = chars[i + 1..close].iter().collect();
                            out.push_str(&clean_inline(&label));
                            i = end;
                            continue;
                        }
                    }
                }
                out.push(c);
            }
            '*' | '`' | '~' => {}
            // Emphasis underscores at a word's edge; inside words (snake_case) they stay.
            '_' => {
                let before = i.checked_sub(1).map(|j| chars[j]);
                let after = chars.get(i + 1).copied();
                let inside = before.is_some_and(char::is_alphanumeric)
                    && after.is_some_and(char::is_alphanumeric);
                if inside {
                    out.push(' ');
                }
            }
            '<' => {
                // An HTML tag such as <br>; a lone "<" (as in 3 < 4) stays.
                if let Some(end) = chars[i..].iter().position(|&c| c == '>') {
                    let tag: String = chars[i + 1..i + end].iter().collect();
                    if tag
                        .trim_start_matches('/')
                        .chars()
                        .next()
                        .is_some_and(char::is_alphabetic)
                        && !tag.contains(' ')
                    {
                        i += end + 1;
                        out.push(' ');
                        continue;
                    }
                }
                out.push(c);
            }
            _ => out.push(c),
        }
        i += 1;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// For a `[` at `open` followed by `](…)`, the index just past the `)`.
fn link_end(chars: &[char], open: usize) -> Option<usize> {
    let close = open + 1 + chars[open + 1..].iter().position(|&c| c == ']')?;
    if chars.get(close + 1) != Some(&'(') {
        return None;
    }
    let end = close + 2 + chars[close + 2..].iter().position(|&c| c == ')')?;
    Some(end + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feeds `text` a few characters at a time, as a stream does.
    fn spoken(text: &str, step: usize) -> Vec<String> {
        let mut s = Sentences::new();
        let chars: Vec<char> = text.chars().collect();
        let mut out = Vec::new();
        for piece in chars.chunks(step) {
            out.extend(s.push(&piece.iter().collect::<String>()));
        }
        out.extend(s.finish());
        out
    }

    #[test]
    fn sentences_come_out_as_soon_as_they_end() {
        let mut s = Sentences::new();
        assert!(s.push("The cam turns once").is_empty());
        assert_eq!(
            s.push(" for every two turns of the crank. So the"),
            vec!["The cam turns once for every two turns of the crank."]
        );
        assert_eq!(
            s.push(" valve opens once! Why"),
            vec!["So the valve opens once!"]
        );
        assert!(s.push("?").is_empty());
        assert_eq!(s.finish(), vec!["Why?"]);
        assert!(s.finish().is_empty());
    }

    #[test]
    fn the_same_sentences_whatever_the_chunks() {
        let reply = "## How it works\n\nThe **camshaft** pushes each valve open. It turns at \
                     *half* the crank's speed, e.g. 1500 rpm at 3000 rpm.\n\n\
                     - Intake opens first\n- Then exhaust\n\nSee [the diagram](https://x.y/z). \
                     Done.";
        let want = vec![
            "How it works.",
            "The camshaft pushes each valve open.",
            "It turns at half the crank's speed, e.g. 1500 rpm at 3000 rpm.",
            "Intake opens first.",
            "Then exhaust.",
            "See the diagram.",
            "Done.",
        ];
        for step in [1, 3, 7, 50, 1000] {
            assert_eq!(spoken(reply, step), want, "step {step}");
        }
    }

    #[test]
    fn blocks_the_app_reads_are_never_spoken() {
        let reply = "Try this one.\n\n```quiz\n{\"question\": \"Which opens first?\"}\n```\n\
                     And some code:\n```rust\nfn main() { println!(\"Hi. There.\"); }\n```\n\
                     | a | b |\n|---|---|\n\nThat's all.\n```teaching\n{\"concept\": \"Cams\"}\n```";
        for step in [1, 4, 1000] {
            assert_eq!(
                spoken(reply, step),
                vec!["Try this one.", "And some code:", "That's all."],
                "step {step}"
            );
        }
    }

    #[test]
    fn abbreviations_initials_and_numbers_do_not_end_a_sentence() {
        assert_eq!(
            spoken(
                "J. S. Bach wrote it, i.e. the fugue. Pi is 3.14 roughly. Next",
                5
            ),
            vec![
                "J. S. Bach wrote it, i.e. the fugue.",
                "Pi is 3.14 roughly.",
                "Next."
            ]
        );
    }

    #[test]
    fn a_long_run_is_cut_at_a_comma() {
        let long = format!(
            "{}, and then it goes on {}",
            "word ".repeat(40),
            "more ".repeat(20)
        );
        let out = spoken(&long, 10);
        assert!(out.len() >= 2, "{out:?}");
        assert!(out[0].ends_with(','));
        assert!(out.iter().all(|s| s.chars().count() <= LONGEST + 1));
    }

    #[test]
    fn markdown_marks_come_off() {
        assert_eq!(
            clean_inline(
                "**Bold** and `code` and ![pic](a.png) and [link](http://a.b) and snake_case <br>"
            ),
            "Bold and code and and link and snake case"
        );
        assert_eq!(clean_inline("3 < 4 and _so_ on"), "3 < 4 and so on");
        assert_eq!(
            spoken("> A quote. \n1. First\n2) Second", 3),
            vec!["A quote.", "First.", "Second."]
        );
        assert!(spoken("---\n***\n", 2).is_empty());
    }

    #[test]
    fn quotes_and_marks_stay_with_their_sentence() {
        assert_eq!(
            spoken("He said \"stop.\" Then *it worked.* Really?! Yes...", 4),
            vec!["He said \"stop.\"", "Then it worked.", "Really?!", "Yes..."]
        );
    }
}
