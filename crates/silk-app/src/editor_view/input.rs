use eframe::egui::{Event, EventFilter, Key, Modifiers};
use silk_core::Editor;

pub const EVENT_FILTER: EventFilter = EventFilter {
    tab: true,
    horizontal_arrows: true,
    vertical_arrows: true,
    escape: false,
};

#[derive(Debug, Default, PartialEq)]
pub struct Applied {
    pub handled: bool,
    pub copied: Option<String>,
}

/// `page_lines` is how many lines Page Up and Page Down move.
pub fn apply_events(editor: &mut Editor, events: &[Event], page_lines: usize) -> Applied {
    let mut applied = Applied::default();
    for event in events {
        apply_event(editor, event, page_lines, &mut applied);
    }
    applied
}

fn apply_event(editor: &mut Editor, event: &Event, page_lines: usize, applied: &mut Applied) {
    match event {
        Event::Text(text) => editor.type_text(text),
        Event::Paste(text) => editor.insert_str(&normalize_newlines(text)),
        Event::Copy => applied.copied = editor.selected_text(),
        Event::Cut => cut(editor, applied),
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } if apply_key(editor, *key, *modifiers, page_lines) => {}
        _ => return,
    }
    applied.handled = true;
}

fn cut(editor: &mut Editor, applied: &mut Applied) {
    applied.copied = editor.selected_text();
    if applied.copied.is_some() {
        editor.backspace();
    }
}

