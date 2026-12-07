use std::path::Path;

use tree_sitter::Language as Grammar;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Rust,
    Toml,
    Json,
    Python,
    JavaScript,
}

impl Language {
    pub fn from_path(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        match extension.as_str() {
            "rs" => Some(Self::Rust),
            "toml" => Some(Self::Toml),
            "json" => Some(Self::Json),
            "py" => Some(Self::Python),
            "js" | "mjs" | "cjs" => Some(Self::JavaScript),
            _ => None,
        }
    }

    /// The name shown in the status bar.
    pub fn name(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::Toml => "TOML",
            Self::Json => "JSON",
            Self::Python => "Python",
            Self::JavaScript => "JavaScript",
        }
    }

    pub(crate) fn grammar(self) -> Grammar {
        match self {
            Self::Rust => tree_sitter_rust::LANGUAGE.into(),
            Self::Toml => tree_sitter_toml_ng::LANGUAGE.into(),
            Self::Json => tree_sitter_json::LANGUAGE.into(),
            Self::Python => tree_sitter_python::LANGUAGE.into(),
            Self::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
        }
    }

    pub(crate) fn highlights_query(self) -> &'static str {
        match self {
            Self::Rust => tree_sitter_rust::HIGHLIGHTS_QUERY,
            Self::Toml => tree_sitter_toml_ng::HIGHLIGHTS_QUERY,
            Self::Json => tree_sitter_json::HIGHLIGHTS_QUERY,
            Self::Python => tree_sitter_python::HIGHLIGHTS_QUERY,
            Self::JavaScript => tree_sitter_javascript::HIGHLIGHT_QUERY,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_follows_the_file_extension() {
        let expected = [
            ("src/main.rs", Language::Rust),
            ("MAIN.RS", Language::Rust),
            ("Cargo.toml", Language::Toml),
            ("package.json", Language::Json),
            ("script.py", Language::Python),
            ("app.js", Language::JavaScript),
            ("module.mjs", Language::JavaScript),
            ("common.cjs", Language::JavaScript),
            ("DATA.JSON", Language::Json),
        ];
        for (path, language) in expected {
            assert_eq!(
                Language::from_path(Path::new(path)),
                Some(language),
                "{path}"
            );
        }
    }

    #[test]
    fn other_files_stay_plain_text() {
        for path in [
            "README.md",
            "Makefile",
            "notes",
            "archive.tar.gz",
            ".gitignore",
            "a.jsx",
        ] {
            assert_eq!(Language::from_path(Path::new(path)), None, "{path}");
        }
    }

    #[test]
    fn every_grammar_loads_with_its_query() {
        use crate::Highlighter;
        for language in [
            Language::Rust,
            Language::Toml,
            Language::Json,
            Language::Python,
            Language::JavaScript,
        ] {
            Highlighter::new(language);
        }
    }
}
