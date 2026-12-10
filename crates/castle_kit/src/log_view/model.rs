// Colima Desk's own: written for castle_kit (MIT); the buffer rules are those of `LogsFeature` (Swift).
//! The pure part of the log view: the bounded line buffer, search, ANSI colour runs and the text of one row. No GPUI here.

use std::collections::BTreeSet;
use std::ops::Range;

/// Lines kept; older ones drop off (the Swift app keeps 10,000; the Rust view is built for far more).
pub const DEFAULT_CAPACITY: usize = 200_000;
/// The log text size in points (View > Bigger / Smaller / Actual Log Text Size).
pub const DEFAULT_TEXT_SIZE: f32 = 12.0;
pub const MIN_TEXT_SIZE: f32 = 9.0;
pub const MAX_TEXT_SIZE: f32 = 24.0;

/// One line of a log, as the page hands it over.
#[derive(Clone, Debug, PartialEq)]
pub struct LogEntry {
    /// The time as it is shown ("12:04:31.250"); `None` when the stream has no times.
    pub time: Option<String>,
    /// The service of a project's combined logs ("web"); `None` for one container.
    pub source: Option<String>,
    /// The text as written, with its ANSI colour codes if any.
    pub text: String,
    /// The line came from the error stream (drawn in the red ink).
    pub stderr: bool,
}

impl LogEntry {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            time: None,
            source: None,
            text: text.into(),
            stderr: false,
        }
    }
    pub fn at(mut self, time: impl Into<String>) -> Self {
        self.time = Some(time.into());
        self
    }
    pub fn from_service(mut self, source: impl Into<String>) -> Self {
        self.source = Some(source.into());
        self
    }
    pub fn error(mut self) -> Self {
        self.stderr = true;
        self
    }
}

/// A stored line: the entry, its text without colour codes, and a number that never changes while lines drop off the front.
#[derive(Clone, Debug)]
pub struct Stored {
    pub id: u64,
    pub entry: LogEntry,
    /// `entry.text` with the ANSI codes taken out (what search looks in and what a copy writes).
    pub plain: String,
}

/// One search hit: the line's id and the byte range in its plain text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchRef {
    pub id: u64,
    pub start: usize,
    pub end: usize,
}

/// The bounded buffer of lines with the search over them.
#[derive(Debug)]
pub struct LogBuffer {
    lines: Vec<Stored>,
    next_id: u64,
    capacity: usize,
    /// Lines dropped from the front since the buffer began.
    pub dropped: usize,
    query: String,
    matches: Vec<MatchRef>,
    current: Option<usize>,
}

impl Default for LogBuffer {
    fn default() -> Self {
        Self::with_capacity(DEFAULT_CAPACITY)
    }
}

