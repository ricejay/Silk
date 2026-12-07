use std::sync::Arc;

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::text_selection::visuals::paint_text_cursor;
use eframe::egui::{
    Align2, Color32, CornerRadius, Galley, Painter, Rect, Stroke, StrokeKind, Ui, pos2,
};
use silk_core::search::Match;
use silk_core::{Editor, Pos};
use silk_syntax::{Group, Highlighter, Run};
use silk_theme::{SyntaxColors, Theme};

use super::layout::Layout;
use crate::theming::{blend, color32};

struct Palette {
    text: Color32,
    muted: Color32,
    highlight: Color32,
    selection: Color32,
    found: Color32,
    found_edge: Color32,
    syntax: SyntaxColors,
}

impl Palette {
    fn new(theme: &Theme) -> Self {
        let ui = &theme.ui;
        Self {
            text: color32(ui.text),
            muted: color32(ui.text_muted),
            highlight: color32(ui.line_highlight),
            selection: color32(ui.selection),
            found: blend(color32(ui.background), color32(theme.status.warning), 0.3),
            found_edge: color32(theme.status.warning),
            syntax: theme.syntax.clone(),
        }
    }

    fn group(&self, group: Option<Group>) -> Color32 {
        let syntax = &self.syntax;
        let color = match group {
            None => return self.text,
            Some(Group::Keyword) => syntax.keyword,
            Some(Group::String) => syntax.string,
            Some(Group::Comment) => syntax.comment,
            Some(Group::Function) => syntax.function,
            Some(Group::TypeName) => syntax.type_name,
            Some(Group::Number) => syntax.number,
            Some(Group::Constant) => syntax.constant,
            Some(Group::Attribute) => syntax.attribute,
            Some(Group::MacroName) => syntax.macro_name,
            Some(Group::Operator) => syntax.operator,
        };
        color32(color)
    }
}

fn styled_galley(
    layout: &Layout,
    painter: &Painter,
    text: &str,
    runs: &[Run],
    palette: &Palette,
) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    for run in runs {
        let Some(piece) = text.get(run.range.clone()) else {
            return layout.galley(painter, text, palette.text);
        };
        let format = TextFormat::simple(layout.font.clone(), palette.group(run.group));
        job.append(piece, 0.0, format);
    }
    painter.layout_job(job)
}

pub struct Scene<'a> {
    ui: &'a Ui,
    editor: &'a Editor,
    layout: &'a Layout,
    palette: Palette,
    painter: Painter,
    text_painter: Painter,
    first_line: usize,
    galleys: Vec<Arc<Galley>>,
    found: &'a [Match],
    current_found: Option<usize>,
}

impl<'a> Scene<'a> {
    pub fn new(
        ui: &'a Ui,
        editor: &'a Editor,
        layout: &'a Layout,
        theme: &Theme,
        highlighter: Option<&Highlighter>,
    ) -> Self {
        let palette = Palette::new(theme);
        let painter = ui.painter().clone();
        let clip = painter.clip_rect();
        let lines = layout.visible_lines(clip, editor.buffer().line_count());
        let runs = highlighter
            .map(|h| h.runs(lines.clone()))
            .unwrap_or_default();
        let galleys = lines
            .clone()
            .enumerate()
            .map(|(index, line)| {
                let text = editor.buffer().line(line).unwrap_or_default();
                match runs.get(index) {
                    Some(runs) if !text.is_empty() => {
                        styled_galley(layout, &painter, text, runs, &palette)
                    }
                    _ => layout.galley(&painter, text, palette.text),
                }
            })
            .collect();
        Self {
            ui,
            editor,
            layout,
            palette,
            text_painter: painter.with_clip_rect(layout.text_area(clip)),
            painter,
            first_line: lines.start,
            galleys,
            found: &[],
            current_found: None,
        }
    }

    /// Marks search matches; `current` also gets an outline.
    pub fn matches(mut self, found: &'a [Match], current: Option<usize>) -> Self {
        self.found = found;
        self.current_found = current;
        self
    }

    pub fn paint(&self, caret_idle_seconds: f64, focused: bool) {
        self.paint_current_line();
        self.paint_matches();
        self.paint_selection();
        self.paint_text();
        self.paint_line_numbers();
        self.paint_caret(caret_idle_seconds, focused);
    }

