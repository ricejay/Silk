use std::ops::Range;
use std::sync::Arc;

use eframe::egui::text::CCursor;
use eframe::egui::{Color32, FontId, Galley, Painter, Pos2, Rect, Ui, Vec2, pos2, vec2};
use silk_core::{Buffer, Pos};

use crate::fonts;

const LINE_HEIGHT_FACTOR: f32 = 1.5;
const GUTTER_PADDING: f32 = 16.0;
const MIN_GUTTER_DIGITS: u32 = 3;
const TRAILING_SPACE: f32 = 32.0;
const SCROLL_MARGIN_COLUMNS: f32 = 4.0;
const SCROLL_MARGIN_LINES: f32 = 2.0;
const REFERENCE_GLYPH: char = '0';

pub struct Layout {
    pub(super) font: FontId,
    pub(super) row_height: f32,
    pub(super) line_height: f32,
    pub(super) char_width: f32,
    pub(super) gutter_width: f32,
    origin: Pos2,
}

impl Layout {
    pub fn measure(ui: &Ui, buffer: &Buffer, font_size: f32) -> Self {
        let font = fonts::editor_font(font_size);
        let (row_height, char_width) = ui.ctx().fonts_mut(|fonts| {
            (
                fonts.row_height(&font),
                fonts.glyph_width(&font, REFERENCE_GLYPH),
            )
        });
        let digits = digit_count(buffer.line_count()).max(MIN_GUTTER_DIGITS);
        Self {
            row_height,
            line_height: (font.size * LINE_HEIGHT_FACTOR).round(),
            char_width,
            gutter_width: 2.0 * GUTTER_PADDING + digits as f32 * char_width,
            origin: ui.next_widget_position(),
            font,
        }
    }

    pub fn content_size(&self, buffer: &Buffer, viewport: Vec2) -> Vec2 {
        let columns = longest_line_len(buffer) as f32;
        let width = self.gutter_width + columns * self.char_width + TRAILING_SPACE;
        let height = buffer.line_count() as f32 * self.line_height;
        vec2(width.max(viewport.x), height.max(viewport.y))
    }

    pub fn line_top(&self, line: usize) -> f32 {
        self.origin.y + line as f32 * self.line_height
    }

    pub fn text_top(&self, line: usize) -> f32 {
        self.line_top(line) + (self.line_height - self.row_height) / 2.0
    }

    pub fn text_left(&self) -> f32 {
        self.origin.x + self.gutter_width
    }

    pub fn number_right(&self, visible_left: f32) -> f32 {
        visible_left + self.gutter_width - GUTTER_PADDING
    }

    pub fn text_area(&self, visible: Rect) -> Rect {
        let left = visible.left() + self.gutter_width;
        Rect::from_min_max(pos2(left, visible.top()), visible.max)
    }

    pub fn visible_lines(&self, clip: Rect, line_count: usize) -> Range<usize> {
        let first = self.row_at(clip.top());
        let end = self.row_at(clip.bottom()) + 1;
        first.min(line_count)..end.min(line_count)
    }

    pub fn galley(&self, painter: &Painter, text: &str, color: Color32) -> Arc<Galley> {
        painter.layout_no_wrap(text.to_owned(), self.font.clone(), color)
    }

    pub fn column_x(&self, galley: &Galley, column: usize) -> f32 {
        self.text_left() + galley.pos_from_cursor(CCursor::new(column)).min.x
    }

    pub fn caret_rect(&self, galley: &Galley, cursor: Pos) -> Rect {
        let x = self.column_x(galley, cursor.col);
        let top = self.text_top(cursor.line);
        Rect::from_min_max(pos2(x, top), pos2(x, top + self.row_height))
    }

    pub fn scroll_target(&self, caret: Rect) -> Rect {
        let margin = vec2(
            SCROLL_MARGIN_COLUMNS * self.char_width,
            SCROLL_MARGIN_LINES * self.line_height,
        );
        let gutter = vec2(self.gutter_width, 0.0);
        Rect::from_min_max(caret.min - margin - gutter, caret.max + margin)
    }

    pub fn position_at(&self, painter: &Painter, buffer: &Buffer, point: Pos2) -> Pos {
        let line = self.row_at(point.y).min(buffer.line_count() - 1);
        let text = buffer.line(line).unwrap_or_default();
        let galley = self.galley(painter, text, Color32::PLACEHOLDER);
        let local = vec2(point.x - self.text_left(), self.row_height / 2.0);
        Pos::new(line, galley.cursor_from_pos(local).index.0)
    }

    fn row_at(&self, y: f32) -> usize {
        ((y - self.origin.y) / self.line_height).floor().max(0.0) as usize
    }
}

fn digit_count(number: usize) -> u32 {
    number.max(1).ilog10() + 1
}

fn longest_line_len(buffer: &Buffer) -> usize {
    (0..buffer.line_count())
        .map(|line| buffer.line_len(line))
        .max()
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Layout {
        Layout {
            font: fonts::editor_font(fonts::EDITOR_SIZE_DEFAULT),
            row_height: 18.0,
            line_height: 21.0,
            char_width: 8.0,
            gutter_width: 80.0,
            origin: pos2(10.0, 100.0),
        }
    }

    #[test]
    fn digit_count_grows_with_line_count() {
        assert_eq!(digit_count(0), 1);
        assert_eq!(digit_count(9), 1);
        assert_eq!(digit_count(10), 2);
        assert_eq!(digit_count(1000), 4);
    }

    #[test]
    fn lines_are_stacked_from_the_origin() {
        let layout = layout();
        assert_eq!(layout.line_top(0), 100.0);
        assert_eq!(layout.line_top(2), 142.0);
        assert_eq!(layout.text_top(0), 101.5);
        assert_eq!(layout.text_left(), 90.0);
    }

    #[test]
    fn visible_lines_cover_the_clip_and_stay_in_bounds() {
        let layout = layout();
        let clip = Rect::from_min_max(pos2(0.0, 121.0), pos2(500.0, 170.0));
        assert_eq!(layout.visible_lines(clip, 100), 1..4);
        assert_eq!(layout.visible_lines(clip, 3), 1..3);
        let above = Rect::from_min_max(pos2(0.0, 0.0), pos2(500.0, 50.0));
        assert_eq!(layout.visible_lines(above, 100), 0..1);
        assert_eq!(layout.visible_lines(clip, 0), 0..0);
    }

    #[test]
    fn content_is_at_least_as_large_as_the_viewport() {
        let layout = layout();
        let buffer = Buffer::from_text("a\nbb");
        let viewport = vec2(400.0, 300.0);
        assert_eq!(layout.content_size(&buffer, viewport), viewport);

        let long = Buffer::from_text(&"x".repeat(100));
        let size = layout.content_size(&long, viewport);
        assert_eq!(size.x, 80.0 + 100.0 * 8.0 + TRAILING_SPACE);
        assert_eq!(size.y, 300.0);
    }

    #[test]
    fn scroll_target_keeps_the_caret_clear_of_the_gutter() {
        let layout = layout();
        let caret = Rect::from_min_max(pos2(200.0, 150.0), pos2(200.0, 168.0));
        let target = layout.scroll_target(caret);
        assert!(target.contains_rect(caret));
        assert_eq!(target.left(), 200.0 - 4.0 * 8.0 - 80.0);
    }
}
