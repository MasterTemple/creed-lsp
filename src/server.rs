//! The language server's answers, one method per request

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use lsp_types::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    complete::{self, Kind, shorten},
    data::{Library, Loc, Segment, Unit, Work},
    document::{self, Document},
    names::Names,
    reference::{self, Reference},
    settings::{HoverField, InlayHints, Settings, Template, TemplateAction},
    text::LineIndex,
    workspace::{Cache, Search},
};

/// `{ "uri": "creed://wlc" }` gives `{ "title", "text" }`: a whole work, for the editor to show
pub const DOCUMENT_REQUEST: &str = "creed/document";
/// No parameters, gives a [`WorkInfo`] for each work
pub const WORKS_REQUEST: &str = "creed/works";
/// `{ "text": "wlc 108" }` gives the `Location` in the work's document, or null
pub const LOCATE_REQUEST: &str = "creed/locate";
/// `{ "text": "wlc 10" }` gives what it can be completed to, as a list of strings
pub const COMPLETE_REQUEST: &str = "creed/complete";
/// `{ "text": "effectual calling" }` gives a [`Found`] for each paragraph with all the words
pub const SEARCH_REQUEST: &str = "creed/search";

#[derive(Deserialize)]
pub struct DocumentParams {
    pub uri: String,
}

#[derive(Deserialize)]
pub struct TextParams {
    pub text: String,
}

#[derive(Serialize)]
pub struct WorkInfo {
    pub id: String,
    /// How it's written in references
    pub name: String,
    pub title: String,
    pub year: Option<u16>,
    pub kind: String,
    pub uri: Uri,
}

#[derive(Serialize)]
pub struct Found {
    pub uri: Uri,
    pub line: u32,
    pub reference: String,
    pub text: String,
}

pub struct Server {
    library: &'static Library,
    names: Arc<Names>,
    settings: Settings,
    documents: HashMap<Uri, String>,
    roots: Vec<PathBuf>,
    /// The workspace's references, under these settings
    cache: Arc<Cache>,
}

/// What's under the cursor: a reference in a note, or a paragraph in a work's document
struct Target {
    work: usize,
    segments: Vec<Segment>,
    range: Option<Range>,
    in_document: bool,
}

fn markdown(value: String) -> MarkupContent {
    MarkupContent {
        kind: MarkupKind::Markdown,
        value,
    }
}

impl Server {
    pub fn new(library: &'static Library, roots: Vec<PathBuf>) -> Self {
        let settings = Settings::default();
        let (names, _) = Names::new(
            library,
            &settings.ids,
            settings.only_ids,
            settings.modernized,
        );
        Self {
            library,
            names: Arc::new(names),
            settings,
            documents: HashMap::new(),
            roots,
            cache: Arc::default(),
        }
    }

    /// Applies the editor's settings. On an error the previous ones stay; ids that no work has
    /// are only warned about
    pub fn configure(&mut self, value: Value) -> Result<(), String> {
        let settings = Settings::read(value)?;
        let (names, unknown) = Names::new(
            self.library,
            &settings.ids,
            settings.only_ids,
            settings.modernized,
        );
        self.names = Arc::new(names);
        self.settings = settings;
        self.cache = Arc::default();
        if unknown.is_empty() {
            return Ok(());
        }
        let known: Vec<&str> = self.library.works.iter().map(|w| w.id.as_str()).collect();
        Err(format!(
            "creed-lsp: no work has the id {} (`ids`); there are {}",
            unknown.join(", "),
            known.join(", ")
        ))
    }

