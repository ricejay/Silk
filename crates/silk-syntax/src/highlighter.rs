use std::cmp::Reverse;
use std::ops::Range;

use tree_sitter::{InputEdit, Parser, Point, Query, QueryCursor, StreamingIterator, Tree};

use crate::{Group, Language};

/// A stretch of one line (byte offsets within the line) sharing one group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub range: Range<usize>,
    pub group: Option<Group>,
}

struct Capture {
    range: Range<usize>,
    pattern: usize,
    group: Group,
}

pub struct Highlighter {
    parser: Parser,
    query: Query,
    tree: Option<Tree>,
    source: String,
    line_starts: Vec<usize>,
}

impl Highlighter {
    pub fn new(language: Language) -> Self {
        let grammar = language.grammar();
        let mut parser = Parser::new();
        parser
            .set_language(&grammar)
            .expect("the bundled grammar matches the tree-sitter version");
        let query = Query::new(&grammar, language.highlights_query())
            .expect("the bundled highlight query is valid");
        Self {
            parser,
            query,
            tree: None,
            source: String::new(),
            line_starts: vec![0],
        }
    }

    /// Re-parses after a change, reusing the previous tree for the parts of the
    /// text that stayed the same.
    pub fn update(&mut self, source: String) {
        let previous = self.tree.take().map(|mut tree| {
            tree.edit(&input_edit(&self.source, &source));
            tree
        });
        self.tree = self.parser.parse(&source, previous.as_ref());
        self.line_starts = line_starts(&source);
        self.source = source;
    }

    /// Runs for each requested line, clamped to the lines that exist.
    pub fn runs(&self, lines: Range<usize>) -> Vec<Vec<Run>> {
        let count = self.line_starts.len();
        let lines = lines.start.min(count)..lines.end.min(count);
        if lines.is_empty() {
            return Vec::new();
        }
        let region = self.line_start(lines.start)..self.line_end(lines.end - 1);
        let groups = self.group_map(&region);
        lines
            .map(|line| self.line_runs(line, region.start, &groups))
            .collect()
    }

    fn line_start(&self, line: usize) -> usize {
        self.line_starts[line]
    }

    fn line_end(&self, line: usize) -> usize {
        match self.line_starts.get(line + 1) {
            Some(next) => next - 1,
            None => self.source.len(),
        }
    }

    fn group_map(&self, region: &Range<usize>) -> Vec<Option<Group>> {
        let mut map = vec![None; region.len()];
        for capture in self.captures_in(region) {
            let start = capture.range.start.max(region.start) - region.start;
            let end = capture.range.end.min(region.end) - region.start;
            if start < end {
                map[start..end].fill(Some(capture.group));
            }
        }
        map
    }

    /// Outer captures first; for equal ranges the earliest pattern comes last and wins.
    fn captures_in(&self, region: &Range<usize>) -> Vec<Capture> {
        let Some(tree) = &self.tree else {
            return Vec::new();
        };
        let names = self.query.capture_names();
        let mut cursor = QueryCursor::new();
        cursor.set_byte_range(region.clone());
        let mut found = Vec::new();
        let mut captures = cursor.captures(&self.query, tree.root_node(), self.source.as_bytes());
        while let Some((query_match, index)) = captures.next() {
            let capture = &query_match.captures()[*index];
            let name = names[capture.index as usize];
            let Some(group) = Group::from_capture(name, capture.node.kind()) else {
                continue;
            };
            found.push(Capture {
                range: capture.node.start_byte()..capture.node.end_byte(),
                pattern: query_match.pattern_index,
                group,
            });
        }
        found.sort_by_key(|capture| (Reverse(capture.range.len()), Reverse(capture.pattern)));
        found
    }

    fn line_runs(&self, line: usize, region_start: usize, groups: &[Option<Group>]) -> Vec<Run> {
        let start = self.line_start(line);
        let text = &self.source[start..self.line_end(line)];
        let mut runs: Vec<Run> = Vec::new();
        for (offset, c) in text.char_indices() {
            let group = groups[start + offset - region_start];
            let end = offset + c.len_utf8();
            match runs.last_mut() {
                Some(last) if last.group == group => last.range.end = end,
                _ => runs.push(Run {
                    range: offset..end,
                    group,
                }),
            }
        }
        runs
    }
}

/// The smallest single edit that turns `old` into `new`.
fn input_edit(old: &str, new: &str) -> InputEdit {
    let limit = old.len().min(new.len());
    let mut start = common_prefix(old.as_bytes(), new.as_bytes());
    while !old.is_char_boundary(start) || !new.is_char_boundary(start) {
        start -= 1;
    }
    let mut suffix = common_suffix(old.as_bytes(), new.as_bytes()).min(limit - start);
    while !old.is_char_boundary(old.len() - suffix) || !new.is_char_boundary(new.len() - suffix) {
        suffix -= 1;
    }
    let (old_end, new_end) = (old.len() - suffix, new.len() - suffix);
    InputEdit {
        start_byte: start,
        old_end_byte: old_end,
        new_end_byte: new_end,
        start_position: point_at(old, start),
        old_end_position: point_at(old, old_end),
        new_end_position: point_at(new, new_end),
    }
}

