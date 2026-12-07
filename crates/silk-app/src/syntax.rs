use std::path::Path;

use silk_core::{Editor, IndentRules};
use silk_syntax::{Highlighter, Language};

/// A highlighter that re-parses only when the editor's text has changed.
pub struct Syntax {
    highlighter: Highlighter,
    parsed_revision: Option<u64>,
    indent_rules: IndentRules,
}

impl Syntax {
    pub fn for_path(path: &Path) -> Option<Self> {
        let language = Language::from_path(path)?;
        Some(Self {
            highlighter: Highlighter::new(language),
            parsed_revision: None,
            indent_rules: indent_rules(language),
        })
    }

    /// How Enter and closing brackets indent in this language.
    pub fn indent_rules(&self) -> IndentRules {
        self.indent_rules
    }

    pub fn refreshed(&mut self, editor: &Editor) -> &Highlighter {
        let revision = editor.revision();
        if self.parsed_revision != Some(revision) {
            self.highlighter.update(editor.text());
            self.parsed_revision = Some(revision);
        }
        &self.highlighter
    }
}

/// Every supported language picks its rules here, so a new one cannot be added
/// without deciding.
fn indent_rules(language: Language) -> IndentRules {
    match language {
        Language::Python => IndentRules {
            brackets: true,
            colon: true,
        },
        Language::Rust | Language::Toml | Language::Json | Language::JavaScript => IndentRules {
            brackets: true,
            colon: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use silk_syntax::Group;

    use super::*;

    #[test]
    fn only_known_languages_get_a_highlighter() {
        assert!(Syntax::for_path(Path::new("main.rs")).is_some());
        assert!(Syntax::for_path(Path::new("notes.txt")).is_none());
    }

    #[test]
    fn every_language_indents_after_brackets_and_only_python_after_a_colon() {
        for (file, colon) in [
            ("a.rs", false),
            ("a.toml", false),
            ("a.json", false),
            ("a.js", false),
            ("a.py", true),
        ] {
            let rules = Syntax::for_path(Path::new(file)).unwrap().indent_rules();
            assert!(rules.brackets, "{file}");
            assert_eq!(rules.colon, colon, "{file}");
        }
    }

    #[test]
    fn highlights_follow_the_editor_text() {
        let mut syntax = Syntax::for_path(Path::new("main.rs")).unwrap();
        let mut editor = Editor::from_text("fn main() {}");
        let first = syntax.refreshed(&editor).runs(0..1);
        assert_eq!(first[0][0].group, Some(Group::Keyword));

        editor.insert_str("// ");
        let second = syntax.refreshed(&editor).runs(0..1);
        assert_eq!(second[0][0].group, Some(Group::Comment));
    }
}