    pub fn capabilities(pull_diagnostics: bool) -> ServerCapabilities {
        ServerCapabilities {
            text_document_sync: Some(TextDocumentSyncKind::FULL.into()),
            completion_provider: Some(CompletionOptions {
                trigger_characters: Some([" ", ".", ":", "-", ",", ";"].map(String::from).to_vec()),
                resolve_provider: Some(true),
                ..CompletionOptions::default()
            }),
            hover_provider: Some(true.into()),
            definition_provider: Some(OneOf::Left(true)),
            declaration_provider: Some(DeclarationCapability::Simple(true)),
            references_provider: Some(OneOf::Left(true)),
            document_symbol_provider: Some(OneOf::Left(true)),
            inlay_hint_provider: Some(OneOf::Left(true)),
            code_action_provider: Some(true.into()),
            document_link_provider: Some(DocumentLinkOptions {
                resolve_provider: None,
                work_done_progress_options: Default::default(),
            }),
            diagnostic_provider: pull_diagnostics.then(|| {
                DiagnosticServerCapabilities::Options(DiagnosticOptions {
                    identifier: Some(String::from("creed")),
                    ..DiagnosticOptions::default()
                })
            }),
            ..ServerCapabilities::default()
        }
    }

    pub fn open(&mut self, uri: Uri, text: String) {
        // Works' documents are the server's own text
        if document::id(uri.as_str()).is_none() {
            self.documents.insert(uri, text);
        }
    }

    pub fn close(&mut self, uri: &Uri) {
        self.documents.remove(uri);
    }

    pub fn open_documents(&self) -> Vec<Uri> {
        self.documents.keys().cloned().collect()
    }

    fn references_in(&self, text: &str) -> Vec<Reference> {
        reference::search(self.library, &self.names, text)
    }

