//! Finding references in text (`2LCF 1.1-3`, `WLC Q. 108`), and writing them

use std::ops::Range;

use crate::{
    data::{Library, Loc, Segment, Work},
    names::Names,
};

/// A work named in text, with the places in it that follow
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub work: usize,
    /// None when only the work is named
    pub segments: Vec<Segment>,
    /// Where it is in the text, in bytes
    pub bytes: Range<usize>,
}

/// The words a number can follow: `chapter 1, paragraph 2`, `Q. 108`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitWord {
    Chapter,
    Paragraph,
    Question,
    /// A section of a catechism that is a Lord's Day
    LordsDay,
}

const UNIT_WORDS: [(&str, UnitWord); 24] = [
    ("lord’s day", UnitWord::LordsDay),
    ("lord's day", UnitWord::LordsDay),
    ("lords day", UnitWord::LordsDay),
    ("ld", UnitWord::LordsDay),
    ("chapter", UnitWord::Chapter),
    ("chap", UnitWord::Chapter),
    ("ch", UnitWord::Chapter),
    ("article", UnitWord::Chapter),
    ("art", UnitWord::Chapter),
    ("paragraph", UnitWord::Paragraph),
    ("para", UnitWord::Paragraph),
    ("par", UnitWord::Paragraph),
    ("section", UnitWord::Paragraph),
    ("sect", UnitWord::Paragraph),
    ("sec", UnitWord::Paragraph),
    ("§", UnitWord::Paragraph),
    ("¶", UnitWord::Paragraph),
    ("questions", UnitWord::Question),
    ("question", UnitWord::Question),
    ("clause", UnitWord::Question),
    ("q&a", UnitWord::Question),
    ("qa", UnitWord::Question),
    ("q", UnitWord::Question),
    ("#", UnitWord::Question),
];

/// Bible books that start with a number, so `WCF 1.1, 2 Tim 3:16` isn't chapter 2
const NUMBERED_BOOKS: [&str; 16] = [
    "sam", "sm", "ki", "kgs", "chr", "cor", "co ", "th", "ti", "tm", "pe", "pt", "jo", "jn", "ma",
    "es",
];

fn spaces(line: &str, at: usize) -> usize {
    line.len() - line[at..].trim_start().len()
}

/// Past a unit word, its full stop, and spaces, if one is at `at`
pub fn skip_unit_word(line: &str, at: usize) -> Option<(usize, UnitWord)> {
    UNIT_WORDS.iter().find_map(|&(word, unit)| {
        let mut rest = line[at..].chars();
        for expected in word.chars() {
            if rest.next()?.to_lowercase().next() != Some(expected) {
                return None;
            }
        }
        let after = rest.as_str();
        if after.starts_with(char::is_alphabetic) {
            return None;
        }
        let end = line.len() - after.strip_prefix('.').unwrap_or(after).len();
        Some((spaces(line, end), unit))
    })
}

/// The number at `at`, and where it ends; none for a year, or a number that starts a word (`2LCF`)
fn number(line: &str, at: usize) -> Option<(u16, usize)> {
    let rest = &line[at..];
    let digits = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    if digits == 0 || digits > 3 || rest[digits..].starts_with(char::is_alphabetic) {
        return None;
    }
    Some((rest[..digits].parse().ok()?, at + digits))
}

/// A chapter in capital Roman numerals; a lone `I` must have a paragraph after it (`WCF I.1`)
fn roman(line: &str, at: usize) -> Option<(u16, usize)> {
    let rest = &line[at..];
    let len = rest.find(|c| !"IVXL".contains(c)).unwrap_or(rest.len());
    let value = |c| match c {
        'I' => 1,
        'V' => 5,
        'X' => 10,
        _ => 50,
    };
    let digits: Vec<u16> = rest[..len].chars().map(value).collect();
    // A digit before a larger one is taken from it: `IV`
    let total = digits.iter().enumerate().fold(0i32, |sum, (i, &d)| {
        let is_less = digits.get(i + 1).is_some_and(|&next| next > d);
        sum + if is_less { -i32::from(d) } else { i32::from(d) }
    });
    let total = u16::try_from(total).ok()?;
    let end = at + len;
    let lone = &rest[..len] == "I" && !starts_paragraph(line, end);
    let ends = !line[end..].starts_with(char::is_alphanumeric);
    (len > 0 && len <= 7 && ends && !lone).then_some((total, end))
}

/// Whether `.2` or `:2` is at `at`
fn starts_paragraph(line: &str, at: usize) -> bool {
    let mut rest = line[at..].chars();
    matches!(rest.next(), Some('.' | ':')) && rest.next().is_some_and(|c| c.is_ascii_digit())
}