fn common_prefix(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

fn common_suffix(a: &[u8], b: &[u8]) -> usize {
    a.iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| x == y)
        .count()
}

fn point_at(text: &str, byte: usize) -> Point {
    let before = &text.as_bytes()[..byte];
    let row = before.iter().filter(|&&b| b == b'\n').count();
    let line_start = before
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(0, |i| i + 1);
    Point::new(row, byte - line_start)
}

fn line_starts(source: &str) -> Vec<usize> {
    let breaks = source.match_indices('\n').map(|(index, _)| index + 1);
    std::iter::once(0).chain(breaks).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn highlighted(source: &str) -> Highlighter {
        let mut highlighter = Highlighter::new(Language::Rust);
        highlighter.update(source.to_string());
        highlighter
    }

    fn group_of(highlighter: &Highlighter, line: usize, needle: &str) -> Option<Group> {
        let text = highlighter.source.lines().nth(line).expect("line exists");
        let column = text.find(needle).expect("needle is on the line");
        let runs = &highlighter.runs(line..line + 1)[0];
        runs.iter()
            .find(|run| run.range.contains(&column))
            .expect("a run covers the column")
            .group
    }

    #[test]
    fn rust_tokens_get_their_groups() {
        let h = highlighted("fn main() {\n    let name = \"silk\"; // note\n}");
        assert_eq!(group_of(&h, 0, "fn"), Some(Group::Keyword));
        assert_eq!(group_of(&h, 0, "main"), Some(Group::Function));
        assert_eq!(group_of(&h, 1, "let"), Some(Group::Keyword));
        assert_eq!(group_of(&h, 1, "name"), None);
        assert_eq!(group_of(&h, 1, "\"silk\""), Some(Group::String));
        assert_eq!(group_of(&h, 1, "// note"), Some(Group::Comment));
    }

    #[test]
    fn numbers_and_booleans_are_told_apart() {
        let h = highlighted("fn f() { let a = 42; let b = 1.5; let c = true; }");
        assert_eq!(group_of(&h, 0, "42"), Some(Group::Number));
        assert_eq!(group_of(&h, 0, "1.5"), Some(Group::Number));
        assert_eq!(group_of(&h, 0, "true"), Some(Group::Constant));
    }

    #[test]
    fn macros_types_and_functions() {
        let h = highlighted("fn f() { println!(\"x\"); let v: Vec<u8> = Vec::new(); }");
        assert_eq!(group_of(&h, 0, "println"), Some(Group::MacroName));
        assert_eq!(group_of(&h, 0, "Vec<"), Some(Group::TypeName));
        assert_eq!(group_of(&h, 0, "u8"), Some(Group::TypeName));
        assert_eq!(group_of(&h, 0, "new"), Some(Group::Function));
    }

    #[test]
    fn attributes_are_one_group() {
        let h = highlighted("#[derive(Debug)]\nstruct A;");
        assert_eq!(group_of(&h, 0, "#["), Some(Group::Attribute));
        assert_eq!(group_of(&h, 0, "derive"), Some(Group::Attribute));
        assert_eq!(group_of(&h, 1, "struct"), Some(Group::Keyword));
    }

    #[test]
    fn escape_sequences_stand_out_inside_strings() {
        let h = highlighted("fn f() { let s = \"a\\nb\"; }");
        assert_eq!(group_of(&h, 0, "a\\nb"), Some(Group::String));
        assert_eq!(group_of(&h, 0, "\\n"), Some(Group::Constant));
    }

    #[test]
    fn a_block_comment_covers_every_line_it_spans() {
        let h = highlighted("/* one\ntwo */\nfn f() {}");
        let all = h.runs(0..3);
        assert!(all[0].iter().all(|run| run.group == Some(Group::Comment)));
        assert!(all[1].iter().all(|run| run.group == Some(Group::Comment)));
        let second_line_only = h.runs(1..2);
        assert_eq!(second_line_only.len(), 1);
        assert!(
            second_line_only[0]
                .iter()
                .all(|run| run.group == Some(Group::Comment))
        );
        assert_eq!(group_of(&h, 2, "fn"), Some(Group::Keyword));
    }

    #[test]
    fn runs_partition_each_line_on_char_boundaries() {
        let source = "fn f() { let s = \"héllo → ok\"; }";
        let h = highlighted(source);
        let runs = &h.runs(0..1)[0];
        assert_eq!(runs.first().map(|run| run.range.start), Some(0));
        assert_eq!(runs.last().map(|run| run.range.end), Some(source.len()));
        for pair in runs.windows(2) {
            assert_eq!(pair[0].range.end, pair[1].range.start);
        }
        assert!(runs.iter().all(|run| {
            source.is_char_boundary(run.range.start) && source.is_char_boundary(run.range.end)
        }));
    }

    #[test]
    fn requested_lines_are_clamped_to_the_source() {
        let h = highlighted("fn f() {}");
        assert_eq!(h.runs(0..5).len(), 1);
        assert!(h.runs(3..9).is_empty());
    }

    #[test]
    fn empty_source_has_one_empty_line() {
        let h = highlighted("");
        assert_eq!(h.runs(0..3), vec![Vec::new()]);
    }

    fn highlighted_as(language: Language, source: &str) -> Highlighter {
        let mut highlighter = Highlighter::new(language);
        highlighter.update(source.to_string());
        highlighter
    }

    #[test]
    fn toml_tokens() {
        let h = highlighted_as(
            Language::Toml,
            "# note\n[package]\nname = \"silk\"\nversion = 3\nok = true\n",
        );
        assert_eq!(group_of(&h, 0, "# note"), Some(Group::Comment));
        assert_eq!(group_of(&h, 2, "name"), Some(Group::TypeName));
        assert_eq!(group_of(&h, 2, "\"silk\""), Some(Group::String));
        assert_eq!(group_of(&h, 3, "3"), Some(Group::Number));
        assert_eq!(group_of(&h, 4, "true"), Some(Group::Constant));
    }

    #[test]
    fn json_tokens() {
        let h = highlighted_as(
            Language::Json,
            "{\n  \"name\": \"silk\",\n  \"n\": -1.5,\n  \"ok\": null\n}",
        );
        assert_eq!(group_of(&h, 1, "\"name\""), Some(Group::Attribute));
        assert_eq!(group_of(&h, 1, "\"silk\""), Some(Group::String));
        assert_eq!(group_of(&h, 2, "1.5"), Some(Group::Number));
        assert_eq!(group_of(&h, 3, "null"), Some(Group::Constant));
    }

    #[test]
    fn python_tokens() {
        let h = highlighted_as(
            Language::Python,
            "# hi\nclass Dog:\n    def bark(self):\n        return \"woof\" + str(3)\n",
        );
        assert_eq!(group_of(&h, 0, "# hi"), Some(Group::Comment));
        assert_eq!(group_of(&h, 1, "class"), Some(Group::Keyword));
        assert_eq!(group_of(&h, 1, "Dog"), Some(Group::TypeName));
        assert_eq!(group_of(&h, 2, "def"), Some(Group::Keyword));
        assert_eq!(group_of(&h, 2, "bark"), Some(Group::Function));
        assert_eq!(group_of(&h, 3, "\"woof\""), Some(Group::String));
        assert_eq!(group_of(&h, 3, "3"), Some(Group::Number));
    }

    #[test]
    fn javascript_tokens() {
        let h = highlighted_as(
            Language::JavaScript,
            "// hi\nfunction add(a, b) {\n  return `x${a}` + \"s\" + 42;\n}\nclass Dog {}\n",
        );
        assert_eq!(group_of(&h, 0, "// hi"), Some(Group::Comment));
        assert_eq!(group_of(&h, 1, "function"), Some(Group::Keyword));
        assert_eq!(group_of(&h, 1, "add"), Some(Group::Function));
        assert_eq!(group_of(&h, 2, "return"), Some(Group::Keyword));
        assert_eq!(group_of(&h, 2, "\"s\""), Some(Group::String));
        assert_eq!(group_of(&h, 2, "42"), Some(Group::Number));
        assert_eq!(group_of(&h, 4, "Dog"), Some(Group::TypeName));
    }

    #[test]
    fn broken_source_never_panics_and_still_highlights_what_it_can() {
        let broken = [
            (Language::Rust, "fn main( { let = ;;; \"unterminated"),
            (Language::Toml, "[oops\nkey = \nvalue == 3\n"),
            (Language::Json, "{\"a\": [1, 2,, }"),
            (Language::Python, "def f(:\n  if x\n    return \"abc"),
            (Language::JavaScript, "function ( { return `abc ${ "),
        ];
        for (language, source) in broken {
            let h = highlighted_as(language, source);
            let lines = source.lines().count();
            assert_eq!(h.runs(0..lines).len(), lines, "{language:?}");
        }
        let h = highlighted_as(Language::Json, "{\"a\": 1, \"b\": }");
        assert_eq!(group_of(&h, 0, "1"), Some(Group::Number));
    }

    #[test]
    fn incremental_updates_match_a_fresh_parse() {
        let versions = [
            "fn a() {}\nlet x = 1;\n",
            "fn a() { 1 }\nlet x = 1;\n",
            "fn a() { 1 }\n// let x = 1;\n",
            "fn a() { 1 }\n/* let x = 1;\n",
            "é fn a() { 1 }\n/* let x = 1; */\n",
            "",
            "fn z() {}",
        ];
        let mut incremental = Highlighter::new(Language::Rust);
        for source in versions {
            incremental.update(source.to_string());
            let fresh = highlighted(source);
            let lines = source.lines().count() + 1;
            assert_eq!(
                incremental.runs(0..lines),
                fresh.runs(0..lines),
                "{source:?}"
            );
        }
    }
}
