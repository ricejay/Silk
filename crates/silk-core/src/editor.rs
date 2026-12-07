use crate::buffer::{Buffer, Pos, end_pos};
use crate::indent::{self, INDENT, IndentRules};
use crate::search::Match;
use crate::words;

/// Where the cursor and the selection's other end are.
#[derive(Clone, Copy)]
struct Caret {
    cursor: Pos,
    anchor: Option<Pos>,
}

struct Edit {
    start: Pos,
    removed: String,
    inserted: String,
    before: Caret,
    after: Caret,
    revision_before: u64,
    revision_after: u64,
}

/// Buffer + cursor + optional selection + undo/redo.
pub struct Editor {
    buf: Buffer,
    cursor: Pos,
    anchor: Option<Pos>,
    want_col: usize,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    revision: u64,
    latest_revision: u64,
    indent_rules: IndentRules,
}

impl Default for Editor {
    fn default() -> Self {
        Self::new()
    }
}

impl Editor {
    pub fn new() -> Self {
        Self::from_text("")
    }

    pub fn from_text(text: &str) -> Self {
        Self {
            buf: Buffer::from_text(text),
            cursor: Pos::default(),
            anchor: None,
            want_col: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            revision: 0,
            latest_revision: 0,
            indent_rules: IndentRules::default(),
        }
    }

    /// Sets how Enter and closing brackets indent, normally from the language.
    pub fn set_indent_rules(&mut self, rules: IndentRules) {
        self.indent_rules = rules;
    }

    pub fn buffer(&self) -> &Buffer {
        &self.buf
    }

    pub fn text(&self) -> String {
        self.buf.text()
    }

    pub fn cursor(&self) -> Pos {
        self.cursor
    }

    /// Ordered `(start, end)` of the selection, if non-empty.
    pub fn selection(&self) -> Option<(Pos, Pos)> {
        let a = self.anchor.filter(|a| *a != self.cursor)?;
        Some(if a < self.cursor {
            (a, self.cursor)
        } else {
            (self.cursor, a)
        })
    }

    pub fn selected_text(&self) -> Option<String> {
        self.selection().map(|(s, e)| self.buf.slice(s, e))
    }

    /// Identifies the current text state. It changes with every edit, returns
    /// to its earlier value when undo or redo returns to that state, and is
    /// never reused for a different state.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    // ---- editing ----

    pub fn insert_str(&mut self, text: &str) {
        let (s, e) = self.selection().unwrap_or((self.cursor, self.cursor));
        self.replace(s, e, text);
    }

    /// Replaces every match with `text` as one undo step and returns how many
    /// there were. The matches must be in order and not overlap, as
    /// `search::find_all` gives them. The cursor ends after the last replacement.
    pub fn replace_matches(&mut self, matches: &[Match], text: &str) -> usize {
        let (Some(first), Some(last)) = (matches.first(), matches.last()) else {
            return 0;
        };
        let mut rebuilt = String::new();
        let mut from = first.0;
        for &(start, end) in matches {
            rebuilt.push_str(&self.buf.slice(from, start));
            rebuilt.push_str(text);
            from = end;
        }
        self.edit(first.0, last.1, &rebuilt, None);
        matches.len()
    }

    pub fn insert_char(&mut self, c: char) {
        let mut tmp = [0u8; 4];
        self.insert_str(c.encode_utf8(&mut tmp));
    }

    /// Starts a new line that carries the indentation of the current one, up to
    /// the cursor. When only whitespace precedes the cursor it moves down with
    /// the text instead of staying behind as trailing whitespace. A line that
    /// opens a block, by the language's rules, gets one level more; between a
    /// bracket and its closer the closer moves to a line of its own.
    pub fn newline(&mut self) {
        let (start, end) = self.selection().unwrap_or((self.cursor, self.cursor));
        let line = self.buf.line(start.line).unwrap_or_default();
        let before: String = line.chars().take(start.col).collect();
        let carried = indent::leading(&before).to_string();
        let from = if before.chars().all(indent::is_indent_char) {
            Pos::new(start.line, 0)
        } else {
            start
        };
        let opener = self.indent_rules.block_opener(&before);
        let deeper = opener.map_or("", |_| indent::unit_for(&carried));
        let next = format!("{carried}{deeper}");
        let closes = opener
            .and_then(indent::closer_of)
            .is_some_and(|closer| self.char_at(end) == Some(closer));
        if !closes {
            return self.replace(from, end, &format!("\n{next}"));
        }
        let cursor = Pos::new(from.line + 1, next.chars().count());
        let caret = Caret {
            cursor,
            anchor: None,
        };
        self.edit(from, end, &format!("\n{next}\n{carried}"), Some(caret));
    }

    /// Text typed (not pasted). A closing bracket typed after nothing but
    /// indentation first steps back one level, where the language wants that.
    pub fn type_text(&mut self, text: &str) {
        let c = self.cursor;
        let line = self.buf.line(c.line).unwrap_or_default();
        let before: String = line.chars().take(c.col).collect();
        let steps_out = self.indent_rules.steps_out(text)
            && self.selection().is_none()
            && !before.is_empty()
            && before.chars().all(indent::is_indent_char);
        if !steps_out {
            return self.insert_str(text);
        }
        let (shallower, _) = indent::dedent_line(&before);
        self.replace(Pos::new(c.line, 0), c, &format!("{shallower}{text}"));
    }

    fn char_at(&self, p: Pos) -> Option<char> {
        self.buf.line(p.line)?.chars().nth(p.col)
    }

    pub fn backspace(&mut self) {
        if let Some((s, e)) = self.selection() {
            return self.replace(s, e, "");
        }
        let c = self.cursor;
        let start = if c.col > 0 {
            Pos::new(c.line, c.col - 1)
        } else if c.line > 0 {
            Pos::new(c.line - 1, self.buf.line_len(c.line - 1))
        } else {
            return;
        };
        self.replace(start, c, "");
    }

    pub fn delete_forward(&mut self) {
        if let Some((s, e)) = self.selection() {
            return self.replace(s, e, "");
        }
        let c = self.cursor;
        let end = if c.col < self.buf.line_len(c.line) {
            Pos::new(c.line, c.col + 1)
        } else if c.line + 1 < self.buf.line_count() {
            Pos::new(c.line + 1, 0)
        } else {
            return;
        };
        self.replace(c, end, "");
    }

    fn replace(&mut self, start: Pos, end: Pos, text: &str) {
        self.edit(start, end, text, None);
    }

