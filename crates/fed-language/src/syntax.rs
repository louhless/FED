//! Incremental parsing directly over rope chunks. Query captures are obtained only for visible bytes.
use crate::Language;
use anyhow::Result;
use ropey::{Rope, RopeSlice};
use std::ops::Range;
use streaming_iterator::StreamingIterator;
use tree_sitter::{InputEdit, Parser, Point, Query, QueryCursor, TextProvider, Tree};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token {
    Comment,
    String,
    Number,
    Keyword,
    Type,
    Function,
    Other,
}

pub struct Syntax {
    parser: Parser,
    tree: Option<Tree>,
    query: Query,
    text: Rope,
}

struct RopeProvider<'a>(&'a Rope);
impl<'a> TextProvider<&'a [u8]> for RopeProvider<'a> {
    type I = std::iter::Map<ropey::iter::Chunks<'a>, fn(&'a str) -> &'a [u8]>;
    fn text(&mut self, node: tree_sitter::Node) -> Self::I {
        self.0
            .byte_slice(node.byte_range())
            .chunks()
            .map(str::as_bytes)
    }
}

fn grammar(language: Language) -> Option<(tree_sitter::Language, &'static str)> {
    Some(match language {
        Language::PlainText => return None,
        Language::Rust => (
            tree_sitter_rust::LANGUAGE.into(),
            tree_sitter_rust::HIGHLIGHTS_QUERY,
        ),
        Language::Python => (
            tree_sitter_python::LANGUAGE.into(),
            tree_sitter_python::HIGHLIGHTS_QUERY,
        ),
        Language::JavaScript => (
            tree_sitter_javascript::LANGUAGE.into(),
            tree_sitter_javascript::HIGHLIGHT_QUERY,
        ),
        Language::TypeScript => (
            tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            tree_sitter_typescript::HIGHLIGHTS_QUERY,
        ),
        Language::Tsx => (
            tree_sitter_typescript::LANGUAGE_TSX.into(),
            tree_sitter_typescript::HIGHLIGHTS_QUERY,
        ),
        Language::Json => (
            tree_sitter_json::LANGUAGE.into(),
            tree_sitter_json::HIGHLIGHTS_QUERY,
        ),
        Language::Toml => (
            tree_sitter_toml_ng::LANGUAGE.into(),
            tree_sitter_toml_ng::HIGHLIGHTS_QUERY,
        ),
        Language::Html => (
            tree_sitter_html::LANGUAGE.into(),
            tree_sitter_html::HIGHLIGHTS_QUERY,
        ),
        Language::Css => (
            tree_sitter_css::LANGUAGE.into(),
            tree_sitter_css::HIGHLIGHTS_QUERY,
        ),
        Language::Markdown => (
            tree_sitter_md::LANGUAGE.into(),
            tree_sitter_md::HIGHLIGHT_QUERY_BLOCK,
        ),
        Language::C => (
            tree_sitter_c::LANGUAGE.into(),
            tree_sitter_c::HIGHLIGHT_QUERY,
        ),
        Language::Cpp => (
            tree_sitter_cpp::LANGUAGE.into(),
            tree_sitter_cpp::HIGHLIGHT_QUERY,
        ),
    })
}

fn point(text: &Rope, byte: usize) -> Point {
    let row = text.byte_to_line(byte);
    Point {
        row,
        column: byte - text.line_to_byte(row),
    }
}

fn common_prefix(a: RopeSlice<'_>, b: RopeSlice<'_>) -> usize {
    a.chars()
        .zip(b.chars())
        .take_while(|(a, b)| a == b)
        .map(|(c, _)| c.len_utf8())
        .sum()
}

