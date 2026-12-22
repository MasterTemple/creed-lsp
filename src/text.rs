//! Converting between bytes and LSP positions, whose columns are UTF-16

use std::ops::Range;

use lsp_types::Position;

pub struct LineIndex<'a> {
    text: &'a str,
    /// Where each line starts
    lines: Vec<usize>,
}

impl<'a> LineIndex<'a> {
    pub fn new(text: &'a str) -> Self {
        let breaks = text.match_indices('\n').map(|(i, _)| i + 1);
        Self {
            text,
            lines: std::iter::once(0).chain(breaks).collect(),
        }
    }

    pub fn position(&self, byte: usize) -> Position {
        let line = self.lines.partition_point(|&start| start <= byte) - 1;
        let before = &self.text[self.lines[line]..byte];
        // Counting is slow in a long line
        let column = match before.is_ascii() {
            true => before.len(),
            false => before.encode_utf16().count(),
        };
        Position::new(line as u32, column as u32)
    }

    pub fn range(&self, bytes: Range<usize>) -> lsp_types::Range {
        lsp_types::Range::new(self.position(bytes.start), self.position(bytes.end))
    }

    /// The byte a position is at; the end of its line if it's past that
    pub fn offset(&self, position: Position) -> Option<usize> {
        let line = self.line(position.line as usize)?;
        let mut column = 0;
        for (i, c) in self.text[line.clone()].char_indices() {
            if column >= position.character as usize {
                return Some(line.start + i);
            }
            column += c.len_utf16();
        }
        Some(line.end)
    }

    /// A line's bytes, without its line break
    pub fn line(&self, line: usize) -> Option<Range<usize>> {
        let start = *self.lines.get(line)?;
        let end = self.lines.get(line + 1).copied().unwrap_or(self.text.len());
        let text = self.text[start..end].trim_end_matches(['\n', '\r']);
        Some(start..start + text.len())
    }
}