/// Dort's third and fourth heads are one chapter, numbered 3: `3/4.5` and `4.5` are both `3.5`
fn joined_chapter(work: &Work, line: &str, chapter: u16, end: usize) -> (u16, usize) {
    if work.chapter(chapter).is_some() && work.chapter(chapter + 1).is_none() {
        for joined in [format!("/{}", chapter + 1), String::from("/IV")] {
            let after = end + joined.len();
            if line[end..].starts_with(&joined) && !line[after..].starts_with(char::is_alphanumeric)
            {
                return (chapter, after);
            }
        }
    }
    let is_inside = work.chapter(chapter).is_none()
        && chapter > 1
        && work.chapter(chapter - 1).is_some()
        && work.chapter(chapter + 1).is_some();
    (if is_inside { chapter - 1 } else { chapter }, end)
}

/// Reads places in one work from a line
struct Reader<'a> {
    names: &'a Names,
    work: &'a Work,
    line: &'a str,
}

impl Reader<'_> {
    /**
    The place at `at`, and where it ends. `chapter` is the chapter a lone number is a paragraph
    of (`5` in `1.4,5`), if it isn't a chapter itself
    */
    fn place(&self, at: usize, chapter: Option<u16>) -> Option<(Segment, usize)> {
        let (at, unit) = match skip_unit_word(self.line, at) {
            Some((at, unit)) => (at, Some(unit)),
            None => (at, None),
        };
        if !self.work.has_chapters() {
            let (n, end) = number(self.line, at)?;
            return match unit {
                Some(UnitWord::LordsDay) => Some((self.lords_day(n)?, end)),
                Some(UnitWord::Chapter | UnitWord::Paragraph) => None,
                _ => {
                    let number = Some(n);
                    Some((Loc { chapter: 0, number }.into(), end))
                }
            };
        }
        let is_paragraph = match (unit, chapter) {
            (Some(UnitWord::Question | UnitWord::LordsDay), _) => return None,
            (Some(UnitWord::Paragraph), None) => return None,
            (Some(UnitWord::Paragraph), Some(_)) => true,
            _ => false,
        };
        let (n, end) = number(self.line, at).or_else(|| roman(self.line, at))?;
        if let Some(chapter) = chapter
            && (is_paragraph || (unit.is_none() && !starts_paragraph(self.line, end)))
        {
            return Some((
                Loc {
                    chapter,
                    number: Some(n),
                }
                .into(),
                end,
            ));
        }
        let (n, end) = joined_chapter(self.work, self.line, n, end);
        let paragraph = if starts_paragraph(self.line, end) {
            number(self.line, end + 1)
        } else {
            let gap = spaces(self.line, end);
            let gap = match self.line[gap..].strip_prefix(',') {
                Some(_) => spaces(self.line, gap + 1),
                None => gap,
            };
            skip_unit_word(self.line, gap)
                .filter(|(_, unit)| *unit == UnitWord::Paragraph)
                .and_then(|(at, _)| number(self.line, at))
        };
        let loc = |number| Loc { chapter: n, number };
        Some(match paragraph {
            Some((number, end)) => (loc(Some(number)).into(), end),
            None => (loc(None).into(), end),
        })
    }

    /// The questions of a Lord's Day
    fn lords_day(&self, n: u16) -> Option<Segment> {
        let heading = self.work.sections.iter().find(|s| s.number == n)?;
        if !heading.title.starts_with("Lord") {
            return None;
        }
        let loc = |number| Loc {
            chapter: 0,
            number: Some(number),
        };
        let mut numbers = (self.work.units.iter())
            .filter(|u| u.section == Some(n))
            .map(|u| u.number);
        let first = numbers.next()?;
        let end = numbers.next_back().map(loc);
        Some(Segment {
            start: loc(first),
            end,
        })
    }

    /// A place, or a range of them, at `at`
    fn segment(&self, at: usize, chapter: Option<u16>) -> Option<(Segment, usize)> {
        let (segment, end) = self.place(at, chapter)?;
        if segment.end.is_some() {
            return Some((segment, end));
        }
        let start = segment.start;
        let dash = spaces(self.line, end);
        let Some(c) = self.line[dash..]
            .chars()
            .next()
            .filter(|c| "-‐‑–—".contains(*c))
        else {
            return Some((segment, end));
        };
        let after = dash + c.len_utf8();
        let next = spaces(self.line, after);
        let in_chapter = start.number.map(|_| start.chapter);
        let Some((to, to_end)) = self.place(next, in_chapter) else {
            return Some((segment, end));
        };
        let range = Segment {
            start,
            end: Some(to.end.unwrap_or(to.start)),
        };
        // `WLC 108 - 3 things` is a dash, not a range
        let spaced = dash > end || next > after;
        if spaced && self.work.units_of(range).is_none() {
            return Some((segment, end));
        }
        Some((range, to_end))
    }

    /// Whether the number at `at`, after a `,` or `;`, belongs to something else
    fn is_something_else(&self, at: usize) -> bool {
        if self.names.match_at(self.line, at).is_some() {
            return true;
        }
        let Some((n, end)) = number(self.line, at) else {
            return false;
        };
        let word = self.line[end..].trim_start().to_lowercase();
        (n <= 4 && NUMBERED_BOOKS.iter().any(|book| word.starts_with(book)))
            || (!self.work.has_chapters() && starts_paragraph(self.line, end))
    }

    /// Every segment from `at` (past a name), and where the last one ends
    fn segments(&self, at: usize) -> (Vec<Segment>, usize) {
        let mut segments: Vec<Segment> = vec![];
        let mut end = at;
        let mut next = spaces(self.line, at);
        if self.line[next..].starts_with(',') {
            next = spaces(self.line, next + 1);
        }
        let mut chapter = None;
        while let Some((segment, segment_end)) = self.segment(next, chapter) {
            // `WLC 108, 500 people`
            let exists = self.work.units_of(segment).is_some();
            let words = self.line[segment_end..].strip_prefix(' ');
            if !segments.is_empty()
                && !exists
                && words.is_some_and(|w| w.starts_with(char::is_alphabetic))
            {
                break;
            }
            segments.push(segment);
            end = segment_end;
            let separator = spaces(self.line, end);
            let last = segment.end.unwrap_or(segment.start);
            chapter = match self.line[separator..].chars().next() {
                Some(',' | '&') => last.number.map(|_| last.chapter),
                Some(';') => None,
                _ => break,
            };
            next = spaces(self.line, separator + 1);
            if self.is_something_else(next) {
                break;
            }
        }
        (segments, end)
    }
}

