//! Indentation rules: four spaces per level, tabs and spaces count as indent.

pub const INDENT: &str = "    ";
const WIDTH: usize = INDENT.len();

/// What Enter and a typed closing bracket do beyond copying the line's
/// indentation. Each language turns on what it needs; plain text has none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IndentRules {
    /// `(`, `[` and `{` at the end of a line open a block, and a closing
    /// bracket typed after nothing but indentation steps back one level.
    pub brackets: bool,
    /// A `:` at the end of a line opens a block.
    pub colon: bool,
}

impl IndentRules {
    /// The last character of `before` if it opens a block under these rules.
    pub fn block_opener(self, before: &str) -> Option<char> {
        let last = before.trim_end().chars().next_back()?;
        let opens = match last {
            '(' | '[' | '{' => self.brackets,
            ':' => self.colon,
            _ => false,
        };
        opens.then_some(last)
    }

    /// Whether `typed` is a single closing bracket that steps back a level.
    pub fn steps_out(self, typed: &str) -> bool {
        self.brackets && matches!(typed, ")" | "]" | "}")
    }
}

/// The bracket that closes `opener`.
pub fn closer_of(opener: char) -> Option<char> {
    match opener {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        _ => None,
    }
}

/// The unit a deeper block adds to `carried`: a tab where the line is already
/// indented with tabs, otherwise four spaces.
pub fn unit_for(carried: &str) -> &'static str {
    if carried.contains('\t') { "\t" } else { INDENT }
}

pub fn is_indent_char(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// The leading spaces and tabs of `text`.
pub fn leading(text: &str) -> &str {
    let end = text.find(|c| !is_indent_char(c)).unwrap_or(text.len());
    &text[..end]
}

/// `line` indented one level and how many columns that moved its text. Empty
/// lines stay empty so no trailing whitespace is created; a line of only
/// whitespace is indented like any other.
pub fn indent_line(line: &str) -> (String, isize) {
    if line.is_empty() {
        return (String::new(), 0);
    }
    (format!("{INDENT}{line}"), WIDTH as isize)
}

/// `line` dedented one level and how many columns that moved its text (zero
/// or negative). One level is a leading tab, or up to four leading spaces.
pub fn dedent_line(line: &str) -> (String, isize) {
    let removed = if line.starts_with('\t') {
        1
    } else {
        line.chars().take(WIDTH).take_while(|&c| c == ' ').count()
    };
    (line[removed..].to_string(), -(removed as isize))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BRACKETS: IndentRules = IndentRules {
        brackets: true,
        colon: false,
    };
    const PYTHON: IndentRules = IndentRules {
        brackets: true,
        colon: true,
    };

    #[test]
    fn a_line_ending_in_an_opener_opens_a_block_when_the_language_says_so() {
        assert_eq!(BRACKETS.block_opener("fn main() {"), Some('{'));
        assert_eq!(BRACKETS.block_opener("let a = [  "), Some('['));
        assert_eq!(BRACKETS.block_opener("call("), Some('('));
        assert_eq!(BRACKETS.block_opener("{ x"), None);
        assert_eq!(BRACKETS.block_opener("{ }"), None);
        assert_eq!(BRACKETS.block_opener("if x:"), None);
        assert_eq!(BRACKETS.block_opener("   "), None);
        assert_eq!(IndentRules::default().block_opener("{"), None);
    }

    #[test]
    fn a_trailing_colon_opens_a_block_only_with_the_colon_rule() {
        assert_eq!(PYTHON.block_opener("if x:"), Some(':'));
        assert_eq!(PYTHON.block_opener("else:  "), Some(':'));
        assert_eq!(PYTHON.block_opener("x = {"), Some('{'));
        assert_eq!(PYTHON.block_opener("x = 1"), None);
    }

    #[test]
    fn only_brackets_have_a_closer() {
        assert_eq!(closer_of('{'), Some('}'));
        assert_eq!(closer_of('['), Some(']'));
        assert_eq!(closer_of('('), Some(')'));
        assert_eq!(closer_of(':'), None);
    }

    #[test]
    fn a_closing_bracket_steps_out_only_where_brackets_are_a_rule() {
        assert!(BRACKETS.steps_out("}"));
        assert!(BRACKETS.steps_out(")"));
        assert!(!BRACKETS.steps_out("{"));
        assert!(!BRACKETS.steps_out("}}"));
        assert!(!IndentRules::default().steps_out("}"));
    }

    #[test]
    fn a_deeper_block_uses_tabs_after_tabs_and_spaces_otherwise() {
        assert_eq!(unit_for("\t"), "\t");
        assert_eq!(unit_for("  \t"), "\t");
        assert_eq!(unit_for("    "), "    ");
        assert_eq!(unit_for(""), "    ");
    }

    #[test]
    fn leading_is_the_spaces_and_tabs_before_the_text() {
        assert_eq!(leading("  \t x"), "  \t ");
        assert_eq!(leading("x  "), "");
        assert_eq!(leading("   "), "   ");
        assert_eq!(leading(""), "");
    }

    #[test]
    fn other_whitespace_is_not_indentation() {
        assert_eq!(leading("\u{a0}\u{3000}x"), "");
    }

    #[test]
    fn indenting_adds_four_spaces_but_leaves_empty_lines_empty() {
        assert_eq!(indent_line("fn"), ("    fn".to_string(), 4));
        assert_eq!(indent_line("  "), ("      ".to_string(), 4));
        assert_eq!(indent_line(""), (String::new(), 0));
        assert_eq!(indent_line("é日"), ("    é日".to_string(), 4));
    }

    #[test]
    fn dedenting_removes_one_tab_or_up_to_four_spaces() {
        assert_eq!(dedent_line("\tx"), ("x".to_string(), -1));
        assert_eq!(dedent_line("        x"), ("    x".to_string(), -4));
        assert_eq!(dedent_line("  x"), ("x".to_string(), -2));
        assert_eq!(dedent_line("  \tx"), ("\tx".to_string(), -2));
        assert_eq!(dedent_line("x"), ("x".to_string(), 0));
        assert_eq!(dedent_line(""), (String::new(), 0));
        assert_eq!(dedent_line("    é"), ("é".to_string(), -4));
    }
}
