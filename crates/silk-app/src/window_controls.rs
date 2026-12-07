use eframe::egui::{
    Color32, Context, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke, Ui, Vec2,
    ViewportCommand, WidgetInfo, pos2, vec2,
};
use silk_theme::Theme;

use crate::theming::{blend, color32};

const DIAMETER: f32 = 12.0;
const SPACING: f32 = 8.0;
const EDGE_PADDING: f32 = 8.0;
const PITCH: f32 = DIAMETER + SPACING;
const GLYPH_STROKE: f32 = 1.4;
const CROSS_REACH: f32 = 2.4;
const BAR_REACH: f32 = 3.0;
const PRESSED_BLEND: f32 = 0.3;

/// Space the three controls take from the right edge of the bar.
pub const WIDTH: f32 = EDGE_PADDING + 3.0 * PITCH;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Control {
    Close,
    Minimize,
    Maximize,
}

const CONTROLS: [Control; 3] = [Control::Close, Control::Minimize, Control::Maximize];

impl Control {
    fn slot(self) -> usize {
        match self {
            Control::Close => 0,
            Control::Minimize => 1,
            Control::Maximize => 2,
        }
    }

    fn label(self, maximized: bool) -> &'static str {
        match self {
            Control::Close => "Close",
            Control::Minimize => "Minimize",
            Control::Maximize if maximized => "Restore",
            Control::Maximize => "Maximize",
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct WindowState {
    focused: bool,
    maximized: bool,
}

fn window_state(ctx: &Context) -> WindowState {
    ctx.input(|input| {
        let viewport = input.viewport();
        WindowState {
            focused: viewport.focused.unwrap_or(true),
            maximized: viewport.maximized.unwrap_or(false),
        }
    })
}

pub fn is_maximized(ctx: &Context) -> bool {
    window_state(ctx).maximized
}

/// The click target of a control: its circle plus the gap around it, as tall
/// as the bar, so the circles are easy to hit.
pub fn rect(bar: Rect, control: Control) -> Rect {
    let left = bar.right() - WIDTH + control.slot() as f32 * PITCH;
    Rect::from_min_size(pos2(left, bar.top()), vec2(PITCH, bar.height()))
}

pub fn perform(ctx: &Context, control: Control) {
    let command = match control {
        Control::Close => ViewportCommand::Close,
        Control::Minimize => ViewportCommand::Minimized(true),
        Control::Maximize => ViewportCommand::Maximized(!is_maximized(ctx)),
    };
    ctx.send_viewport_cmd(command);
}

/// Red, yellow and green come from the theme's error, warning and success
/// colors. An inactive window greys them out, like macOS does.
fn fill(theme: &Theme, control: Control, colored: bool) -> Color32 {
    let color = match (colored, control) {
        (false, _) => theme.ui.border,
        (true, Control::Close) => theme.status.error,
        (true, Control::Minimize) => theme.status.warning,
        (true, Control::Maximize) => theme.status.success,
    };
    color32(color)
}

pub fn show(ui: &mut Ui, theme: &Theme, bar: Rect) {
    let ctx = ui.ctx().clone();
    let state = window_state(&ctx);
    let responses = CONTROLS.map(|control| interact(ui, bar, control, state));
    let group_hovered = responses.iter().any(Response::hovered);
    let group = Group {
        theme,
        state,
        hovered: group_hovered,
    };
    for (control, response) in CONTROLS.into_iter().zip(&responses) {
        group.paint(ui.painter(), control, response);
        if response.clicked() {
            perform(&ctx, control);
        }
    }
}

fn interact(ui: &Ui, bar: Rect, control: Control, state: WindowState) -> Response {
    let label = control.label(state.maximized);
    let response = ui.interact(
        rect(bar, control),
        ui.scope_id().with(control),
        Sense::click(),
    );
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    response.on_hover_text(label)
}

struct Group<'a> {
    theme: &'a Theme,
    state: WindowState,
    hovered: bool,
}

impl Group<'_> {
    fn paint(&self, painter: &Painter, control: Control, response: &Response) {
        let background = color32(self.theme.ui.background);
        let mut color = fill(self.theme, control, self.state.focused || self.hovered);
        if response.is_pointer_button_down_on() {
            color = blend(color, background, PRESSED_BLEND);
        }
        let center = response.rect.center();
        painter.circle_filled(center, DIAMETER / 2.0, color);
        if self.hovered {
            paint_glyph(painter, control, self.state.maximized, center, background);
        }
    }
}

