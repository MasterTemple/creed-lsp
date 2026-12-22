//! Finding references in the workspace's files

use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    str::FromStr,
    sync::{Arc, Mutex},
    time::SystemTime,
};

use ignore::WalkState;
use lsp_types::{Location, Range, Uri};

use crate::{
    data::{Library, Segment},
    names::Names,
    reference,
    text::LineIndex,
};

/// Larger files aren't notes
const MAX_FILE: u64 = 8 * 1024 * 1024;

/// A search for the references that share a paragraph (or question) with a place
pub struct Search {
    pub library: &'static Library,
    pub names: Arc<Names>,
    pub work: usize,
    /// None for every reference to the work
    pub segments: Vec<Segment>,
    pub roots: Vec<PathBuf>,
    pub extensions: Vec<String>,
    /// Open documents, as they are in the editor
    pub open: HashMap<Uri, String>,
    pub cache: Arc<Cache>,
}

/// A reference in a file
pub struct Found {
    range: Range,
    work: usize,
    segments: Vec<Segment>,
}

/// A file's size and modification time: while they're the same, so are its references
type Stamp = (u64, Option<SystemTime>);

type Cached = (Stamp, Arc<Vec<Found>>);

/**
Each file's references, so a search reads only the files changed since the last one (as topos and
logoxide-lsp do). The settings change what's found, so new ones need a new cache
*/
#[derive(Default)]
pub struct Cache(Mutex<HashMap<PathBuf, Cached>>);

impl Cache {
    fn get(&self, path: &Path, stamp: Stamp) -> Option<Arc<Vec<Found>>> {
        let files = self.0.lock().ok()?;
        let (cached, found) = files.get(path)?;
        (*cached == stamp).then(|| found.clone())
    }

    fn insert(&self, path: &Path, stamp: Stamp, found: Arc<Vec<Found>>) {
        if let Ok(mut files) = self.0.lock() {
            files.insert(path.to_path_buf(), (stamp, found));
        }
    }

    /// Forgets the files that are gone
    fn retain(&self, seen: HashSet<PathBuf>) {
        if let Ok(mut files) = self.0.lock() {
            files.retain(|path, _| seen.contains(path));
        }
    }
}

impl Search {
    pub fn run(self) -> Vec<Location> {
        let mut found = vec![];
        let mut open: Vec<_> = self.open.iter().collect();
        open.sort_by_key(|(uri, _)| uri.as_str());
        for (uri, text) in open {
            self.add(uri, &self.find(text), &mut found);
        }
        let opened: Vec<PathBuf> = self.open.keys().filter_map(uri_to_path).collect();
        let Some((first, rest)) = self.roots.split_first() else {
            return found;
        };
        let mut walk = ignore::WalkBuilder::new(first);
        rest.iter().for_each(|root| {
            walk.add(root);
        });
        walk.require_git(false);
        let files = Mutex::new(vec![]);
        walk.build_parallel().run(|| {
            Box::new(|entry| {
                if let Ok(entry) = entry
                    && entry.file_type().is_some_and(|t| t.is_file())
                    && self.has_extension(entry.path())
                    && !opened.iter().any(|path| path == entry.path())
                {
                    let found = self.file(entry.path());
                    if let Ok(mut files) = files.lock() {
                        files.push((entry.into_path(), found));
                    }
                }
                WalkState::Continue
            })
        });
        // The threads find files in any order
        let mut files = files.into_inner().unwrap_or_default();
        files.sort_by(|(a, _), (b, _)| a.cmp(b));
        for (path, references) in &files {
            if references.iter().any(|r| self.matches(r))
                && let Some(uri) = path_to_uri(path)
            {
                self.add(&uri, references, &mut found);
            }
        }
        self.cache
            .retain(files.into_iter().map(|(path, _)| path).collect());
        found
    }

    /// A file's references, from the cache while the file is unchanged
    fn file(&self, path: &Path) -> Arc<Vec<Found>> {
        let Ok(metadata) = path.metadata() else {
            return Arc::default();
        };
        let stamp = (metadata.len(), metadata.modified().ok());
        if let Some(found) = self.cache.get(path, stamp) {
            return found;
        }
        let text = read_text(path);
        let found = Arc::new(text.map_or_else(Vec::new, |text| self.find(&text)));
        self.cache.insert(path, stamp, found.clone());
        found
    }

    fn has_extension(&self, path: &Path) -> bool {
        let extension = path.extension().and_then(|e| e.to_str());
        self.extensions.is_empty()
            || extension.is_some_and(|e| {
                self.extensions
                    .iter()
                    .any(|x| x.trim_start_matches('.') == e)
            })
    }

    /// Every reference in a text, whatever it's to
    fn find(&self, text: &str) -> Vec<Found> {
        let index = LineIndex::new(text);
        reference::search(self.library, &self.names, text)
            .into_iter()
            .map(|r| Found {
                range: index.range(r.bytes),
                work: r.work,
                segments: r.segments,
            })
            .collect()
    }

    fn add(&self, uri: &Uri, references: &[Found], found: &mut Vec<Location>) {
        let matching = references.iter().filter(|r| self.matches(r));
        found.extend(matching.map(|r| Location::new(uri.clone(), r.range)));
    }

    fn matches(&self, reference: &Found) -> bool {
        if reference.work != self.work || self.segments.is_empty() {
            return reference.work == self.work;
        }
        let work = &self.library.works[self.work];
        let units = |segments: &[Segment]| -> Vec<_> {
            segments.iter().filter_map(|&s| work.units_of(s)).collect()
        };
        let wanted = units(&self.segments);
        (units(&reference.segments).iter())
            .any(|a| wanted.iter().any(|b| a.start < b.end && b.start < a.end))
    }
}

/// A file's text; none if it's large or binary, which its start says without reading the rest
fn read_text(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    if file.metadata().ok()?.len() > MAX_FILE {
        return None;
    }
    let mut start = vec![];
    file.by_ref().take(1024).read_to_end(&mut start).ok()?;
    if start.contains(&0) {
        return None;
    }
    file.read_to_end(&mut start).ok()?;
    String::from_utf8(start).ok()
}

pub fn uri_to_path(uri: &Uri) -> Option<PathBuf> {
    let encoded = uri.as_str().strip_prefix("file://")?;
    let mut bytes = vec![];
    let mut rest = encoded.as_bytes();
    while let [first, after @ ..] = rest {
        let escaped = (*first == b'%')
            .then(|| std::str::from_utf8(after.get(..2)?).ok())
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        bytes.push(escaped.unwrap_or(*first));
        rest = if escaped.is_some() {
            &after[2..]
        } else {
            after
        };
    }
    let path = String::from_utf8(bytes).ok()?;
    // `file:///C:/notes`
    let path = match path.as_bytes() {
        [b'/', drive, b':', ..] if drive.is_ascii_alphabetic() => &path[1..],
        _ => &path,
    };
    (!path.is_empty()).then(|| PathBuf::from(path))
}

pub fn path_to_uri(path: &Path) -> Option<Uri> {
    let path = path.to_str()?.replace('\\', "/");
    let mut uri = String::from(if path.starts_with('/') {
        "file://"
    } else {
        "file:///"
    });
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~:".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            uri += &format!("%{byte:02X}");
        }
    }
    Uri::from_str(&uri).ok()
}
