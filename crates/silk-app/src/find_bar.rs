use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{
    Button, Context, Event, Frame, Id, Key, Margin, Response, RichText, TextEdit, Ui,
};
use silk_core::Editor;
use silk_core::search::{self, Match};
use silk_theme::Theme;

use crate::theming::{color32, ring};

const FIELD_ID: &str = "silk_find_field";
const REPLACE_ID: &str = "silk_replace_field";
const CONTROL_HEIGHT: f32 = 28.0;
const FIELD_WIDTH: f32 = 240.0;

#[derive(PartialEq)]
struct Stamp {
    tab: u64,
    revision: u64,
    query: String,
    case_sensitive: bool,
}

enum Action {
    Step(bool),
    Replace,
    ReplaceAll,
    Close,
}

#[derive(Clone, Copy, PartialEq)]
enum Field {
    Find,
    Replace,
}

/// Find in the active document: the bar above the editor and the matches
/// it shows. Closing the bar drops every match.
#[derive(Default)]
pub struct FindBar {
    open: bool,
    query: String,
    replacement: String,
    replace_visible: bool,
    case_sensitive: bool,
    matches: Vec<Match>,
    current: Option<usize>,
    stamp: Option<Stamp>,
    focus: Option<Field>,
    notice: Option<String>,
}

impl FindBar {
    /// Opens the bar with the field focused. A one-line selection becomes the query.
    pub fn open(&mut self, selected: Option<String>) {
        self.open_at(selected, Field::Find);
    }

    /// Like `open`, with the replacement field focused.
    pub fn open_replace(&mut self, selected: Option<String>) {
        self.replace_visible = true;
        self.open_at(selected, Field::Replace);
    }

    fn open_at(&mut self, selected: Option<String>, field: Field) {
        if let Some(text) = selected.filter(|text| !text.is_empty() && !text.contains('\n')) {
            self.query = text;
        }
        self.open = true;
        self.focus = Some(field);
        self.stamp = None;
        self.notice = None;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.matches.clear();
        self.current = None;
        self.stamp = None;
        self.notice = None;
    }

    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn matches(&self) -> &[Match] {
        &self.matches
    }

    pub fn current(&self) -> Option<usize> {
        self.current
    }

