mod input;
mod layout;
mod paint;

use eframe::egui::{Color32, CursorIcon, Pos2, Rect, Response, ScrollArea, Sense, Ui};
use silk_core::search::Match;
use silk_core::{Editor, IndentRules, Pos};
use silk_theme::Theme;

use crate::fonts;
use crate::syntax::Syntax;
use layout::Layout;
use paint::Scene;

#[derive(Default)]
pub struct CaretBlink {
    restarted_at: f64,
}

impl CaretBlink {
    fn restart(&mut self, now: f64) {
        self.restarted_at = now;
    }

    fn idle_seconds(&self, now: f64) -> f64 {
        now - self.restarted_at
    }
}

/// When the editor takes keyboard focus.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Focus {
    /// On a click, or when nothing else has focus.
    #[default]
    Auto,
    /// Right now, whatever has focus.
    Take,
    /// Only on a click: another editor is the one in use.
    Click,
}

pub struct EditorView<'a> {
    editor: &'a mut Editor,
    theme: &'a Theme,
    blink: &'a mut CaretBlink,
    syntax: Option<&'a mut Syntax>,
    id_salt: u64,
    found: &'a [Match],
    current_found: Option<usize>,
    reveal_caret: bool,
    font_size: f32,
    focus: Focus,
}

impl<'a> EditorView<'a> {
    pub fn new(editor: &'a mut Editor, theme: &'a Theme, blink: &'a mut CaretBlink) -> Self {
        editor.set_indent_rules(IndentRules::default());
        Self {
            editor,
            theme,
            blink,
            syntax: None,
            id_salt: 0,
            found: &[],
            current_found: None,
            reveal_caret: false,
            font_size: fonts::EDITOR_SIZE_DEFAULT,
            focus: Focus::Auto,
        }
    }

    /// Highlights with `syntax`, and indents the way its language does.
    pub fn syntax(mut self, syntax: Option<&'a mut Syntax>) -> Self {
        if let Some(syntax) = &syntax {
            self.editor.set_indent_rules(syntax.indent_rules());
        }
        self.syntax = syntax;
        self
    }

    /// Highlights search matches; `current` is the one the search is on.
    pub fn matches(mut self, found: &'a [Match], current: Option<usize>) -> Self {
        self.found = found;
        self.current_found = current;
        self
    }

    /// Scrolls the caret into view on this frame even without input.
    pub fn reveal_caret(mut self, reveal: bool) -> Self {
        self.reveal_caret = reveal;
        self
    }

    /// The text size, kept inside the supported range.
    pub fn font_size(mut self, size: f32) -> Self {
        self.font_size = fonts::clamp_editor_size(size);
        self
    }

    pub fn focus(mut self, focus: Focus) -> Self {
        self.focus = focus;
        self
    }

    /// Gives each document its own scroll position and focus identity.
    pub fn id_salt(mut self, id_salt: u64) -> Self {
        self.id_salt = id_salt;
        self
    }

    pub fn show(mut self, ui: &mut Ui) {
        ScrollArea::both()
            .id_salt(self.id_salt)
            .auto_shrink(false)
            .show_viewport(ui, |ui, viewport| self.show_document(ui, viewport));
    }

