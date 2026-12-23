//! The editor's settings: initialization options, or `workspace/didChangeConfiguration`'s

use std::collections::BTreeMap;

use lsp_types::DiagnosticSeverity;
use serde::Deserialize;
use serde_json::Value;

use crate::{names::CustomNames, reference::Format};

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Settings {
    /// What to call works, by their symbolics.dev ids: `{ "lbcf1689": "2LCF" }`
    pub ids: BTreeMap<String, CustomNames>,
    /// Completion suggests only the works in `ids`; the others are still read
    pub only_ids: bool,
    /// Names that an original and its modernized text share (`WCF`) mean the modernized one
    pub modernized: bool,
    pub format: Format,
    /// What a hover shows, in order
    pub hover: Vec<HoverField>,
    /// How many characters of a text hover shows (0 for no limit)
    pub hover_max: usize,
    /// The diagnostic on each reference
    pub reference_diagnostics: ReferenceDiagnostics,
    pub inlay_hints: InlayHints,
    /// Code actions that write a reference's text, by name
    pub templates: BTreeMap<String, Template>,
    /// Whether a work's document lists each paragraph's Scripture proofs
    pub document_proofs: bool,
    /// Where a work's document breaks its lines, in characters (0 for no limit)
    pub document_width: usize,
    /// The extensions searched for references (every text file when empty)
    pub extensions: Vec<String>,
    /// A command (the editor's) to run after completing a work, to suggest its chapters
    pub suggest_command: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HoverField {
    Text,
    Proofs,
    Related,
    Link,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReferenceDiagnostics {
    Info,
    Hint,
    Never,
}

impl ReferenceDiagnostics {
    pub fn severity(self) -> Option<DiagnosticSeverity> {
        match self {
            Self::Info => Some(DiagnosticSeverity::INFORMATION),
            Self::Hint => Some(DiagnosticSeverity::HINT),
            Self::Never => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum InlayHints {
    Never,
    /// How a reference is written in `format`, where that differs
    Changed,
    /// The chapter's title, the question, or how the paragraph starts
    Title,
}

/// What a code action writes for a reference
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Template {
    /// With `{reference}`, `{text}`, `{work}`, and `{url}`
    pub display: String,
    /// Written before each line
    pub line_prefix: String,
    pub action: TemplateAction,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TemplateAction {
    /// On the lines below the reference
    Insert,
    /// In place of the reference's line
    ReplaceLine,
    /// In place of the reference
    Replace,
}

impl Default for Template {
    fn default() -> Self {
        Self {
            display: String::from("{text}"),
            line_prefix: String::new(),
            action: TemplateAction::Insert,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        let quote = Template {
            display: String::from("{text}\n— {reference}"),
            line_prefix: String::from("> "),
            action: TemplateAction::Insert,
        };
        Self {
            ids: BTreeMap::new(),
            only_ids: false,
            modernized: false,
            format: Format::default(),
            hover: vec![
                HoverField::Text,
                HoverField::Proofs,
                HoverField::Related,
                HoverField::Link,
            ],
            hover_max: 4000,
            reference_diagnostics: ReferenceDiagnostics::Hint,
            inlay_hints: InlayHints::Never,
            templates: BTreeMap::from([(String::from("quote"), quote)]),
            document_proofs: true,
            document_width: 80,
            extensions: ["md", "markdown", "txt", "typ", "tex", "org", "rst", "adoc"]
                .map(String::from)
                .to_vec(),
            suggest_command: None,
        }
    }
}

impl Settings {
    /// Reads settings, which may be under a `creed` key
    pub fn read(mut value: Value) -> Result<Self, String> {
        if let Some(nested) = value.get_mut("creed") {
            value = nested.take();
        }
        // Neovim sends an empty table as a list
        if value.is_null() || value.as_array().is_some_and(Vec::is_empty) {
            return Ok(Self::default());
        }
        if let Some(settings) = value.as_object_mut() {
            settings.retain(|key, value| {
                let is_map = matches!(key.as_str(), "ids" | "templates" | "format");
                !(is_map && value.as_array().is_some_and(Vec::is_empty))
            });
        }
        serde_json::from_value(value).map_err(|err| format!("creed-lsp settings: {err}"))
    }
}