impl Syntax {
    pub fn new(language: Language) -> Result<Option<Self>> {
        let selected = language;
        let Some((language, query)) = grammar(selected) else {
            return Ok(None);
        };
        let mut parser = Parser::new();
        parser.set_language(&language)?;
        let inherited = match selected {
            Language::TypeScript => tree_sitter_javascript::HIGHLIGHT_QUERY.to_owned(),
            Language::Tsx => format!(
                "{}\n{}",
                tree_sitter_javascript::HIGHLIGHT_QUERY,
                tree_sitter_javascript::JSX_HIGHLIGHT_QUERY
            ),
            Language::Cpp => tree_sitter_c::HIGHLIGHT_QUERY.to_owned(),
            Language::JavaScript => tree_sitter_javascript::JSX_HIGHLIGHT_QUERY.to_owned(),
            _ => String::new(),
        };
        let query = Query::new(&language, &format!("{inherited}\n{query}"))?;
        Ok(Some(Self {
            parser,
            query,
            tree: None,
            text: Rope::new(),
        }))
    }
    pub fn update(&mut self, text: Rope) {
        if let Some(tree) = &mut self.tree {
            // Discover the changed range without flattening either rope. This scan runs off the UI thread.
            let start = common_prefix(self.text.slice(..), text.slice(..));
            if start == self.text.len_bytes() && start == text.len_bytes() {
                return;
            }
            let suffix: usize = self
                .text
                .byte_slice(start..)
                .chars()
                .reversed()
                .zip(text.byte_slice(start..).chars().reversed())
                .take_while(|(a, b)| a == b)
                .map(|(c, _)| c.len_utf8())
                .sum();
            let old_end = self.text.len_bytes() - suffix;
            let new_end = text.len_bytes() - suffix;
            tree.edit(&InputEdit {
                start_byte: start,
                old_end_byte: old_end,
                new_end_byte: new_end,
                start_position: point(&self.text, start),
                old_end_position: point(&self.text, old_end),
                new_end_position: point(&text, new_end),
            });
        }
        self.tree = self.parser.parse_with_options(
            &mut |byte, _| {
                if byte >= text.len_bytes() {
                    return &[] as &[u8];
                }
                let (chunk, start, _, _) = text.chunk_at_byte(byte);
                &chunk.as_bytes()[byte - start..]
            },
            self.tree.as_ref(),
            None,
        );
        self.text = text;
    }
    pub fn spans(&self, range: Range<usize>) -> Vec<(Range<usize>, Token)> {
        let Some(tree) = &self.tree else {
            return Vec::new();
        };
        let mut cursor = QueryCursor::new();
        cursor.set_byte_range(range);
        let mut captures = cursor.captures(&self.query, tree.root_node(), RopeProvider(&self.text));
        let mut spans = Vec::new();
        while let Some((m, index)) = captures.next() {
            let capture = m.captures[*index];
            let name = self.query.capture_names()[capture.index as usize];
            let kind = name.split('.').next().unwrap_or(name);
            let token = match kind {
                "comment" => Token::Comment,
                "string" | "character" | "text" => Token::String,
                "number" | "float" | "constant" | "boolean" => Token::Number,
                "keyword" | "conditional" | "repeat" | "operator" => Token::Keyword,
                "type" | "constructor" | "tag" | "attribute" => Token::Type,
                "function" | "method" => Token::Function,
                _ => Token::Other,
            };
            if token != Token::Other {
                spans.push((capture.node.byte_range(), token));
            }
        }
        spans.sort_by_key(|(range, _)| range.start);
        spans
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_grammars_load_and_incremental_rust_highlights() -> Result<()> {
        for language in Language::ALL {
            Syntax::new(language)?;
        }
        let mut syntax = Syntax::new(Language::Rust)?.unwrap();
        let mut text = Rope::from_str("fn main() { let name = \"é🌍\"; }\n");
        syntax.update(text.clone());
        assert!(
            syntax
                .spans(0..text.len_bytes())
                .iter()
                .any(|(_, t)| *t == Token::String)
        );
        text.insert(0, "// hello\n");
        syntax.update(text.clone());
        assert_eq!(syntax.spans(0..8)[0].1, Token::Comment);
        Ok(())
    }
}
