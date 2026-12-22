//! The works from symbolics.dev, built into the binary (`scripts/update-data.py` makes the file)

use std::{collections::BTreeMap, ops::Range};

use serde::Deserialize;

const DATA: &str = include_str!("../data/symbolics.json");

#[derive(Deserialize)]
pub struct Library {
    /// The symbolics.dev release the texts are from
    pub version: String,
    pub works: Vec<Work>,
}

impl Library {
    pub fn load() -> Self {
        serde_json::from_str(DATA).expect("the built-in data is what update-data.py wrote")
    }
}

#[derive(Deserialize)]
pub struct Work {
    pub id: String,
    pub kind: String,
    pub title: String,
    /// How it's abbreviated: `2LCF`
    pub short: Option<String>,
    pub aliases: Vec<String>,
    pub year: Option<u16>,
    pub edition: Option<String>,
    /// The work this one is a modern spelling of
    pub modernized: Option<String>,
    /// A confession's chapters (or articles); empty for the others
    pub chapters: Vec<Heading>,
    /// A catechism's parts, like the Heidelberg's Lord's Days
    pub sections: Vec<Heading>,
    /// Every paragraph, question, or clause, in order
    pub units: Vec<Unit>,
    /// The whole text of a creed that isn't divided
    pub text: Option<String>,
}

#[derive(Deserialize)]
pub struct Heading {
    pub number: u16,
    pub title: String,
}

/// A confession's paragraph, a catechism's question, or a creed's clause
#[derive(Deserialize)]
pub struct Unit {
    /// 0 in a work without chapters
    pub chapter: u16,
    pub number: u16,
    pub question: Option<String>,
    pub text: String,
    #[serde(default)]
    pub proofs: Vec<String>,
    /// The same teaching in other works: their ids, and the units' (`1.1`, `108`)
    #[serde(default)]
    pub related: BTreeMap<String, Vec<String>>,
    pub section: Option<u16>,
}

/// A place in a work: a chapter, or a paragraph of it. Questions and clauses are in chapter 0
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Loc {
    pub chapter: u16,
    pub number: Option<u16>,
}

/// A place, or a range up to and including another
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    pub start: Loc,
    pub end: Option<Loc>,
}

impl From<Loc> for Segment {
    fn from(start: Loc) -> Self {
        Self { start, end: None }
    }
}

impl Work {
    /// Whether places have a chapter and a paragraph (`1.1`), not one number (`108`)
    pub fn has_chapters(&self) -> bool {
        !self.chapters.is_empty()
    }

    /// Whether it's one text, with nothing to refer to inside it (the Nicene Creed)
    pub fn is_whole(&self) -> bool {
        self.units.is_empty()
    }

    pub fn chapter(&self, number: u16) -> Option<&Heading> {
        self.chapters.iter().find(|c| c.number == number)
    }

    /// The numbers of a chapter's paragraphs (of every question, for chapter 0)
    pub fn numbers(&self, chapter: u16) -> impl Iterator<Item = u16> {
        (self.units.iter())
            .filter(move |u| u.chapter == chapter)
            .map(|u| u.number)
    }

    /// The units a place covers, as indexes in `units`; none if it doesn't exist
    pub fn find(&self, loc: Loc) -> Option<Range<usize>> {
        let is_in = |u: &Unit| u.chapter == loc.chapter && loc.number.is_none_or(|n| n == u.number);
        let start = self.units.iter().position(is_in)?;
        let end = self.units.iter().rposition(is_in)?;
        Some(start..end + 1)
    }

    /// The units a segment covers; none if either end doesn't exist or it runs backwards
    pub fn units_of(&self, segment: Segment) -> Option<Range<usize>> {
        let start = self.find(segment.start)?;
        let Some(end) = segment.end else {
            return Some(start);
        };
        let end = self.find(end)?;
        (end.start > start.start).then_some(start.start..end.end)
    }

    /// Why a segment doesn't exist, if it doesn't
    pub fn problem(&self, segment: Segment, name: &str) -> Option<String> {
        for loc in std::iter::once(segment.start).chain(segment.end) {
            if self.find(loc).is_some() {
                continue;
            }
            let count =
                |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
            return Some(if !self.has_chapters() {
                let what = if self.kind == "catechism" {
                    "question"
                } else {
                    "clause"
                };
                format!("{name} has {}", count(self.units.len(), what))
            } else if self.chapter(loc.chapter).is_none() {
                // Dort's third and fourth heads are one chapter, so the last number, not how many
                let last = self.chapters.last().map_or(0, |c| c.number);
                format!("{name} has {}", count(last.into(), "chapter"))
            } else {
                let paragraphs = count(self.numbers(loc.chapter).count(), "paragraph");
                format!("{name} {} has {paragraphs}", loc.chapter)
            });
        }
        (self.units_of(segment).is_none()).then(|| String::from("This range ends before it starts"))
    }

    /// The work's page on symbolics.dev, or a unit's
    pub fn url(&self, unit: Option<&Unit>) -> String {
        match unit {
            Some(unit) => format!("https://symbolics.dev/{}/{}", self.id, unit.id()),
            None => format!("https://symbolics.dev/{}", self.id),
        }
    }
}

impl Unit {
    /// As symbolics.dev writes it: `1.1`, or `108`
    pub fn id(&self) -> String {
        match self.chapter {
            0 => self.number.to_string(),
            chapter => format!("{chapter}.{}", self.number),
        }
    }
}
