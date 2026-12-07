//! Word boundaries for cursor movement.
//!
//! Characters belong to one of three classes: word (letters, digits and `_`),
//! symbol (everything else that is not whitespace) and whitespace. A move over
//! a word skips whitespace, then one run of characters of a single class, so
//! `foo::bar` is crossed in three steps: `foo`, `::`, `bar`.

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Space,
    Word,
    Symbol,
}

fn class(c: char) -> Class {
    if c.is_whitespace() {
        Class::Space
    } else if c.is_alphanumeric() || c == '_' {
        Class::Word
    } else {
        Class::Symbol
    }
}

/// The run of same-class characters around the character at `col`, as
/// `(start, end)` columns: a word, a run of symbols or a run of whitespace.
/// A `col` at or past the end of the line means the last character, and an
/// empty line has no run.
pub fn run_around(line: &str, col: usize) -> Option<(usize, usize)> {
    let chars: Vec<char> = line.chars().collect();
    let at = col.min(chars.len().checked_sub(1)?);
    let run = class(chars[at]);
    let mut start = at;
    while start > 0 && class(chars[start - 1]) == run {
        start -= 1;
    }
    let mut end = at + 1;
    while end < chars.len() && class(chars[end]) == run {
        end += 1;
    }
    Some((start, end))
}

/// The column the cursor reaches when moving a word to the right of `col`, or
/// `None` when it already is at the end of the line.
pub fn next_boundary(line: &str, col: usize) -> Option<usize> {
    let chars: Vec<char> = line.chars().collect();
    if col >= chars.len() {
        return None;
    }
    let mut at = col;
    while at < chars.len() && class(chars[at]) == Class::Space {
        at += 1;
    }
    if let Some(&first) = chars.get(at) {
        let run = class(first);
        while at < chars.len() && class(chars[at]) == run {
            at += 1;
        }
    }
    Some(at)
}

/// The column the cursor reaches when moving a word to the left of `col`, or
/// `None` when it already is at the start of the line.
pub fn prev_boundary(line: &str, col: usize) -> Option<usize> {
    let chars: Vec<char> = line.chars().collect();
    let mut at = col.min(chars.len());
    if at == 0 {
        return None;
    }
    while at > 0 && class(chars[at - 1]) == Class::Space {
        at -= 1;
    }
    if at > 0 {
        let run = class(chars[at - 1]);
        while at > 0 && class(chars[at - 1]) == run {
            at -= 1;
        }
    }
    Some(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_right_stops_at_the_end_of_each_run() {
        let line = "foo::bar  baz";
        assert_eq!(next_boundary(line, 0), Some(3));
        assert_eq!(next_boundary(line, 3), Some(5));
        assert_eq!(next_boundary(line, 5), Some(8));
        assert_eq!(next_boundary(line, 8), Some(13));
        assert_eq!(next_boundary(line, 13), None);
    }

    #[test]
    fn moving_left_stops_at_the_start_of_each_run() {
        let line = "foo::bar  baz";
        assert_eq!(prev_boundary(line, 13), Some(10));
        assert_eq!(prev_boundary(line, 10), Some(5));
        assert_eq!(prev_boundary(line, 5), Some(3));
        assert_eq!(prev_boundary(line, 3), Some(0));
        assert_eq!(prev_boundary(line, 0), None);
    }

    #[test]
    fn trailing_and_leading_whitespace_is_crossed_in_one_step() {
        assert_eq!(next_boundary("ab   ", 2), Some(5));
        assert_eq!(prev_boundary("   ab", 3), Some(0));
        assert_eq!(next_boundary("   ", 0), Some(3));
    }

    #[test]
    fn underscores_and_digits_belong_to_words() {
        assert_eq!(next_boundary("snake_case9 x", 0), Some(11));
    }

    #[test]
    fn columns_count_chars_so_unicode_words_stay_whole() {
        let line = "héllo wörld 日本語";
        assert_eq!(next_boundary(line, 0), Some(5));
        assert_eq!(next_boundary(line, 5), Some(11));
        assert_eq!(next_boundary(line, 11), Some(15));
        assert_eq!(prev_boundary(line, 15), Some(12));
    }

    #[test]
    fn a_column_past_the_line_is_treated_as_its_end() {
        assert_eq!(prev_boundary("ab", 9), Some(0));
        assert_eq!(next_boundary("ab", 9), None);
    }

    #[test]
    fn the_run_around_a_character_is_its_word_symbols_or_whitespace() {
        let line = "foo::bar  baz";
        assert_eq!(run_around(line, 1), Some((0, 3)));
        assert_eq!(run_around(line, 0), Some((0, 3)));
        assert_eq!(run_around(line, 2), Some((0, 3)));
        assert_eq!(run_around(line, 3), Some((3, 5)));
        assert_eq!(run_around(line, 6), Some((5, 8)));
        assert_eq!(run_around(line, 8), Some((8, 10)));
        assert_eq!(run_around(line, 12), Some((10, 13)));
    }

    #[test]
    fn the_run_past_the_end_of_a_line_is_the_last_one() {
        assert_eq!(run_around("ab cd", 5), Some((3, 5)));
        assert_eq!(run_around("ab cd", 99), Some((3, 5)));
        assert_eq!(run_around("ab ", 3), Some((2, 3)));
    }

    #[test]
    fn the_run_counts_characters_not_bytes() {
        assert_eq!(run_around("héllo 日本語", 1), Some((0, 5)));
        assert_eq!(run_around("héllo 日本語", 7), Some((6, 9)));
    }

    #[test]
    fn an_empty_line_has_no_run() {
        assert_eq!(run_around("", 0), None);
    }

    #[test]
    fn an_empty_line_has_no_boundaries() {
        assert_eq!(next_boundary("", 0), None);
        assert_eq!(prev_boundary("", 0), None);
    }
}
