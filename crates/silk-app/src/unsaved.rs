use std::collections::VecDeque;

use eframe::egui::{Context, Id, RichText, Ui};
use silk_theme::Theme;

use crate::modal;
use crate::theming::{color32, primary_button, ring};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Save,
    Discard,
    Cancel,
}

/// The dirty tabs still waiting for a decision. Tabs are tracked by id so the
/// prompt keeps pointing at the same document if the tab order changes.
#[derive(Debug)]
pub struct Prompt {
    tabs: VecDeque<u64>,
    quitting: bool,
}

impl Prompt {
    pub fn close_tab(id: u64) -> Self {
        Self {
            tabs: VecDeque::from([id]),
            quitting: false,
        }
    }

    pub fn quit(ids: Vec<u64>) -> Self {
        Self {
            tabs: ids.into(),
            quitting: true,
        }
    }

    pub fn current(&self) -> Option<u64> {
        self.tabs.front().copied()
    }

    pub fn is_quit(&self) -> bool {
        self.quitting
    }

    /// The prompt for the next tab, or `None` once every tab has an answer.
    pub fn advance(mut self) -> Option<Self> {
        self.tabs.pop_front();
        (!self.tabs.is_empty()).then_some(self)
    }

    fn more(&self) -> usize {
        self.tabs.len().saturating_sub(1)
    }
}

/// Shows the modal for the prompt's current tab. Escape and a click outside
/// the dialog count as Cancel; Save has keyboard focus so Enter saves.
pub fn show(ctx: &Context, theme: &Theme, prompt: &Prompt, name: &str) -> Option<Choice> {
    let id = Id::NULL.with(("unsaved-changes", prompt.current()));
    let response = modal::show(ctx, id, |ui| content(ui, theme, prompt, name));
    response
        .inner
        .or_else(|| response.should_close().then_some(Choice::Cancel))
}

fn content(ui: &mut Ui, theme: &Theme, prompt: &Prompt, name: &str) -> Option<Choice> {
    modal::title(ui, "Unsaved changes");
    ui.label(question(prompt, name));
    if let Some(note) = remaining_note(prompt) {
        ui.label(RichText::new(note).color(color32(theme.ui.text_secondary)));
    }
    ui.add_space(modal::SECTION_GAP);
    buttons(ui, theme)
}

fn question(prompt: &Prompt, name: &str) -> String {
    let action = if prompt.is_quit() {
        "quitting"
    } else {
        "closing"
    };
    format!("Save changes to {name} before {action}?")
}

fn remaining_note(prompt: &Prompt) -> Option<String> {
    let more = prompt.more();
    let files = if more == 1 { "file has" } else { "files have" };
    (more > 0).then(|| format!("{more} more {files} unsaved changes."))
}

/// Keeps keyboard focus inside the dialog, on Save unless the user moved it.
fn buttons(ui: &mut Ui, theme: &Theme) -> Option<Choice> {
    ui.columns_const(|[cancel, discard, save]| {
        let cancel = modal::stretched(cancel, |ui| {
            let button = ui.button("Cancel");
            ring(theme, button)
        });
        let discard = modal::stretched(discard, |ui| {
            let button = ui.button("Discard");
            ring(theme, button)
        });
        let save = modal::stretched(save, |ui| primary_button(ui, theme, "Save"));
        let focused = [&cancel, &discard, &save]
            .iter()
            .any(|button| button.has_focus());
        if !focused {
            save.request_focus();
        }
        [
            (&cancel, Choice::Cancel),
            (&discard, Choice::Discard),
            (&save, Choice::Save),
        ]
        .into_iter()
        .find(|(button, _)| button.clicked())
        .map(|(_, choice)| choice)
    })
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Event, Key, Modifiers};

    use super::*;
    use crate::test_support::raw_input;

    fn press(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn frame(ctx: &Context, prompt: &Prompt, events: Vec<Event>) -> Option<Choice> {
        let mut choice = None;
        let theme = Theme::default();
        ctx.run_ui(raw_input(events), |ui| {
            choice = show(ui.ctx(), &theme, prompt, "notes.txt");
        })
        .drop_without_applying_deltas();
        choice
    }

    fn settled(prompt: &Prompt) -> Context {
        let ctx = Context::default();
        for _ in 0..3 {
            assert_eq!(frame(&ctx, prompt, vec![]), None);
        }
        ctx
    }

    #[test]
    fn a_close_prompt_has_one_tab_and_a_quit_prompt_walks_through_all() {
        let prompt = Prompt::close_tab(7);
        assert_eq!(prompt.current(), Some(7));
        assert!(!prompt.is_quit());
        assert!(prompt.advance().is_none());

        let prompt = Prompt::quit(vec![1, 2]);
        assert!(prompt.is_quit());
        assert_eq!(prompt.more(), 1);
        let prompt = prompt.advance().unwrap();
        assert_eq!(prompt.current(), Some(2));
        assert!(prompt.advance().is_none());
    }

    #[test]
    fn enter_chooses_save_by_default() {
        let prompt = Prompt::close_tab(1);
        let ctx = settled(&prompt);
        let events = vec![press(Key::Enter, Modifiers::NONE)];
        assert_eq!(frame(&ctx, &prompt, events), Some(Choice::Save));
    }

    #[test]
    fn escape_chooses_cancel() {
        let prompt = Prompt::close_tab(1);
        let ctx = settled(&prompt);
        let events = vec![press(Key::Escape, Modifiers::NONE)];
        assert_eq!(frame(&ctx, &prompt, events), Some(Choice::Cancel));
    }

    #[test]
    fn shift_tab_moves_focus_to_discard() {
        let prompt = Prompt::close_tab(1);
        let ctx = settled(&prompt);
        frame(&ctx, &prompt, vec![press(Key::Tab, Modifiers::SHIFT)]);
        frame(&ctx, &prompt, vec![]);
        let events = vec![press(Key::Enter, Modifiers::NONE)];
        assert_eq!(frame(&ctx, &prompt, events), Some(Choice::Discard));
    }

    #[test]
    fn tab_wraps_from_save_to_cancel() {
        let prompt = Prompt::close_tab(1);
        let ctx = settled(&prompt);
        frame(&ctx, &prompt, vec![press(Key::Tab, Modifiers::NONE)]);
        frame(&ctx, &prompt, vec![]);
        frame(&ctx, &prompt, vec![]);
        let events = vec![press(Key::Enter, Modifiers::NONE)];
        assert_eq!(frame(&ctx, &prompt, events), Some(Choice::Cancel));
    }

    #[test]
    fn the_question_names_the_file_and_the_action() {
        assert_eq!(
            question(&Prompt::close_tab(1), "a.rs"),
            "Save changes to a.rs before closing?"
        );
        assert_eq!(
            question(&Prompt::quit(vec![1]), "a.rs"),
            "Save changes to a.rs before quitting?"
        );
    }

    #[test]
    fn only_a_quit_with_more_tabs_shows_a_remaining_note() {
        assert_eq!(remaining_note(&Prompt::quit(vec![1])), None);
        assert_eq!(
            remaining_note(&Prompt::quit(vec![1, 2])).as_deref(),
            Some("1 more file has unsaved changes.")
        );
        assert_eq!(
            remaining_note(&Prompt::quit(vec![1, 2, 3])).as_deref(),
            Some("2 more files have unsaved changes.")
        );
    }
}