    /// Draws the bar. Returns true when the editor should scroll its caret into view.
    pub fn show(&mut self, ui: &mut Ui, theme: &Theme, editor: &mut Editor, tab: u64) -> bool {
        if !self.open {
            return false;
        }
        let mut reveal = self.refresh(editor, tab).1;
        let mut action = None;
        Frame::NONE
            .fill(color32(theme.ui.panel))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                action = self.controls(ui, theme);
            });
        match action {
            Some(Action::Step(forward)) => {
                self.notice = None;
                reveal |= self.step(editor, forward);
            }
            Some(Action::Replace) => reveal |= self.replace_current(editor, tab),
            Some(Action::ReplaceAll) => self.replace_all(editor),
            Some(Action::Close) => self.close(),
            None => {}
        }
        reveal | self.refresh(editor, tab).1
    }

    /// Brings the matches up to date after the editor changed them. Asks for
    /// another frame when it did, so the highlights are not a frame behind.
    pub fn sync(&mut self, ctx: &Context, editor: &mut Editor, tab: u64) {
        if self.refresh(editor, tab).0 {
            ctx.request_repaint();
        }
    }

    fn controls(&mut self, ui: &mut Ui, theme: &Theme) -> Option<Action> {
        let (find, replace) = (Id::NULL.with(FIELD_ID), Id::NULL.with(REPLACE_ID));
        let (enter_keys, escape) = ui.input(|input| {
            let enter = input.events.iter().find_map(|event| match event {
                Event::Key {
                    key: Key::Enter,
                    pressed: true,
                    modifiers,
                    ..
                } => Some(*modifiers),
                _ => None,
            });
            (enter, input.key_pressed(Key::Escape))
        });
        let enter = enter_keys.is_some();
        let shift = enter_keys.is_some_and(|keys| keys.shift);
        let replace_all = enter_keys.is_some_and(|keys| keys.command && keys.shift);
        let found = !self.matches.is_empty();
        let mut action = None;
        ui.vertical(|ui| {
            // Same control height as the dialog buttons' scale (DESIGN.md).
            ui.spacing_mut().interact_size.y = CONTROL_HEIGHT;
            ui.horizontal_wrapped(|ui| {
                let field = ui.add(
                    TextEdit::singleline(&mut self.query)
                        .id(find)
                        .hint_text("Find")
                        .desired_width(ui.available_width().min(FIELD_WIDTH)),
                );
                self.focus_field(ui, &field, Field::Find, find);
                if (field.has_focus() || field.lost_focus()) && enter {
                    field.request_focus();
                    action = Some(Action::Step(!shift));
                }
                if (field.has_focus() || field.lost_focus()) && escape {
                    action = Some(Action::Close);
                }
                if ring(theme, ui.add_enabled(found, Button::new("Previous"))).clicked() {
                    action = Some(Action::Step(false));
                }
                if ring(theme, ui.add_enabled(found, Button::new("Next"))).clicked() {
                    action = Some(Action::Step(true));
                }
                if ui
                    .selectable_label(self.case_sensitive, "Match case")
                    .clicked()
                {
                    self.case_sensitive = !self.case_sensitive;
                }
                let count = self.count_text();
                // An empty label makes a wrapping row jump back without moving down.
                if !count.is_empty() {
                    ui.label(RichText::new(count).small().weak());
                }
                if ui
                    .selectable_label(self.replace_visible, "Replace...")
                    .clicked()
                {
                    self.replace_visible = !self.replace_visible;
                    if self.replace_visible {
                        self.focus = Some(Field::Replace);
                    }
                }
                if ring(theme, ui.button("Close")).clicked() {
                    action = Some(Action::Close);
                }
            });
            if !self.replace_visible {
                return;
            }
            ui.horizontal_wrapped(|ui| {
                let field = ui.add(
                    TextEdit::singleline(&mut self.replacement)
                        .id(replace)
                        .hint_text("Replace")
                        .desired_width(ui.available_width().min(FIELD_WIDTH)),
                );
                self.focus_field(ui, &field, Field::Replace, replace);
                if (field.has_focus() || field.lost_focus()) && enter {
                    field.request_focus();
                    action = Some(if replace_all {
                        Action::ReplaceAll
                    } else {
                        Action::Replace
                    });
                }
                if (field.has_focus() || field.lost_focus()) && escape {
                    action = Some(Action::Close);
                }
                if ring(theme, ui.add_enabled(found, Button::new("Replace"))).clicked() {
                    action = Some(Action::Replace);
                }
                if ring(theme, ui.add_enabled(found, Button::new("Replace all"))).clicked() {
                    action = Some(Action::ReplaceAll);
                }
            });
        });
        action
    }

    fn focus_field(&mut self, ui: &Ui, response: &Response, field: Field, id: Id) {
        if self.focus == Some(field) {
            response.request_focus();
            let text = if field == Field::Find {
                &self.query
            } else {
                &self.replacement
            };
            select_all(ui.ctx(), id, text);
            self.focus = None;
        }
    }

    #[cfg(test)]
    pub fn status(&self) -> String {
        self.count_text()
    }

    fn count_text(&self) -> String {
        if let Some(notice) = &self.notice {
            return notice.clone();
        }
        match (self.current, self.matches.len()) {
            _ if self.query.is_empty() => String::new(),
            (_, 0) => "No results".to_string(),
            (Some(index), total) => format!("{} of {total}", index + 1),
            (None, 1) => "1 match".to_string(),
            (None, total) => format!("{total} matches"),
        }
    }

    /// Returns (recomputed, scroll the caret into view). A changed query or
    /// case setting selects the first match from the cursor on; an edit or a
    /// tab switch only recomputes the matches.
    fn refresh(&mut self, editor: &mut Editor, tab: u64) -> (bool, bool) {
        if !self.open {
            return (false, false);
        }
        let stamp = Stamp {
            tab,
            revision: editor.revision(),
            query: self.query.clone(),
            case_sensitive: self.case_sensitive,
        };
        if self.stamp.as_ref() == Some(&stamp) {
            return (false, false);
        }
        let search_changed = self.stamp.as_ref().is_none_or(|old| {
            old.query != stamp.query || old.case_sensitive != stamp.case_sensitive
        });
        if search_changed {
            self.notice = None;
        }
        self.matches = search::find_all(editor.buffer(), &self.query, self.case_sensitive);
        self.stamp = Some(stamp);
        self.current = None;
        if search_changed {
            let from = selection_edges(editor).0;
            if let Some(index) = search::step(&self.matches, from, true) {
                self.select(editor, index);
                return (true, true);
            }
        } else {
            self.current = self
                .matches
                .iter()
                .position(|found| editor.selection() == Some(*found));
        }
        (true, false)
    }

    fn step(&mut self, editor: &mut Editor, forward: bool) -> bool {
        let (start, end) = selection_edges(editor);
        let from = if forward { end } else { start };
        let Some(index) = search::step(&self.matches, from, forward) else {
            return false;
        };
        self.select(editor, index);
        true
    }

    /// Replaces the current match and moves on to the next one. With no
    /// current match it only selects the next, so nothing is replaced unseen.
    fn replace_current(&mut self, editor: &mut Editor, tab: u64) -> bool {
        self.notice = None;
        let Some(index) = self.current else {
            return self.step(editor, true);
        };
        if editor.selection() != Some(self.matches[index]) {
            return self.step(editor, true);
        }
        editor.replace_matches(&self.matches[index..=index], &self.replacement);
        self.refresh(editor, tab);
        self.step(editor, true);
        true
    }

    fn replace_all(&mut self, editor: &mut Editor) {
        let count = editor.replace_matches(&self.matches, &self.replacement);
        self.notice = Some(match count {
            0 => "No matches".to_string(),
            1 => "Replaced 1 match".to_string(),
            count => format!("Replaced {count} matches"),
        });
    }

    fn select(&mut self, editor: &mut Editor, index: usize) {
        let (start, end) = self.matches[index];
        editor.select_range(start, end);
        self.current = Some(index);
    }
}

fn selection_edges(editor: &Editor) -> (silk_core::Pos, silk_core::Pos) {
    editor
        .selection()
        .unwrap_or((editor.cursor(), editor.cursor()))
}

fn select_all(ctx: &Context, id: Id, text: &str) {
    if let Some(mut state) = TextEditState::load(ctx, id) {
        let end = CCursor::new(text.chars().count());
        state
            .cursor
            .set_char_range(Some(CCursorRange::two(CCursor::new(0), end)));
        state.store(ctx, id);
    }
}