fn normalize_newlines(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// Word jumps use Ctrl, or Option on macOS.
fn jumps_words(modifiers: Modifiers) -> bool {
    if cfg!(target_os = "macos") {
        modifiers.alt
    } else {
        modifiers.ctrl
    }
}

/// Word, document and page movement. Page keys with Ctrl or Alt held are left
/// alone so they stay free for shortcuts.
fn navigate(editor: &mut Editor, key: Key, modifiers: Modifiers, page_lines: usize) -> bool {
    let extend = modifiers.shift;
    let words = jumps_words(modifiers);
    let paging = !modifiers.command && !modifiers.alt && !modifiers.ctrl;
    match key {
        Key::ArrowLeft if words => editor.move_word_left(extend),
        Key::ArrowRight if words => editor.move_word_right(extend),
        Key::Home if modifiers.command => editor.move_document_start(extend),
        Key::End if modifiers.command => editor.move_document_end(extend),
        Key::PageUp if paging => editor.move_page_up(page_lines, extend),
        Key::PageDown if paging => editor.move_page_down(page_lines, extend),
        _ => return false,
    }
    true
}

fn apply_key(editor: &mut Editor, key: Key, modifiers: Modifiers, page_lines: usize) -> bool {
    if navigate(editor, key, modifiers, page_lines) {
        return true;
    }
    if modifiers.command {
        return apply_shortcut(editor, key, modifiers.shift);
    }
    let extend = modifiers.shift;
    match key {
        Key::Enter => editor.newline(),
        Key::Tab if extend => editor.dedent(),
        Key::Tab => editor.indent(),
        Key::Backspace => editor.backspace(),
        Key::Delete => editor.delete_forward(),
        Key::ArrowLeft => editor.move_left(extend),
        Key::ArrowRight => editor.move_right(extend),
        Key::ArrowUp => editor.move_up(extend),
        Key::ArrowDown => editor.move_down(extend),
        Key::Home => editor.move_home(extend),
        Key::End => editor.move_end(extend),
        _ => return false,
    }
    true
}

fn apply_shortcut(editor: &mut Editor, key: Key, shift: bool) -> bool {
    match (key, shift) {
        (Key::A, _) => editor.select_all(),
        (Key::Z, false) => {
            editor.undo();
        }
        (Key::Z, true) | (Key::Y, _) => {
            editor.redo();
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: usize = 3;

    fn press(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn tap(key: Key) -> Event {
        press(key, Modifiers::NONE)
    }

    fn apply(text: &str, events: &[Event]) -> (Editor, Applied) {
        let mut editor = Editor::from_text(text);
        let applied = apply_events(&mut editor, events, PAGE);
        (editor, applied)
    }

    #[test]
    fn typed_text_is_inserted_at_the_cursor() {
        let (editor, applied) = apply("ac", &[tap(Key::ArrowRight), Event::Text("b".into())]);
        assert_eq!(editor.text(), "abc");
        assert!(applied.handled);
    }

    #[test]
    fn enter_backspace_and_delete_edit_the_text() {
        let events = [tap(Key::Enter), tap(Key::Backspace), tap(Key::Delete)];
        let (editor, _) = apply("ab", &events);
        assert_eq!(editor.text(), "b");
    }

    #[test]
    fn shift_with_arrows_extends_the_selection() {
        let events = [
            press(Key::ArrowRight, Modifiers::SHIFT),
            press(Key::ArrowRight, Modifiers::SHIFT),
        ];
        let (editor, _) = apply("hello", &events);
        assert_eq!(editor.selected_text().as_deref(), Some("he"));
    }

    #[test]
    fn home_and_end_move_within_the_line() {
        let (editor, _) = apply("abc\ndef", &[tap(Key::ArrowDown), tap(Key::End)]);
        assert_eq!(editor.cursor(), silk_core::Pos::new(1, 3));
        let (editor, _) = apply("abc\ndef", &[tap(Key::ArrowDown), tap(Key::Home)]);
        assert_eq!(editor.cursor(), silk_core::Pos::new(1, 0));
    }

    #[test]
    fn tab_indents_and_shift_tab_dedents() {
        let (editor, applied) = apply("x", &[tap(Key::Tab)]);
        assert_eq!(editor.text(), "    x");
        assert!(applied.handled);

        let (editor, applied) = apply("    x", &[press(Key::Tab, Modifiers::SHIFT)]);
        assert_eq!(editor.text(), "x");
        assert!(applied.handled);
    }

    #[test]
    fn shift_tab_with_nothing_to_remove_is_still_taken_by_the_editor() {
        let (editor, applied) = apply("x", &[press(Key::Tab, Modifiers::SHIFT)]);
        assert_eq!(editor.text(), "x");
        assert!(applied.handled);
    }

    #[test]
    fn tab_with_a_selection_keeps_the_selected_text() {
        let events = [
            press(Key::ArrowRight, Modifiers::SHIFT),
            press(Key::ArrowRight, Modifiers::SHIFT),
            tap(Key::Tab),
        ];
        let (editor, _) = apply("hello", &events);
        assert_eq!(editor.text(), "he    llo");
        assert_eq!(editor.selection(), None);
        assert_eq!(editor.cursor(), silk_core::Pos::new(0, 6));
    }

    #[test]
    fn tab_with_a_backward_selection_inserts_at_its_end() {
        let events = [
            tap(Key::End),
            press(Key::ArrowLeft, Modifiers::SHIFT),
            press(Key::ArrowLeft, Modifiers::SHIFT),
            tap(Key::Tab),
        ];
        let (editor, _) = apply("hello", &events);
        assert_eq!(editor.text(), "hello    ");
        assert_eq!(editor.cursor(), silk_core::Pos::new(0, 9));
    }

    #[test]
    fn tab_with_a_multiline_selection_indents_every_selected_line() {
        let events = [
            press(Key::ArrowDown, Modifiers::SHIFT),
            press(Key::ArrowDown, Modifiers::SHIFT),
            press(Key::ArrowRight, Modifiers::SHIFT),
            tap(Key::Tab),
        ];
        let (editor, _) = apply("ab\ncd\nef", &events);
        assert_eq!(editor.text(), "    ab\n    cd\n    ef");
        assert_eq!(
            editor.selected_text().as_deref(),
            Some("    ab\n    cd\n    e")
        );
    }

    #[test]
    fn a_selection_ending_at_a_line_start_leaves_that_line_alone() {
        let events = [press(Key::ArrowDown, Modifiers::SHIFT), tap(Key::Tab)];
        let (editor, _) = apply("ab\ncd", &events);
        assert_eq!(editor.text(), "    ab\ncd");
    }

    #[test]
    fn shift_tab_dedents_every_selected_line() {
        let events = [
            press(Key::A, Modifiers::COMMAND),
            press(Key::Tab, Modifiers::SHIFT),
        ];
        let (editor, _) = apply("    a\n  b\nc", &events);
        assert_eq!(editor.text(), "a\nb\nc");
    }

    #[test]
    fn enter_carries_the_indentation_of_the_line() {
        let events = [tap(Key::End), tap(Key::Enter), Event::Text("y".into())];
        let (editor, _) = apply("    x", &events);
        assert_eq!(editor.text(), "    x\n    y");
    }

    #[test]
    fn undo_reverts_a_whole_multiline_indent_in_one_step() {
        let events = [
            press(Key::A, Modifiers::COMMAND),
            tap(Key::Tab),
            press(Key::Z, Modifiers::COMMAND),
        ];
        let (editor, _) = apply("a\nb\nc", &events);
        assert_eq!(editor.text(), "a\nb\nc");
        assert_eq!(editor.selected_text().as_deref(), Some("a\nb\nc"));
    }

    #[test]
    fn undo_after_tab_with_a_selection_restores_the_text() {
        let mut editor = Editor::from_text("hello");
        apply_events(
            &mut editor,
            &[press(Key::ArrowRight, Modifiers::SHIFT), tap(Key::Tab)],
            PAGE,
        );
        apply_events(&mut editor, &[press(Key::Z, Modifiers::COMMAND)], PAGE);
        assert_eq!(editor.text(), "hello");
        apply_events(&mut editor, &[press(Key::Y, Modifiers::COMMAND)], PAGE);
        assert_eq!(editor.text(), "h    ello");
    }

    #[test]
    fn undo_and_redo_shortcuts() {
        let mut editor = Editor::new();
        editor.insert_str("abc");
        apply_events(&mut editor, &[press(Key::Z, Modifiers::COMMAND)], PAGE);
        assert_eq!(editor.text(), "");
        apply_events(&mut editor, &[press(Key::Y, Modifiers::COMMAND)], PAGE);
        assert_eq!(editor.text(), "abc");
        apply_events(&mut editor, &[press(Key::Z, Modifiers::COMMAND)], PAGE);
        let shift_redo = Modifiers::COMMAND | Modifiers::SHIFT;
        apply_events(&mut editor, &[press(Key::Z, shift_redo)], PAGE);
        assert_eq!(editor.text(), "abc");
    }

    #[test]
    fn select_all_shortcut_selects_everything() {
        let (editor, _) = apply("a\nb", &[press(Key::A, Modifiers::COMMAND)]);
        assert_eq!(editor.selected_text().as_deref(), Some("a\nb"));
    }

    #[test]
    fn copy_reports_the_selection_without_changing_the_text() {
        let events = [press(Key::A, Modifiers::COMMAND), Event::Copy];
        let (editor, applied) = apply("hi", &events);
        assert_eq!(applied.copied.as_deref(), Some("hi"));
        assert_eq!(editor.text(), "hi");
    }

    #[test]
    fn cut_removes_the_selection_and_reports_it() {
        let events = [press(Key::A, Modifiers::COMMAND), Event::Cut];
        let (editor, applied) = apply("hi", &events);
        assert_eq!(applied.copied.as_deref(), Some("hi"));
        assert_eq!(editor.text(), "");
    }

    #[test]
    fn cut_without_a_selection_changes_nothing() {
        let (editor, applied) = apply("hi", &[tap(Key::End), Event::Cut]);
        assert_eq!(applied.copied, None);
        assert_eq!(editor.text(), "hi");
    }

    #[test]
    fn paste_normalizes_windows_newlines() {
        let (editor, _) = apply("", &[Event::Paste("a\r\nb".into())]);
        assert_eq!(editor.text(), "a\nb");
    }

    #[test]
    fn released_and_unknown_keys_are_ignored() {
        let released = Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let (editor, applied) = apply("a", &[released, tap(Key::F1), Event::PointerGone]);
        assert_eq!(editor.text(), "a");
        assert_eq!(applied, Applied::default());
    }

    fn word_jump(shift: bool) -> Modifiers {
        Modifiers {
            ctrl: !cfg!(target_os = "macos"),
            alt: cfg!(target_os = "macos"),
            command: !cfg!(target_os = "macos"),
            shift,
            ..Modifiers::NONE
        }
    }

    fn with_command(shift: bool) -> Modifiers {
        Modifiers {
            command: true,
            shift,
            ..Modifiers::NONE
        }
    }

    #[test]
    fn word_jumps_move_by_words_and_shift_extends() {
        let (editor, applied) = apply("foo bar", &[press(Key::ArrowRight, word_jump(false))]);
        assert_eq!(editor.cursor(), silk_core::Pos::new(0, 3));
        assert!(applied.handled);

        let events = [
            press(Key::ArrowRight, word_jump(true)),
            press(Key::ArrowRight, word_jump(true)),
        ];
        let (editor, _) = apply("foo bar", &events);
        assert_eq!(editor.selected_text().as_deref(), Some("foo bar"));

        let events = [tap(Key::End), press(Key::ArrowLeft, word_jump(true))];
        let (editor, _) = apply("foo bar", &events);
        assert_eq!(editor.selected_text().as_deref(), Some("bar"));
    }

    #[test]
    fn command_home_and_end_jump_to_the_document_edges() {
        let text = "one\ntwo\nthree";
        let (editor, _) = apply(text, &[press(Key::End, with_command(false))]);
        assert_eq!(editor.cursor(), silk_core::Pos::new(2, 5));

        let events = [
            press(Key::End, with_command(false)),
            press(Key::Home, with_command(true)),
        ];
        let (editor, _) = apply(text, &events);
        assert_eq!(editor.selected_text().as_deref(), Some(text));
    }

    #[test]
    fn page_keys_move_by_the_page_and_shift_extends() {
        let text = "a\nb\nc\nd\ne\nf\ng";
        let (editor, applied) = apply(text, &[tap(Key::PageDown)]);
        assert_eq!(editor.cursor(), silk_core::Pos::new(PAGE, 0));
        assert!(applied.handled);

        let events = [tap(Key::PageDown), tap(Key::PageUp)];
        let (editor, _) = apply(text, &events);
        assert_eq!(editor.cursor(), silk_core::Pos::new(0, 0));

        let (editor, _) = apply(text, &[press(Key::PageDown, Modifiers::SHIFT)]);
        assert_eq!(editor.selected_text().as_deref(), Some("a\nb\nc\n"));
    }

    #[test]
    fn page_keys_with_ctrl_or_alt_are_left_for_shortcuts() {
        for modifiers in [with_command(false), Modifiers::ALT, Modifiers::CTRL] {
            let (editor, applied) = apply("a\nb\nc\nd\ne", &[press(Key::PageDown, modifiers)]);
            assert_eq!(editor.cursor(), silk_core::Pos::new(0, 0));
            assert!(!applied.handled);
        }
    }

    #[test]
    fn plain_arrows_and_the_select_all_shortcut_still_work() {
        let events = [
            tap(Key::ArrowRight),
            press(Key::ArrowRight, Modifiers::SHIFT),
        ];
        let (editor, _) = apply("abc", &events);
        assert_eq!(editor.selected_text().as_deref(), Some("b"));
        let (editor, _) = apply("a b", &[press(Key::A, Modifiers::COMMAND)]);
        assert_eq!(editor.selected_text().as_deref(), Some("a b"));
    }

    #[test]
    fn typed_text_follows_the_editors_indent_rules_but_pasted_text_does_not() {
        let rules = silk_core::IndentRules {
            brackets: true,
            colon: false,
        };
        let mut editor = Editor::from_text("    ");
        editor.set_indent_rules(rules);
        editor.set_cursor(silk_core::Pos::new(0, 4));
        apply_events(&mut editor, &[Event::Text("}".into())], PAGE);
        assert_eq!(editor.text(), "}");

        let mut editor = Editor::from_text("    ");
        editor.set_indent_rules(rules);
        editor.set_cursor(silk_core::Pos::new(0, 4));
        apply_events(&mut editor, &[Event::Paste("}".into())], PAGE);
        assert_eq!(editor.text(), "    }");
    }

    #[test]
    fn enter_in_a_language_with_rules_indents_after_an_opener() {
        let mut editor = Editor::from_text("fn f() {");
        editor.set_indent_rules(silk_core::IndentRules {
            brackets: true,
            colon: false,
        });
        editor.move_document_end(false);
        apply_events(&mut editor, &[tap(Key::Enter)], PAGE);
        assert_eq!(editor.text(), "fn f() {\n    ");
    }
}
