use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{FontId, Painter, Role, WidgetInfo};
use eframe::egui::{
    Frame, Id, Panel, Rect, ScrollArea, Sense, Stroke, Ui, UiBuilder, Vec2, pos2,
    scroll_area::ScrollBarVisibility, vec2,
};
use silk_theme::Theme;

use crate::split;
use crate::theming::color32;
use crate::workspace::{Tab, Workspace};

const HEIGHT: f32 = 36.0;
const PADDING: f32 = 16.0;
const TITLE_GAP: f32 = 8.0;
const MAX_TITLE_WIDTH: f32 = 180.0;
const CLOSE_SIZE: f32 = 20.0;
const CROSS_RADIUS: f32 = 3.5;
const DOT_RADIUS: f32 = 3.5;
const UNDERLINE: f32 = 2.0;
const TITLE_SIZE: f32 = 14.0;
const ACTIVE_TAB_KEY: &str = "silk_tab_bar_active";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabAction {
    Activate(usize),
    Close(usize),
}

/// One group's tabs. `focused` is whether keyboard input goes to this group.
pub struct Strip<'a> {
    pub workspace: &'a Workspace,
    pub focused: bool,
}

/// Draws one strip per group, side by side as the editor below them is, and
/// returns what was clicked with the position of its strip.
pub fn show(
    ui: &mut Ui,
    strips: &[Strip],
    ratio: f32,
    theme: &Theme,
) -> Option<(usize, TabAction)> {
    let frame = Frame::NONE.fill(color32(theme.ui.panel));
    Panel::top("tab_bar")
        .exact_size(HEIGHT)
        .frame(frame)
        .show(ui, |ui| all_strips(ui, strips, ratio, theme))
        .inner
}

fn all_strips(
    ui: &mut Ui,
    strips: &[Strip],
    ratio: f32,
    theme: &Theme,
) -> Option<(usize, TabAction)> {
    let area = ui.max_rect();
    let rects = match strips {
        [_, _] => {
            let (left, right) = split::group_rects(area, ratio);
            split::paint_line(ui, theme, left, right, false);
            vec![left, right]
        }
        _ => vec![area],
    };
    let mut action = None;
    for (slot, (strip, rect)) in strips.iter().zip(rects).enumerate() {
        let builder = UiBuilder::new().max_rect(rect).id_salt(slot);
        let result = ui.scope_builder(builder, |ui| {
            ui.set_clip_rect(rect.intersect(ui.clip_rect()));
            scrolling_tabs(ui, slot, strip, theme)
        });
        action = action.or(result.inner.map(|clicked| (slot, clicked)));
    }
    action
}

fn scrolling_tabs(ui: &mut Ui, slot: usize, strip: &Strip, theme: &Theme) -> Option<TabAction> {
    ScrollArea::horizontal()
        .id_salt(slot)
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.horizontal_top(|ui| {
                let mut action = None;
                for (index, tab) in strip.workspace.tabs().iter().enumerate() {
                    let state = TabState {
                        active: index == strip.workspace.active_index(),
                        focused: strip.focused,
                        slot,
                    };
                    let result = ui.push_id(tab.id(), |ui| show_tab(ui, index, tab, state, theme));
                    action = action.or(result.inner);
                }
                action
            })
            .inner
        })
        .inner
}

#[derive(Clone, Copy)]
struct TabState {
    active: bool,
    focused: bool,
    slot: usize,
}

fn show_tab(
    ui: &mut Ui,
    index: usize,
    tab: &Tab,
    state: TabState,
    theme: &Theme,
) -> Option<TabAction> {
    let TabState {
        active,
        focused,
        slot,
    } = state;
    let font = FontId::proportional(TITLE_SIZE);
    let galley = ui.painter().layout_job(title_job(&tab.title(), font));
    let width = 2.0 * PADDING + galley.size().x + TITLE_GAP + CLOSE_SIZE;
    let (rect, tab_response) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::click());
    let close_rect = Rect::from_center_size(
        pos2(rect.right() - PADDING - CLOSE_SIZE / 2.0, rect.center().y),
        Vec2::splat(CLOSE_SIZE),
    );
    let close = ui.interact(close_rect, tab_response.id.with("close"), Sense::click());
    // The tab is painted by hand, so say what it is for screen readers.
    let title = tab.title();
    tab_response.widget_info(|| WidgetInfo::selected(Role::Tab, true, active, &title));
    close.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Close {title}")));
    if active {
        reveal_once(ui, slot, tab, &tab_response);
    }

    let ui_colors = &theme.ui;
    let panel = color32(ui_colors.panel);
    let hovered = tab_response.hovered() || close.hovered();
    let background = if active {
        color32(ui_colors.background)
    } else if hovered {
        color32(ui_colors.hover)
    } else {
        panel
    };
    let text_color = color32(if active {
        ui_colors.text
    } else {
        ui_colors.text_muted
    });
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, background);
    if active {
        let underline = Rect::from_min_max(pos2(rect.left(), rect.bottom() - UNDERLINE), rect.max);
        let color = if focused {
            ui_colors.accent
        } else {
            ui_colors.text_muted
        };
        painter.rect_filled(underline, 0.0, color32(color));
    }
    let title_pos = pos2(
        rect.left() + PADDING,
        rect.center().y - galley.size().y / 2.0,
    );
    painter.galley(title_pos, galley, text_color);

    let dirty = tab.document().is_dirty();
    if hovered || active || dirty {
        let slot = CloseSlot {
            rect: close_rect,
            hovered: close.hovered(),
            show_dot: dirty && !hovered,
        };
        paint_close_slot(painter, &slot, theme);
    }

    if close.clicked() || tab_response.middle_clicked() {
        Some(TabAction::Close(index))
    } else if tab_response.clicked() {
        Some(TabAction::Activate(index))
    } else {
        None
    }
}

fn title_job(title: &str, font: FontId) -> LayoutJob {
    let mut job =
        LayoutJob::simple_singleline(title.to_owned(), font, eframe::egui::Color32::PLACEHOLDER);
    job.wrap = TextWrapping::truncate_at_width(MAX_TITLE_WIDTH);
    job
}

/// Scrolls the active tab into view when it becomes active, not every frame,
/// so manual scrolling is left alone.
fn reveal_once(ui: &Ui, slot: usize, tab: &Tab, response: &eframe::egui::Response) {
    let key = Id::NULL.with(ACTIVE_TAB_KEY).with(slot);
    let seen = ui.data_mut(|data| data.get_temp::<u64>(key));
    if seen != Some(tab.id()) {
        response.scroll_to_me(None);
        ui.data_mut(|data| data.insert_temp(key, tab.id()));
    }
}

struct CloseSlot {
    rect: Rect,
    hovered: bool,
    show_dot: bool,
}

fn paint_close_slot(painter: &Painter, slot: &CloseSlot, theme: &Theme) {
    let center = slot.rect.center();
    let muted = color32(theme.ui.text_muted);
    if slot.hovered {
        let fill = color32(theme.ui.active);
        painter.circle_filled(center, CLOSE_SIZE / 2.0, fill);
    }
    if slot.show_dot {
        painter.circle_filled(center, DOT_RADIUS, color32(theme.ui.accent));
        return;
    }
    let color = if slot.hovered {
        color32(theme.ui.text)
    } else {
        muted
    };
    let stroke = Stroke::new(1.5, color);
    let r = CROSS_RADIUS;
    painter.line_segment([center + vec2(-r, -r), center + vec2(r, r)], stroke);
    painter.line_segment([center + vec2(-r, r), center + vec2(r, -r)], stroke);
}
