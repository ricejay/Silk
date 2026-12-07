//! The panel under the editor. It holds the Terminal and Problems tabs; both
//! are placeholders for now. Sizes and states follow DESIGN.md.

use std::ops::RangeInclusive;

use eframe::egui::{
    CornerRadius, FontId, Frame, Id, Label, Margin, Panel, Rect, Response, RichText, Role, Sense,
    Stroke, Ui, WidgetInfo, pos2, vec2,
};
use silk_theme::Theme;

use crate::icons::{self, Icon};
use crate::theming::color32;

const STRIP_HEIGHT: f32 = 32.0;
const TAB_PADDING: f32 = 16.0;
const TAB_TEXT_SIZE: f32 = 14.0;
const UNDERLINE: f32 = 2.0;
const CLOSE_SIZE: f32 = 24.0;
const CLOSE_ICON: f32 = 16.0;
const CLOSE_INSET: f32 = 8.0;
const BODY_PADDING: i8 = 16;
const DEFAULT_HEIGHT: f32 = 200.0;
const MIN_HEIGHT: f32 = 96.0;
const MAX_SHARE: f32 = 0.5;
/// Below this much room for the editor and the panel together, the panel hides.
const MIN_ROOM: f32 = 200.0;
const CORNER: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BottomTab {
    Terminal,
    Problems,
}

impl BottomTab {
    pub const ALL: [BottomTab; 2] = [BottomTab::Terminal, BottomTab::Problems];

    pub fn label(self) -> &'static str {
        match self {
            BottomTab::Terminal => "Terminal",
            BottomTab::Problems => "Problems",
        }
    }

    pub fn placeholder(self) -> &'static str {
        match self {
            BottomTab::Terminal => "The terminal is not available yet.",
            BottomTab::Problems => "Problems are not available yet.",
        }
    }
}

pub fn tab_id(tab: BottomTab) -> Id {
    Id::NULL.with("silk_bottom_tab").with(tab.label())
}

pub fn close_id() -> Id {
    Id::NULL.with("silk_bottom_close")
}

pub struct BottomPanel {
    visible: bool,
    active: BottomTab,
}

impl BottomPanel {
    pub fn new() -> Self {
        Self {
            visible: false,
            active: BottomTab::Terminal,
        }
    }

    pub fn toggle(&mut self) {
        self.visible = !self.visible;
    }

    #[cfg(test)]
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    #[cfg(test)]
    pub fn active(&self) -> BottomTab {
        self.active
    }

    /// Draws the panel at the bottom of the room that is left. It stays out of
    /// the way (without forgetting that it was open) when that room is too
    /// small to share with the editor.
    pub fn show(&mut self, ui: &mut Ui, theme: &Theme) {
        let room = ui.available_height();
        let mut open = self.visible && room >= MIN_ROOM;
        let (default, range) = height_limits(room);
        let frame = Frame::NONE.fill(color32(theme.ui.panel));
        let shown = Panel::bottom("bottom_panel")
            .default_size(default)
            .size_range(range)
            .resizable(true)
            .frame(frame)
            .show_collapsible(ui, &mut open, |ui| self.contents(ui, theme));
        if shown.is_some_and(|response| response.inner) {
            self.visible = false;
        }
    }

    /// Returns true when the close button was pressed.
    fn contents(&mut self, ui: &mut Ui, theme: &Theme) -> bool {
        // The panel is stored at the size of its content, so fill the space.
        ui.set_min_height(ui.available_height());
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let closed = self.strip(ui, theme);
        Frame::NONE
            .inner_margin(Margin::symmetric(BODY_PADDING, BODY_PADDING))
            .show(ui, |ui| {
                let text = RichText::new(self.active.placeholder()).weak();
                ui.add(Label::new(text).wrap());
            });
        closed
    }

