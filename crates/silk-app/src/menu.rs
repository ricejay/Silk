use eframe::egui::{
    Align2, Color32, CursorIcon, FontId, Rect, Response, Role, Sense, Ui, WidgetInfo, pos2, vec2,
};
use silk_theme::Theme;

use crate::theming::{blend, color32};

pub const WIDTH: f32 = 240.0;
const ROW_MIN_WIDTH: f32 = 160.0;
const ROW_HEIGHT: f32 = 28.0;
const ROW_SPACING: f32 = 2.0;
const ITEM_PADDING: f32 = 12.0;
const DOT_SLOT: f32 = 16.0;
const DOT_RADIUS: f32 = 3.0;
const CORNER_RADIUS: f32 = 4.0;
const TEXT_SIZE: f32 = 14.0;
const DANGER_LIT_MIX: f32 = 0.3;
const OPEN_THEME_FILE: &str = "Open Theme File...";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeAction {
    Select(Theme),
    OpenFile,
}

/// Sizes and spaces the contents of a popup menu.
pub fn begin(ui: &mut Ui, width: f32) {
    ui.set_width(width);
    ui.spacing_mut().item_spacing.y = ROW_SPACING;
}

/// One menu row. `marked` draws the accent dot of the active choice and
/// `shortcut` is shown at the right edge.
pub fn item(ui: &mut Ui, theme: &Theme, label: &str, shortcut: &str, marked: bool) -> Response {
    let entry = Entry {
        label,
        shortcut,
        marked,
        danger: false,
    };
    show_entry(ui, theme, &entry)
}

/// A row for an action that destroys something; the label uses the theme's
/// error color.
pub fn danger_item(ui: &mut Ui, theme: &Theme, label: &str) -> Response {
    let entry = Entry {
        label,
        shortcut: "",
        marked: false,
        danger: true,
    };
    show_entry(ui, theme, &entry)
}

struct Entry<'a> {
    label: &'a str,
    shortcut: &'a str,
    marked: bool,
    danger: bool,
}

fn show_entry(ui: &mut Ui, theme: &Theme, entry: &Entry) -> Response {
    let size = vec2(ui.available_width().max(ROW_MIN_WIDTH), ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::MenuItem, true, entry.label));
    // Keyboard focus looks like hover, so arrow keys show where they are.
    let lit = response.hovered() || response.has_focus();
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let colors = &theme.ui;
    let painter = ui.painter();
    if lit {
        painter.rect_filled(rect, CORNER_RADIUS, color32(colors.hover));
    } else if entry.marked {
        painter.rect_filled(rect, CORNER_RADIUS, color32(colors.selection));
    }
    if entry.marked {
        let center = pos2(rect.left() + ITEM_PADDING + DOT_RADIUS, rect.center().y);
        painter.circle_filled(center, DOT_RADIUS, color32(colors.accent));
    }
    let label_color = label_color(theme, entry, lit);
    let font = FontId::proportional(TEXT_SIZE);
    painter.text(
        pos2(rect.left() + ITEM_PADDING + DOT_SLOT, rect.center().y),
        Align2::LEFT_CENTER,
        entry.label,
        font.clone(),
        label_color,
    );
    painter.text(
        pos2(rect.right() - ITEM_PADDING, rect.center().y),
        Align2::RIGHT_CENTER,
        entry.shortcut,
        font,
        color32(colors.text_secondary),
    );
    response
}

fn label_color(theme: &Theme, entry: &Entry, lit: bool) -> Color32 {
    let colors = &theme.ui;
    if entry.danger {
        let error = color32(theme.status.error);
        // The lit row sits on a lighter or darker surface; moving toward the
        // text color keeps the red legible there.
        return if lit {
            blend(error, color32(colors.text), DANGER_LIT_MIX)
        } else {
            error
        };
    }
    if entry.marked || lit {
        color32(colors.text)
    } else {
        color32(colors.text_secondary)
    }
}

/// The built-in themes, then "Open Theme File...". Each row's rectangle is
/// appended to `items` so tests can click it.
pub fn theme_items(
    ui: &mut Ui,
    active: &Theme,
    items: &mut Vec<(String, Rect)>,
) -> Option<ThemeAction> {
    let mut action = None;
    for preset in Theme::builtins() {
        let response = item(ui, active, &preset.name, "", *active == preset);
        items.push((preset.name.clone(), response.rect));
        if response.clicked() {
            action = Some(ThemeAction::Select(preset));
        }
    }
    ui.separator();
    let response = item(ui, active, OPEN_THEME_FILE, "", false);
    items.push((OPEN_THEME_FILE.to_string(), response.rect));
    if response.clicked() {
        action = Some(ThemeAction::OpenFile);
    }
    action
}

#[cfg(test)]
mod tests {
    use silk_theme::Color;

    use super::*;

    #[test]
    fn the_danger_label_is_legible_on_the_menu_and_on_hover_in_every_theme() {
        let entry = Entry {
            label: "Delete",
            shortcut: "",
            marked: false,
            danger: true,
        };
        for theme in Theme::builtins() {
            for (lit, surface) in [(false, theme.ui.elevated), (true, theme.ui.hover)] {
                let label = label_color(&theme, &entry, lit);
                let label = Color::rgb(label.r(), label.g(), label.b());
                let ratio = surface.contrast_ratio(label);
                assert!(ratio >= 4.5, "{} lit={lit}: {ratio:.2}", theme.name);
            }
        }
    }
}