/// The references in one line, whose text starts at `offset`
fn search_line(
    library: &Library,
    names: &Names,
    line: &str,
    offset: usize,
    found: &mut Vec<Reference>,
) {
    let mut at = 0;
    while let Some(c) = line[at..].chars().next() {
        let Some(name) = c
            .is_alphanumeric()
            .then(|| names.match_at(line, at))
            .flatten()
        else {
            at += c.len_utf8();
            continue;
        };
        let work = &library.works[name.work];
        let (segments, end) = match work.is_whole() {
            true => (vec![], name.end),
            false => Reader { names, work, line }.segments(name.end),
        };
        if !segments.is_empty() || !name.weak {
            found.push(Reference {
                work: name.work,
                segments,
                bytes: offset + at..offset + end,
            });
        }
        at = end;
    }
}

/// Every reference in a text, in order. A reference is on one line
pub fn search(library: &Library, names: &Names, text: &str) -> Vec<Reference> {
    let mut found = vec![];
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        search_line(
            library,
            names,
            line.trim_end_matches(['\n', '\r']),
            offset,
            &mut found,
        );
        offset += line.len();
    }
    found
}

/// The places in a work that all of `text` is (` 1.1-3, 5`)
pub fn parse_places(
    library: &Library,
    names: &Names,
    work: usize,
    text: &str,
) -> Option<Vec<Segment>> {
    let reader = Reader {
        names,
        work: &library.works[work],
        line: text,
    };
    let (segments, end) = reader.segments(0);
    (!segments.is_empty() && end == text.trim_end().len()).then_some(segments)
}

/// How references are written (the `format` setting)
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Format {
    /// Between a chapter and its paragraph
    pub paragraph: String,
    pub range: String,
    /// Between two paragraphs of a chapter, or two questions
    pub list: String,
    /// Before another chapter
    pub chapter: String,
    /// After the work's name
    pub work: String,
}

impl Default for Format {
    fn default() -> Self {
        Self {
            paragraph: ".".into(),
            range: "-".into(),
            list: ",".into(),
            chapter: "; ".into(),
            work: " ".into(),
        }
    }
}

impl Format {
    fn loc(&self, loc: Loc, chapter: Option<u16>) -> String {
        match loc.number {
            Some(n) if loc.chapter == 0 || chapter == Some(loc.chapter) => n.to_string(),
            Some(n) => format!("{}{}{n}", loc.chapter, self.paragraph),
            None => loc.chapter.to_string(),
        }
    }

    /// `1.1-3,5; 2.1`
    pub fn segments(&self, segments: &[Segment]) -> String {
        let mut text = String::new();
        // The chapter a lone number would be a paragraph of
        let mut chapter: Option<u16> = None;
        for (i, segment) in segments.iter().enumerate() {
            let start = segment.start;
            let same = start.number.is_some() && chapter == Some(start.chapter);
            // A list of whole chapters: `1,3`
            let chapters = start.number.is_none() && chapter.is_none();
            if i > 0 {
                text += if same || chapters {
                    &self.list
                } else {
                    &self.chapter
                };
            }
            text += &self.loc(start, chapter.filter(|_| same));
            chapter = start.number.map(|_| start.chapter);
            if let Some(end) = segment.end {
                text += &self.range;
                text += &self.loc(end, chapter);
                chapter = end.number.map(|_| end.chapter);
            }
        }
        text
    }

    pub fn reference(&self, name: &str, segments: &[Segment]) -> String {
        match segments {
            [] => name.to_string(),
            _ => format!("{name}{}{}", self.work, self.segments(segments)),
        }
    }
}
