use eframe::egui::{
    Align, CursorIcon, Frame, Layout, Margin, Panel, Popup, Rect, RectAlign, Response, RichText,
    Sense, TextStyle, Ui, pos2, vec2,
};
use silk_core::Editor;
use silk_theme::Theme;

use crate::menu::{self, ThemeAction};
use crate::theming::color32;

const HEIGHT: f32 = 28.0;
const HORIZONTAL_PADDING: i8 = 12;
const TRIGGER_PADDING: f32 = 8.0;
const MENU_WIDTH: f32 = menu::WIDTH;
const MENU_GAP: f32 = 8.0;

pub fn show(ui: &mut Ui, editor: &Editor, theme: &Theme, language: &str) -> Option<ThemeAction> {
    show_inner(ui, editor, theme, language).action
}

struct MenuLayout {
    #[cfg_attr(not(test), allow(dead_code))]
    trigger: Rect,
    items: Vec<(String, Rect)>,
}

struct ShowOutcome {
    action: Option<ThemeAction>,
    #[cfg_attr(not(test), allow(dead_code))]
    layout: MenuLayout,
}

fn show_inner(ui: &mut Ui, editor: &Editor, theme: &Theme, language: &str) -> ShowOutcome {
    let frame = Frame::NONE
        .fill(color32(theme.ui.panel))
        .inner_margin(Margin::symmetric(HORIZONTAL_PADDING, 0));
    Panel::bottom("status_bar")
        .exact_size(HEIGHT)
        .frame(frame)
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.label(muted(cursor_label(editor)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let outcome = theme_picker(ui, theme);
                    ui.label(muted(language.to_owned()));
                    outcome
                })
                .inner
            })
            .inner
        })
        .inner
}

fn theme_picker(ui: &mut Ui, theme: &Theme) -> ShowOutcome {
    let trigger = theme_trigger(ui, theme);
    let mut layout = MenuLayout {
        trigger: trigger.rect,
        items: Vec::new(),
    };
    let action = Popup::menu(&trigger)
        .align(RectAlign::TOP_END)
        .gap(MENU_GAP)
        .show(|ui| theme_menu(ui, theme, &mut layout.items))
        .and_then(|response| response.inner);
    ShowOutcome { action, layout }
}

fn theme_trigger(ui: &mut Ui, theme: &Theme) -> Response {
    let font = TextStyle::Small.resolve(ui.style());
    let galley =
        ui.painter()
            .layout_no_wrap(theme.name.clone(), font, eframe::egui::Color32::PLACEHOLDER);
    let size = vec2(galley.size().x + 2.0 * TRIGGER_PADDING, HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
    let active = response.hovered() || open;
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let color = if active {
        color32(theme.ui.text)
    } else {
        color32(theme.ui.text_muted)
    };
    let text_pos = pos2(
        rect.left() + TRIGGER_PADDING,
        rect.center().y - galley.size().y / 2.0,
    );
    ui.painter().galley(text_pos, galley, color);
    response.on_hover_text("Change theme")
}

fn theme_menu(
    ui: &mut Ui,
    active_theme: &Theme,
    items: &mut Vec<(String, Rect)>,
) -> Option<ThemeAction> {
    menu::begin(ui, MENU_WIDTH);
    menu::theme_items(ui, active_theme, items)
}

fn muted(text: String) -> RichText {
    RichText::new(text).small().weak()
}

fn cursor_label(editor: &Editor) -> String {
    let cursor = editor.cursor();
    let place = format!("Ln {}, Col {}", cursor.line + 1, cursor.col + 1);
    match editor.selected_text() {
        Some(text) => format!("{place}  ({} selected)", text.chars().count()),
        None => place,
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Context, Event, Modifiers, PointerButton, Pos2};

    use super::*;
    use crate::fonts;
    use crate::test_support::raw_input;

    fn click_events(pos: Pos2) -> Vec<Event> {
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ]
    }

    fn run_bar(ctx: &Context, editor: &Editor, theme: &Theme, events: Vec<Event>) -> ShowOutcome {
        let mut out = ShowOutcome {
            action: None,
            layout: MenuLayout {
                trigger: Rect::NOTHING,
                items: Vec::new(),
            },
        };
        ctx.run_ui(raw_input(events), |ui| {
            out = show_inner(ui, editor, theme, "Plain text");
        })
        .drop_without_applying_deltas();
        out
    }

    fn open_menu(ctx: &Context, editor: &Editor, theme: &Theme) -> MenuLayout {
        let initial = run_bar(ctx, editor, theme, vec![]);
        run_bar(
            ctx,
            editor,
            theme,
            click_events(initial.layout.trigger.center()),
        );
        // Run one extra frame so the popup Area finishes sizing above the bar.
        run_bar(ctx, editor, theme, vec![]).layout
    }

    #[test]
    fn cursor_label_is_one_based() {
        let mut editor = Editor::from_text("fn main() {\n}\n");
        assert_eq!(cursor_label(&editor), "Ln 1, Col 1");
        editor.move_down(false);
        editor.move_end(false);
        assert_eq!(cursor_label(&editor), "Ln 2, Col 2");
    }

    #[test]
    fn cursor_label_counts_the_selection() {
        let mut editor = Editor::from_text("hello");
        editor.move_end(true);
        assert_eq!(cursor_label(&editor), "Ln 1, Col 6  (5 selected)");
    }

    #[test]
    fn clicking_the_theme_name_opens_the_menu_above_the_bar() {
        let ctx = Context::default();
        fonts::install(&ctx);
        let editor = Editor::new();
        let theme = Theme::default();

        let layout = open_menu(&ctx, &editor, &theme);
        assert!(Popup::is_any_open(&ctx));

        let (_, target) = layout
            .items
            .iter()
            .find(|(name, _)| name == "Mocha Light")
            .expect("Mocha Light menu item");
        assert!(
            target.bottom() <= layout.trigger.top(),
            "{target:?} vs {:?}",
            layout.trigger
        );
        assert!(
            target.right() <= 800.0 && target.left() >= 0.0,
            "{target:?}"
        );
        assert_eq!(target.width(), MENU_WIDTH);

        let outcome = run_bar(&ctx, &editor, &theme, click_events(target.center()));
        assert_eq!(
            outcome.action,
            Some(ThemeAction::Select(Theme::mocha_light()))
        );
        assert!(!Popup::is_any_open(&ctx));
    }

    #[test]
    fn clicking_open_theme_file_emits_open_file_action() {
        let ctx = Context::default();
        fonts::install(&ctx);
        let editor = Editor::new();
        let theme = Theme::default();

        let layout = open_menu(&ctx, &editor, &theme);
        let (_, target) = layout
            .items
            .iter()
            .find(|(name, _)| name == "Open Theme File...")
            .expect("Open Theme File menu item");

        let outcome = run_bar(&ctx, &editor, &theme, click_events(target.center()));
        assert_eq!(outcome.action, Some(ThemeAction::OpenFile));
        assert!(!Popup::is_any_open(&ctx));
    }
}
