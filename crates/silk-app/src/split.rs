//! Where the two editor groups sit when the editor is split, and the divider
//! between them. Sizes follow DESIGN.md.

use eframe::egui::{CornerRadius, CursorIcon, Id, Rect, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use silk_theme::Theme;

use crate::theming::color32;

/// The narrowest a group may be.
pub const MIN_GROUP: f32 = 240.0;
/// The editor needs at least this much room before it can be split.
pub const MIN_WIDTH: f32 = 560.0;
pub const DEFAULT_RATIO: f32 = 0.5;
const LINE: f32 = 1.0;
pub const HIT_WIDTH: f32 = 5.0;

pub fn divider_id() -> Id {
    Id::NULL.with("silk_split_divider")
}

/// Whether `width` leaves room for two groups.
pub fn fits(width: f32) -> bool {
    width >= MIN_WIDTH
}

/// The left and the right group inside `area`. `ratio` is the left group's
/// share of the width; each group keeps at least `MIN_GROUP`.
pub fn group_rects(area: Rect, ratio: f32) -> (Rect, Rect) {
    let room = area.width() - LINE;
    let left = (room * ratio).clamp(
        MIN_GROUP.min(room / 2.0),
        (room - MIN_GROUP).max(room / 2.0),
    );
    let divider = area.left() + left;
    (
        Rect::from_min_max(area.min, pos2(divider, area.bottom())),
        Rect::from_min_max(pos2(divider + LINE, area.top()), area.max),
    )
}

/// Paints the one pixel line between the groups.
pub fn paint_line(ui: &Ui, theme: &Theme, left: Rect, right: Rect, strong: bool) {
    let line = Rect::from_min_max(
        pos2(left.right(), left.top()),
        pos2(right.left(), right.bottom()),
    );
    let color = if strong {
        theme.ui.accent
    } else {
        theme.ui.border
    };
    ui.painter()
        .rect_filled(line, CornerRadius::ZERO, color32(color));
}

/// The draggable divider between the groups. Returns the new ratio while it
/// is being dragged.
pub fn divider(ui: &mut Ui, theme: &Theme, area: Rect, ratio: f32) -> Option<f32> {
    let (left, right) = group_rects(area, ratio);
    let line = Rect::from_min_max(left.right_top(), right.left_bottom());
    let hit = Rect::from_center_size(line.center(), vec2(HIT_WIDTH, line.height()));
    let response = ui.interact(hit, divider_id(), Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::labeled(Role::Splitter, true, "Resize editor groups"));
    let active = response.hovered() || response.dragged();
    if active {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    }
    paint_line(ui, theme, left, right, active);
    if !response.dragged() {
        return None;
    }
    let pointer = response.interact_pointer_pos()?;
    let room = area.width() - LINE;
    Some(((pointer.x - area.left()) / room).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(width: f32) -> Rect {
        Rect::from_min_size(pos2(48.0, 100.0), vec2(width, 300.0))
    }

    #[test]
    fn splitting_needs_560_pixels() {
        assert!(!fits(559.0));
        assert!(fits(560.0));
    }

    #[test]
    fn the_groups_and_the_line_fill_the_area_without_gaps() {
        let area = area(800.0);
        let (left, right) = group_rects(area, 0.5);
        assert_eq!(left.left(), area.left());
        assert_eq!(right.right(), area.right());
        assert_eq!(right.left() - left.right(), LINE);
        assert_eq!((left.top(), left.bottom()), (area.top(), area.bottom()));
        assert_eq!(left.width() + LINE + right.width(), 800.0);
    }

    #[test]
    fn neither_group_gets_narrower_than_the_minimum() {
        let area = area(800.0);
        let (left, right) = group_rects(area, 0.0);
        assert_eq!(left.width(), MIN_GROUP);
        assert!(right.width() >= MIN_GROUP);
        let (left, right) = group_rects(area, 1.0);
        assert_eq!(right.width(), MIN_GROUP);
        assert!(left.width() >= MIN_GROUP);
    }

    #[test]
    fn the_smallest_splittable_area_still_gives_each_group_the_minimum() {
        let (left, right) = group_rects(area(MIN_WIDTH), 0.5);
        assert!(left.width() >= MIN_GROUP && right.width() >= MIN_GROUP);
        let (left, right) = group_rects(area(MIN_WIDTH), 0.9);
        assert!(left.width() >= MIN_GROUP && right.width() >= MIN_GROUP);
    }
}