    fn show_document(&mut self, ui: &mut Ui, viewport: Rect) {
        let layout = Layout::measure(ui, self.editor.buffer(), self.font_size);
        let size = layout.content_size(self.editor.buffer(), viewport.size());
        let (_, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        self.claim_focus(ui, &response);

        let page_lines = page_lines(viewport.height(), layout.line_height);
        let interacted = self.handle_input(ui, &response, &layout, page_lines);
        let now = ui.input(|input| input.time);
        if interacted {
            self.blink.restart(now);
        }
        let highlighter = self
            .syntax
            .as_mut()
            .map(|syntax| syntax.refreshed(self.editor));
        Scene::new(ui, self.editor, &layout, self.theme, highlighter)
            .matches(self.found, self.current_found)
            .paint(self.blink.idle_seconds(now), response.has_focus());
        if interacted || self.reveal_caret {
            self.scroll_to_caret(ui, &layout);
        }
    }

    fn claim_focus(&self, ui: &Ui, response: &Response) {
        let idle = ui.memory(|memory| memory.focused().is_none());
        let wanted = match self.focus {
            Focus::Auto => idle,
            Focus::Take => true,
            Focus::Click => false,
        };
        if response.is_pointer_button_down_on() || wanted {
            response.request_focus();
        }
        ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, input::EVENT_FILTER));
    }

    fn handle_input(
        &mut self,
        ui: &Ui,
        response: &Response,
        layout: &Layout,
        page_lines: usize,
    ) -> bool {
        let typed = response.has_focus() && self.handle_keyboard(ui, page_lines);
        let pointed = self.handle_pointer(ui, response, layout);
        typed || pointed
    }

    fn handle_keyboard(&mut self, ui: &Ui, page_lines: usize) -> bool {
        let applied = ui.input(|input| input::apply_events(self.editor, &input.events, page_lines));
        if let Some(text) = applied.copied {
            ui.ctx().copy_text(text);
        }
        applied.handled
    }

    fn handle_pointer(&mut self, ui: &Ui, response: &Response, layout: &Layout) -> bool {
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Text);
        }
        let Some(point) = response.interact_pointer_pos() else {
            return false;
        };
        let target = layout.position_at(ui.painter(), self.editor.buffer(), point);
        if response.triple_clicked() {
            self.editor.select_line(target.line);
            return true;
        }
        if response.double_clicked() {
            let under = Pos::new(target.line, self.column_under(ui, layout, point, target));
            self.editor.select_word_at(under);
            return true;
        }
        let (pressed, shift) =
            ui.input(|input| (input.pointer.primary_pressed(), input.modifiers.shift));
        if pressed && !shift {
            self.editor.set_cursor(target);
        } else if pressed || response.dragged() {
            self.editor.select_to(target);
        } else {
            return false;
        }
        true
    }

    /// The column of the character under `point`. `target` is the nearest gap
    /// between characters, which is the one before the pointer when the
    /// pointer is on the left half of a character, otherwise the one after.
    fn column_under(&self, ui: &Ui, layout: &Layout, point: Pos2, target: Pos) -> usize {
        let text = self.editor.buffer().line(target.line).unwrap_or_default();
        let galley = layout.galley(ui.painter(), text, Color32::PLACEHOLDER);
        let gap = layout.caret_rect(&galley, target);
        if point.x < gap.left() {
            target.col.saturating_sub(1)
        } else {
            target.col
        }
    }

    fn scroll_to_caret(&self, ui: &Ui, layout: &Layout) {
        let cursor = self.editor.cursor();
        let text = self.editor.buffer().line(cursor.line).unwrap_or_default();
        let galley = layout.galley(ui.painter(), text, Color32::PLACEHOLDER);
        let caret = layout.caret_rect(&galley, cursor);
        ui.scroll_to_rect(layout.scroll_target(caret), None);
    }
}

