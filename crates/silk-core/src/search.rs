use crate::buffer::{Buffer, Pos};

/// A found piece of text: where it starts and where it ends (exclusive).
pub type Match = (Pos, Pos);

/// Every match of `query` in `buffer`, in document order and without
/// overlaps. A query that is empty or spans lines finds nothing. Case-
/// insensitive search compares characters one by one, so columns stay in chars.
pub fn find_all(buffer: &Buffer, query: &str, case_sensitive: bool) -> Vec<Match> {
    let needle: Vec<char> = query.chars().collect();
    if needle.is_empty() || query.contains('\n') {
        return Vec::new();
    }
    let mut found = Vec::new();
    for line in 0..buffer.line_count() {
        let hay: Vec<char> = buffer.line(line).unwrap_or_default().chars().collect();
        let mut col = 0;
        while col + needle.len() <= hay.len() {
            let window = &hay[col..col + needle.len()];
            if window
                .iter()
                .zip(&needle)
                .all(|(&a, &b)| same(a, b, case_sensitive))
            {
                found.push((Pos::new(line, col), Pos::new(line, col + needle.len())));
                col += needle.len();
            } else {
                col += 1;
            }
        }
    }
    found
}

fn same(a: char, b: char, case_sensitive: bool) -> bool {
    a == b || (!case_sensitive && a.to_lowercase().eq(b.to_lowercase()))
}

/// The match to go to from `from`: forward, the first one starting at or after
/// it; backward, the last one starting before it. Both wrap around the
/// document. `None` when there are no matches.
pub fn step(matches: &[Match], from: Pos, forward: bool) -> Option<usize> {
    if matches.is_empty() {
        return None;
    }
    if forward {
        let index = matches.partition_point(|(start, _)| *start < from);
        Some(if index == matches.len() { 0 } else { index })
    } else {
        let index = matches.partition_point(|(start, _)| *start < from);
        Some(index.checked_sub(1).unwrap_or(matches.len() - 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(line: usize, start: usize, end: usize) -> Match {
        (Pos::new(line, start), Pos::new(line, end))
    }

    #[test]
    fn finds_every_match_in_order_across_lines() {
        let buffer = Buffer::from_text("foo bar foo\nxfoo");
        assert_eq!(
            find_all(&buffer, "foo", true),
            [at(0, 0, 3), at(0, 8, 11), at(1, 1, 4)]
        );
    }

    #[test]
    fn matches_do_not_overlap() {
        let buffer = Buffer::from_text("aaaa");
        assert_eq!(find_all(&buffer, "aa", true), [at(0, 0, 2), at(0, 2, 4)]);
    }

    #[test]
    fn case_sensitivity_is_respected() {
        let buffer = Buffer::from_text("Foo foo FOO");
        assert_eq!(find_all(&buffer, "foo", true), [at(0, 4, 7)]);
        assert_eq!(
            find_all(&buffer, "foo", false),
            [at(0, 0, 3), at(0, 4, 7), at(0, 8, 11)]
        );
    }

    #[test]
    fn columns_count_chars_not_bytes() {
        let buffer = Buffer::from_text("héllo wörld wörld");
        assert_eq!(
            find_all(&buffer, "wörld", true),
            [at(0, 6, 11), at(0, 12, 17)]
        );
    }

    #[test]
    fn empty_and_multi_line_queries_find_nothing() {
        let buffer = Buffer::from_text("a\nb");
        assert!(find_all(&buffer, "", true).is_empty());
        assert!(find_all(&buffer, "a\nb", true).is_empty());
        assert!(find_all(&buffer, "zzz", true).is_empty());
    }

    #[test]
    fn stepping_forward_wraps_from_the_last_match_to_the_first() {
        let matches = [at(0, 0, 1), at(1, 0, 1), at(2, 0, 1)];
        assert_eq!(step(&matches, Pos::new(0, 0), true), Some(0));
        assert_eq!(step(&matches, Pos::new(0, 1), true), Some(1));
        assert_eq!(step(&matches, Pos::new(2, 1), true), Some(0));
    }

    #[test]
    fn stepping_backward_wraps_from_the_first_match_to_the_last() {
        let matches = [at(0, 0, 1), at(1, 0, 1), at(2, 0, 1)];
        assert_eq!(step(&matches, Pos::new(2, 0), false), Some(1));
        assert_eq!(step(&matches, Pos::new(0, 0), false), Some(2));
        assert_eq!(step(&matches, Pos::new(0, 5), false), Some(0));
    }

    #[test]
    fn stepping_with_no_matches_goes_nowhere() {
        assert_eq!(step(&[], Pos::new(0, 0), true), None);
        assert_eq!(step(&[], Pos::new(0, 0), false), None);
    }

    #[test]
    fn a_single_match_is_its_own_next_and_previous() {
        let matches = [at(3, 2, 4)];
        assert_eq!(step(&matches, Pos::new(3, 4), true), Some(0));
        assert_eq!(step(&matches, Pos::new(3, 2), false), Some(0));
    }
}
