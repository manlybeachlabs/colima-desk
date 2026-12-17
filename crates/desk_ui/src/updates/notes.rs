// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The release notes as the window shows them: the feed's Markdown read as plain text with the few marks release notes use (headings,
//! bullets, **bold**, `code`, links). Nothing is run and nothing is fetched: a link only opens in the browser when it is pressed, and
//! only `http` and `https` addresses are links.

/// A run of text inside a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Span {
    Text(String),
    Bold(String),
    Code(String),
    Link { text: String, url: String },
}

impl Span {
    pub fn text(&self) -> &str {
        match self {
            Span::Text(t) | Span::Bold(t) | Span::Code(t) => t,
            Span::Link { text, .. } => text,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// `#`, `##`, `###`: the level (1 to 3) and the line.
    Heading(u8, Vec<Span>),
    Bullet(Vec<Span>),
    Paragraph(Vec<Span>),
}

impl Block {
    pub fn spans(&self) -> &[Span] {
        match self {
            Block::Heading(_, s) | Block::Bullet(s) | Block::Paragraph(s) => s,
        }
    }
}

/// The notes of a release: its Markdown, or when the packer gave none, its HTML made plain.
pub fn parse_notes(markdown: &str, html: &str) -> Vec<Block> {
    if markdown.trim().is_empty() {
        parse(&plain_from_html(html))
    } else {
        parse(markdown)
    }
}

pub fn parse(markdown: &str) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    // The text of the paragraph or bullet that is still being written (lines join with a space).
    let mut open: Option<(bool, String)> = None;
    let flush = |open: &mut Option<(bool, String)>, blocks: &mut Vec<Block>| {
        if let Some((bullet, text)) = open.take() {
            let spans = inline(text.trim());
            if !spans.is_empty() {
                blocks.push(if bullet {
                    Block::Bullet(spans)
                } else {
                    Block::Paragraph(spans)
                });
            }
        }
    };
    for raw in markdown.replace("\r\n", "\n").lines() {
        let line = raw.trim_end();
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            flush(&mut open, &mut blocks);
            continue;
        }
        if trimmed.chars().all(|c| matches!(c, '-' | '*' | '_' | '=')) && trimmed.len() >= 3 {
            flush(&mut open, &mut blocks);
            continue;
        }
        let hashes = trimmed.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
            flush(&mut open, &mut blocks);
            let spans = inline(trimmed[hashes..].trim().trim_end_matches('#').trim());
            if !spans.is_empty() {
                blocks.push(Block::Heading(hashes.min(3) as u8, spans));
            }
            continue;
        }
        let quoted = trimmed.strip_prefix('>').map(str::trim_start);
        let content = quoted.unwrap_or(trimmed);
        if let Some(rest) = bullet_text(content) {
            flush(&mut open, &mut blocks);
            open = Some((true, rest.to_string()));
            continue;
        }
        match &mut open {
            Some((_, text)) => {
                text.push(' ');
                text.push_str(content);
            }
            None => open = Some((false, content.to_string())),
        }
    }
    flush(&mut open, &mut blocks);
    blocks
}

