use eframe::egui::viewport::ResizeDirection;
use eframe::egui::{
    Context, CornerRadius, CursorIcon, Id, LayerId, Order, Pos2, Rect, Stroke, StrokeKind,
    ViewportCommand,
};
use silk_theme::Theme;

use crate::theming::color32;
use crate::window_controls;

/// Thickness of the invisible band along each edge that resizes the window.
pub const EDGE: f32 = 5.0;
const CORNER: f32 = 12.0;
const BORDER_WIDTH: f32 = 1.0;
const BORDER_LAYER: &str = "silk_window_border";
/// macOS resizes borderless windows by itself, and `winit` has no
/// app-driven resize there.
const APP_RESIZES: bool = cfg!(not(target_os = "macos"));

/// Draws the window border and resizes from the edges. Without the system
/// frame the app has to do both itself.
pub fn show(ctx: &Context, theme: &Theme) {
    if window_controls::is_maximized(ctx) {
        return;
    }
    paint_border(ctx, theme);
    resize(ctx);
}

#[derive(Clone, Copy)]
struct Sides {
    left: bool,
    right: bool,
    top: bool,
    bottom: bool,
}

impl Sides {
    fn within(pos: Pos2, window: Rect, depth: f32) -> Self {
        Self {
            left: pos.x < window.left() + depth,
            right: pos.x > window.right() - depth,
            top: pos.y < window.top() + depth,
            bottom: pos.y > window.bottom() - depth,
        }
    }
}

pub fn direction_at(pos: Pos2, window: Rect) -> Option<ResizeDirection> {
    if !window.contains(pos) {
        return None;
    }
    let edge = Sides::within(pos, window, EDGE);
    let near = Sides::within(pos, window, CORNER);
    let along_vertical_edge = edge.left || edge.right;
    let along_horizontal_edge = edge.top || edge.bottom;
    let top = edge.top || (near.top && along_vertical_edge);
    let bottom = edge.bottom || (near.bottom && along_vertical_edge);
    let left = edge.left || (near.left && along_horizontal_edge);
    let right = edge.right || (near.right && along_horizontal_edge);
    match (top, bottom, left, right) {
        (true, _, true, _) => Some(ResizeDirection::NorthWest),
        (true, _, _, true) => Some(ResizeDirection::NorthEast),
        (_, true, true, _) => Some(ResizeDirection::SouthWest),
        (_, true, _, true) => Some(ResizeDirection::SouthEast),
        (true, ..) => Some(ResizeDirection::North),
        (_, true, ..) => Some(ResizeDirection::South),
        (_, _, true, _) => Some(ResizeDirection::West),
        (_, _, _, true) => Some(ResizeDirection::East),
        _ => None,
    }
}

fn cursor(direction: ResizeDirection) -> CursorIcon {
    match direction {
        ResizeDirection::North => CursorIcon::ResizeNorth,
        ResizeDirection::South => CursorIcon::ResizeSouth,
        ResizeDirection::East => CursorIcon::ResizeEast,
        ResizeDirection::West => CursorIcon::ResizeWest,
        ResizeDirection::NorthEast => CursorIcon::ResizeNorthEast,
        ResizeDirection::NorthWest => CursorIcon::ResizeNorthWest,
        ResizeDirection::SouthEast => CursorIcon::ResizeSouthEast,
        ResizeDirection::SouthWest => CursorIcon::ResizeSouthWest,
    }
}

fn resize(ctx: &Context) {
    if !APP_RESIZES {
        return;
    }
    let Some(pos) = ctx.input(|input| input.pointer.hover_pos()) else {
        return;
    };
    let Some(direction) = direction_at(pos, ctx.content_rect()) else {
        return;
    };
    ctx.set_cursor_icon(cursor(direction));
    if ctx.input(|input| input.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
    }
}

fn paint_border(ctx: &Context, theme: &Theme) {
    let layer = LayerId::new(Order::Foreground, Id::NULL.with(BORDER_LAYER));
    ctx.layer_painter(layer).rect_stroke(
        ctx.content_rect(),
        CornerRadius::ZERO,
        Stroke::new(BORDER_WIDTH, color32(theme.ui.border)),
        StrokeKind::Inside,
    );
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Event, Modifiers, PointerButton, ViewportId, pos2};

    use super::*;
    use crate::test_support::raw_input;

    const WINDOW: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(800.0, 600.0));

    #[test]
    fn edges_and_corners_map_to_resize_directions() {
        let at = |x, y| direction_at(pos2(x, y), WINDOW);
        assert_eq!(at(400.0, 1.0), Some(ResizeDirection::North));
        assert_eq!(at(400.0, 599.0), Some(ResizeDirection::South));
        assert_eq!(at(1.0, 300.0), Some(ResizeDirection::West));
        assert_eq!(at(799.0, 300.0), Some(ResizeDirection::East));
        assert_eq!(at(1.0, 1.0), Some(ResizeDirection::NorthWest));
        assert_eq!(at(799.0, 1.0), Some(ResizeDirection::NorthEast));
        assert_eq!(at(1.0, 599.0), Some(ResizeDirection::SouthWest));
        assert_eq!(at(799.0, 599.0), Some(ResizeDirection::SouthEast));
    }

    #[test]
    fn a_corner_reaches_along_the_edge_but_not_into_the_window() {
        let at = |x, y| direction_at(pos2(x, y), WINDOW);
        assert_eq!(at(10.0, 1.0), Some(ResizeDirection::NorthWest));
        assert_eq!(at(1.0, 10.0), Some(ResizeDirection::NorthWest));
        assert_eq!(at(10.0, 10.0), None);
        assert_eq!(at(40.0, 1.0), Some(ResizeDirection::North));
    }

    #[test]
    fn the_middle_and_the_outside_do_not_resize() {
        assert_eq!(direction_at(pos2(400.0, 300.0), WINDOW), None);
        assert_eq!(direction_at(pos2(-1.0, 300.0), WINDOW), None);
        assert_eq!(direction_at(pos2(400.0, 700.0), WINDOW), None);
    }

    fn press_at(ctx: &Context, pos: Pos2, maximized: bool) -> Vec<ViewportCommand> {
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let mut input = raw_input(vec![Event::PointerMoved(pos), button(true)]);
        let root = input.viewports.get_mut(&ViewportId::ROOT).unwrap();
        root.maximized = Some(maximized);
        let theme = Theme::default();
        let output = ctx.run_ui(input, |ui| show(ui.ctx(), &theme));
        let commands = &output.viewport_output[&ViewportId::ROOT].commands;
        let resizes = commands
            .iter()
            .filter(|command| matches!(command, ViewportCommand::BeginResize(_)))
            .cloned()
            .collect();
        output.drop_without_applying_deltas();
        resizes
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn pressing_on_an_edge_begins_a_resize() {
        let ctx = Context::default();
        let commands = press_at(&ctx, pos2(1.0, 1.0), false);
        assert_eq!(
            commands,
            [ViewportCommand::BeginResize(ResizeDirection::NorthWest)]
        );
    }

    #[test]
    fn pressing_inside_or_while_maximized_does_not_resize() {
        let ctx = Context::default();
        assert!(press_at(&ctx, pos2(400.0, 300.0), false).is_empty());
        assert!(press_at(&ctx, pos2(1.0, 1.0), true).is_empty());
    }
}
