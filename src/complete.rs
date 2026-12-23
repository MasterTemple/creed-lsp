//! Completing a reference as it's typed: the work, then its chapters or questions, then
//! paragraphs, and ranges and lists of them

use std::ops::Range;

use crate::{
    data::{Library, Loc, Segment, Work},
    names::{Names, key},
    reference::{Format, UnitWord, parse_places, skip_unit_word},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Work,
    Chapter,
    /// A paragraph, question, or clause
    Unit,
}

#[derive(Clone, Debug)]
pub struct Completion {
    /// The whole reference: `WCF 1.1-3`
    pub label: String,
    pub kind: Kind,
    /// What `label` replaces, in bytes
    pub range: Range<usize>,
    pub text: String,
    pub work: usize,
    pub segments: Vec<Segment>,
    /// The place being completed (the end of a range, the last of a list)
    pub last: Option<Loc>,
}

/// The completions for what's typed before `cursor`
pub fn complete(
    library: &Library,
    names: &Names,
    format: &Format,
    text: &str,
    cursor: usize,
) -> Vec<Completion> {
    if !text.is_char_boundary(cursor) {
        return vec![];
    }
    let line_start = text[..cursor].rfind('\n').map_or(0, |i| i + 1);
    let line = &text[line_start..cursor];
    // After a whole name, its chapters are likelier than a longer name (`WLC modernized`)
    let mut completions = places(library, names, format, line);
    completions.extend(works(library, names, format, line, &text[cursor..]));
    for completion in &mut completions {
        completion.range.start += line_start;
        completion.range.end += line_start;
    }
    completions
}

fn word_starts(line: &str) -> impl DoubleEndedIterator<Item = usize> {
    line.char_indices().map(|(i, _)| i).filter(|&i| {
        let is_word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        is_word(line[i..].chars().next()) && !is_word(line[..i].chars().next_back())
    })
}

/// How many words back a work's name can start (`Westminster Confession of Fa`)
const NAME_WORDS: usize = 8;

fn works(
    library: &Library,
    names: &Names,
    format: &Format,
    line: &str,
    after: &str,
) -> Vec<Completion> {
    // Only while a word with a letter is being typed (not `WLC 1`)
    let last_word = line
        .trim_end()
        .rsplit(char::is_whitespace)
        .next()
        .unwrap_or("");
    if !last_word.chars().any(char::is_alphabetic) {
        return vec![];
    }
    let starts: Vec<usize> = word_starts(line).rev().take(NAME_WORDS).collect();
    for &start in starts.iter().rev() {
        let typed = &line[start..];
        let is_name = |c: char| c.is_alphanumeric() || " -_’'()".contains(c);
        // One lowercase letter starts too many ordinary words
        let is_short = typed.chars().count() < 2 && !typed.starts_with(char::is_uppercase);
        let is_article = ["the", "an", "a"].contains(&typed.to_lowercase().trim_end())
            || ["the ", "an ", "a "]
                .iter()
                .any(|a| typed.to_lowercase().starts_with(a));
        if is_short || is_article || !typed.chars().all(is_name) {
            continue;
        }
        let found = names.starting_with(typed);
        if found.is_empty() {
            continue;
        }
        return (found.into_iter())
            // Typing the whole name already offers its chapters, unless it needs a number first
            .filter(|&work| {
                let is_whole = library.works[work].is_whole() || names.is_weak(typed);
                key(names.display(work)) != key(typed) || is_whole
            })
            .filter(|&work| names.display(work) != typed)
            .map(|work| {
                let name = names.display(work);
                let ends = library.works[work].is_whole() || after.starts_with([' ', '\t']);
                Completion {
                    label: name.to_string(),
                    kind: Kind::Work,
                    range: start..line.len(),
                    text: if ends {
                        name.to_string()
                    } else {
                        format!("{name}{}", format.work)
                    },
                    work,
                    segments: vec![],
                    last: None,
                }
            })
            .collect();
    }
    vec![]
}

/// How the place being typed follows what's before it
enum After {
    /// The first place, or one after a `;`
    Start,
    /// After a `,`: a paragraph of the same chapter, if the place before is a paragraph
    List,
    Range,
}

fn places(library: &Library, names: &Names, format: &Format, line: &str) -> Vec<Completion> {
    // The end of the last name that isn't suggested, whose words aren't other works' names
    let mut skipped = 0;
    for start in word_starts(line) {
        if start < skipped {
            continue;
        }
        let Some(name) = names.match_at(line, start) else {
            continue;
        };
        if !names.is_suggested(name.work) {
            skipped = name.end;
            continue;
        }
        let work = &library.works[name.work];
        let tail = &line[name.end..];
        // `the apostles ` offers nothing, but `AC ` (written as completing it writes it) does
        let is_written = line[start..name.end] == *names.display(name.work);
        let has_number = tail.contains(|c: char| c.is_ascii_digit());
        if work.is_whole() || (name.weak && !has_number && !(is_written && tail.starts_with(' '))) {
            continue;
        }
        let Some((before, next)) = next_places(library, names, name.work, tail) else {
            continue;
        };
        return (next.into_iter())
            .map(|(segment, last)| {
                let mut segments = before.clone();
                segments.push(segment);
                let label = format.reference(names.display(name.work), &segments);
                Completion {
                    text: label.clone(),
                    label,
                    kind: if last.number.is_some() {
                        Kind::Unit
                    } else {
                        Kind::Chapter
                    },
                    range: start..line.len(),
                    work: name.work,
                    segments,
                    last: Some(last),
                }
            })
            .collect();
    }
    vec![]
}