/// A page is the lines on screen minus one, so the last line stays in view.
fn page_lines(viewport_height: f32, line_height: f32) -> usize {
    let visible = (viewport_height / line_height).floor();
    (visible as usize).saturating_sub(1).max(1)
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, vec2};
    use silk_core::Pos;

    use super::*;
    use crate::fonts;

    struct Harness {
        ctx: Context,
        editor: Editor,
        theme: Theme,
        blink: CaretBlink,
        time: f64,
    }

    impl Harness {
        fn new(text: &str) -> Self {
            let mut harness = Self {
                ctx: Context::default(),
                editor: Editor::from_text(text),
                theme: Theme::dark(),
                blink: CaretBlink::default(),
                time: 0.0,
            };
            fonts::install(&harness.ctx);
            harness.frame(vec![]);
            harness
        }

        fn frame(&mut self, events: Vec<Event>) -> Layout {
            self.frame_with(Modifiers::NONE, events)
        }

        /// One frame 50 ms after the last, so quick clicks count as multi-clicks.
        fn frame_with(&mut self, modifiers: Modifiers, events: Vec<Event>) -> Layout {
            self.time += 0.05;
            let mut held = vec![Event::ModifiersChanged(modifiers)];
            held.extend(events);
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
                time: Some(self.time),
                events: held,
                ..Default::default()
            };
            let mut measured = None;
            let output = self.ctx.run_ui(input, |ui| {
                measured = Some(Layout::measure(
                    ui,
                    self.editor.buffer(),
                    fonts::EDITOR_SIZE_DEFAULT,
                ));
                EditorView::new(&mut self.editor, &self.theme, &mut self.blink).show(ui);
            });
            output.drop_without_applying_deltas();
            measured.expect("the frame ran")
        }

        fn point_at(&mut self, target: Pos) -> Pos2 {
            let layout = self.frame(vec![]);
            let x = layout.text_left() + target.col as f32 * layout.char_width;
            let y = layout.line_top(target.line) + layout.line_height / 2.0;
            Pos2::new(x, y)
        }
    }

    fn primary_button(position: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos: position,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn the_editor_takes_keyboard_focus_on_its_own() {
        let mut harness = Harness::new("");
        harness.frame(vec![Event::Text("let".into())]);
        assert_eq!(harness.editor.text(), "let");
    }

    #[test]
    fn clicking_places_the_cursor() {
        let mut harness = Harness::new("hello\nworld");
        let click = harness.point_at(Pos::new(1, 2));
        harness.frame(vec![
            Event::PointerMoved(click),
            primary_button(click, true),
        ]);
        assert_eq!(harness.editor.cursor(), Pos::new(1, 2));
        assert_eq!(harness.editor.selection(), None);
    }

    #[test]
    fn dragging_selects_from_the_press_point() {
        let mut harness = Harness::new("hello\nworld");
        let start = harness.point_at(Pos::new(1, 2));
        let end = harness.point_at(Pos::new(0, 1));
        harness.frame(vec![
            Event::PointerMoved(start),
            primary_button(start, true),
        ]);
        harness.frame(vec![Event::PointerMoved(end)]);
        harness.frame(vec![primary_button(end, false)]);
        assert_eq!(
            harness.editor.selection(),
            Some((Pos::new(0, 1), Pos::new(1, 2)))
        );
    }

    #[test]
    fn clicking_below_the_text_moves_to_the_end() {
        let mut harness = Harness::new("hello\nworld");
        let below = harness.point_at(Pos::new(14, 30));
        harness.frame(vec![
            Event::PointerMoved(below),
            primary_button(below, true),
        ]);
        assert_eq!(harness.editor.cursor(), Pos::new(1, 5));
    }

    #[test]
    fn a_page_is_the_visible_lines_minus_one_and_never_zero() {
        assert_eq!(page_lines(300.0, 20.0), 14);
        assert_eq!(page_lines(310.0, 20.0), 14);
        assert_eq!(page_lines(20.0, 20.0), 1);
        assert_eq!(page_lines(0.0, 20.0), 1);
    }

    #[test]
    fn page_down_and_page_up_move_the_caret_by_a_screen() {
        let text = (0..300)
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        let mut harness = Harness::new(&text);
        let press = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        harness.frame(vec![press(Key::PageDown)]);
        let first = harness.editor.cursor().line;
        assert!(first >= 10, "a page is several lines, not {first}");
        harness.frame(vec![press(Key::PageDown)]);
        assert_eq!(harness.editor.cursor().line, first * 2);
        harness.frame(vec![press(Key::PageUp)]);
        assert_eq!(harness.editor.cursor().line, first);
    }

    #[test]
    fn the_view_gives_the_editor_its_languages_indent_rules_and_takes_them_away_again() {
        let ctx = Context::default();
        fonts::install(&ctx);
        let theme = Theme::dark();
        let mut blink = CaretBlink::default();
        let input = || RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
            ..Default::default()
        };

        let mut editor = Editor::from_text("if x:");
        editor.move_end(false);
        let mut syntax = Syntax::for_path(std::path::Path::new("a.py")).unwrap();
        ctx.run_ui(input(), |ui| {
            EditorView::new(&mut editor, &theme, &mut blink)
                .syntax(Some(&mut syntax))
                .show(ui);
        })
        .drop_without_applying_deltas();
        editor.newline();
        assert_eq!(editor.text(), "if x:\n    ");

        let mut editor = Editor::from_text("if x:");
        editor.move_end(false);
        ctx.run_ui(input(), |ui| {
            EditorView::new(&mut editor, &theme, &mut blink).show(ui);
        })
        .drop_without_applying_deltas();
        editor.newline();
        assert_eq!(editor.text(), "if x:\n");
    }

    fn click(harness: &mut Harness, at: Pos2) {
        harness.frame(vec![Event::PointerMoved(at), primary_button(at, true)]);
        harness.frame(vec![primary_button(at, false)]);
    }

    #[test]
    fn a_double_click_selects_the_word_under_the_pointer() {
        let mut harness = Harness::new("hello world");
        let at = harness.point_at(Pos::new(0, 2));
        click(&mut harness, at);
        click(&mut harness, at);
        assert_eq!(harness.editor.selected_text().as_deref(), Some("hello"));
    }

    #[test]
    fn the_right_half_of_a_words_last_letter_still_selects_that_word() {
        let mut harness = Harness::new("hello world");
        let gap = harness.point_at(Pos::new(0, 5));
        let at = Pos2::new(gap.x - 2.0, gap.y);
        click(&mut harness, at);
        click(&mut harness, at);
        assert_eq!(harness.editor.selected_text().as_deref(), Some("hello"));
    }

    #[test]
    fn a_triple_click_selects_the_line_with_its_break() {
        let mut harness = Harness::new("hello\nworld\nend");
        let at = harness.point_at(Pos::new(1, 2));
        for _ in 0..3 {
            click(&mut harness, at);
        }
        assert_eq!(harness.editor.selected_text().as_deref(), Some("world\n"));
    }

    #[test]
    fn a_triple_click_on_the_last_line_stops_at_its_end() {
        let mut harness = Harness::new("hello\nworld");
        let at = harness.point_at(Pos::new(1, 2));
        for _ in 0..3 {
            click(&mut harness, at);
        }
        assert_eq!(harness.editor.selected_text().as_deref(), Some("world"));
    }

    #[test]
    fn a_double_click_on_an_empty_line_selects_nothing() {
        let mut harness = Harness::new("a\n\nb");
        let at = harness.point_at(Pos::new(1, 0));
        click(&mut harness, at);
        click(&mut harness, at);
        assert_eq!(harness.editor.selection(), None);
        assert_eq!(harness.editor.cursor(), Pos::new(1, 0));
    }

    #[test]
    fn slow_clicks_stay_plain_clicks() {
        let mut harness = Harness::new("hello world");
        let at = harness.point_at(Pos::new(0, 2));
        click(&mut harness, at);
        for _ in 0..10 {
            harness.frame(vec![]);
        }
        click(&mut harness, at);
        assert_eq!(harness.editor.selection(), None);
        assert_eq!(harness.editor.cursor(), Pos::new(0, 2));
    }

    #[test]
    fn a_click_elsewhere_after_a_double_click_places_the_cursor_again() {
        let mut harness = Harness::new("hello world");
        let word = harness.point_at(Pos::new(0, 2));
        click(&mut harness, word);
        click(&mut harness, word);
        for _ in 0..10 {
            harness.frame(vec![]);
        }
        let elsewhere = harness.point_at(Pos::new(0, 8));
        click(&mut harness, elsewhere);
        assert_eq!(harness.editor.selection(), None);
        assert_eq!(harness.editor.cursor(), Pos::new(0, 8));
    }

    #[test]
    fn shift_click_still_extends_the_selection() {
        let mut harness = Harness::new("hello world");
        let start = harness.point_at(Pos::new(0, 2));
        click(&mut harness, start);
        for _ in 0..10 {
            harness.frame(vec![]);
        }
        let end = harness.point_at(Pos::new(0, 8));
        let shift = Modifiers::SHIFT;
        harness.frame_with(
            shift,
            vec![
                Event::PointerMoved(end),
                Event::PointerButton {
                    pos: end,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: shift,
                },
            ],
        );
        assert_eq!(harness.editor.selected_text().as_deref(), Some("llo wo"));
    }

    #[test]
    fn the_font_size_scales_the_text_cells_and_is_kept_in_range() {
        let ctx = Context::default();
        fonts::install(&ctx);
        let editor = Editor::from_text("fn main() {}");
        let measure = |size: f32| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
                ..Default::default()
            };
            let mut cell = (0.0, 0.0);
            let output = ctx.run_ui(input, |ui| {
                let layout = Layout::measure(ui, editor.buffer(), size);
                cell = (layout.char_width, layout.line_height);
            });
            output.drop_without_applying_deltas();
            cell
        };
        measure(14.0);
        let (small_width, small_height) = measure(14.0);
        let (large_width, large_height) = measure(28.0);
        assert!(
            large_width > small_width * 1.8,
            "{small_width} {large_width}"
        );
        assert_eq!(small_height, 21.0);
        assert_eq!(large_height, 42.0);
        assert_eq!(fonts::clamp_editor_size(1.0), fonts::EDITOR_SIZE_MIN);
        assert_eq!(fonts::clamp_editor_size(99.0), fonts::EDITOR_SIZE_MAX);
        assert_eq!(
            fonts::clamp_editor_size(f32::NAN),
            fonts::EDITOR_SIZE_DEFAULT
        );
    }
}