    /// Replaces a range as one undo step. The cursor ends after the new text
    /// without a selection, unless `after` says where it and the selection go.
    fn edit(&mut self, start: Pos, end: Pos, text: &str, after: Option<Caret>) {
        let before = self.caret();
        let removed = self.buf.delete(start, end);
        if removed.is_empty() && text.is_empty() {
            return;
        }
        let end_of_text = self.buf.insert(start, text);
        let after = after.unwrap_or(Caret {
            cursor: end_of_text,
            anchor: None,
        });
        let revision_after = self.latest_revision + 1;
        self.undo.push(Edit {
            start,
            removed,
            inserted: text.to_string(),
            before,
            after,
            revision_before: self.revision,
            revision_after,
        });
        self.revision = revision_after;
        self.latest_revision = revision_after;
        self.redo.clear();
        self.restore(after);
    }

    fn caret(&self) -> Caret {
        Caret {
            cursor: self.cursor,
            anchor: self.anchor.filter(|anchor| *anchor != self.cursor),
        }
    }

    fn restore(&mut self, caret: Caret) {
        self.cursor = self.buf.clamp(caret.cursor);
        self.anchor = caret.anchor.map(|anchor| self.buf.clamp(anchor));
        self.want_col = self.cursor.col;
    }

    // ---- indentation ----

    /// Tab. A selection over several lines indents them all; with a selection
    /// inside one line the spaces go in after it, so no text is replaced.
    pub fn indent(&mut self) {
        if let Some(lines) = self.selected_lines() {
            return self.shift_lines(lines, true);
        }
        if self.selection().is_some() {
            self.move_right(false);
        }
        self.insert_str(INDENT);
    }

    /// Shift+Tab: dedents the selected lines, or the cursor's line.
    pub fn dedent(&mut self) {
        let line = self.cursor.line;
        let lines = self.selected_lines().unwrap_or((line, line));
        self.shift_lines(lines, false);
    }

    /// First and last line a multi-line selection touches. A selection that
    /// ends at the start of a line does not touch that line.
    fn selected_lines(&self) -> Option<(usize, usize)> {
        let (start, end) = self.selection()?;
        if start.line == end.line {
            return None;
        }
        let last = if end.col == 0 { end.line - 1 } else { end.line };
        Some((start.line, last))
    }

    /// Indents or dedents `first..=last` as one edit and keeps the cursor and
    /// selection on the text they were on.
    fn shift_lines(&mut self, (first, last): (usize, usize), deeper: bool) {
        let (lines, moved): (Vec<String>, Vec<isize>) = (first..=last)
            .map(|i| self.buf.line(i).unwrap_or_default())
            .map(|line| {
                if deeper {
                    indent::indent_line(line)
                } else {
                    indent::dedent_line(line)
                }
            })
            .unzip();
        let (start, end) = (Pos::new(first, 0), Pos::new(last, self.buf.line_len(last)));
        let text = lines.join("\n");
        if text == self.buf.slice(start, end) {
            return;
        }
        // A column 0 stays before the new indentation; anything else follows
        // its text.
        let follow = |p: Pos| match moved.get(p.line.wrapping_sub(first)) {
            Some(&by) if by >= 0 && p.col > 0 => Pos::new(p.line, p.col + by as usize),
            Some(&by) if by < 0 => Pos::new(p.line, p.col.saturating_sub(by.unsigned_abs())),
            _ => p,
        };
        let after = Caret {
            cursor: follow(self.cursor),
            anchor: self.anchor.map(follow),
        };
        self.edit(start, end, &text, Some(after));
    }

    // ---- undo / redo ----

    pub fn undo(&mut self) -> bool {
        let Some(e) = self.undo.pop() else {
            return false;
        };
        self.buf.delete(e.start, end_pos(e.start, &e.inserted));
        self.buf.insert(e.start, &e.removed);
        self.restore(e.before);
        self.revision = e.revision_before;
        self.redo.push(e);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(e) = self.redo.pop() else {
            return false;
        };
        self.buf.delete(e.start, end_pos(e.start, &e.removed));
        self.buf.insert(e.start, &e.inserted);
        self.restore(e.after);
        self.revision = e.revision_after;
        self.undo.push(e);
        true
    }

    // ---- movement (`extend` = keep selecting) ----

    pub fn move_left(&mut self, extend: bool) {
        if !extend && let Some((s, _)) = self.selection() {
            return self.move_to(s, false, false);
        }
        let c = self.cursor;
        let p = if c.col > 0 {
            Pos::new(c.line, c.col - 1)
        } else if c.line > 0 {
            Pos::new(c.line - 1, self.buf.line_len(c.line - 1))
        } else {
            c
        };
        self.move_to(p, extend, false);
    }

    pub fn move_right(&mut self, extend: bool) {
        if !extend && let Some((_, e)) = self.selection() {
            return self.move_to(e, false, false);
        }
        let c = self.cursor;
        let p = if c.col < self.buf.line_len(c.line) {
            Pos::new(c.line, c.col + 1)
        } else if c.line + 1 < self.buf.line_count() {
            Pos::new(c.line + 1, 0)
        } else {
            c
        };
        self.move_to(p, extend, false);
    }

    pub fn move_up(&mut self, extend: bool) {
        self.move_lines_up(1, extend);
    }

    pub fn move_down(&mut self, extend: bool) {
        self.move_lines_down(1, extend);
    }

    /// Moves a page up, `lines` being the number of lines a page holds. The
    /// column is kept where it fits, like with the arrow keys.
    pub fn move_page_up(&mut self, lines: usize, extend: bool) {
        self.move_lines_up(lines.max(1), extend);
    }

    pub fn move_page_down(&mut self, lines: usize, extend: bool) {
        self.move_lines_down(lines.max(1), extend);
    }

    /// On the first line there is nowhere to go up to: the cursor goes to the
    /// start of the document.
    fn move_lines_up(&mut self, lines: usize, extend: bool) {
        let c = self.cursor;
        let p = if c.line > 0 {
            let line = c.line.saturating_sub(lines);
            Pos::new(line, self.want_col.min(self.buf.line_len(line)))
        } else {
            Pos::new(0, 0)
        };
        self.move_to(p, extend, c.line > 0);
    }

    /// On the last line the cursor goes to the end of the document.
    fn move_lines_down(&mut self, lines: usize, extend: bool) {
        let c = self.cursor;
        let last = self.buf.line_count() - 1;
        let (p, keep) = if c.line < last {
            let line = (c.line + lines).min(last);
            (
                Pos::new(line, self.want_col.min(self.buf.line_len(line))),
                true,
            )
        } else {
            (Pos::new(last, self.buf.line_len(last)), false)
        };
        self.move_to(p, extend, keep);
    }