    fn strip(&mut self, ui: &mut Ui, theme: &Theme) -> bool {
        let (strip, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), STRIP_HEIGHT), Sense::hover());
        let colors = &theme.ui;
        let painter = ui.painter();
        painter.hline(
            strip.x_range(),
            strip.bottom() - 0.5,
            Stroke::new(1.0, color32(colors.border)),
        );

        let mut left = strip.left();
        for tab in BottomTab::ALL {
            let selected = tab == self.active;
            let color = color32(if selected {
                colors.text
            } else {
                colors.text_muted
            });
            let galley = ui.painter().layout_no_wrap(
                tab.label().to_string(),
                FontId::proportional(TAB_TEXT_SIZE),
                color,
            );
            let width = 2.0 * TAB_PADDING + galley.size().x;
            let rect = Rect::from_min_size(pos2(left, strip.top()), vec2(width, STRIP_HEIGHT));
            let response = ui.interact(rect, tab_id(tab), Sense::click());
            response.widget_info(|| WidgetInfo::selected(Role::Tab, true, selected, tab.label()));
            if response.hovered() && !selected {
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, color32(colors.hover));
            }
            if selected {
                let underline = Rect::from_min_max(
                    pos2(rect.left(), rect.bottom() - UNDERLINE),
                    rect.right_bottom(),
                );
                ui.painter()
                    .rect_filled(underline, CornerRadius::ZERO, color32(colors.accent));
            }
            let text_pos = pos2(
                rect.left() + TAB_PADDING,
                rect.center().y - galley.size().y / 2.0,
            );
            ui.painter().galley(text_pos, galley, color);
            if response.clicked() {
                self.active = tab;
            }
            left = rect.right();
        }

        let close = Rect::from_center_size(
            pos2(
                strip.right() - CLOSE_INSET - CLOSE_SIZE / 2.0,
                strip.center().y,
            ),
            vec2(CLOSE_SIZE, CLOSE_SIZE),
        );
        let response = ui.interact(close, close_id(), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Close panel"));
        let response = response.on_hover_text("Close panel");
        paint_close(ui, theme, close, &response);
        response.clicked()
    }
}

fn paint_close(ui: &Ui, theme: &Theme, rect: Rect, response: &Response) {
    let colors = &theme.ui;
    let painter = ui.painter();
    let corner = CornerRadius::same(CORNER);
    if response.is_pointer_button_down_on() {
        painter.rect_filled(rect, corner, color32(colors.active));
    } else if response.hovered() {
        painter.rect_filled(rect, corner, color32(colors.hover));
    }
    if response.has_focus() {
        let ring = Stroke::new(1.5, color32(colors.accent));
        painter.rect_stroke(rect, corner, ring, eframe::egui::StrokeKind::Outside);
    }
    let color = color32(if response.hovered() {
        colors.text
    } else {
        colors.text_muted
    });
    let icon = Rect::from_center_size(rect.center(), vec2(CLOSE_ICON, CLOSE_ICON));
    icons::paint(painter, icon, Icon::Close, color);
}

/// The default height and the allowed range when `room` is available for the
/// editor and the panel together.
fn height_limits(room: f32) -> (f32, RangeInclusive<f32>) {
    let max = (room * MAX_SHARE).max(MIN_HEIGHT);
    (DEFAULT_HEIGHT.min(max), MIN_HEIGHT..=max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_takes_at_most_half_of_the_room_and_at_least_the_minimum() {
        let (default, range) = height_limits(600.0);
        assert_eq!(
            (default, *range.start(), *range.end()),
            (200.0, 96.0, 300.0)
        );
        let (default, range) = height_limits(220.0);
        assert_eq!((default, *range.end()), (110.0, 110.0));
        let (default, range) = height_limits(120.0);
        assert_eq!((default, *range.end()), (96.0, 96.0));
    }

    #[test]
    fn every_tab_has_its_own_label_and_placeholder() {
        let labels = BottomTab::ALL.map(BottomTab::label);
        assert_eq!(labels, ["Terminal", "Problems"]);
        assert_ne!(
            BottomTab::Terminal.placeholder(),
            BottomTab::Problems.placeholder()
        );
    }
}
