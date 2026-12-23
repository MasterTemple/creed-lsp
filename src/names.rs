//! What works are called, and finding those names in text whatever their case and spacing

use std::collections::{BTreeMap, HashMap};

use serde::Deserialize;

use crate::data::{Library, Work};

/// The `ids` setting's value for a work: what to call it, or `false` to leave it out
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum CustomNames {
    One(String),
    /// The first is how it's written; the others are only recognized
    Many(Vec<String>),
    Enabled(bool),
}

/**
Names that are also ordinary words or common abbreviations (`500 BC`, `the apostles`). These need
a number after them to mean a work
*/
const WEAK: [&str; 10] = [
    "ac",
    "bc",
    "cd",
    "hc",
    "apostles",
    "athanasian",
    "nicene",
    "heidelberg",
    "thecreed",
    "savoy",
];

struct Name {
    /// Lowercase letters and digits only
    key: Vec<char>,
    /// Whether the text may have a space before this character of `key`: where the name has one,
    /// or goes from letters to digits or back (`WCF 1646`, `2 LCF`)
    gaps: Vec<bool>,
    work: usize,
    weak: bool,
}

/// A name found in text
#[derive(Clone, Copy, Debug)]
pub struct NameMatch {
    pub work: usize,
    pub end: usize,
    pub weak: bool,
}

#[derive(Default)]
pub struct Names {
    names: Vec<Name>,
    by_first: HashMap<char, Vec<usize>>,
    keys: HashMap<String, usize>,
    /// How each work is written (`2LCF`), by index
    display: Vec<String>,
    enabled: Vec<bool>,
    /// Whether completion offers each work
    suggested: Vec<bool>,
}

/// A name's letters and digits, in lowercase: `2 LCF` and `2lcf` are the same
pub fn key(name: &str) -> String {
    (name.chars().filter(|c| c.is_alphanumeric()))
        .flat_map(char::to_lowercase)
        .collect()
}

fn is_apostrophe(c: char) -> bool {
    matches!(c, '\'' | '’' | '‘' | '`')
}

/// The name without the article it starts with, if what's left is still a name
fn without_article(name: &str) -> Option<&str> {
    let rest = ["The ", "An ", "A "]
        .iter()
        .find_map(|a| name.strip_prefix(a))?;
    rest.contains(' ').then_some(rest)
}

impl Names {
    /**
    Every name of every work. A name goes to the first work that has it: the `ids` setting's names
    come first, then symbolics.dev's ids, abbreviations, titles, and other names. A modernized
    text has the same names as the original, which gets them unless `modernized` is set
    - With `only_custom`, completion suggests only the works in `custom`
    - Gives the ids in `custom` that no work has, too
    */
    pub fn new(
        library: &Library,
        custom: &BTreeMap<String, CustomNames>,
        only_custom: bool,
        modernized: bool,
    ) -> (Self, Vec<String>) {
        let works = &library.works;
        let mut names = Self {
            enabled: vec![true; works.len()],
            suggested: vec![!only_custom; works.len()],
            display: vec![String::new(); works.len()],
            ..Self::default()
        };
        let mut unknown = vec![];
        let mut written: HashMap<usize, String> = HashMap::new();
        for (id, value) in custom {
            let Some(work) = works.iter().position(|w| key(&w.id) == key(id)) else {
                unknown.push(id.clone());
                continue;
            };
            names.suggested[work] = true;
            let list = match value {
                CustomNames::One(name) => std::slice::from_ref(name),
                CustomNames::Many(list) => list.as_slice(),
                CustomNames::Enabled(on) => {
                    names.enabled[work] = *on;
                    &[]
                }
            };
            for name in list {
                names.add(name, work, false);
            }
            if let Some(first) = list.iter().find(|name| !key(name).is_empty()) {
                written.insert(work, first.trim().to_string());
            }
        }
        let mut order: Vec<usize> = (0..works.len()).filter(|&i| names.enabled[i]).collect();
        order.sort_by_key(|&i| works[i].modernized.is_some() != modernized);
        for &i in &order {
            names.add(&works[i].id, i, true);
        }
        for &i in &order {
            if let Some(short) = &works[i].short {
                names.add(short, i, true);
                if works[i].modernized.is_some() {
                    names.add(&format!("{short} modernized"), i, true);
                }
            }
        }
        let titles = |w: &Work| {
            let plain = w.title.trim_end_matches(" (modernized)").to_string();
            [w.title.clone(), plain]
        };
        for &i in &order {
            titles(&works[i]).iter().for_each(|t| names.add_title(t, i));
        }
        for &i in &order {
            works[i].aliases.iter().for_each(|a| names.add_title(a, i));
        }
        // Each work is written as its best name that means it and not another work
        for (i, work) in works.iter().enumerate() {
            let title = without_article(&work.title).unwrap_or(&work.title);
            let best = work.short.as_deref().unwrap_or(title);
            names.display[i] = match written.remove(&i) {
                Some(name) if names.is(&name, i) => name,
                _ if names.is(best, i) => best.to_string(),
                _ => work.id.clone(),
            };
        }
        (names, unknown)
    }

    fn is(&self, name: &str, work: usize) -> bool {
        self.keys.get(&key(name)) == Some(&work)
    }

    fn add_title(&mut self, title: &str, work: usize) {
        self.add(title, work, true);
        if let Some(title) = without_article(title) {
            self.add(title, work, true);
        }
    }

