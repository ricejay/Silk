//! Fuzzy matching for short labels, such as the command palette's list.
//!
//! The query matches when its characters appear in the text in order, case
//! ignored. Among the ways to place them, the best score wins: letters that
//! follow each other and letters that start a word score higher, and a match
//! that starts early or leaves few gaps scores higher than a scattered one.

const MATCH: i32 = 10;
const CONSECUTIVE: i32 = 12;
const WORD_START: i32 = 8;
const GAP: i32 = 1;
const LATE_START: i32 = 1;
const MAX_LATE_START: usize = 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub score: i32,
    /// Character (not byte) indices in the text, one per query character.
    pub positions: Vec<usize>,
}

/// One entry of `rank`: where it was in the input and how it matched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ranked {
    pub index: usize,
    pub found: Match,
}

pub fn fuzzy_match(query: &str, text: &str) -> Option<Match> {
    let query: Vec<char> = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(fold)
        .collect();
    if query.is_empty() {
        return Some(Match {
            score: 0,
            positions: Vec::new(),
        });
    }
    let text: Vec<char> = text.chars().collect();
    if query.len() > text.len() {
        return None;
    }
    let folded: Vec<char> = text.iter().copied().map(fold).collect();

    // best[i][j]: the best score with query[i] placed on text[j], and the
    // column the previous query character was placed on.
    let mut best: Vec<Vec<Option<(i32, usize)>>> = vec![vec![None; text.len()]; query.len()];
    for (i, &wanted) in query.iter().enumerate() {
        for j in 0..text.len() {
            if folded[j] != wanted {
                continue;
            }
            let here = MATCH + if starts_word(&text, j) { WORD_START } else { 0 };
            if i == 0 {
                let late = j.min(MAX_LATE_START) as i32 * LATE_START;
                best[0][j] = Some((here - late, 0));
                continue;
            }
            let mut chosen: Option<(i32, usize)> = None;
            for (previous, entry) in best[i - 1].iter().enumerate().take(j) {
                let Some((score, _)) = *entry else {
                    continue;
                };
                let gap = (j - previous - 1) as i32;
                let link = if gap == 0 { CONSECUTIVE } else { -gap * GAP };
                let total = score + here + link;
                if chosen.is_none_or(|(top, _)| total > top) {
                    chosen = Some((total, previous));
                }
            }
            best[i][j] = chosen;
        }
    }

    let last = query.len() - 1;
    let (end, (score, _)) = best[last]
        .iter()
        .enumerate()
        .filter_map(|(j, entry)| entry.map(|found| (j, found)))
        .max_by_key(|&(j, (score, _))| (score, std::cmp::Reverse(j)))?;
    let mut positions = vec![0; query.len()];
    let mut column = end;
    for i in (0..query.len()).rev() {
        positions[i] = column;
        column = best[i][column].map_or(0, |(_, previous)| previous);
    }
    Some(Match { score, positions })
}

/// The items that match, best first; equal scores put the shorter text first,
/// then keep the input order. An empty query keeps every item in its input
/// order.
pub fn rank<S: AsRef<str>>(query: &str, items: &[S]) -> Vec<Ranked> {
    if query.chars().all(char::is_whitespace) {
        return (0..items.len())
            .map(|index| Ranked {
                index,
                found: Match {
                    score: 0,
                    positions: Vec::new(),
                },
            })
            .collect();
    }
    let mut found: Vec<Ranked> = items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            fuzzy_match(query, item.as_ref()).map(|found| Ranked { index, found })
        })
        .collect();
    found.sort_by_key(|ranked| {
        let length = items[ranked.index].as_ref().chars().count();
        (std::cmp::Reverse(ranked.found.score), length, ranked.index)
    });
    found
}

fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn starts_word(text: &[char], index: usize) -> bool {
    let Some(before) = index.checked_sub(1).map(|i| text[i]) else {
        return true;
    };
    !before.is_alphanumeric() || (before.is_lowercase() && text[index].is_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn positions(query: &str, text: &str) -> Vec<usize> {
        fuzzy_match(query, text).expect("matches").positions
    }

    #[test]
    fn the_query_must_appear_in_order() {
        assert!(fuzzy_match("sav", "Save As...").is_some());
        assert!(fuzzy_match("eav", "Save As...").is_none());
        assert!(fuzzy_match("saz", "Save").is_none());
        assert!(fuzzy_match("savee", "Save").is_none());
    }

    #[test]
    fn case_is_ignored_in_both_directions() {
        assert_eq!(positions("FIND", "find"), [0, 1, 2, 3]);
        assert_eq!(positions("find", "FIND"), [0, 1, 2, 3]);
    }

    #[test]
    fn spaces_in_the_query_are_ignored() {
        assert_eq!(
            positions("tog side", "Toggle Sidebar"),
            positions("togside", "Toggle Sidebar")
        );
    }

    #[test]
    fn an_empty_query_matches_everything_with_no_positions() {
        let found = fuzzy_match("", "anything").unwrap();
        assert_eq!((found.score, found.positions.len()), (0, 0));
        assert!(fuzzy_match("   ", "anything").is_some());
    }

    #[test]
    fn positions_are_character_indices_not_bytes() {
        assert_eq!(positions("e", "éé e"), [3]);
        assert_eq!(positions("ab", "äb ab"), [3, 4]);
    }

    #[test]
    fn letters_in_a_row_beat_scattered_letters() {
        let together = fuzzy_match("save", "Save").unwrap().score;
        let apart = fuzzy_match("save", "Show All Visible Edits").unwrap().score;
        assert!(together > apart);
    }

    #[test]
    fn word_starts_beat_letters_in_the_middle_of_a_word() {
        let initials = fuzzy_match("ts", "Toggle Sidebar").unwrap();
        assert_eq!(initials.positions, [0, 7]);
        let middle = fuzzy_match("ts", "Costs").unwrap();
        assert!(initials.score > middle.score);
    }

    #[test]
    fn the_best_placement_is_found_not_just_the_first() {
        // The leftmost "s" and "a" would be scattered; the word "Save" is a
        // solid run later in the text.
        assert_eq!(positions("sav", "Some Save"), [5, 6, 7]);
    }

    #[test]
    fn rank_orders_by_score_then_shorter_text_then_input_order() {
        let items = ["Toggle Sidebar", "Save As...", "Save", "Select All"];
        let order: Vec<usize> = rank("sa", &items).iter().map(|r| r.index).collect();
        // "Save" and "Save As..." score alike; the shorter one comes first.
        assert_eq!(order, [2, 1, 3, 0]);
        let ties = ["bb", "bb", "bb"];
        let order: Vec<usize> = rank("b", &ties).iter().map(|r| r.index).collect();
        assert_eq!(order, [0, 1, 2]);
    }

    #[test]
    fn rank_with_an_empty_query_keeps_every_item_in_order() {
        // Not even the shorter-text rule reorders them.
        let items = ["bbb", "a", "cc"];
        let ranked = rank("", &items);
        assert_eq!(
            ranked.iter().map(|r| r.index).collect::<Vec<_>>(),
            [0, 1, 2]
        );
    }

    #[test]
    fn rank_drops_what_does_not_match() {
        let items = ["Find", "Replace", "Save"];
        let order: Vec<usize> = rank("rep", &items).iter().map(|r| r.index).collect();
        assert_eq!(order, [1]);
    }
}