impl LogBuffer {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            lines: Vec::new(),
            next_id: 0,
            capacity: capacity.max(10),
            dropped: 0,
            query: String::new(),
            matches: Vec::new(),
            current: None,
        }
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
    pub fn capacity(&self) -> usize {
        self.capacity
    }
    pub fn lines(&self) -> &[Stored] {
        &self.lines
    }
    pub fn get(&self, index: usize) -> Option<&Stored> {
        self.lines.get(index)
    }
    /// The index of the line with this id, if it is still held.
    pub fn index_of(&self, id: u64) -> Option<usize> {
        let first = self.lines.first()?.id;
        let ix = id.checked_sub(first)? as usize;
        (ix < self.lines.len()).then_some(ix)
    }

    /// Appends lines; returns how many dropped off the front (older lines past the capacity go in a block of a tenth, so a stream
    /// does not move the whole buffer on every batch).
    pub fn push(&mut self, batch: impl IntoIterator<Item = LogEntry>) -> usize {
        for entry in batch {
            let plain = if entry.text.contains('\u{1b}') {
                ansi_strip(&entry.text)
            } else {
                entry.text.clone()
            };
            let id = self.next_id;
            self.next_id += 1;
            if !self.query.is_empty() {
                for r in find_ranges(&plain, &self.query) {
                    self.matches.push(MatchRef {
                        id,
                        start: r.start,
                        end: r.end,
                    });
                }
            }
            self.lines.push(Stored { id, entry, plain });
        }
        if self.lines.len() > self.capacity + self.capacity / 10 {
            self.trim()
        } else {
            0
        }
    }

    fn trim(&mut self) -> usize {
        let drop = self.lines.len().saturating_sub(self.capacity);
        if drop == 0 {
            return 0;
        }
        self.lines.drain(..drop);
        self.dropped += drop;
        let first = self.lines[0].id;
        let gone = self.matches.partition_point(|m| m.id < first);
        self.matches.drain(..gone);
        self.current = match self.current {
            _ if self.matches.is_empty() => None,
            Some(c) => Some(c.saturating_sub(gone).min(self.matches.len() - 1)),
            None => None,
        };
        drop
    }

    pub fn clear(&mut self) {
        self.lines.clear();
        self.matches.clear();
        self.current = None;
        self.dropped = 0;
    }

    // ---- search

    pub fn query(&self) -> &str {
        &self.query
    }

    /// Searches every line (case does not matter). The last match is the marked one, as in the Swift app (the newest line is the
    /// one a person looking at a log wants).
    pub fn set_query(&mut self, query: &str) {
        self.query = query.to_string();
        self.matches.clear();
        self.current = None;
        if query.is_empty() {
            return;
        }
        for l in &self.lines {
            for r in find_ranges(&l.plain, query) {
                self.matches.push(MatchRef {
                    id: l.id,
                    start: r.start,
                    end: r.end,
                });
            }
        }
        if !self.matches.is_empty() {
            self.current = Some(self.matches.len() - 1);
        }
    }

    pub fn matches(&self) -> &[MatchRef] {
        &self.matches
    }
    pub fn current_match(&self) -> Option<MatchRef> {
        self.current.and_then(|c| self.matches.get(c).copied())
    }
    pub fn current_index(&self) -> Option<usize> {
        self.current
    }
    /// The matches of one line, as byte ranges of its plain text.
    pub fn matches_in(&self, id: u64) -> &[MatchRef] {
        let lo = self.matches.partition_point(|m| m.id < id);
        let hi = self.matches.partition_point(|m| m.id <= id);
        &self.matches[lo..hi]
    }

    /// Moves the mark to the next match (wrapping round); returns the line id it reached.
    pub fn next_match(&mut self) -> Option<u64> {
        self.step(1)
    }
    pub fn previous_match(&mut self) -> Option<u64> {
        self.step(-1)
    }
    fn step(&mut self, by: isize) -> Option<u64> {
        let n = self.matches.len();
        if n == 0 {
            return None;
        }
        let at = match self.current {
            Some(c) => (c as isize + by).rem_euclid(n as isize) as usize,
            None => {
                if by > 0 {
                    0
                } else {
                    n - 1
                }
            }
        };
        self.current = Some(at);
        Some(self.matches[at].id)
    }

    /// "3 of 12", "No matches" or `None` when nothing is searched.
    pub fn summary(&self) -> Option<String> {
        if self.query.is_empty() {
            return None;
        }
        if self.matches.is_empty() {
            return Some("No matches".into());
        }
        Some(format!(
            "{} of {}",
            self.current.map_or(1, |c| c + 1),
            self.matches.len()
        ))
    }

    /// The text of lines: the ones whose ids are in `selection` when it is not empty and `selection_only`, else every line.
    pub fn export_text(
        &self,
        selection: &BTreeSet<u64>,
        selection_only: bool,
        timestamps: bool,
        filter: Option<&str>,
    ) -> String {
        let chosen = self.lines.iter().filter(|l| {
            filter.is_none_or(|f| l.entry.source.as_deref() == Some(f))
                && (!selection_only || selection.is_empty() || selection.contains(&l.id))
        });
        let mut out = String::new();
        for (i, l) in chosen.enumerate() {
            if i > 0 {
                out.push('\n');
            }
            if timestamps {
                if let Some(t) = &l.entry.time {
                    out.push_str(t);
                    out.push_str("  ");
                }
            }
            if let Some(s) = &l.entry.source {
                out.push_str(s);
                out.push_str(" | ");
            }
            out.push_str(&l.plain);
        }
        out
    }
}

/// Every non-overlapping occurrence of `needle` in `hay`, ignoring case, as byte ranges of `hay`.
pub fn find_ranges(hay: &str, needle: &str) -> Vec<Range<usize>> {
    if needle.is_empty() || hay.is_empty() {
        return Vec::new();
    }
    // ASCII lowercasing keeps every byte offset, so the ranges are valid for `hay`. Non-ASCII letters match by their exact case.
    let h = hay.to_ascii_lowercase();
    let n = needle.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = h[from..].find(&n) {
        let start = from + at;
        out.push(start..start + n.len());
        from = start + n.len();
    }
    out
}

// ---- ANSI