fn paint_glyph(painter: &Painter, control: Control, maximized: bool, center: Pos2, color: Color32) {
    let stroke = Stroke::new(GLYPH_STROKE, color);
    match control {
        Control::Close => {
            painter.line_segment(
                [
                    center + vec2(-CROSS_REACH, -CROSS_REACH),
                    center + vec2(CROSS_REACH, CROSS_REACH),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    center + vec2(-CROSS_REACH, CROSS_REACH),
                    center + vec2(CROSS_REACH, -CROSS_REACH),
                ],
                stroke,
            );
        }
        Control::Minimize => {
            painter.line_segment(
                [
                    center + vec2(-BAR_REACH, 0.0),
                    center + vec2(BAR_REACH, 0.0),
                ],
                stroke,
            );
        }
        Control::Maximize => paint_arrows(painter, center, maximized, color),
    }
}

/// Two triangles on the diagonal: pointing outwards to maximize, inwards to
/// restore.
fn paint_arrows(painter: &Painter, center: Pos2, maximized: bool, color: Color32) {
    let (corner, leg, toward_center) = if maximized {
        (0.7, 3.4, -1.0)
    } else {
        (2.8, 4.2, 1.0)
    };
    let top_right: [Vec2; 3] = [
        vec2(corner, -corner),
        vec2(corner - toward_center * leg, -corner),
        vec2(corner, -corner + toward_center * leg),
    ];
    for side in [1.0, -1.0] {
        let points = top_right
            .iter()
            .map(|offset| center + *offset * side)
            .collect();
        painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Event, Modifiers, PointerButton, ViewportId};

    use super::*;
    use crate::test_support::raw_input;

    const BAR: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(800.0, 36.0));

    fn click_events(pos: Pos2) -> Vec<Event> {
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        vec![Event::PointerMoved(pos), button(true), button(false)]
    }

    fn frame(
        ctx: &Context,
        theme: &Theme,
        events: Vec<Event>,
        maximized: bool,
    ) -> Vec<ViewportCommand> {
        let mut input = raw_input(events);
        let root = input.viewports.get_mut(&ViewportId::ROOT).unwrap();
        root.maximized = Some(maximized);
        let output = ctx.run_ui(input, |ui| show(ui, theme, BAR));
        let commands = output.viewport_output[&ViewportId::ROOT].commands.clone();
        output.drop_without_applying_deltas();
        commands
    }

    fn click(control: Control, maximized: bool) -> Vec<ViewportCommand> {
        let (ctx, theme) = (Context::default(), Theme::default());
        frame(&ctx, &theme, vec![], maximized);
        let center = rect(BAR, control).center();
        frame(&ctx, &theme, click_events(center), maximized)
    }

    #[test]
    fn each_control_sends_its_window_command() {
        assert_eq!(click(Control::Close, false), [ViewportCommand::Close]);
        assert_eq!(
            click(Control::Minimize, false),
            [ViewportCommand::Minimized(true)]
        );
        assert_eq!(
            click(Control::Maximize, false),
            [ViewportCommand::Maximized(true)]
        );
    }

    #[test]
    fn the_green_control_restores_a_maximized_window() {
        assert_eq!(
            click(Control::Maximize, true),
            [ViewportCommand::Maximized(false)]
        );
    }

    #[test]
    fn the_click_target_fills_the_bar_height_and_tiles_without_gaps() {
        let targets = CONTROLS.map(|control| rect(BAR, control));
        assert!(targets.iter().all(|target| target.height() == BAR.height()));
        assert_eq!(targets[0].right(), targets[1].left());
        assert_eq!(targets[1].right(), targets[2].left());
        assert!(targets[0].left() >= BAR.right() - WIDTH);
        assert!(targets[2].right() < BAR.right());
    }

    #[test]
    fn controls_take_their_colors_from_the_theme() {
        let theme = Theme::mocha_light();
        assert_eq!(
            fill(&theme, Control::Close, true),
            color32(theme.status.error)
        );
        assert_eq!(
            fill(&theme, Control::Minimize, true),
            color32(theme.status.warning)
        );
        assert_eq!(
            fill(&theme, Control::Maximize, true),
            color32(theme.status.success)
        );
        assert_eq!(
            fill(&theme, Control::Close, false),
            color32(theme.ui.border)
        );
    }

    #[test]
    fn controls_and_their_glyphs_are_legible_in_every_theme() {
        for theme in Theme::builtins() {
            let statuses = [
                theme.status.error,
                theme.status.warning,
                theme.status.success,
            ];
            for status in statuses {
                let glyph = theme.ui.background.contrast_ratio(status);
                let circle = status.contrast_ratio(theme.ui.panel);
                assert!(glyph >= 4.5, "{}: glyph {glyph:.2}", theme.name);
                assert!(circle >= 3.0, "{}: circle {circle:.2}", theme.name);
            }
        }
    }
}