fn trailing_digits(text: &str) -> (&str, &str) {
    text.split_at(text.trim_end_matches(|c: char| c.is_ascii_digit()).len())
}

/// `text` without the unit word it ends with (`Q. ` in ` Q. `), if it does
fn strip_unit_word(text: &str) -> Option<(&str, UnitWord)> {
    (text.char_indices()).find_map(|(i, _)| {
        let starts = !text[..i].ends_with(char::is_alphabetic);
        let (end, unit) = starts.then(|| skip_unit_word(text, i)).flatten()?;
        (end == text.len()).then_some((&text[..i], unit))
    })
}

type Places = (Vec<Segment>, Vec<(Segment, Loc)>);

/// The places before the one `tail` ends in, and what that one can be
fn next_places(library: &Library, names: &Names, index: usize, tail: &str) -> Option<Places> {
    let work = &library.works[index];
    let (mut rest, typed) = trailing_digits(tail);
    // `1.` or `chapter 1 paragraph `: the chapter whose paragraph is being typed
    let mut chapter = None;
    let mut in_chapter = rest
        .strip_suffix(['.', ':'])
        .filter(|r| r.ends_with(|c: char| c.is_ascii_digit()));
    if let Some((before, unit)) = strip_unit_word(rest) {
        match (unit, work.has_chapters()) {
            (UnitWord::Paragraph, true) => in_chapter = Some(before.trim_end_matches([' ', ','])),
            (UnitWord::Chapter, true) | (UnitWord::Question, false) => rest = before,
            _ => return None,
        }
    }
    if let Some(before) = in_chapter.filter(|_| work.has_chapters()) {
        let (before, digits) = trailing_digits(before);
        chapter = Some(digits.parse::<u16>().ok()?);
        rest = strip_unit_word(before).map_or(before, |(before, _)| before);
    }

    let trimmed = rest.trim_end();
    let (before, after) = match trimmed.chars().next_back() {
        None => ("", After::Start),
        Some(c) => {
            let before = &trimmed[..trimmed.len() - c.len_utf8()];
            match c {
                ';' => (before, After::Start),
                ',' | '&' if before.trim().is_empty() => ("", After::Start),
                ',' | '&' => (before, After::List),
                '-' | '‐' | '‑' | '–' | '—' => (before, After::Range),
                _ => return None,
            }
        }
    };
    let mut segments = match before {
        "" => vec![],
        _ => parse_places(library, names, index, before)?,
    };
    let last = segments.last().map(|s| s.end.unwrap_or(s.start));
    let loc = |chapter: u16, number: u16| Loc {
        chapter,
        number: Some(number),
    };
    let chapters = || {
        work.chapters.iter().map(|c| Loc {
            chapter: c.number,
            number: None,
        })
    };
    let all = |chapter: u16| work.numbers(chapter).map(move |n| loc(chapter, n));

    let mut candidates: Vec<Loc> = match (chapter, &after, last) {
        (Some(chapter), ..) => all(chapter).collect(),
        (None, ..) if !work.has_chapters() => all(0).collect(),
        (
            None,
            After::List | After::Range,
            Some(Loc {
                chapter,
                number: Some(_),
            }),
        ) => {
            let mut paragraphs: Vec<Loc> = all(chapter).collect();
            // A range can end in a later chapter: `1.9-2.1`
            if matches!(after, After::Range) && typed.is_empty() {
                let later = work.chapters.iter().filter(|c| c.number > chapter);
                paragraphs.extend(later.filter_map(|c| all(c.number).next()));
            }
            paragraphs
        }
        _ => chapters().collect(),
    };
    // Only what comes after the place before
    if let Some(last) = last {
        candidates.retain(|loc| *loc > last);
    }
    candidates.retain(|loc| {
        loc.number
            .unwrap_or(loc.chapter)
            .to_string()
            .starts_with(typed)
    });
    let start = match after {
        After::Range => {
            let range = segments.pop()?;
            // `1-3-` isn't a range
            if range.end.is_some() {
                return None;
            }
            Some(range.start)
        }
        _ => None,
    };
    let next = (candidates.into_iter())
        .map(|loc| match start {
            Some(start) => (
                Segment {
                    start,
                    end: Some(loc),
                },
                loc,
            ),
            None => (loc.into(), loc),
        })
        .collect();
    Some((segments, next))
}

/// What a completion's menu entry says beside it: the chapter's title, the question, or how the
/// paragraph starts
pub fn describe(work: &Work, loc: Loc) -> Option<String> {
    let Some(_) = loc.number else {
        return Some(work.chapter(loc.chapter)?.title.clone());
    };
    let unit = &work.units[work.find(loc)?.start];
    Some(shorten(unit.question.as_deref().unwrap_or(&unit.text), 60))
}

/// The start of a text, on one line, cut at a space
pub fn shorten(text: &str, max: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let Some((end, _)) = text.char_indices().nth(max) else {
        return text;
    };
    let cut = text[..end].rfind(' ').unwrap_or(end);
    format!("{}…", text[..cut].trim_end_matches([',', ';', ':', '.']))
}