/// The eight colours a log line asks for (the SGR 30-37 and 90-97 range).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnsiColour {
    Red,
    Green,
    Yellow,
    Blue,
    Magenta,
    Cyan,
    Grey,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnsiRun {
    pub text: String,
    pub colour: Option<AnsiColour>,
    pub bold: bool,
}

/// The text with every escape sequence taken out.
pub fn ansi_strip(text: &str) -> String {
    ansi_runs(text).into_iter().map(|r| r.text).collect()
}

/// Splits a line at its colour codes. Only the colour (30-37, 90-97) and bold (1) codes are kept; every other sequence is dropped.
pub fn ansi_runs(text: &str) -> Vec<AnsiRun> {
    let mut runs: Vec<AnsiRun> = Vec::new();
    let mut colour = None;
    let mut bold = false;
    let mut cur = String::new();
    let mut chars = text.chars().peekable();
    let flush = |cur: &mut String, runs: &mut Vec<AnsiRun>, colour, bold| {
        if !cur.is_empty() {
            runs.push(AnsiRun {
                text: std::mem::take(cur),
                colour,
                bold,
            });
        }
    };
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            cur.push(c);
            continue;
        }
        match chars.peek() {
            Some('[') => {
                chars.next();
                let mut params = String::new();
                let mut fin = None;
                for n in chars.by_ref() {
                    if ('@'..='~').contains(&n) {
                        fin = Some(n);
                        break;
                    }
                    params.push(n);
                }
                if fin == Some('m') {
                    flush(&mut cur, &mut runs, colour, bold);
                    let codes: Vec<u32> = if params.is_empty() {
                        vec![0]
                    } else {
                        params.split(';').map(|p| p.parse().unwrap_or(0)).collect()
                    };
                    for code in codes {
                        match code {
                            0 => {
                                colour = None;
                                bold = false
                            }
                            1 => bold = true,
                            22 => bold = false,
                            39 => colour = None,
                            31 | 91 => colour = Some(AnsiColour::Red),
                            32 | 92 => colour = Some(AnsiColour::Green),
                            33 | 93 => colour = Some(AnsiColour::Yellow),
                            34 | 94 => colour = Some(AnsiColour::Blue),
                            35 | 95 => colour = Some(AnsiColour::Magenta),
                            36 | 96 => colour = Some(AnsiColour::Cyan),
                            30 | 90 | 37 | 97 => colour = Some(AnsiColour::Grey),
                            _ => {}
                        }
                    }
                }
            }
            Some(_) => {
                chars.next();
            }
            None => {}
        }
    }
    flush(&mut cur, &mut runs, colour, bold);
    runs
}

// ---- one row

/// What a row draws: one string and the spans of it that are styled.
#[derive(Clone, Debug, PartialEq)]
pub struct RowText {
    pub text: String,
    pub time: Option<Range<usize>>,
    pub source: Option<Range<usize>>,
    /// Coloured runs of the line's own text (byte ranges of `text`).
    pub coloured: Vec<(Range<usize>, Option<AnsiColour>, bool)>,
    /// The line's own text (after the time and the service).
    pub body: Range<usize>,
    /// Search hits in `text` (byte ranges), and whether the first of them is the marked one.
    pub hits: Vec<Range<usize>>,
}

/// The string and spans of one row. `colours` keeps the ANSI colours (else they are taken out), `hits` are byte ranges of the line's
/// plain text (they are moved onto the row's text; with colours on, the plain text and the drawn text are the same characters).
pub fn row_text(
    entry: &LogEntry,
    plain: &str,
    timestamps: bool,
    colours: bool,
    hits: &[MatchRef],
) -> RowText {
    let mut text = String::new();
    let mut time = None;
    let mut source = None;
    if timestamps {
        if let Some(t) = &entry.time {
            time = Some(text.len()..text.len() + t.len());
            text.push_str(t);
            text.push_str("  ");
        }
    }
    if let Some(s) = &entry.source {
        let label = format!("{s} | ");
        source = Some(text.len()..text.len() + label.len() - 1);
        text.push_str(&label);
    }
    let body_start = text.len();
    let mut coloured = Vec::new();
    if colours && entry.text.contains('\u{1b}') {
        for run in ansi_runs(&entry.text) {
            let at = text.len();
            text.push_str(&run.text);
            if run.colour.is_some() || run.bold {
                coloured.push((at..text.len(), run.colour, run.bold));
            }
        }
    } else {
        text.push_str(plain);
    }
    let hits = hits
        .iter()
        .map(|m| body_start + m.start..body_start + m.end)
        .collect();
    RowText {
        body: body_start..text.len(),
        text,
        time,
        source,
        coloured,
        hits,
    }
}
