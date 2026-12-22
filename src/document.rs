//! A whole work as a Markdown document (`creed://lbcf1689`), which go to definition opens

use std::{ops::Range, str::FromStr};

use lsp_types::Uri;

use crate::data::{Loc, Work};

pub const SCHEME: &str = "creed://";

pub struct Document {
    pub text: String,
    /// The place each line is about
    lines: Vec<Option<Loc>>,
    /// The lines that are Scripture proofs
    proofs: Vec<Range<usize>>,
}

struct Writer {
    document: Document,
    /// Lines break at a space before this many characters (0 for no limit)
    width: usize,
}

impl Writer {
    fn line(&mut self, text: &str, loc: Option<Loc>) {
        self.document.text += text;
        self.document.text.push('\n');
        self.document.lines.push(loc);
    }

    /// Lines, then a blank one
    fn block(&mut self, text: &str, loc: Option<Loc>) {
        for line in text.lines() {
            self.wrap(line.split(' '), " ", loc);
        }
        self.line("", loc);
    }

    /// Pieces joined with `separator`, which lines break after
    fn wrap<'a>(
        &mut self,
        pieces: impl Iterator<Item = &'a str>,
        separator: &str,
        loc: Option<Loc>,
    ) {
        let length = |text: &str| text.trim_end().chars().count();
        let mut line = String::new();
        let mut pieces = pieces.peekable();
        while let Some(piece) = pieces.next() {
            let mut piece = piece.to_string();
            if pieces.peek().is_some() {
                piece += separator;
            }
            if self.width > 0 && !line.is_empty() && length(&line) + 1 + length(&piece) > self.width
            {
                self.line(line.trim_end(), loc);
                line.clear();
            }
            line += &piece;
        }
        self.line(line.trim_end(), loc);
    }

    /// A heading, which has to be on one line
    fn heading(&mut self, text: &str, loc: Option<Loc>) {
        self.line(text, loc);
        self.line("", loc);
    }
}

/// Proofs as printed, with a book's later passages after `;` (`Romans 1:19–21; 2:14–15`)
pub fn proofs(proofs: &[String]) -> String {
    proofs.join("; ")
}

impl Document {
    pub fn new(work: &Work, with_proofs: bool, width: usize) -> Self {
        let document = Self {
            text: String::new(),
            lines: vec![],
            proofs: vec![],
        };
        let mut writer = Writer { document, width };
        let year = work.year.map(|y| format!(" ({y})")).unwrap_or_default();
        writer.heading(&format!("# {}{year}", work.title), None);
        if let Some(edition) = &work.edition {
            writer.block(&format!("*{edition}*"), None);
        }
        if let Some(text) = &work.text {
            writer.block(text, None);
        }
        let mut heading = None;
        for unit in &work.units {
            let loc = |number| {
                Some(Loc {
                    chapter: unit.chapter,
                    number,
                })
            };
            let this = if work.has_chapters() {
                Some(unit.chapter)
            } else {
                unit.section
            };
            if this != heading {
                heading = this;
                if let Some(chapter) = work.chapter(unit.chapter) {
                    let title = format!("## {}. {}", chapter.number, chapter.title);
                    writer.heading(&title, loc(None));
                } else if let Some(section) = work.sections.iter().find(|s| Some(s.number) == this)
                {
                    writer.heading(&format!("## {}", section.title), loc(Some(unit.number)));
                }
            }
            let loc = loc(Some(unit.number));
            match &unit.question {
                Some(question) => {
                    writer.block(&format!("**{}. {question}**", unit.id()), loc);
                    writer.block(&unit.text, loc);
                }
                None => writer.block(&format!("**{}** {}", unit.id(), unit.text), loc),
            }
            if with_proofs && !unit.proofs.is_empty() {
                // Between proofs, so each stays whole for whatever reads Bible references
                let proofs = format!("*{}*", proofs(&unit.proofs));
                let start = writer.document.lines.len();
                writer.wrap(proofs.split("; "), "; ", loc);
                let end = writer.document.lines.len();
                writer.document.proofs.push(start..end);
                writer.line("", loc);
            }
        }
        // One line break at the end, not a blank line too
        writer.document.text.pop();
        writer.document.lines.pop();
        writer.document
    }

    /// The place a line is about
    pub fn at(&self, line: u32) -> Option<Loc> {
        self.lines.get(line as usize).copied().flatten()
    }

    /// Whether a line is Scripture proofs, which are for a Bible's language server to answer about
    pub fn is_proofs(&self, line: u32) -> bool {
        self.proofs
            .iter()
            .any(|lines| lines.contains(&(line as usize)))
    }

    /// The line a place starts on (the first, for the whole work)
    pub fn line_of(&self, loc: Option<Loc>) -> u32 {
        let Some(loc) = loc else {
            return 0;
        };
        // A Lord's Day's heading comes before its first question, whose own line starts with `**`
        let mut lines = self.text.lines().zip(&self.lines).enumerate();
        let line = lines.find(|(_, (text, at))| {
            **at == Some(loc)
                && (loc.number.is_none() || !text.starts_with("## "))
                && !text.is_empty()
        });
        line.map_or(0, |(i, _)| i as u32)
    }
}

pub fn uri(work: &Work) -> Uri {
    Uri::from_str(&format!("{SCHEME}{}", work.id)).expect("ids are letters, digits, and hyphens")
}

/// The id in a work's URI
pub fn id(uri: &str) -> Option<&str> {
    uri.strip_prefix(SCHEME).map(|id| id.trim_matches('/'))
}