    fn work(&self, index: usize) -> &'static Work {
        &self.library.works[index]
    }

    fn write(&self, work: usize, segments: &[Segment]) -> String {
        self.settings
            .format
            .reference(self.names.display(work), segments)
    }

    fn document(&self, work: &Work) -> Document {
        Document::new(
            work,
            self.settings.document_proofs,
            self.settings.document_width,
        )
    }

    fn work_at(&self, uri: &str) -> Option<usize> {
        let id = document::id(uri)?;
        self.library.works.iter().position(|w| w.id == id)
    }

    fn target(&self, uri: &Uri, position: Position) -> Option<Target> {
        if let Some(work) = self.work_at(uri.as_str()) {
            let document = self.document(self.work(work));
            if document.is_proofs(position.line) {
                return None;
            }
            let loc = document.at(position.line);
            return Some(Target {
                work,
                segments: loc.map(Segment::from).into_iter().collect(),
                range: None,
                in_document: true,
            });
        }
        let text = self.documents.get(uri)?;
        let index = LineIndex::new(text);
        let offset = index.offset(position)?;
        let found = self.references_in(text).into_iter();
        let reference = { found }.find(|r| r.bytes.start <= offset && offset <= r.bytes.end)?;
        Some(Target {
            work: reference.work,
            segments: reference.segments,
            range: Some(index.range(reference.bytes)),
            in_document: false,
        })
    }

    /// The units of segments, those that exist
    fn units(&self, work: &'static Work, segments: &[Segment]) -> Vec<&'static Unit> {
        (segments.iter())
            .filter_map(|&s| work.units_of(s))
            .flat_map(|range| &work.units[range])
            .collect()
    }

    pub fn completion(&self, params: CompletionParams) -> Option<CompletionResponse> {
        let at = params.text_document_position;
        let text = self.documents.get(&at.text_document.uri)?;
        let index = LineIndex::new(text);
        let cursor = index.offset(at.position)?;
        let format = &self.settings.format;
        let items = complete::complete(self.library, &self.names, format, text, cursor)
            .into_iter()
            .enumerate()
            .map(|(i, completion)| {
                let work = self.work(completion.work);
                let description = match completion.last {
                    Some(loc) => complete::describe(work, loc),
                    None => Some(work.title.clone()),
                };
                let suggests = completion.kind == Kind::Work && !work.is_whole();
                let command = (self.settings.suggest_command.clone()).filter(|_| suggests);
                CompletionItem {
                    label: completion.label.clone(),
                    label_details: Some(CompletionItemLabelDetails {
                        detail: None,
                        description,
                    }),
                    kind: Some(match completion.kind {
                        Kind::Work => CompletionItemKind::FOLDER,
                        Kind::Chapter => CompletionItemKind::MODULE,
                        Kind::Unit => CompletionItemKind::REFERENCE,
                    }),
                    // What was typed, for editors that match it from its start, then the label,
                    // for those that match the last word
                    filter_text: Some(format!(
                        "{} {}",
                        &text[completion.range.clone()],
                        completion.label
                    )),
                    sort_text: Some(format!("{i:05}")),
                    data: Some(json!({
                        "work": work.id,
                        "places": self.settings.format.segments(&completion.segments),
                    })),
                    text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                        range: index.range(completion.range),
                        new_text: completion.text,
                    })),
                    command: command.map(|command| Command {
                        title: String::from("Suggest"),
                        command,
                        arguments: None,
                    }),
                    ..CompletionItem::default()
                }
            })
            .collect();
        // Incomplete, so the editor asks again as you type instead of filtering this list
        Some(CompletionResponse::List(CompletionList {
            is_incomplete: true,
            items,
        }))
    }

    /// Adds the text to a completion
    pub fn resolve(&self, mut item: CompletionItem) -> CompletionItem {
        let text = item.data.as_ref().and_then(|data| {
            let id = data.get("work")?.as_str()?;
            let work = self.library.works.iter().position(|w| w.id == id)?;
            let places = data.get("places")?.as_str()?;
            let segments = reference::parse_places(self.library, &self.names, work, places);
            Some(self.describe(work, &segments.unwrap_or_default(), true))
        });
        item.documentation = text.map(|text| Documentation::MarkupContent(markdown(text)));
        item
    }

    pub fn hover(&self, params: HoverParams) -> Option<Hover> {
        let at = params.text_document_position_params;
        let target = self.target(&at.text_document.uri, at.position)?;
        let work = self.work(target.work);
        let missing = (target.segments.iter())
            .find_map(|&s| work.problem(s, self.names.display(target.work)));
        let text = match missing {
            Some(missing) => format!(
                "**{}**\n\n{missing}",
                self.write(target.work, &target.segments)
            ),
            None => self.describe(target.work, &target.segments, !target.in_document),
        };
        Some(Hover {
            contents: HoverContents::Markup(markdown(text)),
            range: target.range,
        })
    }

    /// A reference in Markdown: its text, proofs, and relations (as the `hover` setting says),
    /// or what a work is
    fn describe(&self, index: usize, segments: &[Segment], with_text: bool) -> String {
        let work = self.work(index);
        let year = work.year.map(|y| format!(" ({y})")).unwrap_or_default();
        let units = self.units(work, segments);
        let mut parts = vec![];
        if segments.is_empty() {
            parts.push(format!("**{}**{year}", work.title));
            parts.extend(work.edition.as_ref().map(|e| format!("*{e}*")));
        } else {
            parts.push(format!(
                "**{}** · {}{year}",
                self.write(index, segments),
                work.title
            ));
        }
        for field in &self.settings.hover {
            match field {
                HoverField::Text if with_text => match segments {
                    [] => parts.push(self.overview(work)),
                    _ => parts.push(self.limit(self.passage(work, &units, true))),
                },
                HoverField::Text => {}
                HoverField::Proofs => {
                    if let [unit] = units[..]
                        && !unit.proofs.is_empty()
                    {
                        parts.push(format!("*Proofs:* {}", document::proofs(&unit.proofs)));
                    }
                }
                HoverField::Related => {
                    if let [unit] = units[..] {
                        let related = self.related(work, unit);
                        if !related.is_empty() {
                            parts.push(format!("*Related:* {}", related.join(" · ")));
                        }
                    }
                }
                HoverField::Link => {
                    let unit = units.first().copied();
                    parts.push(format!("[symbolics.dev]({})", work.url(unit)));
                }
            }
        }
        parts.join("\n\n")
    }

    /// The same teaching in other works, but not in another spelling of this one
    fn related(&self, work: &Work, unit: &Unit) -> Vec<String> {
        (self.library.works.iter().enumerate())
            .filter(|(i, other)| {
                let is_spelling = other.modernized.is_some() != self.settings.modernized
                    && (other.modernized.is_some()
                        || self
                            .library
                            .works
                            .iter()
                            .any(|w| w.modernized.as_ref() == Some(&other.id)));
                let is_same = other.modernized.as_ref() == Some(&work.id)
                    || work.modernized.as_ref() == Some(&other.id);
                self.names.is_enabled(*i) && !is_spelling && !is_same
            })
            .filter_map(|(i, other)| {
                let ids = unit.related.get(&other.id)?;
                let places = ids.join(if other.has_chapters() { "; " } else { ", " });
                let segments = reference::parse_places(self.library, &self.names, i, &places)?;
                Some(self.write(i, &segments))
            })
            .collect()
    }

    /// A whole work's text (an undivided creed's), or what's in it
    fn overview(&self, work: &Work) -> String {
        if let Some(text) = &work.text {
            return self.limit(text.clone());
        }
        if !work.has_chapters() {
            let what = if work.kind == "catechism" {
                "questions"
            } else {
                "clauses"
            };
            return format!("{} {what}", work.units.len());
        }
        let chapters = work
            .chapters
            .iter()
            .map(|c| format!("{}. {}", c.number, c.title));
        chapters.collect::<Vec<_>>().join("\n")
    }

    /// Units' text, with their numbers when there are several
    fn passage(&self, work: &Work, units: &[&Unit], markdown: bool) -> String {
        let bold = if markdown { "**" } else { "" };
        let mut parts = vec![];
        let mut chapter = 0;
        for unit in units {
            if markdown
                && unit.chapter != chapter
                && let Some(heading) = work.chapter(unit.chapter)
            {
                parts.push(format!("*{}. {}*", heading.number, heading.title));
            }
            chapter = unit.chapter;
            let number = match units.len() {
                1 => String::new(),
                _ => format!("{}. ", unit.id())
                    .replace(". ", if unit.chapter == 0 { ". " } else { " " }),
            };
            match &unit.question {
                Some(question) => {
                    parts.push(format!("{bold}{number}{question}{bold}"));
                    parts.push(unit.text.clone());
                }
                None if number.is_empty() => parts.push(unit.text.clone()),
                None => parts.push(format!("{bold}{}{bold} {}", number.trim_end(), unit.text)),
            }
        }
        parts.join("\n\n")
    }

    fn limit(&self, text: String) -> String {
        let max = self.settings.hover_max;
        match text.char_indices().nth(max) {
            Some((end, _)) if max > 0 => {
                let cut = text[..end].rfind(char::is_whitespace).unwrap_or(end);
                format!("{} …", text[..cut].trim_end())
            }
            _ => text,
        }
    }

    pub fn definition(&self, params: GotoDefinitionParams) -> Option<Location> {
        let at = params.text_document_position_params;
        let target = self.target(&at.text_document.uri, at.position)?;
        // Already there
        if target.in_document {
            return None;
        }
        let first = target.segments.first().map(|s| s.start);
        self.location(target.work, first)
    }

    /// Where a place is in its work's document; none if it doesn't exist
    fn location(&self, index: usize, loc: Option<Loc>) -> Option<Location> {
        let work = self.work(index);
        if loc.is_some_and(|loc| work.find(loc).is_none()) {
            return None;
        }
        let start = Position::new(self.document(work).line_of(loc), 0);
        Some(Location::new(document::uri(work), Range::new(start, start)))
    }

    /// The search that answers go to references; it reads the workspace, so it runs elsewhere
    pub fn references(&self, params: ReferenceParams) -> Option<Search> {
        let at = params.text_document_position;
        let target = self.target(&at.text_document.uri, at.position)?;
        Some(Search {
            library: self.library,
            names: self.names.clone(),
            work: target.work,
            segments: target.segments,
            roots: self.roots.clone(),
            extensions: self.settings.extensions.clone(),
            open: self.documents.clone(),
            cache: self.cache.clone(),
        })
    }

    pub fn diagnostics(&self, uri: &Uri) -> Vec<Diagnostic> {
        let Some(text) = self.documents.get(uri) else {
            return vec![];
        };
        let index = LineIndex::new(text);
        let mut diagnostics = vec![];
        for reference in self.references_in(text) {
            if reference.segments.is_empty() {
                continue;
            }
            let work = self.work(reference.work);
            let range = index.range(reference.bytes.clone());
            let mut add = |severity, code: &str, message| {
                diagnostics.push(Diagnostic {
                    range,
                    severity: Some(severity),
                    code: Some(NumberOrString::String(code.into())),
                    source: Some(String::from("creed")),
                    message,
                    ..Diagnostic::default()
                });
            };
            let name = self.names.display(reference.work);
            let problems: Vec<String> = (reference.segments.iter())
                .filter_map(|&s| work.problem(s, name))
                .collect();
            if !problems.is_empty() {
                let written = self.write(reference.work, &reference.segments);
                let message = format!("{written} does not exist: {}", problems.join("; "));
                add(DiagnosticSeverity::WARNING, "missing", message);
            } else if let Some(severity) = self.settings.reference_diagnostics.severity() {
                add(severity, "reference", self.summary(&reference));
            }
        }
        diagnostics
    }

    /// A reference and what it's about: `WLC 1: What is the chief and highest end of man?`
    fn summary(&self, reference: &Reference) -> String {
        let written = self.write(reference.work, &reference.segments);
        let first = reference.segments.first();
        let about = first.and_then(|s| complete::describe(self.work(reference.work), s.start));
        about.map_or(written.clone(), |about| format!("{written}: {about}"))
    }

    pub fn inlay_hints(&self, params: InlayHintParams) -> Option<Vec<InlayHint>> {
        let text = self.documents.get(&params.text_document.uri)?;
        let index = LineIndex::new(text);
        let hints = self
            .references_in(text)
            .into_iter()
            .filter_map(|reference| {
                let work = self.work(reference.work);
                let range = index.range(reference.bytes.clone());
                let is_shown = range.end >= params.range.start && range.start <= params.range.end;
                let exists = !reference.segments.is_empty()
                    && reference
                        .segments
                        .iter()
                        .all(|&s| work.units_of(s).is_some());
                if !is_shown || !exists {
                    return None;
                }
                let label = match self.settings.inlay_hints {
                    InlayHints::Never => return None,
                    InlayHints::Changed => {
                        let written = self.write(reference.work, &reference.segments);
                        (written != text[reference.bytes]).then_some(written)?
                    }
                    InlayHints::Title => complete::describe(work, reference.segments[0].start)?,
                };
                Some(InlayHint {
                    position: range.end,
                    label: InlayHintLabel::String(label),
                    kind: None,
                    text_edits: None,
                    tooltip: None,
                    padding_left: Some(true),
                    padding_right: None,
                    data: None,
                })
            });
        Some(hints.collect())
    }

    /// The references in a note, or the chapters and questions of a work's document
    #[allow(deprecated)] // `DocumentSymbol::deprecated` must be given
    pub fn symbols(&self, uri: &Uri) -> Option<Vec<DocumentSymbol>> {
        let symbol = |name, kind, range| DocumentSymbol {
            name,
            detail: None,
            kind,
            tags: None,
            deprecated: None,
            range,
            selection_range: range,
            children: None,
        };
        if let Some(index) = self.work_at(uri.as_str()) {
            let work = self.work(index);
            let document = self.document(work);
            let at = |loc| {
                let start = Position::new(document.line_of(Some(loc)), 0);
                Range::new(start, start)
            };
            let chapters = work.chapters.iter().map(|c| {
                let loc = Loc {
                    chapter: c.number,
                    number: None,
                };
                symbol(
                    format!("{}. {}", c.number, c.title),
                    SymbolKind::MODULE,
                    at(loc),
                )
            });
            let units = work.units.iter().filter(|u| u.chapter == 0).map(|u| {
                let loc = Loc {
                    chapter: 0,
                    number: Some(u.number),
                };
                let about = u.question.clone().unwrap_or_else(|| shorten(&u.text, 60));
                symbol(
                    format!("{}. {about}", u.number),
                    SymbolKind::STRING,
                    at(loc),
                )
            });
            return Some(chapters.chain(units).collect());
        }
        let text = self.documents.get(uri)?;
        let index = LineIndex::new(text);
        let symbols = self.references_in(text).into_iter().map(|reference| {
            let range = index.range(reference.bytes.clone());
            symbol(
                self.write(reference.work, &reference.segments),
                SymbolKind::STRING,
                range,
            )
        });
        Some(symbols.collect())
    }

    /// Each reference's page on symbolics.dev
    pub fn links(&self, uri: &Uri) -> Option<Vec<DocumentLink>> {
        let text = self.documents.get(uri)?;
        let index = LineIndex::new(text);
        let links = self
            .references_in(text)
            .into_iter()
            .filter_map(|reference| {
                let work = self.work(reference.work);
                let unit = self.units(work, &reference.segments).first().copied();
                if unit.is_none() && !work.is_whole() {
                    return None;
                }
                Some(DocumentLink {
                    range: index.range(reference.bytes),
                    target: work.url(unit).parse().ok(),
                    tooltip: Some(String::from("Open on symbolics.dev")),
                    data: None,
                })
            });
        Some(links.collect())
    }

    /// Reformats the references in the range, and writes the first one's text (the `templates`)
    pub fn code_actions(&self, params: CodeActionParams) -> Option<Vec<CodeAction>> {
        let uri = &params.text_document.uri;
        let text = self.documents.get(uri)?;
        let index = LineIndex::new(text);
        let start = index.offset(params.range.start)?;
        let end = index.offset(params.range.end)?;
        let action = |title, kind, edits| CodeAction {
            title,
            kind: Some(kind),
            edit: Some(WorkspaceEdit::new(HashMap::from([(uri.clone(), edits)]))),
            ..CodeAction::default()
        };
        let all = self.references_in(text);
        let here = (all.iter()).find(|r| r.bytes.start <= end && start <= r.bytes.end)?;
        let reformat = |r: &Reference| {
            let written = self.write(r.work, &r.segments);
            let differs = !r.segments.is_empty() && written != text[r.bytes.clone()];
            differs.then(|| TextEdit::new(index.range(r.bytes.clone()), written))
        };
        let mut actions = vec![];
        if let Some(edit) = reformat(here) {
            let title = format!("Reformat as \"{}\"", edit.new_text);
            actions.push(action(title, CodeActionKind::REFACTOR_REWRITE, vec![edit]));
        }
        let edits: Vec<TextEdit> = all.iter().filter_map(reformat).collect();
        if edits.len() > 1 {
            let title = format!("Reformat all {} creed references in this file", edits.len());
            actions.push(action(title, CodeActionKind::REFACTOR_REWRITE, edits));
        }
        for (name, template) in &self.settings.templates {
            let Some(filled) = self.fill(template, here) else {
                continue;
            };
            let line = index.line(index.position(here.bytes.start).line as usize)?;
            let (title, bytes, new_text) = match template.action {
                TemplateAction::Insert => (
                    format!("Insert {name}"),
                    line.end..line.end,
                    format!("\n{filled}"),
                ),
                TemplateAction::ReplaceLine => (format!("Replace line with {name}"), line, filled),
                TemplateAction::Replace => {
                    (format!("Replace with {name}"), here.bytes.clone(), filled)
                }
            };
            let edit = TextEdit::new(index.range(bytes), new_text);
            actions.push(action(title, CodeActionKind::REFACTOR, vec![edit]));
        }
        Some(actions)
    }

    /// What a template writes for a reference; none if it has no text
    fn fill(&self, template: &Template, reference: &Reference) -> Option<String> {
        let work = self.work(reference.work);
        let units = self.units(work, &reference.segments);
        let text = match &work.text {
            Some(text) => text.clone(),
            None if units.is_empty() => return None,
            None => self.passage(work, &units, false),
        };
        // `{text}` last: the others aren't looked for in it
        let filled = (template.display)
            .replace(
                "{reference}",
                &self.write(reference.work, &reference.segments),
            )
            .replace("{work}", &work.title)
            .replace("{url}", &work.url(units.first().copied()))
            .replace("{text}", &text);
        let prefix = &template.line_prefix;
        let lines = filled
            .lines()
            .map(|line| format!("{prefix}{line}").trim_end().to_string());
        Some(lines.collect::<Vec<_>>().join("\n"))
    }

    pub fn whole_document(&self, uri: &str) -> Option<Value> {
        let work = self.work(self.work_at(uri)?);
        Some(json!({ "title": work.title, "text": self.document(work).text }))
    }

    pub fn works(&self) -> Vec<WorkInfo> {
        (self.library.works.iter().enumerate())
            .filter(|(i, _)| self.names.is_enabled(*i))
            .map(|(i, work)| WorkInfo {
                id: work.id.clone(),
                name: self.names.display(i).to_string(),
                title: work.title.clone(),
                year: work.year,
                kind: work.kind.clone(),
                uri: document::uri(work),
            })
            .collect()
    }

    /// The work a text starts with (even one that needs a number in prose), and the rest of it
    fn leading_work<'a>(&self, text: &'a str) -> Option<(usize, &'a str)> {
        let text = text.trim();
        let name = self.names.match_at(text, 0)?;
        Some((name.work, &text[name.end..]))
    }

    pub fn locate(&self, text: &str) -> Option<Location> {
        let (work, rest) = self.leading_work(text)?;
        if rest.trim().is_empty() {
            return self.location(work, None);
        }
        let segments = reference::parse_places(self.library, &self.names, work, rest)?;
        self.location(work, Some(segments.first()?.start))
    }

    pub fn complete_text(&self, text: &str) -> Vec<String> {
        let format = &self.settings.format;
        let found = complete::complete(self.library, &self.names, format, text, text.len());
        found.into_iter().map(|c| c.label).collect()
    }

    /// The units with every word (or `"phrase"`), ignoring case, in every work or the one the
    /// query starts with (`wlc effectual calling`)
    pub fn search(&self, query: &str) -> Vec<Found> {
        let (only, words) = match self.leading_work(query) {
            Some((work, rest)) if rest.starts_with(' ') => (Some(work), rest),
            _ => (None, query),
        };
        let fold = |text: &str| text.to_lowercase().replace('’', "'");
        let words: Vec<String> = (fold(words).split('"').enumerate())
            .flat_map(|(i, part)| match i % 2 {
                1 => vec![part.trim().to_string()],
                _ => part.split_whitespace().map(String::from).collect(),
            })
            .filter(|word| !word.is_empty())
            .collect();
        let mut found = vec![];
        if words.is_empty() {
            return found;
        }
        let has_words = |text: &str| {
            let text = fold(text);
            words.iter().all(|word| text.contains(word.as_str()))
        };
        for (i, work) in self.library.works.iter().enumerate() {
            // Not a text and its other spelling both
            let is_other = match self.settings.modernized {
                false => work.modernized.is_some(),
                true => {
                    (self.library.works.iter()).any(|w| w.modernized.as_ref() == Some(&work.id))
                }
            };
            if !only.map_or(self.names.is_enabled(i) && !is_other, |only| only == i) {
                continue;
            }
            let document = self.document(work);
            let mut add = |loc: Option<Loc>, text: String| {
                let segments: Vec<Segment> = loc.map(Segment::from).into_iter().collect();
                found.push(Found {
                    uri: document::uri(work),
                    line: document.line_of(loc),
                    reference: self.write(i, &segments),
                    text,
                });
            };
            if let Some(text) = work.text.as_ref().filter(|text| has_words(text)) {
                add(None, text.replace('\n', " "));
            }
            for unit in &work.units {
                let text = match &unit.question {
                    Some(question) => format!("{question} {}", unit.text),
                    None => unit.text.clone(),
                };
                if has_words(&text) {
                    let loc = Loc {
                        chapter: unit.chapter,
                        number: Some(unit.number),
                    };
                    add(Some(loc), text.replace('\n', " "));
                }
            }
        }
        found
    }
}