    pub fn move_home(&mut self, extend: bool) {
        self.move_to(Pos::new(self.cursor.line, 0), extend, false);
    }

    pub fn move_end(&mut self, extend: bool) {
        let l = self.cursor.line;
        self.move_to(Pos::new(l, self.buf.line_len(l)), extend, false);
    }

    /// Moves to the end of the next word, or to the start of the next line
    /// from the end of a line. See `words` for what a word is. Unlike the
    /// plain arrows it moves from the cursor, not from the selection's edge.
    pub fn move_word_right(&mut self, extend: bool) {
        let c = self.cursor;
        let line = self.buf.line(c.line).unwrap_or_default();
        let p = match words::next_boundary(line, c.col) {
            Some(col) => Pos::new(c.line, col),
            None if c.line + 1 < self.buf.line_count() => Pos::new(c.line + 1, 0),
            None => c,
        };
        self.move_to(p, extend, false);
    }

    /// Moves to the start of the previous word, or to the end of the previous
    /// line from the start of a line.
    pub fn move_word_left(&mut self, extend: bool) {
        let c = self.cursor;
        let line = self.buf.line(c.line).unwrap_or_default();
        let p = match words::prev_boundary(line, c.col) {
            Some(col) => Pos::new(c.line, col),
            None if c.line > 0 => Pos::new(c.line - 1, self.buf.line_len(c.line - 1)),
            None => c,
        };
        self.move_to(p, extend, false);
    }

    pub fn move_document_start(&mut self, extend: bool) {
        self.move_to(Pos::new(0, 0), extend, false);
    }

    pub fn move_document_end(&mut self, extend: bool) {
        let last = self.buf.line_count() - 1;
        self.move_to(Pos::new(last, self.buf.line_len(last)), extend, false);
    }

    pub fn select_all(&mut self) {
        let last = self.buf.line_count() - 1;
        self.anchor = Some(Pos::new(0, 0));
        self.cursor = Pos::new(last, self.buf.line_len(last));
        self.want_col = self.cursor.col;
    }

    /// Places the cursor (e.g. on mouse click); clears the selection.
    pub fn set_cursor(&mut self, p: Pos) {
        self.move_to(self.buf.clamp(p), false, false);
    }

    /// Selects `start..end`, leaving the cursor at `end`.
    pub fn select_range(&mut self, start: Pos, end: Pos) {
        self.set_cursor(start);
        self.select_to(end);
    }

    /// Extends the selection to `p` (e.g. on shift+click or mouse drag).
    pub fn select_to(&mut self, p: Pos) {
        self.move_to(self.buf.clamp(p), true, false);
    }

    /// Selects the word, run of symbols or run of whitespace around the
    /// character at `at` (a double click). At or past the end of a line it
    /// takes the last character; on an empty line it only places the cursor.
    pub fn select_word_at(&mut self, at: Pos) {
        let at = self.buf.clamp(at);
        let line = self.buf.line(at.line).unwrap_or_default();
        match words::run_around(line, at.col) {
            Some((start, end)) => {
                self.set_cursor(Pos::new(at.line, start));
                self.select_to(Pos::new(at.line, end));
            }
            None => self.set_cursor(at),
        }
    }

    /// Selects `line` with its line break (a triple click), so cutting it
    /// removes the line. The last line has no break and is selected to its
    /// end; an empty last line has nothing to select.
    pub fn select_line(&mut self, line: usize) {
        let last = self.buf.line_count() - 1;
        let line = line.min(last);
        let start = Pos::new(line, 0);
        let end = if line < last {
            Pos::new(line + 1, 0)
        } else {
            Pos::new(line, self.buf.line_len(line))
        };
        self.set_cursor(start);
        self.select_to(end);
    }