    fn visible(&self) -> impl Iterator<Item = (usize, &Arc<Galley>)> {
        (self.first_line..).zip(&self.galleys)
    }

    fn galley_of(&self, line: usize) -> Option<&Arc<Galley>> {
        self.galleys.get(line.checked_sub(self.first_line)?)
    }

    fn line_band(&self, line: usize, left: f32, right: f32) -> Rect {
        let top = self.layout.line_top(line);
        Rect::from_min_max(pos2(left, top), pos2(right, top + self.layout.line_height))
    }

    fn paint_current_line(&self) {
        if self.editor.selection().is_some() {
            return;
        }
        let clip = self.painter.clip_rect();
        let band = self.line_band(self.editor.cursor().line, clip.left(), clip.right());
        self.painter
            .rect_filled(band, CornerRadius::ZERO, self.palette.highlight);
    }

    fn paint_matches(&self) {
        let last_line = self.first_line + self.galleys.len();
        let first = self
            .found
            .partition_point(|(start, _)| start.line < self.first_line);
        for (index, &(start, end)) in self.found.iter().enumerate().skip(first) {
            if start.line >= last_line {
                break;
            }
            let Some(galley) = self.galley_of(start.line) else {
                continue;
            };
            if end.col > self.editor.buffer().line_len(start.line) {
                continue;
            }
            let band = self.line_band(
                start.line,
                self.layout.column_x(galley, start.col),
                self.layout.column_x(galley, end.col),
            );
            let radius = CornerRadius::same(2);
            self.text_painter
                .rect_filled(band, radius, self.palette.found);
            if Some(index) == self.current_found {
                let edge = Stroke::new(1.0, self.palette.found_edge);
                self.text_painter
                    .rect_stroke(band, radius, edge, StrokeKind::Inside);
            }
        }
    }

    fn paint_selection(&self) {
        let Some(selection) = self.editor.selection() else {
            return;
        };
        let lines = selection.0.line..=selection.1.line;
        for (line, galley) in self.visible().filter(|(line, _)| lines.contains(line)) {
            let band = self.selection_band(line, galley, selection);
            self.text_painter
                .rect_filled(band, CornerRadius::ZERO, self.palette.selection);
        }
    }

    fn selection_band(&self, line: usize, galley: &Galley, (start, end): (Pos, Pos)) -> Rect {
        let from = if line == start.line { start.col } else { 0 };
        let to = if line == end.line {
            end.col
        } else {
            self.editor.buffer().line_len(line)
        };
        let left = self.layout.column_x(galley, from);
        let mut right = self.layout.column_x(galley, to);
        if line < end.line {
            right += self.layout.char_width;
        }
        self.line_band(line, left, right)
    }

    fn paint_text(&self) {
        for (line, galley) in self.visible() {
            let origin = pos2(self.layout.text_left(), self.layout.text_top(line));
            self.text_painter
                .galley(origin, galley.clone(), self.palette.text);
        }
    }

    fn paint_line_numbers(&self) {
        let right = self.layout.number_right(self.painter.clip_rect().left());
        let current = self.editor.cursor().line;
        for (line, _) in self.visible() {
            let middle = self.layout.line_top(line) + self.layout.line_height / 2.0;
            let color = if line == current {
                self.palette.text
            } else {
                self.palette.muted
            };
            self.painter.text(
                pos2(right, middle),
                Align2::RIGHT_CENTER,
                line + 1,
                self.layout.font.clone(),
                color,
            );
        }
    }

    /// The focused editor blinks its caret; one without focus keeps a dim,
    /// steady caret so the position stays visible without competing.
    fn paint_caret(&self, idle_seconds: f64, focused: bool) {
        let cursor = self.editor.cursor();
        let Some(galley) = self.galley_of(cursor.line) else {
            return;
        };
        let caret = self.layout.caret_rect(galley, cursor);
        if focused {
            paint_text_cursor(self.ui, &self.text_painter, caret, idle_seconds);
        } else {
            let color = self.palette.muted;
            let x = caret.center().x;
            self.text_painter.line_segment(
                [pos2(x, caret.top()), pos2(x, caret.bottom())],
                Stroke::new(1.5, color),
            );
        }
    }
}
