/// A position in the buffer. `col` counts Unicode scalar values (chars), not bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos {
    pub line: usize,
    pub col: usize,
}

impl Pos {
    pub const fn new(line: usize, col: usize) -> Self {
        Self { line, col }
    }
}

/// Position reached after inserting `text` at `start`.
pub fn end_pos(start: Pos, text: &str) -> Pos {
    let mut segs = text.split('\n');
    let first = segs.next().unwrap_or("");
    let mut line = start.line;
    let mut last = None;
    for seg in segs {
        line += 1;
        last = Some(seg);
    }
    match last {
        None => Pos::new(line, start.col + first.chars().count()),
        Some(seg) => Pos::new(line, seg.chars().count()),
    }
}

fn byte_idx(line: &str, col: usize) -> usize {
    line.char_indices()
        .nth(col)
        .map(|(i, _)| i)
        .unwrap_or(line.len())
}

/// Line-based text buffer. Always holds at least one (possibly empty) line.
#[derive(Clone, Debug)]
pub struct Buffer {
    lines: Vec<String>,
}

impl Default for Buffer {
    fn default() -> Self {
        Self::new()
    }
}

impl Buffer {
    pub fn new() -> Self {
        Self {
            lines: vec![String::new()],
        }
    }

    pub fn from_text(text: &str) -> Self {
        let lines = text
            .split('\n')
            .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
            .collect();
        Self { lines }
    }

    pub fn text(&self) -> String {
        self.lines.join("\n")
    }

    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    pub fn line(&self, i: usize) -> Option<&str> {
        self.lines.get(i).map(String::as_str)
    }

    pub fn line_len(&self, i: usize) -> usize {
        self.lines.get(i).map_or(0, |l| l.chars().count())
    }

    pub fn clamp(&self, p: Pos) -> Pos {
        let line = p.line.min(self.lines.len() - 1);
        Pos::new(line, p.col.min(self.line_len(line)))
    }

    pub fn slice(&self, start: Pos, end: Pos) -> String {
        let (s, e) = (self.clamp(start), self.clamp(end));
        if s >= e {
            return String::new();
        }
        let b0 = byte_idx(&self.lines[s.line], s.col);
        let b1 = byte_idx(&self.lines[e.line], e.col);
        if s.line == e.line {
            return self.lines[s.line][b0..b1].to_string();
        }
        let mut out = self.lines[s.line][b0..].to_string();
        for l in s.line + 1..e.line {
            out.push('\n');
            out.push_str(&self.lines[l]);
        }
        out.push('\n');
        out.push_str(&self.lines[e.line][..b1]);
        out
    }

    /// Inserts `text` at `at`; returns the position right after the inserted text.
    pub fn insert(&mut self, at: Pos, text: &str) -> Pos {
        let at = self.clamp(at);
        let segs: Vec<&str> = text.split('\n').collect();
        let b = byte_idx(&self.lines[at.line], at.col);
        let tail = self.lines[at.line].split_off(b);
        self.lines[at.line].push_str(segs[0]);

        if segs.len() == 1 {
            self.lines[at.line].push_str(&tail);
            return Pos::new(at.line, at.col + segs[0].chars().count());
        }

        let last = segs[segs.len() - 1];
        let end = Pos::new(at.line + segs.len() - 1, last.chars().count());
        let mut new_lines: Vec<String> = segs[1..segs.len() - 1]
            .iter()
            .map(|s| s.to_string())
            .collect();
        new_lines.push(format!("{last}{tail}"));
        self.lines.splice(at.line + 1..at.line + 1, new_lines);
        end
    }

    /// Deletes `start..end`; returns the removed text.
    pub fn delete(&mut self, start: Pos, end: Pos) -> String {
        let (s, e) = (self.clamp(start), self.clamp(end));
        if s >= e {
            return String::new();
        }
        let removed = self.slice(s, e);
        let b0 = byte_idx(&self.lines[s.line], s.col);
        let b1 = byte_idx(&self.lines[e.line], e.col);
        if s.line == e.line {
            self.lines[s.line].replace_range(b0..b1, "");
        } else {
            let tail = self.lines[e.line][b1..].to_string();
            self.lines[s.line].truncate(b0);
            self.lines[s.line].push_str(&tail);
            self.lines.drain(s.line + 1..=e.line);
        }
        removed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_single_and_multi_line() {
        let mut b = Buffer::from_text("ac");
        assert_eq!(b.insert(Pos::new(0, 1), "b"), Pos::new(0, 2));
        assert_eq!(b.text(), "abc");
        let end = b.insert(Pos::new(0, 1), "X\nY\nZ");
        assert_eq!(end, Pos::new(2, 1));
        assert_eq!(b.text(), "aX\nY\nZbc");
    }

    #[test]
    fn delete_across_lines_returns_removed() {
        let mut b = Buffer::from_text("abc\ndef\nghi");
        let removed = b.delete(Pos::new(0, 1), Pos::new(2, 2));
        assert_eq!(removed, "bc\ndef\ngh");
        assert_eq!(b.text(), "ai");
    }

    #[test]
    fn unicode_columns_are_chars() {
        let mut b = Buffer::from_text("héllo");
        b.insert(Pos::new(0, 2), "ñ");
        assert_eq!(b.text(), "héñllo");
        assert_eq!(b.line_len(0), 6);
        assert_eq!(b.delete(Pos::new(0, 1), Pos::new(0, 3)), "éñ");
    }

    #[test]
    fn end_pos_matches_insert() {
        let mut b = Buffer::new();
        let start = Pos::new(0, 0);
        for t in ["a", "a\nb", "\n", "x\n\ny"] {
            assert_eq!(b.insert(start, t), end_pos(start, t));
        }
    }

    #[test]
    fn crlf_is_normalized() {
        assert_eq!(Buffer::from_text("a\r\nb").text(), "a\nb");
    }
}