    fn add(&mut self, name: &str, work: usize, built_in: bool) {
        let whole = key(name);
        // `1742` alone isn't a name, unless the user says so
        let is_name = !whole.is_empty() && (!built_in || whole.chars().any(char::is_alphabetic));
        if !is_name || self.keys.contains_key(&whole) {
            return;
        }
        let (mut chars, mut gaps) = (vec![], vec![]);
        let mut previous: Option<char> = None;
        let mut separated = false;
        for c in name.chars() {
            if !c.is_alphanumeric() {
                separated |= !is_apostrophe(c);
                continue;
            }
            let turns = previous.is_some_and(|p| p.is_numeric() != c.is_numeric());
            for (i, lower) in c.to_lowercase().enumerate() {
                chars.push(lower);
                gaps.push(i == 0 && previous.is_some() && (separated || turns));
            }
            previous = Some(c);
            separated = false;
        }
        self.by_first
            .entry(chars[0])
            .or_default()
            .push(self.names.len());
        self.names.push(Name {
            weak: built_in && WEAK.contains(&whole.as_str()),
            key: chars,
            gaps,
            work,
        });
        self.keys.insert(whole, work);
    }

    /// How a work is written: `2LCF`
    pub fn display(&self, work: usize) -> &str {
        &self.display[work]
    }

    /// Whether a name needs a number after it to mean a work (`BC`)
    pub fn is_weak(&self, name: &str) -> bool {
        let name = key(name);
        (self.names.iter()).any(|n| n.weak && n.key.iter().copied().eq(name.chars()))
    }

    pub fn is_enabled(&self, work: usize) -> bool {
        self.enabled[work]
    }

    /// Whether completion offers the work (the `only-ids` setting)
    pub fn is_suggested(&self, work: usize) -> bool {
        self.enabled[work] && self.suggested[work]
    }

    /// The longest name that starts at `start` in a line, where a word must start
    pub fn match_at(&self, line: &str, start: usize) -> Option<NameMatch> {
        let first = line[start..].chars().next()?;
        let before = line[..start].chars().next_back();
        // `1.2 LCF`, `x2LCF`
        if before.is_some_and(|c| c.is_alphanumeric() || (c == '.' && first.is_numeric())) {
            return None;
        }
        let first = first.to_lowercase().next()?;
        (self.by_first.get(&first)?.iter())
            .filter_map(|&i| {
                let name = &self.names[i];
                let end = name.matches(&line[start..])? + start;
                ends_name(line, end).then_some(NameMatch {
                    work: name.work,
                    end,
                    weak: name.weak,
                })
            })
            .max_by_key(|m| m.end)
    }

    /// The works to suggest with a name that starts with `typed`, those with the shortest such name first
    pub fn starting_with(&self, typed: &str) -> Vec<usize> {
        let mut found: Vec<(usize, usize)> = (self.names.iter())
            .filter(|name| self.is_suggested(name.work) && name.starts_with(typed))
            .map(|name| (name.key.len(), name.work))
            .collect();
        found.sort();
        let mut works = vec![];
        for (_, work) in found {
            if !works.contains(&work) {
                works.push(work);
            }
        }
        works
    }
}

/// Whether a name may end here: `WLC`, `WLC108`, and `WLCQ108`, but not `WLCs` or `lbcf16890`
fn ends_name(line: &str, end: usize) -> bool {
    let last = line[..end].chars().next_back();
    match line[end..].chars().next() {
        Some(c) if c.is_numeric() => last.is_some_and(|l| !l.is_numeric()),
        Some(c) if c.is_alphabetic() => crate::reference::skip_unit_word(line, end)
            .is_some_and(|(at, _)| line[at..].starts_with(|c: char| c.is_ascii_digit())),
        _ => true,
    }
}

impl Name {
    /// Whether the text may have `c` before this name's character `i`
    fn skips(&self, i: usize, c: char) -> bool {
        let is_gap = |c: char| c.is_whitespace() || "-_,()".contains(c);
        i > 0 && (is_apostrophe(c) || (self.gaps.get(i) == Some(&true) && is_gap(c)))
    }

    /// Whether this name starts with all of `typed`, whose spaces must be where the name's are
    fn starts_with(&self, typed: &str) -> bool {
        let mut i = 0;
        for c in typed.chars() {
            if self.key.get(i).copied() == c.to_lowercase().next() {
                i += 1;
            } else if !self.skips(i, c) {
                return false;
            }
        }
        i > 0
    }

    /// How many bytes of `text` this name takes up, if it starts with it
    fn matches(&self, text: &str) -> Option<usize> {
        let mut chars = text.char_indices().peekable();
        let mut open = false;
        for (i, &expected) in self.key.iter().enumerate() {
            loop {
                let (_, c) = chars.next()?;
                if c.to_lowercase().next() == Some(expected) {
                    break;
                }
                if !self.skips(i, c) {
                    return None;
                }
                open = (open || c == '(') && c != ')';
            }
        }
        // `Apostles’ Creed`, `(1677)`
        while let Some(&(_, c)) = chars.peek() {
            if !(open && c == ')') {
                break;
            }
            open = false;
            chars.next();
        }
        Some(chars.peek().map_or(text.len(), |&(at, _)| at))
    }
}
