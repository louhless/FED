pub mod lsp;
pub mod syntax;

use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Language {
    #[default]
    PlainText,
    Rust,
    Python,
    JavaScript,
    TypeScript,
    Tsx,
    Json,
    Toml,
    Html,
    Css,
    Markdown,
    C,
    Cpp,
}

impl Language {
    pub const ALL: [Self; 13] = [
        Self::PlainText,
        Self::Rust,
        Self::Python,
        Self::JavaScript,
        Self::TypeScript,
        Self::Tsx,
        Self::Json,
        Self::Toml,
        Self::Html,
        Self::Css,
        Self::Markdown,
        Self::C,
        Self::Cpp,
    ];
    pub fn detect(path: &Path) -> Self {
        match path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase()
            .as_str()
        {
            "rs" => Self::Rust,
            "py" | "pyi" => Self::Python,
            "js" | "jsx" | "mjs" | "cjs" => Self::JavaScript,
            "ts" | "mts" | "cts" => Self::TypeScript,
            "tsx" => Self::Tsx,
            "json" => Self::Json,
            "toml" => Self::Toml,
            "html" | "htm" => Self::Html,
            "css" => Self::Css,
            "md" | "markdown" => Self::Markdown,
            "c" | "h" => Self::C,
            "cpp" | "cc" | "cxx" | "hpp" | "hxx" => Self::Cpp,
            _ => Self::PlainText,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::PlainText => "Plain Text",
            Self::Rust => "Rust",
            Self::Python => "Python",
            Self::JavaScript => "JavaScript",
            Self::TypeScript => "TypeScript",
            Self::Tsx => "TSX",
            Self::Json => "JSON",
            Self::Toml => "TOML",
            Self::Html => "HTML",
            Self::Css => "CSS",
            Self::Markdown => "Markdown",
            Self::C => "C",
            Self::Cpp => "C++",
        }
    }
    pub fn comment(self) -> Option<&'static str> {
        match self {
            Self::Python | Self::Toml => Some("#"),
            Self::Rust | Self::JavaScript | Self::TypeScript | Self::Tsx | Self::C | Self::Cpp => {
                Some("//")
            }
            _ => None,
        }
    }
}
