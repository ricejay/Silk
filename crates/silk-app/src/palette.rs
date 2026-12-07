//! The command palette: a box near the top of the window that lists every
//! command, narrows the list as you type, and runs the chosen one.
//! Sizes and states follow DESIGN.md.

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    Align2, Area, Color32, Context, CornerRadius, FontId, Frame, Id, Key, Margin, Modifiers, Order,
    Rect, Role, ScrollArea, Sense, TextEdit, Ui, WidgetInfo, pos2, vec2,
};
use silk_core::fuzzy::{self, Ranked};
use silk_theme::Theme;

use crate::commands::{self, Command};
use crate::theming::color32;

const WIDTH: f32 = 560.0;
const SIDE_MARGIN: f32 = 16.0;
const TOP_OFFSET: f32 = 64.0;
const INPUT_HEIGHT: f32 = 40.0;
const PADDING: f32 = 16.0;
const ROW_HEIGHT: f32 = 28.0;
const MAX_ROWS: usize = 8;
/// Room kept below the palette: its border and a little air.
const BOTTOM_MARGIN: f32 = 8.0;
const TEXT_SIZE: f32 = 14.0;
const ROW_CORNER: u8 = 4;
const EMPTY_TEXT: &str = "No matching commands";
const HINT: &str = "Type a command";

pub fn area_id() -> Id {
    Id::NULL.with("silk_palette")
}

pub fn input_id() -> Id {
    Id::NULL.with("silk_palette_input")
}

pub fn row_id(command: Command) -> Id {
    Id::NULL.with("silk_palette_row").with(command.label())
}

pub struct Palette {
    open: bool,
    query: String,
    selected: usize,
    wants_focus: bool,
}