/// "- x", "* x", "+ x", "1. x": the text after the mark.
fn bullet_text(line: &str) -> Option<&str> {
    for mark in ["- ", "* ", "+ ", "• "] {
        if let Some(rest) = line.strip_prefix(mark) {
            return Some(rest.trim_start());
        }
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if (1..=3).contains(&digits) {
        if let Some(rest) = line[digits..].strip_prefix(". ") {
            return Some(rest.trim_start());
        }
    }
    None
}

fn is_web(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://"))
        && url.len() > 8
        && !url.contains(char::is_whitespace)
}

/// Where the `)` that closes a link address is, counting any `(` `)` pairs inside the address.
fn closing_paren(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (at, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return Some(at),
            ')' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// The spans of one line: `[text](url)`, `**bold**`, `` `code` ``, and a bare http(s) address.
pub fn inline(text: &str) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    let push_plain = |plain: &mut String, out: &mut Vec<Span>| {
        if !plain.is_empty() {
            out.push(Span::Text(std::mem::take(plain)));
        }
    };
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("**") {
            if let Some(end) = after.find("**").filter(|e| *e > 0) {
                push_plain(&mut plain, &mut out);
                out.push(Span::Bold(after[..end].to_string()));
                rest = &after[end + 2..];
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix('`') {
            if let Some(end) = after.find('`').filter(|e| *e > 0) {
                push_plain(&mut plain, &mut out);
                out.push(Span::Code(after[..end].to_string()));
                rest = &after[end + 1..];
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix('[') {
            if let Some(close) = after.find("](") {
                if let Some(end) = closing_paren(&after[close + 2..]) {
                    let label = &after[..close];
                    let url = after[close + 2..close + 2 + end].trim();
                    if !label.is_empty() && !label.contains('\n') {
                        push_plain(&mut plain, &mut out);
                        if is_web(url) {
                            out.push(Span::Link {
                                text: label.to_string(),
                                url: url.to_string(),
                            });
                        } else {
                            out.push(Span::Text(label.to_string()));
                        }
                        rest = &after[close + 2 + end + 1..];
                        continue;
                    }
                }
            }
        }
        let lower = rest.to_ascii_lowercase();
        if (lower.starts_with("http://") || lower.starts_with("https://"))
            && plain.chars().last().is_none_or(|c| !c.is_alphanumeric())
        {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let word = &rest[..end];
            let url = word.trim_end_matches(['.', ',', ';', ':', ')', '!', '?', '>']);
            if is_web(url) {
                push_plain(&mut plain, &mut out);
                out.push(Span::Link {
                    text: url.to_string(),
                    url: url.to_string(),
                });
                rest = &rest[url.len()..];
                continue;
            }
        }
        let ch = rest.chars().next().unwrap();
        plain.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    push_plain(&mut plain, &mut out);
    out
}

/// A packer that gave only HTML: headings, list items and paragraphs become the Markdown above, every other tag goes.
pub fn plain_from_html(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('>') else {
            rest = "";
            break;
        };
        let tag = rest[open + 1..open + close]
            .trim()
            .trim_end_matches('/')
            .to_ascii_lowercase();
        let name = tag
            .trim_start_matches('/')
            .split_whitespace()
            .next()
            .unwrap_or("");
        let closing = tag.starts_with('/');
        match (name, closing) {
            ("h1", false) => out.push_str("\n\n# "),
            ("h2", false) => out.push_str("\n\n## "),
            ("h3" | "h4" | "h5" | "h6", false) => out.push_str("\n\n### "),
            ("li", false) => out.push_str("\n- "),
            ("p" | "ul" | "ol" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6", true) => {
                out.push_str("\n\n")
            }
            ("br", _) => out.push('\n'),
            _ => {}
        }
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> Span {
        Span::Text(s.into())
    }

    #[test]
    fn case_updr_27_notes_read_headings_bullets_and_paragraphs() {
        let blocks = parse(
            "## What's new\n\n- A faster Containers page\n- Updates\n  through Velopack\n\nFixes the tray.\nOn GNOME.\n\n1. First\n2. Second\n",
        );
        assert_eq!(
            blocks,
            vec![
                Block::Heading(2, vec![t("What's new")]),
                Block::Bullet(vec![t("A faster Containers page")]),
                Block::Bullet(vec![t("Updates through Velopack")]),
                Block::Paragraph(vec![t("Fixes the tray. On GNOME.")]),
                Block::Bullet(vec![t("First")]),
                Block::Bullet(vec![t("Second")]),
            ]
        );
        assert!(parse("").is_empty());
        assert!(parse("  \n\n---\n").is_empty());
        assert_eq!(
            parse("#### Deep")[0],
            Block::Heading(3, vec![t("Deep")]),
            "levels stop at 3"
        );
        assert_eq!(
            parse("#hashtag"),
            vec![Block::Paragraph(vec![t("#hashtag")])],
            "a # with no space is text"
        );
    }

    #[test]
    fn case_updr_27_links_open_only_when_they_are_web_addresses() {
        assert_eq!(
            inline("See [the notes](https://example.com/a?b=1) now"),
            vec![
                t("See "),
                Span::Link {
                    text: "the notes".into(),
                    url: "https://example.com/a?b=1".into()
                },
                t(" now")
            ]
        );
        // a script or file address is only its words
        assert_eq!(
            inline("[run](javascript:alert(1)) and [f](file:///etc/passwd)"),
            vec![t("run"), t(" and "), t("f")]
        );
        // a bare address becomes a link without its closing punctuation
        assert_eq!(
            inline("Download from https://github.com/manlybeachlabs/colima-desk/releases."),
            vec![
                t("Download from "),
                Span::Link {
                    text: "https://github.com/manlybeachlabs/colima-desk/releases".into(),
                    url: "https://github.com/manlybeachlabs/colima-desk/releases".into()
                },
                t(".")
            ]
        );
        assert_eq!(
            inline("**Fast** and `cargo run`"),
            vec![
                Span::Bold("Fast".into()),
                t(" and "),
                Span::Code("cargo run".into())
            ]
        );
        // unbalanced marks stay as typed
        assert_eq!(inline("a ** b [c"), vec![t("a ** b [c")]);
    }

    #[test]
    fn case_updr_27_html_notes_are_made_plain_when_there_is_no_markdown() {
        let blocks = parse_notes(
            "",
            "<h2>What&#39;s new</h2><ul><li>A faster <b>Containers</b> page</li><li>Fixes &amp; more</li></ul><p>Thanks!</p>",
        );
        assert_eq!(
            blocks,
            vec![
                Block::Heading(2, vec![t("What's new")]),
                Block::Bullet(vec![t("A faster Containers page")]),
                Block::Bullet(vec![t("Fixes & more")]),
                Block::Paragraph(vec![t("Thanks!")]),
            ]
        );
        assert_eq!(
            parse_notes("- md wins", "<p>html</p>"),
            vec![Block::Bullet(vec![t("md wins")])]
        );
    }
}
