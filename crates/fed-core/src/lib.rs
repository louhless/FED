//! UI-independent editor model. All positions are Unicode scalar indices in a rope.
pub mod files;

use ropey::Rope;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

pub use ropey;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
}

impl Selection {
    pub fn range(self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }
    pub fn is_empty(self) -> bool {
        self.anchor == self.head
    }
    pub fn caret(index: usize) -> Self {
        Self {
            anchor: index,
            head: index,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    CrLf,
}

impl LineEnding {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Lf => "LF",
            Self::CrLf => "CRLF",
        }
    }
}

#[derive(Clone)]
struct Snapshot {
    text: Rope,
    selection: Selection,
    state: u64,
}

/// Undo uses cheap, structurally shared rope snapshots, never a full String per keystroke.
pub struct Document {
    text: Rope,
    pub selection: Selection,
    pub line_ending: LineEnding,
    pub bom: bool,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    state: u64,
    next_state: u64,
    saved_state: u64,
    revision: u64,
}

impl Default for Document {
    fn default() -> Self {
        Self::from_rope(Rope::new())
    }
}

impl Document {
    pub fn new(text: &str) -> Self {
        Self::from_rope(Rope::from_str(text))
    }
    pub fn from_rope(text: Rope) -> Self {
        let line_ending = if text.chars().take(8192).collect::<String>().contains("\r\n") {
            LineEnding::CrLf
        } else {
            LineEnding::Lf
        };
        Self {
            text,
            selection: Selection::default(),
            line_ending,
            bom: false,
            undo: Vec::new(),
            redo: Vec::new(),
            state: 0,
            next_state: 1,
            saved_state: 0,
            revision: 0,
        }
    }
    pub fn rope(&self) -> &Rope {
        &self.text
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn state_id(&self) -> u64 {
        self.state
    }
    pub fn is_dirty(&self) -> bool {
        self.state != self.saved_state
    }
    pub fn mark_saved(&mut self, state: u64) {
        self.saved_state = state;
    }
    pub fn mark_unsaved(&mut self) {
        self.saved_state = u64::MAX;
    }
    pub fn len(&self) -> usize {
        self.text.len_chars()
    }
    pub fn is_empty(&self) -> bool {
        self.text.len_chars() == 0
    }
    pub fn line_count(&self) -> usize {
        self.text.len_lines()
    }
    pub fn line(&self, index: usize) -> String {
        self.text
            .line(index.min(self.line_count() - 1))
            .to_string()
            .trim_end_matches(['\r', '\n'])
            .to_owned()
    }
    pub fn position(&self, index: usize) -> (usize, usize) {
        let index = index.min(self.len());
        let line = self.text.char_to_line(index);
        (line, index - self.text.line_to_char(line))
    }
    pub fn index(&self, line: usize, column: usize) -> usize {
        let line = line.min(self.line_count() - 1);
        let slice = self.text.line(line);
        let mut len = slice.len_chars();
        while len > 0 && matches!(slice.char(len - 1), '\n' | '\r') {
            len -= 1;
        }
        self.text.line_to_char(line) + column.min(len)
    }
    pub fn set_cursor(&mut self, index: usize, extend: bool) {
        self.selection.head = index.min(self.len());
        if !extend {
            self.selection.anchor = self.selection.head;
        }
    }
    pub fn selected_text(&self) -> String {
        self.text.slice(self.selection.range()).to_string()
    }
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            text: self.text.clone(),
            selection: self.selection,
            state: self.state,
        }
    }
    fn push_undo(&mut self) {
        self.undo.push(self.snapshot());
        if self.undo.len() > 512 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
    fn checkpoint(&mut self) {
        self.push_undo();
        self.state = self.next_state;
        self.next_state += 1;
        self.revision += 1;
    }
    fn restore(&mut self, snapshot: Snapshot) {
        self.text = snapshot.text;
        self.selection = snapshot.selection;
        self.state = snapshot.state;
        self.revision += 1;
    }
    pub fn undo(&mut self) {
        if let Some(previous) = self.undo.pop() {
            self.redo.push(self.snapshot());
            self.restore(previous);
        }
    }
    /// Oldest first, excluding the live document and any redo entries.
    pub fn history_len(&self) -> usize {
        self.undo.len()
    }

    pub fn history_text(&self, index: usize) -> Option<&Rope> {
        self.undo.get(index).map(|s| &s.text)
    }

    pub fn saved_history_index(&self) -> Option<usize> {
        self.undo.iter().rposition(|s| s.state == self.saved_state)
    }

    /// Revisit an earlier state as one undoable edit. Its identity matters for
    /// dirty tracking, including a save completing while the preview is open.
    pub fn rewind(&mut self, index: usize) -> bool {
        let Some(target) = self.undo.get(index).cloned() else {
            return false;
        };
        self.push_undo();
        self.restore(target);
        true
    }
    pub fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(self.snapshot());
            self.restore(next);
        }
    }
    pub fn replace(&mut self, range: Range<usize>, text: &str) {
        assert!(range.start <= range.end && range.end <= self.len());
        if range.is_empty() && text.is_empty() {
            return;
        }
        self.checkpoint();
        self.text.remove(range.clone());
        self.text.insert(range.start, text);
        self.selection = Selection::caret(range.start + text.chars().count());
    }
    pub fn insert(&mut self, text: &str) {
        self.replace(self.selection.range(), text);
    }
    pub fn paste(&mut self, text: &str) {
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        self.insert(&normalized.replace('\n', self.line_ending.as_str()));
    }
    pub fn previous_grapheme(&self, index: usize) -> usize {
        if index == 0 {
            return 0;
        }
        // Work on one line (plus its preceding newline), so movement never copies a document.
        let line = self.text.char_to_line(index.min(self.len()));
        let start = if index == self.text.line_to_char(line) && line > 0 {
            self.text.line_to_char(line - 1)
        } else {
            self.text.line_to_char(line)
        };
        let prefix = self.text.slice(start..index).to_string();
        start
            + prefix
                .graphemes(true)
                .rev()
                .skip(1)
                .map(|g| g.chars().count())
                .sum::<usize>()
    }
    pub fn next_grapheme(&self, index: usize) -> usize {
        if index >= self.len() {
            return self.len();
        }
        let line = self.text.char_to_line(index);
        let end = if line + 1 < self.line_count() {
            self.text.line_to_char(line + 1)
        } else {
            self.len()
        };
        let suffix = self.text.slice(index..end).to_string();
        index
            + suffix
                .graphemes(true)
                .next()
                .map_or(1, |g| g.chars().count())
    }
    pub fn backspace(&mut self) {
        let mut range = self.selection.range();
        if range.is_empty() {
            range.start = self.previous_grapheme(range.start);
        }
        self.replace(range, "");
    }
    pub fn delete_forward(&mut self) {
        let mut range = self.selection.range();
        if range.is_empty() {
            range.end = self.next_grapheme(range.end);
        }
        self.replace(range, "");
    }
    pub fn newline(&mut self, tab_width: usize, spaces: bool) {
        let (line, col) = self.position(self.selection.range().start);
        let before: String = self.line(line).chars().take(col).collect();
        let indent: String = before
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        let extra = if before.trim_end().ends_with(['{', '[', '(', ':']) {
            if spaces {
                " ".repeat(tab_width)
            } else {
                "\t".to_owned()
            }
        } else {
            String::new()
        };
        self.insert(&format!("{}{}{}", self.line_ending.as_str(), indent, extra));
    }
    pub fn type_text(&mut self, text: &str, auto_pairs: bool) {
        if auto_pairs && text.chars().count() == 1 {
            let closing = match text {
                "(" => Some(')'),
                "[" => Some(']'),
                "{" => Some('}'),
                "\"" => Some('"'),
                "'" => Some('\''),
                _ => None,
            };
            let at = self.selection.head;
            if self.selection.is_empty()
                && matches!(text, ")" | "]" | "}" | "\"" | "'")
                && at < self.len()
                && self.text.char(at).to_string() == text
            {
                self.set_cursor(at + 1, false);
                return;
            }
            if let Some(close) = closing {
                let range = self.selection.range();
                let selected = self.selected_text();
                // Do not pair quotes in the middle of identifiers.
                let in_word = matches!(text, "\"" | "'")
                    && at > 0
                    && self.text.char(at - 1).is_alphanumeric();
                if !in_word {
                    self.replace(range.clone(), &format!("{text}{selected}{close}"));
                    self.selection = if selected.is_empty() {
                        Selection::caret(range.start + 1)
                    } else {
                        Selection {
                            anchor: range.start + 1,
                            head: range.start + 1 + selected.chars().count(),
                        }
                    };
                    return;
                }
            }
        }
        self.insert(text);
    }
    fn selected_lines(&self) -> Range<usize> {
        let r = self.selection.range();
        let first = self.position(r.start).0;
        let (last, col) = self.position(r.end);
        first..if last > first && col == 0 {
            last
        } else {
            last + 1
        }
    }
    pub fn indent(&mut self, width: usize, spaces: bool, outdent: bool) {
        let lines = self.selected_lines();
        if self.selection.is_empty() && !outdent {
            let col = self.position(self.selection.head).1;
            self.insert(&if spaces {
                " ".repeat(width - col % width)
            } else {
                "\t".to_owned()
            });
            return;
        }
        let start = self.text.line_to_char(lines.start);
        let end = if lines.end < self.line_count() {
            self.text.line_to_char(lines.end)
        } else {
            self.len()
        };
        let mut replacement = String::new();
        for i in lines {
            let line = self.text.line(i).to_string();
            if outdent {
                let remove = if line.starts_with('\t') {
                    1
                } else {
                    line.chars().take(width).take_while(|c| *c == ' ').count()
                };
                replacement.extend(line.chars().skip(remove));
            } else {
                replacement.push_str(&if spaces {
                    " ".repeat(width)
                } else {
                    "\t".to_owned()
                });
                replacement.push_str(&line);
            }
        }
        self.replace(start..end, &replacement);
        self.selection = Selection {
            anchor: start,
            head: start + replacement.chars().count(),
        };
    }
    pub fn toggle_comment(&mut self, prefix: &str) {
        let lines = self.selected_lines();
        let start = self.text.line_to_char(lines.start);
        let end = if lines.end < self.line_count() {
            self.text.line_to_char(lines.end)
        } else {
            self.len()
        };
        let remove = lines
            .clone()
            .all(|i| self.line(i).trim_start().starts_with(prefix));
        let mut output = String::new();
        for i in lines {
            let line = self.text.line(i).to_string();
            let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
            output.push_str(&line[..indent]);
            let rest = &line[indent..];
            if remove {
                let rest = rest.strip_prefix(prefix).unwrap_or(rest);
                output.push_str(rest.strip_prefix(' ').unwrap_or(rest));
            } else {
                output.push_str(prefix);
                output.push(' ');
                output.push_str(rest);
            }
        }
        self.replace(start..end, &output);
        self.selection = Selection {
            anchor: start,
            head: start + output.chars().count(),
        };
    }
    pub fn duplicate_lines(&mut self) {
        let lines = self.selected_lines();
        let start = self.text.line_to_char(lines.start);
        let end = if lines.end < self.line_count() {
            self.text.line_to_char(lines.end)
        } else {
            self.len()
        };
        let mut text = self.text.slice(start..end).to_string();
        if !text.ends_with('\n') {
            text.insert_str(0, self.line_ending.as_str());
        }
        self.replace(end..end, &text);
    }
    pub fn move_lines(&mut self, down: bool) {
        let lines = self.selected_lines();
        if (!down && lines.start == 0) || (down && lines.end >= self.line_count()) {
            return;
        }
        let start_line = if down { lines.start } else { lines.start - 1 };
        let end_line = if down { lines.end + 1 } else { lines.end };
        let start = self.text.line_to_char(start_line);
        let end = if end_line < self.line_count() {
            self.text.line_to_char(end_line)
        } else {
            self.len()
        };
        let mut content: Vec<_> = (start_line..end_line).map(|i| self.line(i)).collect();
        if down {
            content.rotate_right(1);
        } else {
            content.rotate_left(1);
        }
        let trailing = self.text.slice(start..end).to_string().ends_with('\n');
        let mut text = content.join(self.line_ending.as_str());
        if trailing {
            text.push_str(self.line_ending.as_str());
        }
        let (old_line, old_col) = self.position(self.selection.head);
        self.replace(start..end, &text);
        let line = if down { old_line + 1 } else { old_line - 1 };
        self.set_cursor(self.index(line, old_col), false);
    }
    pub fn find_next(
        &self,
        needle: &str,
        from: usize,
        case_sensitive: bool,
    ) -> Option<Range<usize>> {
        if needle.is_empty() {
            return None;
        }
        // Search each line without allocating a second document. Multiline needles use a rope iterator.
        let needle: Vec<char> = needle.chars().collect();
        let matches =
            |a: char, b: char| a == b || (!case_sensitive && a.to_lowercase().eq(b.to_lowercase()));
        let from = from.min(self.len());
        for range in [from..self.len(), 0..from] {
            let mut chars = self.text.chars_at(range.start);
            for i in range {
                let mut candidate = chars.clone();
                if needle
                    .iter()
                    .all(|expected| candidate.next().is_some_and(|c| matches(c, *expected)))
                {
                    return Some(i..i + needle.len());
                }
                chars.next();
            }
        }
        None
    }
    pub fn replace_all(&mut self, needle: &str, replacement: &str, case_sensitive: bool) -> usize {
        let mut ranges = Vec::new();
        let mut from = 0;
        while let Some(range) = self.find_next(needle, from, case_sensitive) {
            if range.start < from {
                break;
            }
            from = range.end;
            ranges.push(range);
            if from >= self.len() {
                break;
            }
        }
        if ranges.is_empty() {
            return 0;
        }
        self.checkpoint();
        for range in ranges.iter().rev() {
            self.text.remove(range.clone());
            self.text.insert(range.start, replacement);
        }
        self.selection = Selection::caret(ranges[0].start + replacement.chars().count());
        ranges.len()
    }
    pub fn matching_bracket(&self) -> Option<(usize, usize)> {
        let head = self.selection.head;
        let at = [Some(head).filter(|i| *i < self.len()), head.checked_sub(1)]
            .into_iter()
            .flatten()
            .find(|i| "()[]{}".contains(self.text.char(*i)))?;
        let c = self.text.char(at);
        let (other, forward) = match c {
            '(' => (')', true),
            '[' => (']', true),
            '{' => ('}', true),
            ')' => ('(', false),
            ']' => ('[', false),
            '}' => ('{', false),
            _ => return None,
        };
        let mut depth = 0;
        let chars = if forward {
            self.text.chars_at(at + 1)
        } else {
            self.text.chars_at(at).reversed()
        };
        for (offset, next) in chars.take(100_000).enumerate() {
            let i = if forward {
                at + offset + 1
            } else {
                at - offset - 1
            };
            if next == c {
                depth += 1;
            }
            if next == other {
                if depth == 0 {
                    return Some((at, i));
                }
                depth -= 1;
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rewind_preserves_saved_identity_selection_and_redo() {
        let mut doc = Document::new("one\r\n🍎");
        doc.bom = true;
        doc.selection = Selection { anchor: 6, head: 5 };
        doc.insert("two");
        let saved = doc.state_id();
        doc.insert("!");
        doc.mark_saved(saved);
        let rev = doc.revision();
        assert_eq!(doc.history_text(0).unwrap(), "one\r\n🍎");
        assert_eq!(doc.saved_history_index(), Some(1));
        assert!(!doc.rewind(2));
        assert_eq!(doc.revision(), rev);
        assert!(doc.rewind(1));
        assert!(!doc.is_dirty());
        assert_eq!(doc.revision(), rev + 1);
        doc.undo();
        assert_eq!(doc.rope(), "one\r\ntwo!");
        doc.redo();
        assert!(!doc.is_dirty());
        assert!(doc.rewind(0));
        assert_eq!(doc.selected_text(), "🍎");
        assert_eq!(doc.line_ending, LineEnding::CrLf);
        assert!(doc.bom && doc.is_dirty());
    }

    #[test]
    fn rewind_at_capacity_keeps_the_live_state_and_discards_redo_on_edit() {
        let mut doc = Document::default();
        for _ in 0..514 {
            doc.insert("x");
        }
        assert_eq!(doc.history_len(), 512);
        assert_eq!(doc.saved_history_index(), None);
        assert!(doc.rewind(0));
        assert_eq!(doc.len(), 2);
        doc.undo();
        assert_eq!(doc.len(), 514);
        doc.undo();
        assert!(doc.rewind(0));
        let len = doc.len();
        doc.redo();
        assert_eq!(doc.len(), len);
    }
    #[test]
    fn unicode_edit_undo_and_saved_state() {
        let mut doc = Document::new("hello 🌍\n");
        doc.set_cursor(7, false);
        doc.backspace();
        assert_eq!(doc.rope().to_string(), "hello \n");
        assert!(doc.is_dirty());
        doc.undo();
        assert_eq!(doc.rope().to_string(), "hello 🌍\n");
        assert!(!doc.is_dirty());
        doc.redo();
        doc.mark_saved(doc.state_id());
        doc.insert("中");
        doc.undo();
        assert!(!doc.is_dirty());
    }
    #[test]
    fn grapheme_and_crlf_integrity() {
        let mut doc = Document::new("a\u{301}👩‍💻\r\nx");
        doc.set_cursor(7, false);
        doc.backspace();
        assert_eq!(doc.rope().to_string(), "a\u{301}👩‍💻x");
        doc.backspace();
        assert_eq!(doc.rope().to_string(), "a\u{301}x");
        doc.backspace();
        assert_eq!(doc.rope().to_string(), "x");
    }
    #[test]
    fn pairs_indentation_and_comment_roundtrip() {
        let mut doc = Document::new("fn main() ");
        doc.set_cursor(doc.len(), false);
        doc.type_text("{", true);
        doc.newline(4, true);
        assert_eq!(doc.rope().to_string(), "fn main() {\n    }");
        let original = doc.rope().to_string();
        doc.selection = Selection {
            anchor: 0,
            head: doc.len(),
        };
        doc.toggle_comment("//");
        doc.toggle_comment("//");
        assert_eq!(doc.rope().to_string(), original);
    }
    #[test]
    fn replace_all_is_atomic_and_unicode_safe() {
        let mut doc = Document::new("é foo\nfoo é FOO");
        assert_eq!(doc.replace_all("foo", "🦀", false), 3);
        assert_eq!(doc.rope().to_string(), "é 🦀\n🦀 é 🦀");
        doc.undo();
        assert_eq!(doc.rope().to_string(), "é foo\nfoo é FOO");
        assert_eq!(doc.replace_all("", "oops", true), 0);
    }
    #[test]
    fn move_and_duplicate_last_line() {
        let mut doc = Document::new("a\r\nb\r\nc");
        doc.set_cursor(doc.index(2, 0), false);
        doc.move_lines(false);
        assert_eq!(doc.rope().to_string(), "a\r\nc\r\nb");
        doc.undo();
        doc.duplicate_lines();
        assert_eq!(doc.rope().to_string(), "a\r\nb\r\nc\r\nc");
    }
    #[test]
    fn rope_snapshots_do_not_mutate_source() {
        let mut doc = Document::new(&"line\n".repeat(100_000));
        let snapshot = doc.rope().clone();
        doc.replace(250_000..250_004, "changed");
        assert_eq!(snapshot.len_chars(), 500_000);
        assert_eq!(snapshot.slice(250_000..250_004).to_string(), "line");
        doc.undo();
        assert_eq!(doc.rope(), &snapshot);
    }
}