impl Palette {
    pub fn new() -> Self {
        Self {
            open: false,
            query: String::new(),
            selected: 0,
            wants_focus: false,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn toggle(&mut self) {
        if self.open {
            self.close();
        } else {
            self.open = true;
            self.query.clear();
            self.selected = 0;
            self.wants_focus = true;
        }
    }

    fn close(&mut self) {
        self.open = false;
    }

    /// Draws the palette while it is open. Returns the command to run when
    /// one was chosen (the palette has closed by then).
    pub fn show(&mut self, ctx: &Context, theme: &Theme) -> Option<Command> {
        if !self.open {
            return None;
        }
        let (up, down, enter, escape) = ctx.input_mut(|input| {
            (
                input.consume_key(Modifiers::NONE, Key::ArrowUp),
                input.consume_key(Modifiers::NONE, Key::ArrowDown),
                input.consume_key(Modifiers::NONE, Key::Enter),
                input.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        if escape {
            self.close();
            return None;
        }

        let screen = ctx.content_rect();
        let width = WIDTH.min(screen.width() - 2.0 * SIDE_MARGIN);
        let position = pos2(screen.center().x - width / 2.0, screen.top() + TOP_OFFSET);
        let rows_that_fit =
            (screen.height() - TOP_OFFSET - INPUT_HEIGHT - 1.0 - BOTTOM_MARGIN) / ROW_HEIGHT;
        let visible_rows = MAX_ROWS.min(rows_that_fit.floor().max(1.0) as usize);
        let mut chosen = None;
        let mut moved = false;
        let frame = Frame::popup(&ctx.global_style()).inner_margin(Margin::ZERO);
        let area = Area::new(area_id())
            .order(Order::Foreground)
            .fixed_pos(position)
            .show(ctx, |ui| {
                frame.show(ui, |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    let changed = self.input_row(ui, theme, width);
                    let entries = self.entries();
                    if changed {
                        self.selected = 0;
                    }
                    self.selected = self.selected.min(entries.len().saturating_sub(1));
                    if !entries.is_empty() {
                        let count = entries.len();
                        if down {
                            self.selected = (self.selected + 1) % count;
                            moved = true;
                        }
                        if up {
                            self.selected = (self.selected + count - 1) % count;
                            moved = true;
                        }
                    }
                    if let Some(clicked) =
                        self.rows(ui, theme, width, &entries, (visible_rows, moved))
                    {
                        chosen = Some(clicked);
                    }
                    if enter && chosen.is_none() {
                        chosen = entries.get(self.selected).map(palette_command);
                    }
                });
            });

        let pressed_outside = ctx.input(|input| {
            input.pointer.any_pressed()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|pos| !area.response.rect.contains(pos))
        });
        if chosen.is_some() || pressed_outside {
            self.close();
        }
        chosen
    }

    fn input_row(&mut self, ui: &mut Ui, theme: &Theme, width: f32) -> bool {
        let before = self.query.clone();
        ui.horizontal(|ui| {
            ui.add_space(PADDING);
            let field = ui.add_sized(
                vec2(width - 2.0 * PADDING, INPUT_HEIGHT),
                TextEdit::singleline(&mut self.query)
                    .id(input_id())
                    .frame(Frame::NONE)
                    .hint_text(HINT)
                    .font(FontId::proportional(TEXT_SIZE))
                    .align(Align2::LEFT_CENTER),
            );
            if std::mem::take(&mut self.wants_focus)
                || ui.memory(|memory| memory.focused().is_none())
            {
                field.request_focus();
            }
        });
        let (line, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
        ui.painter()
            .rect_filled(line, CornerRadius::ZERO, color32(theme.ui.border));
        self.query != before
    }

    fn rows(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        width: f32,
        entries: &[Ranked],
        (visible_rows, scroll_to_selected): (usize, bool),
    ) -> Option<Command> {
        if entries.is_empty() {
            let (rect, _) = ui.allocate_exact_size(vec2(width, ROW_HEIGHT), Sense::hover());
            let font = FontId::proportional(TEXT_SIZE);
            let color = color32(theme.ui.text_muted);
            ui.painter().text(
                pos2(rect.left() + PADDING, rect.center().y),
                Align2::LEFT_CENTER,
                EMPTY_TEXT,
                font,
                color,
            );
            return None;
        }
        let mut chosen = None;
        ScrollArea::vertical()
            .max_height(visible_rows as f32 * ROW_HEIGHT)
            .min_scrolled_height(visible_rows as f32 * ROW_HEIGHT)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for (position, ranked) in entries.iter().enumerate() {
                    let command = palette_command(ranked);
                    let (rect, _) = ui.allocate_exact_size(
                        vec2(ui.available_width(), ROW_HEIGHT),
                        Sense::click(),
                    );
                    let response = ui.interact(rect, row_id(command), Sense::click());
                    let selected = position == self.selected;
                    response.widget_info(|| {
                        WidgetInfo::selected(Role::Button, true, selected, command.label())
                    });
                    if selected && scroll_to_selected {
                        ui.scroll_to_rect(rect, None);
                    }
                    paint_row(ui, theme, rect, ranked, selected, response.hovered());
                    if response.clicked() {
                        chosen = Some(command);
                    }
                }
            });
        chosen
    }

    fn entries(&self) -> Vec<Ranked> {
        let labels = Command::PALETTE.map(Command::label);
        fuzzy::rank(&self.query, &labels)
    }
}

fn palette_command(ranked: &Ranked) -> Command {
    Command::PALETTE[ranked.index]
}

fn paint_row(ui: &Ui, theme: &Theme, rect: Rect, ranked: &Ranked, selected: bool, hovered: bool) {
    let colors = &theme.ui;
    let painter = ui.painter();
    let inset = rect.shrink2(vec2(4.0, 0.0));
    if selected {
        painter.rect_filled(
            inset,
            CornerRadius::same(ROW_CORNER),
            color32(colors.active),
        );
    } else if hovered {
        painter.rect_filled(inset, CornerRadius::same(ROW_CORNER), color32(colors.hover));
    }
    let command = palette_command(ranked);
    let font = FontId::proportional(TEXT_SIZE);
    let galley = ui.painter().layout_job(label_job(
        command.label(),
        &ranked.found.positions,
        &font,
        color32(colors.text),
        color32(colors.text_secondary),
    ));
    let text_pos = pos2(
        rect.left() + PADDING,
        rect.center().y - galley.size().y / 2.0,
    );
    painter.galley(text_pos, galley, Color32::PLACEHOLDER);
    if let Some(shortcut) = commands::shortcut(command) {
        painter.text(
            pos2(rect.right() - PADDING, rect.center().y),
            Align2::RIGHT_CENTER,
            ui.ctx().format_shortcut(&shortcut),
            font,
            color32(colors.text_muted),
        );
    }
}

/// The label with the matched letters in the strong color and the rest in the
/// supporting one.
fn label_job(
    label: &str,
    matched: &[usize],
    font: &FontId,
    strong: Color32,
    weak: Color32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut run = String::new();
    let mut run_is_match = false;
    let mut flush = |run: &mut String, is_match: bool| {
        if run.is_empty() {
            return;
        }
        let color = if is_match { strong } else { weak };
        job.append(run, 0.0, TextFormat::simple(font.clone(), color));
        run.clear();
    };
    for (index, c) in label.chars().enumerate() {
        let is_match = matched.contains(&index);
        if is_match != run_is_match {
            flush(&mut run, run_is_match);
            run_is_match = is_match;
        }
        run.push(c);
    }
    flush(&mut run, run_is_match);
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(palette: &Palette) -> Vec<&'static str> {
        palette
            .entries()
            .iter()
            .map(|ranked| palette_command(ranked).label())
            .collect()
    }

    #[test]
    fn an_empty_query_lists_every_command_in_menu_order() {
        let palette = Palette::new();
        assert_eq!(labels(&palette), Command::PALETTE.map(Command::label));
    }

    #[test]
    fn typing_narrows_the_list_and_puts_the_best_match_first() {
        let mut palette = Palette::new();
        palette.query = "side".to_string();
        assert_eq!(labels(&palette), ["Toggle Sidebar"]);
        palette.query = "save".to_string();
        assert_eq!(labels(&palette)[..2], ["Save", "Save As..."]);
        palette.query = "zzz".to_string();
        assert!(labels(&palette).is_empty());
    }

    #[test]
    fn opening_clears_the_old_query_and_toggling_closes() {
        let mut palette = Palette::new();
        palette.toggle();
        palette.query = "find".to_string();
        palette.selected = 3;
        palette.toggle();
        assert!(!palette.is_open());
        palette.toggle();
        assert!(palette.is_open() && palette.query.is_empty() && palette.selected == 0);
    }

    #[test]
    fn matched_letters_are_drawn_in_the_strong_color() {
        let font = FontId::proportional(14.0);
        let (strong, weak) = (Color32::WHITE, Color32::GRAY);
        let job = label_job("Save As...", &[0, 5], &font, strong, weak);
        let colors: Vec<(String, Color32)> = job
            .sections
            .iter()
            .map(|section| {
                (
                    job.text[section.byte_range.start.0..section.byte_range.end.0].to_string(),
                    section.format.color,
                )
            })
            .collect();
        assert_eq!(
            colors,
            [
                ("S".to_string(), strong),
                ("ave ".to_string(), weak),
                ("A".to_string(), strong),
                ("s...".to_string(), weak),
            ]
        );
    }
}