    fn move_to(&mut self, p: Pos, extend: bool, keep_want: bool) {
        if extend {
            self.anchor.get_or_insert(self.cursor);
        } else {
            self.anchor = None;
        }
        self.cursor = p;
        if !keep_want {
            self.want_col = p.col;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_and_backspace() {
        let mut ed = Editor::new();
        ed.insert_str("héy");
        ed.newline();
        ed.insert_char('x');
        assert_eq!(ed.text(), "héy\nx");
        ed.backspace();
        ed.backspace(); // joins lines
        assert_eq!(ed.text(), "héy");
        assert_eq!(ed.cursor(), Pos::new(0, 3));
    }

    #[test]
    fn delete_forward_joins_lines() {
        let mut ed = Editor::from_text("a\nb");
        ed.move_end(false);
        ed.delete_forward();
        assert_eq!(ed.text(), "ab");
    }

    #[test]
    fn undo_redo_round_trip() {
        let mut ed = Editor::from_text("abc\ndef");
        ed.select_all();
        ed.insert_str("new\ntext");
        assert_eq!(ed.text(), "new\ntext");
        assert!(ed.undo());
        assert_eq!(ed.text(), "abc\ndef");
        assert!(ed.redo());
        assert_eq!(ed.text(), "new\ntext");
        assert!(ed.undo());
        assert!(!ed.undo());
        assert_eq!(ed.text(), "abc\ndef");
    }

    #[test]
    fn new_edit_clears_redo() {
        let mut ed = Editor::new();
        ed.insert_str("a");
        ed.undo();
        ed.insert_str("b");
        assert!(!ed.redo());
        assert_eq!(ed.text(), "b");
    }

    #[test]
    fn selection_replace_and_collapse() {
        let mut ed = Editor::from_text("hello world");
        ed.move_right(true);
        ed.move_right(true);
        assert_eq!(ed.selected_text().as_deref(), Some("he"));
        ed.move_left(false);
        assert_eq!(ed.selection(), None);
        assert_eq!(ed.cursor(), Pos::new(0, 0));
        ed.move_end(true);
        ed.insert_str("bye");
        assert_eq!(ed.text(), "bye");
    }

    #[test]
    fn vertical_move_keeps_wanted_column() {
        let mut ed = Editor::from_text("abcdef\nab\nabcdef");
        ed.move_end(false);
        ed.move_down(false);
        assert_eq!(ed.cursor(), Pos::new(1, 2));
        ed.move_down(false);
        assert_eq!(ed.cursor(), Pos::new(2, 6));
        ed.move_up(false);
        ed.move_up(false);
        assert_eq!(ed.cursor(), Pos::new(0, 6));
    }

    #[test]
    fn select_to_extends_from_the_cursor_and_clamps() {
        let mut ed = Editor::from_text("hello\nworld");
        ed.set_cursor(Pos::new(0, 1));
        ed.select_to(Pos::new(1, 3));
        assert_eq!(ed.selected_text().as_deref(), Some("ello\nwor"));
        ed.select_to(Pos::new(0, 0));
        assert_eq!(ed.selected_text().as_deref(), Some("h"));
        ed.select_to(Pos::new(99, 99));
        assert_eq!(ed.cursor(), Pos::new(1, 5));
    }

    #[test]
    fn revision_follows_edits_undo_and_redo() {
        let mut ed = Editor::from_text("abc");
        let original = ed.revision();
        ed.insert_str("x");
        let edited = ed.revision();
        assert_ne!(edited, original);
        ed.undo();
        assert_eq!(ed.revision(), original);
        ed.redo();
        assert_eq!(ed.revision(), edited);
    }

    #[test]
    fn revision_is_never_reused_for_a_different_state() {
        let mut ed = Editor::new();
        ed.insert_str("a");
        let first = ed.revision();
        ed.undo();
        ed.insert_str("b");
        assert_ne!(ed.revision(), first);
    }

    #[test]
    fn moves_and_no_op_edits_keep_the_revision() {
        let mut ed = Editor::from_text("abc");
        let revision = ed.revision();
        ed.select_all();
        ed.set_cursor(Pos::new(0, 0));
        ed.backspace();
        assert_eq!(ed.revision(), revision);
    }

    fn editor_at(text: &str, line: usize, col: usize) -> Editor {
        let mut ed = Editor::from_text(text);
        ed.set_cursor(Pos::new(line, col));
        ed
    }

    #[test]
    fn word_right_walks_the_words_then_wraps_to_the_next_line() {
        let mut ed = Editor::from_text("ab cd\nef");
        let mut seen = Vec::new();
        for _ in 0..5 {
            ed.move_word_right(false);
            seen.push(ed.cursor());
        }
        let expected = [(0, 2), (0, 5), (1, 0), (1, 2), (1, 2)];
        assert_eq!(seen, expected.map(|(l, c)| Pos::new(l, c)));
    }

    #[test]
    fn word_left_walks_back_then_wraps_to_the_previous_line() {
        let mut ed = editor_at("ab cd\nef", 1, 2);
        let mut seen = Vec::new();
        for _ in 0..5 {
            ed.move_word_left(false);
            seen.push(ed.cursor());
        }
        let expected = [(1, 0), (0, 5), (0, 3), (0, 0), (0, 0)];
        assert_eq!(seen, expected.map(|(l, c)| Pos::new(l, c)));
    }

    #[test]
    fn shift_word_moves_extend_and_shrink_the_selection() {
        let mut ed = Editor::from_text("ab cd ef");
        ed.move_word_right(true);
        ed.move_word_right(true);
        assert_eq!(ed.selected_text().as_deref(), Some("ab cd"));
        ed.move_word_left(true);
        assert_eq!(ed.selected_text().as_deref(), Some("ab "));
        ed.move_word_left(true);
        assert_eq!(ed.selection(), None);
    }

    #[test]
    fn a_plain_word_move_clears_the_selection_and_starts_at_the_cursor() {
        let mut ed = Editor::from_text("ab cd");
        ed.select_all();
        ed.move_word_left(false);
        assert_eq!(ed.selection(), None);
        assert_eq!(ed.cursor(), Pos::new(0, 3));
    }

    #[test]
    fn document_start_and_end_move_and_extend() {
        let mut ed = editor_at("one\ntwo\nthree", 1, 1);
        ed.move_document_end(false);
        assert_eq!(ed.cursor(), Pos::new(2, 5));
        ed.move_document_start(false);
        assert_eq!(ed.cursor(), Pos::new(0, 0));

        let mut ed = editor_at("one\ntwo\nthree", 1, 1);
        ed.move_document_end(true);
        assert_eq!(ed.selected_text().as_deref(), Some("wo\nthree"));
        ed.move_document_start(true);
        assert_eq!(ed.selected_text().as_deref(), Some("one\nt"));
    }

    #[test]
    fn nothing_panics_or_moves_in_an_empty_document() {
        let mut ed = Editor::new();
        for extend in [false, true] {
            ed.move_word_left(extend);
            ed.move_word_right(extend);
            ed.move_document_start(extend);
            ed.move_document_end(extend);
            ed.move_page_up(5, extend);
            ed.move_page_down(5, extend);
        }
        assert_eq!(ed.cursor(), Pos::new(0, 0));
        assert_eq!(ed.selection(), None);
    }

    fn numbered(lines: usize) -> String {
        (0..lines)
            .map(|n| format!("line {n:02}"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn a_page_moves_that_many_lines_and_keeps_the_column() {
        let mut ed = editor_at(&numbered(20), 2, 5);
        ed.move_page_down(6, false);
        assert_eq!(ed.cursor(), Pos::new(8, 5));
        ed.move_page_up(4, false);
        assert_eq!(ed.cursor(), Pos::new(4, 5));
    }

    #[test]
    fn a_page_remembers_the_wanted_column_across_short_lines() {
        let mut ed = editor_at("abcdefgh\nab\nabcdefgh", 0, 6);
        ed.move_page_down(1, false);
        assert_eq!(ed.cursor(), Pos::new(1, 2));
        ed.move_page_down(1, false);
        assert_eq!(ed.cursor(), Pos::new(2, 6));
    }

    #[test]
    fn pages_stop_at_the_document_edges() {
        let mut ed = editor_at(&numbered(5), 3, 2);
        ed.move_page_down(50, false);
        assert_eq!(ed.cursor(), Pos::new(4, 2));
        ed.move_page_down(50, false);
        assert_eq!(ed.cursor(), Pos::new(4, 7));

        let mut ed = editor_at(&numbered(5), 1, 2);
        ed.move_page_up(50, false);
        assert_eq!(ed.cursor(), Pos::new(0, 2));
        ed.move_page_up(50, false);
        assert_eq!(ed.cursor(), Pos::new(0, 0));
    }

    #[test]
    fn shift_page_moves_select_whole_lines_of_text() {
        let mut ed = editor_at("aa\nbb\ncc\ndd", 0, 1);
        ed.move_page_down(2, true);
        assert_eq!(ed.selected_text().as_deref(), Some("a\nbb\nc"));
        ed.move_page_up(1, true);
        assert_eq!(ed.selected_text().as_deref(), Some("a\nb"));
    }

    #[test]
    fn a_page_of_zero_lines_still_moves_one_line() {
        let mut ed = editor_at("a\nb\nc", 0, 0);
        ed.move_page_down(0, false);
        assert_eq!(ed.cursor(), Pos::new(1, 0));
    }

    #[test]
    fn crlf_text_never_puts_the_cursor_after_the_carriage_return() {
        let mut ed = Editor::from_text("one two\r\nthree\r\n");
        ed.move_word_right(false);
        ed.move_word_right(false);
        assert_eq!(ed.cursor(), Pos::new(0, 7));
        ed.move_word_right(false);
        assert_eq!(ed.cursor(), Pos::new(1, 0));
        ed.move_page_down(10, false);
        assert_eq!(ed.cursor(), Pos::new(2, 0));
        ed.move_word_left(false);
        assert_eq!(ed.cursor(), Pos::new(1, 5));
    }

    #[test]
    fn very_long_lines_are_crossed_word_by_word() {
        let line = "word ".repeat(40_000);
        let mut ed = Editor::from_text(&line);
        for expected in [4, 9, 14] {
            ed.move_word_right(false);
            assert_eq!(ed.cursor(), Pos::new(0, expected));
        }
        ed.move_document_end(false);
        assert_eq!(ed.cursor(), Pos::new(0, 200_000));
        ed.move_word_left(false);
        assert_eq!(ed.cursor(), Pos::new(0, 199_995));
    }

    fn selecting(text: &str, anchor: (usize, usize), cursor: (usize, usize)) -> Editor {
        let mut ed = Editor::from_text(text);
        ed.set_cursor(Pos::new(anchor.0, anchor.1));
        ed.select_to(Pos::new(cursor.0, cursor.1));
        ed
    }

    fn pos(line: usize, col: usize) -> Pos {
        Pos::new(line, col)
    }

    #[test]
    fn enter_carries_spaces_and_tabs_to_the_new_line() {
        let mut ed = editor_at("    foo", 0, 7);
        ed.newline();
        assert_eq!(ed.text(), "    foo\n    ");
        assert_eq!(ed.cursor(), pos(1, 4));

        let mut ed = editor_at("\t \tfoo", 0, 6);
        ed.newline();
        assert_eq!(ed.text(), "\t \tfoo\n\t \t");
    }

    #[test]
    fn enter_in_the_middle_of_a_line_splits_it_and_keeps_the_indent() {
        let mut ed = editor_at("    foobar", 0, 7);
        ed.newline();
        assert_eq!(ed.text(), "    foo\n    bar");
        assert_eq!(ed.cursor(), pos(1, 4));
    }

    #[test]
    fn enter_inside_the_indentation_keeps_the_text_where_it_was() {
        let mut ed = editor_at("      foo", 0, 2);
        ed.newline();
        assert_eq!(ed.text(), "\n      foo");
        assert_eq!(ed.cursor(), pos(1, 2));

        let mut ed = editor_at("    foo", 0, 0);
        ed.newline();
        assert_eq!(ed.text(), "\n    foo");
        assert_eq!(ed.cursor(), pos(1, 0));
    }

    #[test]
    fn enter_on_a_whitespace_only_line_moves_the_indentation_down() {
        let mut ed = editor_at("a\n    ", 1, 4);
        ed.newline();
        assert_eq!(ed.text(), "a\n\n    ");
        assert_eq!(ed.cursor(), pos(2, 4));
    }

    #[test]
    fn enter_on_an_empty_line_adds_an_empty_line() {
        let mut ed = editor_at("a\n\nb", 1, 0);
        ed.newline();
        assert_eq!(ed.text(), "a\n\n\nb");
        assert_eq!(ed.cursor(), pos(2, 0));
    }

    #[test]
    fn enter_replaces_a_selection_and_indents_like_its_start() {
        let mut ed = selecting("  ab cd", (0, 4), (0, 6));
        ed.newline();
        assert_eq!(ed.text(), "  ab\n  d");
        assert_eq!(ed.cursor(), pos(1, 2));
        assert_eq!(ed.selection(), None);
    }

    #[test]
    fn other_whitespace_is_not_carried_by_enter() {
        let mut ed = editor_at("\u{a0}x", 0, 2);
        ed.newline();
        assert_eq!(ed.text(), "\u{a0}x\n");
    }

    #[test]
    fn one_undo_reverts_enter_even_when_it_moved_the_indentation() {
        let mut ed = editor_at("    ", 0, 4);
        ed.newline();
        assert_eq!(ed.text(), "\n    ");
        assert!(ed.undo());
        assert_eq!(ed.text(), "    ");
        assert_eq!(ed.cursor(), pos(0, 4));
        assert!(!ed.undo());
        assert!(ed.redo());
        assert_eq!(ed.text(), "\n    ");
        assert_eq!(ed.cursor(), pos(1, 4));
    }

    #[test]
    fn enter_in_crlf_text_adds_no_carriage_return() {
        let mut ed = Editor::from_text("  a\r\nb");
        ed.set_cursor(pos(0, 3));
        ed.newline();
        assert_eq!(ed.text(), "  a\n  \nb");
    }

    #[test]
    fn indenting_lines_keeps_the_selection_on_its_text() {
        let mut ed = selecting("ab\ncd\nef", (0, 1), (2, 1));
        ed.indent();
        assert_eq!(ed.text(), "    ab\n    cd\n    ef");
        assert_eq!(ed.selection(), Some((pos(0, 5), pos(2, 5))));
        assert_eq!(ed.cursor(), pos(2, 5));
    }

    #[test]
    fn a_selection_edge_at_column_zero_stays_before_the_indentation() {
        let mut ed = selecting("a\nb", (0, 0), (1, 1));
        ed.indent();
        assert_eq!(ed.text(), "    a\n    b");
        assert_eq!(ed.selection(), Some((pos(0, 0), pos(1, 5))));
        ed.indent();
        assert_eq!(ed.text(), "        a\n        b");
    }

    #[test]
    fn a_selection_ending_at_a_line_start_does_not_indent_that_line() {
        let mut ed = selecting("a\nb\nc", (0, 0), (2, 0));
        ed.indent();
        assert_eq!(ed.text(), "    a\n    b\nc");
        assert_eq!(ed.selection(), Some((pos(0, 0), pos(2, 0))));

        let mut ed = selecting("a\nb", (0, 0), (1, 0));
        ed.indent();
        assert_eq!(ed.text(), "    a\nb");
    }

    #[test]
    fn blank_lines_stay_blank_and_whitespace_only_lines_are_indented() {
        let mut ed = selecting("a\n\n  \nb", (0, 0), (3, 1));
        ed.indent();
        assert_eq!(ed.text(), "    a\n\n      \n    b");
    }

    #[test]
    fn a_backward_selection_keeps_its_direction() {
        let mut ed = selecting("ab\ncd", (1, 1), (0, 1));
        ed.indent();
        assert_eq!(ed.cursor(), pos(0, 5));
        assert_eq!(ed.selection(), Some((pos(0, 5), pos(1, 5))));
        ed.select_to(pos(0, 0));
        assert_eq!(ed.cursor(), pos(0, 0));
    }

    #[test]
    fn one_undo_and_redo_cover_a_multiline_indent_with_its_selection() {
        let mut ed = selecting("ab\ncd", (0, 1), (1, 1));
        ed.indent();
        assert!(ed.undo());
        assert_eq!(ed.text(), "ab\ncd");
        assert_eq!(ed.selection(), Some((pos(0, 1), pos(1, 1))));
        assert!(!ed.undo());
        assert!(ed.redo());
        assert_eq!(ed.text(), "    ab\n    cd");
        assert_eq!(ed.selection(), Some((pos(0, 5), pos(1, 5))));
    }

    #[test]
    fn dedenting_lines_removes_one_level_and_leaves_other_lines_alone() {
        let mut ed = selecting("        a\n  b\n\tc\nd", (0, 8), (3, 1));
        ed.dedent();
        assert_eq!(ed.text(), "    a\nb\nc\nd");
        assert_eq!(ed.selection(), Some((pos(0, 4), pos(3, 1))));
    }

    #[test]
    fn dedent_without_a_selection_works_on_the_cursor_line() {
        let mut ed = editor_at("a\n      foo\nb", 1, 8);
        ed.dedent();
        assert_eq!(ed.text(), "a\n  foo\nb");
        assert_eq!(ed.cursor(), pos(1, 4));
        assert_eq!(ed.selection(), None);
    }

    #[test]
    fn a_cursor_inside_the_removed_indentation_goes_to_the_line_start() {
        let mut ed = editor_at("      foo", 0, 2);
        ed.dedent();
        assert_eq!(ed.text(), "  foo");
        assert_eq!(ed.cursor(), pos(0, 0));
    }

    #[test]
    fn dedent_inside_one_line_keeps_a_selection_on_its_text() {
        let mut ed = selecting("    hello", (0, 6), (0, 9));
        ed.dedent();
        assert_eq!(ed.text(), "hello");
        assert_eq!(ed.selected_text().as_deref(), Some("llo"));
    }

    #[test]
    fn dedent_with_nothing_to_remove_changes_nothing_and_leaves_no_undo_step() {
        let mut ed = selecting("a\nb", (0, 0), (1, 1));
        let revision = ed.revision();
        ed.dedent();
        assert_eq!(ed.text(), "a\nb");
        assert_eq!(ed.revision(), revision);
        assert_eq!(ed.selection(), Some((pos(0, 0), pos(1, 1))));
        assert!(!ed.undo());
    }

    #[test]
    fn indent_with_only_empty_lines_changes_nothing() {
        let mut ed = selecting("\n\n", (0, 0), (2, 0));
        ed.indent();
        assert_eq!(ed.text(), "\n\n");
        assert!(!ed.undo());
    }

    #[test]
    fn indent_then_dedent_restores_the_text() {
        let text = "a\n\n b\n\tc";
        let mut ed = Editor::from_text(text);
        ed.select_all();
        ed.indent();
        ed.dedent();
        assert_eq!(ed.text(), text);
    }

    #[test]
    fn tab_without_a_selection_inserts_four_spaces_at_the_cursor() {
        let mut ed = editor_at("ab", 0, 1);
        ed.indent();
        assert_eq!(ed.text(), "a    b");
        assert_eq!(ed.cursor(), pos(0, 5));
    }

    #[test]
    fn tab_with_a_selection_inside_one_line_keeps_the_selected_text() {
        let mut ed = selecting("hello", (0, 0), (0, 2));
        ed.indent();
        assert_eq!(ed.text(), "he    llo");
        assert_eq!(ed.selection(), None);
        assert_eq!(ed.cursor(), pos(0, 6));
    }

    #[test]
    fn unicode_lines_are_indented_by_characters_and_keep_their_text() {
        let mut ed = Editor::from_text("é\n日本語");
        ed.select_all();
        ed.indent();
        assert_eq!(ed.text(), "    é\n    日本語");
        assert_eq!(ed.cursor(), pos(1, 7));
        ed.dedent();
        assert_eq!(ed.text(), "é\n日本語");
        assert_eq!(ed.cursor(), pos(1, 3));
    }

    #[test]
    fn undo_now_restores_the_selection_a_replacing_edit_removed() {
        let mut ed = selecting("hello", (0, 1), (0, 4));
        ed.insert_str("X");
        assert_eq!(ed.text(), "hXo");
        assert!(ed.undo());
        assert_eq!(ed.text(), "hello");
        assert_eq!(ed.selected_text().as_deref(), Some("ell"));
    }

    const BRACES: IndentRules = IndentRules {
        brackets: true,
        colon: false,
    };
    const PYTHON: IndentRules = IndentRules {
        brackets: true,
        colon: true,
    };

    fn ruled(rules: IndentRules, text: &str, line: usize, col: usize) -> Editor {
        let mut ed = editor_at(text, line, col);
        ed.set_indent_rules(rules);
        ed
    }

    #[test]
    fn enter_after_an_opening_bracket_indents_one_level() {
        for (text, opener) in [("fn main() {", 11), ("let a = [", 9), ("call(", 5)] {
            let mut ed = ruled(BRACES, text, 0, opener);
            ed.newline();
            assert_eq!(ed.text(), format!("{text}\n    "));
            assert_eq!(ed.cursor(), pos(1, 4));
        }
    }

    #[test]
    fn a_nested_block_adds_to_the_indentation_it_carries() {
        let mut ed = ruled(BRACES, "    if x {", 0, 10);
        ed.newline();
        assert_eq!(ed.text(), "    if x {\n        ");
        assert_eq!(ed.cursor(), pos(1, 8));
    }

    #[test]
    fn trailing_spaces_after_the_opener_do_not_hide_it() {
        let mut ed = ruled(BRACES, "{  ", 0, 3);
        ed.newline();
        assert_eq!(ed.text(), "{  \n    ");
    }

    #[test]
    fn without_rules_or_without_an_opener_enter_only_carries_the_indentation() {
        let mut ed = editor_at("  fn main() {", 0, 13);
        ed.newline();
        assert_eq!(ed.text(), "  fn main() {\n  ");

        let mut ed = ruled(BRACES, "  let x = 1;", 0, 12);
        ed.newline();
        assert_eq!(ed.text(), "  let x = 1;\n  ");

        let mut ed = ruled(BRACES, "if x:", 0, 5);
        ed.newline();
        assert_eq!(ed.text(), "if x:\n");
    }

    #[test]
    fn text_after_an_opener_moves_to_the_indented_line() {
        let mut ed = ruled(BRACES, "{foo", 0, 1);
        ed.newline();
        assert_eq!(ed.text(), "{\n    foo");
        assert_eq!(ed.cursor(), pos(1, 4));
    }

    #[test]
    fn enter_between_a_bracket_and_its_closer_puts_the_closer_on_its_own_line() {
        for (text, col) in [("{}", 1), ("[]", 1), ("()", 1)] {
            let mut ed = ruled(BRACES, text, 0, col);
            ed.newline();
            let (open, close) = text.split_at(1);
            assert_eq!(ed.text(), format!("{open}\n    \n{close}"));
            assert_eq!(ed.cursor(), pos(1, 4));
        }
        let mut ed = ruled(BRACES, "  fn f() {}", 0, 10);
        ed.newline();
        assert_eq!(ed.text(), "  fn f() {\n      \n  }");
        assert_eq!(ed.cursor(), pos(1, 6));
    }

    #[test]
    fn a_closer_that_does_not_match_stays_on_the_new_line() {
        let mut ed = ruled(BRACES, "{)", 0, 1);
        ed.newline();
        assert_eq!(ed.text(), "{\n    )");
    }

    #[test]
    fn enter_between_brackets_is_one_undo_step() {
        let mut ed = ruled(BRACES, "{}", 0, 1);
        ed.newline();
        assert!(ed.undo());
        assert_eq!(ed.text(), "{}");
        assert_eq!(ed.cursor(), pos(0, 1));
        assert!(!ed.undo());
        assert!(ed.redo());
        assert_eq!(ed.text(), "{\n    \n}");
        assert_eq!(ed.cursor(), pos(1, 4));
    }

    #[test]
    fn a_trailing_colon_opens_a_block_in_python_only() {
        let mut ed = ruled(PYTHON, "def f(x):", 0, 9);
        ed.newline();
        assert_eq!(ed.text(), "def f(x):\n    ");

        let mut ed = ruled(PYTHON, "    else:  ", 0, 11);
        ed.newline();
        assert_eq!(ed.text(), "    else:  \n        ");

        let mut ed = ruled(PYTHON, "x = 1", 0, 5);
        ed.newline();
        assert_eq!(ed.text(), "x = 1\n");
    }

    #[test]
    fn a_deeper_block_after_tabs_uses_a_tab() {
        let mut ed = ruled(BRACES, "\tif x {", 0, 7);
        ed.newline();
        assert_eq!(ed.text(), "\tif x {\n\t\t");
        assert_eq!(ed.cursor(), pos(1, 2));
    }

    #[test]
    fn the_opener_is_read_up_to_the_start_of_a_selection() {
        let mut ed = selecting("if x {abc", (0, 6), (0, 9));
        ed.set_indent_rules(BRACES);
        ed.newline();
        assert_eq!(ed.text(), "if x {\n    ");
    }

    #[test]
    fn unicode_before_an_opener_is_counted_in_characters() {
        let mut ed = ruled(BRACES, "日本 {", 0, 4);
        ed.newline();
        assert_eq!(ed.text(), "日本 {\n    ");
        assert_eq!(ed.cursor(), pos(1, 4));
    }

    #[test]
    fn a_closing_bracket_after_only_indentation_steps_back_a_level() {
        let mut ed = ruled(BRACES, "fn f() {\n    ", 1, 4);
        ed.type_text("}");
        assert_eq!(ed.text(), "fn f() {\n}");
        assert_eq!(ed.cursor(), pos(1, 1));

        let mut ed = ruled(BRACES, "        ", 0, 8);
        ed.type_text(")");
        assert_eq!(ed.text(), "    )");

        let mut ed = ruled(BRACES, "\t\t", 0, 2);
        ed.type_text("]");
        assert_eq!(ed.text(), "\t]");
    }

    #[test]
    fn a_closing_bracket_elsewhere_is_typed_as_it_is() {
        let mut ed = ruled(BRACES, "    x", 0, 5);
        ed.type_text("}");
        assert_eq!(ed.text(), "    x}");

        let mut ed = ruled(BRACES, "", 0, 0);
        ed.type_text("}");
        assert_eq!(ed.text(), "}");

        let mut ed = editor_at("    ", 0, 4);
        ed.type_text("}");
        assert_eq!(ed.text(), "    }");

        let mut ed = ruled(BRACES, "    ", 0, 4);
        ed.type_text("{");
        assert_eq!(ed.text(), "    {");

        let mut ed = ruled(BRACES, "    ", 0, 4);
        ed.type_text("}}");
        assert_eq!(ed.text(), "    }}");
    }

    #[test]
    fn a_closing_bracket_typed_over_a_selection_replaces_it_as_usual() {
        let mut ed = selecting("    abc", (0, 4), (0, 7));
        ed.set_indent_rules(BRACES);
        ed.type_text("}");
        assert_eq!(ed.text(), "    }");
    }

    #[test]
    fn stepping_out_is_one_undo_step() {
        let mut ed = ruled(BRACES, "    ", 0, 4);
        ed.type_text("}");
        assert!(ed.undo());
        assert_eq!(ed.text(), "    ");
        assert_eq!(ed.cursor(), pos(0, 4));
        assert!(!ed.undo());
    }

    #[test]
    fn a_block_typed_with_enter_and_a_closer_ends_where_it_began() {
        let mut ed = ruled(BRACES, "fn f() {", 0, 8);
        ed.newline();
        ed.type_text("x");
        ed.newline();
        ed.type_text("}");
        assert_eq!(ed.text(), "fn f() {\n    x\n}");
    }

    #[test]
    fn selecting_a_word_takes_its_whole_run() {
        let mut ed = Editor::from_text("let foo_bar = x::y;");
        ed.select_word_at(pos(0, 6));
        assert_eq!(ed.selected_text().as_deref(), Some("foo_bar"));
        assert_eq!(ed.cursor(), pos(0, 11));
        ed.select_word_at(pos(0, 16));
        assert_eq!(ed.selected_text().as_deref(), Some("::"));
        ed.select_word_at(pos(0, 3));
        assert_eq!(ed.selected_text().as_deref(), Some(" "));
    }

    #[test]
    fn selecting_a_word_at_the_end_of_a_line_takes_the_last_run() {
        let mut ed = Editor::from_text("ab cd\nef");
        ed.select_word_at(pos(0, 5));
        assert_eq!(ed.selected_text().as_deref(), Some("cd"));
        ed.select_word_at(pos(0, 50));
        assert_eq!(ed.selected_text().as_deref(), Some("cd"));
        ed.select_word_at(pos(9, 0));
        assert_eq!(ed.selected_text().as_deref(), Some("ef"));
    }

    #[test]
    fn selecting_a_word_on_an_empty_line_only_places_the_cursor() {
        let mut ed = Editor::from_text("a\n\nb");
        ed.select_word_at(pos(1, 0));
        assert_eq!(ed.cursor(), pos(1, 0));
        assert_eq!(ed.selection(), None);
        let mut ed = Editor::new();
        ed.select_word_at(pos(0, 0));
        assert_eq!(ed.selection(), None);
    }

    #[test]
    fn a_selected_word_replaces_and_extends_like_any_selection() {
        let mut ed = Editor::from_text("one two three");
        ed.select_word_at(pos(0, 5));
        ed.insert_str("2");
        assert_eq!(ed.text(), "one 2 three");
        ed.select_word_at(pos(0, 0));
        ed.move_word_right(true);
        assert_eq!(ed.selected_text().as_deref(), Some("one 2"));
    }

    #[test]
    fn selecting_a_unicode_word_uses_characters() {
        let mut ed = Editor::from_text("héllo 日本語");
        ed.select_word_at(pos(0, 8));
        assert_eq!(ed.selected_text().as_deref(), Some("日本語"));
        assert_eq!(ed.cursor(), pos(0, 9));
    }

    #[test]
    fn selecting_a_line_includes_its_line_break() {
        let mut ed = Editor::from_text("one\ntwo\nthree");
        ed.select_line(1);
        assert_eq!(ed.selection(), Some((pos(1, 0), pos(2, 0))));
        assert_eq!(ed.selected_text().as_deref(), Some("two\n"));
        ed.insert_str("");
        assert_eq!(ed.text(), "one\nthree");
    }

    #[test]
    fn selecting_the_first_line() {
        let mut ed = Editor::from_text("one\ntwo");
        ed.select_line(0);
        assert_eq!(ed.selected_text().as_deref(), Some("one\n"));
    }

    #[test]
    fn selecting_the_last_line_stops_at_its_end() {
        let mut ed = Editor::from_text("one\ntwo");
        ed.select_line(1);
        assert_eq!(ed.selection(), Some((pos(1, 0), pos(1, 3))));
        ed.select_line(40);
        assert_eq!(ed.selected_text().as_deref(), Some("two"));
    }

    #[test]
    fn selecting_an_empty_line_selects_its_line_break() {
        let mut ed = Editor::from_text("a\n\nb");
        ed.select_line(1);
        assert_eq!(ed.selection(), Some((pos(1, 0), pos(2, 0))));
        assert_eq!(ed.selected_text().as_deref(), Some("\n"));
    }

    #[test]
    fn an_empty_last_line_or_document_has_nothing_to_select() {
        let mut ed = Editor::from_text("a\n");
        ed.select_line(1);
        assert_eq!(ed.selection(), None);
        assert_eq!(ed.cursor(), pos(1, 0));
        let mut ed = Editor::new();
        ed.select_line(0);
        assert_eq!(ed.selection(), None);
    }

    #[test]
    fn selecting_a_line_in_crlf_text_leaves_out_the_carriage_return() {
        let mut ed = Editor::from_text("one\r\ntwo\r\n");
        ed.select_line(0);
        assert_eq!(ed.selected_text().as_deref(), Some("one\n"));
    }

    #[test]
    fn replace_matches_changes_every_match_as_one_undo_step() {
        let mut ed = Editor::from_text("foo bar foo\nfoo");
        let found = crate::search::find_all(ed.buffer(), "foo", true);
        assert_eq!(ed.replace_matches(&found, "quux"), 3);
        assert_eq!(ed.text(), "quux bar quux\nquux");
        assert_eq!(ed.cursor(), Pos::new(1, 4));
        assert!(ed.undo());
        assert_eq!(ed.text(), "foo bar foo\nfoo");
        assert_eq!(ed.revision(), 0);
        assert!(!ed.undo());
        assert!(ed.redo());
        assert_eq!(ed.text(), "quux bar quux\nquux");
    }

    #[test]
    fn replace_matches_with_nothing_removes_them() {
        let mut ed = Editor::from_text("a-b-c");
        let found = crate::search::find_all(ed.buffer(), "-", true);
        assert_eq!(ed.replace_matches(&found, ""), 2);
        assert_eq!(ed.text(), "abc");
    }

    #[test]
    fn replace_matches_handles_unicode_and_line_breaks_in_the_replacement() {
        let mut ed = Editor::from_text("héllo wörld héllo");
        let found = crate::search::find_all(ed.buffer(), "héllo", true);
        assert_eq!(ed.replace_matches(&found, "a\nb"), 2);
        assert_eq!(ed.text(), "a\nb wörld a\nb");
        assert_eq!(ed.cursor(), Pos::new(2, 1));
        assert!(ed.undo());
        assert_eq!(ed.text(), "héllo wörld héllo");
    }

    #[test]
    fn replace_matches_does_not_rescan_its_own_output() {
        let mut ed = Editor::from_text("aa aa");
        let found = crate::search::find_all(ed.buffer(), "a", true);
        assert_eq!(ed.replace_matches(&found, "aa"), 4);
        assert_eq!(ed.text(), "aaaa aaaa");
    }

    #[test]
    fn replace_matches_with_no_matches_changes_nothing() {
        let mut ed = Editor::from_text("abc");
        assert_eq!(ed.replace_matches(&[], "x"), 0);
        assert_eq!(ed.text(), "abc");
        assert_eq!(ed.revision(), 0);
        assert!(!ed.undo());
    }
}
