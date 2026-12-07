//! The icon rail on the left. It picks which panel the side panel shows.
//! Sizes and states follow DESIGN.md.

use eframe::egui::{
    CornerRadius, Frame, Id, Panel, Rect, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2,
    vec2,
};
use silk_theme::Theme;

use crate::icons::{self, Icon};
use crate::theming::color32;

pub const WIDTH: f32 = 48.0;
const ITEM_SIZE: f32 = 40.0;
const ICON_SIZE: f32 = 20.0;
const ITEM_GAP: f32 = 4.0;
const TOP_PADDING: f32 = 8.0;
const INDICATOR_WIDTH: f32 = 2.0;
const FOCUS_RING: f32 = 1.5;
const CORNER: u8 = 4;

/// What the side panel shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidePanel {
    Explorer,
    Search,
}

impl SidePanel {
    pub const ALL: [SidePanel; 2] = [SidePanel::Explorer, SidePanel::Search];

    pub fn label(self) -> &'static str {
        match self {
            SidePanel::Explorer => "Explorer",
            SidePanel::Search => "Search",
        }
    }

    fn icon(self) -> Icon {
        match self {
            SidePanel::Explorer => Icon::Files,
            SidePanel::Search => Icon::Search,
        }
    }
}

pub fn item_id(panel: SidePanel) -> Id {
    Id::NULL.with("silk_activity_item").with(panel.label())
}

/// Draws the bar. `open` is whether the side panel is showing, so only then
/// does the active item look active. Returns the item that was clicked.
pub fn show(ui: &mut Ui, theme: &Theme, active: SidePanel, open: bool) -> Option<SidePanel> {
    let frame = Frame::NONE.fill(color32(theme.ui.panel));
    Panel::left("activity_bar")
        .exact_size(WIDTH)
        .resizable(false)
        .frame(frame)
        .show(ui, |ui| items(ui, theme, active, open))
        .inner
}

fn items(ui: &mut Ui, theme: &Theme, active: SidePanel, open: bool) -> Option<SidePanel> {
    let bar = ui.max_rect();
    let mut clicked = None;
    for (index, panel) in SidePanel::ALL.into_iter().enumerate() {
        let top = bar.top() + TOP_PADDING + index as f32 * (ITEM_SIZE + ITEM_GAP);
        let left = bar.left() + (WIDTH - ITEM_SIZE) / 2.0;
        let rect = Rect::from_min_size(pos2(left, top), vec2(ITEM_SIZE, ITEM_SIZE));
        let selected = open && panel == active;
        let response = ui.interact(rect, item_id(panel), Sense::click());
        response.widget_info(|| WidgetInfo::selected(Role::Tab, true, selected, panel.label()));
        let response = response.on_hover_text(panel.label());
        paint_item(ui, theme, panel, rect, bar.left(), selected, &response);
        if response.clicked() {
            clicked = Some(panel);
        }
    }
    clicked
}

fn paint_item(
    ui: &Ui,
    theme: &Theme,
    panel: SidePanel,
    rect: Rect,
    bar_left: f32,
    selected: bool,
    response: &eframe::egui::Response,
) {
    let colors = &theme.ui;
    let painter = ui.painter();
    let corner = CornerRadius::same(CORNER);
    if response.is_pointer_button_down_on() {
        painter.rect_filled(rect, corner, color32(colors.active));
    } else if response.hovered() {
        painter.rect_filled(rect, corner, color32(colors.hover));
    }
    if selected {
        let bar = Rect::from_min_max(
            pos2(bar_left, rect.top()),
            pos2(bar_left + INDICATOR_WIDTH, rect.bottom()),
        );
        painter.rect_filled(bar, CornerRadius::ZERO, color32(colors.accent));
    }
    if response.has_focus() {
        let ring = Stroke::new(FOCUS_RING, color32(colors.accent));
        painter.rect_stroke(rect, corner, ring, StrokeKind::Outside);
    }
    let bright = selected || response.hovered();
    let color = color32(if bright {
        colors.text
    } else {
        colors.text_muted
    });
    let icon = Rect::from_center_size(rect.center(), vec2(ICON_SIZE, ICON_SIZE));
    icons::paint(painter, icon, panel.icon(), color);
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Context, Event, PointerButton, Pos2, RawInput};

    use super::*;

    fn frame(
        ctx: &Context,
        active: SidePanel,
        open: bool,
        events: Vec<Event>,
    ) -> Option<SidePanel> {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(480.0, 320.0))),
            events,
            ..Default::default()
        };
        let mut clicked = None;
        let theme = Theme::default();
        ctx.run_ui(input, |ui| clicked = show(ui, &theme, active, open))
            .drop_without_applying_deltas();
        clicked
    }

    fn item_rect(ctx: &Context, panel: SidePanel) -> Rect {
        ctx.read_response(item_id(panel))
            .expect("the item was drawn")
            .rect
    }

    fn click(at: Pos2) -> Vec<Event> {
        [true, false]
            .map(|pressed| Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            })
            .to_vec()
    }

    #[test]
    fn the_items_are_forty_pixel_targets_inside_a_forty_eight_pixel_rail() {
        let ctx = Context::default();
        frame(&ctx, SidePanel::Explorer, true, vec![]);
        frame(&ctx, SidePanel::Explorer, true, vec![]);
        let rects = SidePanel::ALL.map(|panel| item_rect(&ctx, panel));
        for rect in rects {
            assert_eq!(rect.size(), vec2(40.0, 40.0));
            assert!(rect.left() >= 0.0 && rect.right() <= WIDTH, "{rect:?}");
        }
        assert_eq!(rects[1].top() - rects[0].bottom(), 4.0);
    }

    #[test]
    fn clicking_an_item_reports_that_panel() {
        let ctx = Context::default();
        frame(&ctx, SidePanel::Explorer, true, vec![]);
        for panel in SidePanel::ALL {
            let center = item_rect(&ctx, panel).center();
            let mut events = vec![Event::PointerMoved(center)];
            events.extend(click(center));
            assert_eq!(frame(&ctx, SidePanel::Explorer, true, events), Some(panel));
            frame(&ctx, SidePanel::Explorer, true, vec![]);
        }
    }

    #[test]
    fn a_click_beside_the_items_does_nothing() {
        let ctx = Context::default();
        frame(&ctx, SidePanel::Explorer, true, vec![]);
        let below = pos2(WIDTH / 2.0, 300.0);
        let mut events = vec![Event::PointerMoved(below)];
        events.extend(click(below));
        assert_eq!(frame(&ctx, SidePanel::Explorer, true, events), None);
    }
}
