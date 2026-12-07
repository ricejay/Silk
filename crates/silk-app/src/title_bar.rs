use eframe::egui::containers::menu::{MenuBar, MenuButton, menu_style};
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    Align, Button, Color32, Context, CornerRadius, FontId, Frame, Key, KeyboardShortcut, Layout,
    Modifiers, Panel, PointerButton, Rect, RichText, Sense, Stroke, Style, Ui, UiBuilder,
    ViewportCommand, pos2, vec2,
};
use silk_theme::Theme;

use crate::commands::{self, Command};
use crate::menu::{self, ThemeAction};
use crate::theming::color32;
use crate::window_controls::{self, Control};
use crate::window_frame;

pub const HEIGHT: f32 = 36.0;
const MENU_PADDING: f32 = 12.0;
const MENU_TEXT_SIZE: f32 = 14.0;
const MENU_WIDTH: f32 = menu::WIDTH;
const MENUS_INSET: f32 = 4.0;
const TITLE_SIZE: f32 = 12.0;
const TITLE_GAP: f32 = 16.0;
const MIN_CENTERED_TITLE: f32 = 120.0;
const DIVIDER_WIDTH: f32 = 1.0;
const DRAG_ID: &str = "silk_title_bar_drag";
const THEME_MENU: &str = "Theme";
const SELECT_ALL: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::A);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Command(Command),
    SelectAll,
    ClearSelection,
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TitleAction {
    Menu(MenuAction),
    Theme(ThemeAction),
}

enum Entry {
    Item(&'static str, MenuAction),
    Separator,
}

impl Entry {
    const fn command(label: &'static str, command: Command) -> Self {
        Entry::Item(label, MenuAction::Command(command))
    }
}

const FILE: [Entry; 10] = [
    Entry::command("New File", Command::NewFile),
    Entry::command("Open File...", Command::OpenFile),
    Entry::command("Open Folder...", Command::OpenFolder),
    Entry::Separator,
    Entry::command("Save", Command::Save),
    Entry::command("Save As...", Command::SaveAs),
    Entry::Separator,
    Entry::command("Close Tab", Command::CloseTab),
    Entry::Separator,
    Entry::Item("Quit", MenuAction::Quit),
];

const SELECTION: [Entry; 5] = [
    Entry::Item("Select All", MenuAction::SelectAll),
    Entry::Item("Clear Selection", MenuAction::ClearSelection),
    Entry::Separator,
    Entry::command("Find", Command::Find),
    Entry::command("Replace", Command::Replace),
];

const VIEW: [Entry; 12] = [
    Entry::command("Command Palette...", Command::ShowCommands),
    Entry::Separator,
    Entry::command("Toggle Sidebar", Command::ToggleSidebar),
    Entry::command("Toggle Bottom Panel", Command::ToggleBottomPanel),
    Entry::command("Split Editor", Command::SplitEditor),
    Entry::Separator,
    Entry::command("Increase Font Size", Command::IncreaseFontSize),
    Entry::command("Decrease Font Size", Command::DecreaseFontSize),
    Entry::command("Reset Font Size", Command::ResetFontSize),
    Entry::Separator,
    Entry::command("Next Tab", Command::NextTab),
    Entry::command("Previous Tab", Command::PreviousTab),
];

enum Menu {
    Entries(&'static str, &'static [Entry]),
    Themes,
}

const MENUS: [Menu; 4] = [
    Menu::Entries("File", &FILE),
    Menu::Entries("Selection", &SELECTION),
    Menu::Themes,
    Menu::Entries("View", &VIEW),
];

/// Where things ended up, so tests can click them.
struct BarLayout {
    menus: Vec<(String, Rect)>,
    items: Vec<(String, Rect)>,
    #[cfg_attr(not(test), allow(dead_code))]
    drag: Rect,
}

impl BarLayout {
    fn new() -> Self {
        Self {
            menus: Vec::new(),
            items: Vec::new(),
            drag: Rect::NOTHING,
        }
    }
}

struct Outcome {
    action: Option<TitleAction>,
    #[cfg_attr(not(test), allow(dead_code))]
    layout: BarLayout,
}

/// Window controls, the menus and the file title. The empty part of the bar
/// drags the window and a double click on it maximizes or restores it.
pub fn show(ui: &mut Ui, theme: &Theme, title: &str) -> Option<TitleAction> {
    show_inner(ui, theme, title).action
}

fn show_inner(ui: &mut Ui, theme: &Theme, title: &str) -> Outcome {
    let frame = Frame::NONE.fill(color32(theme.ui.panel));
    Panel::top("title_bar")
        .exact_size(HEIGHT)
        .frame(frame)
        .show(ui, |ui| {
            let bar = Bar {
                theme,
                rect: ui.max_rect(),
            };
            bar.show(ui, title)
        })
        .inner
}

struct Bar<'a> {
    theme: &'a Theme,
    rect: Rect,
}

impl Bar<'_> {
    fn show(&self, ui: &mut Ui, title: &str) -> Outcome {
        self.paint_divider(ui);
        window_controls::show(ui, self.theme, self.rect);
        let mut layout = BarLayout::new();
        let action = self.menus(ui, &mut layout);
        let menus_right = layout
            .menus
            .last()
            .map_or(self.rect.left(), |(_, rect)| rect.right());
        self.paint_title(ui, title, menus_right);
        layout.drag = self.drag_area(ui, menus_right);
        Outcome { action, layout }
    }

    /// The window controls fill the right end of the bar.
    fn controls_left(&self) -> f32 {
        self.rect.right() - window_controls::WIDTH
    }

    fn menus(&self, ui: &mut Ui, layout: &mut BarLayout) -> Option<TitleAction> {
        let area = Rect::from_min_max(
            pos2(self.rect.left() + MENUS_INSET, self.rect.top()),
            pos2(self.controls_left(), self.rect.bottom()),
        );
        let builder = UiBuilder::new()
            .max_rect(area)
            .layout(Layout::left_to_right(Align::Center));
        ui.scope_builder(builder, |ui| {
            ui.spacing_mut().interact_size.y = HEIGHT;
            MenuBar::new()
                .style(bar_style)
                .ui(ui, |ui| menu_buttons(ui, self.theme, layout))
                .inner
        })
        .inner
    }

    fn paint_divider(&self, ui: &Ui) {
        let y = self.rect.bottom() - DIVIDER_WIDTH / 2.0;
        let stroke = Stroke::new(DIVIDER_WIDTH, color32(self.theme.ui.border));
        ui.painter().hline(self.rect.x_range(), y, stroke);
    }

    /// Centered on the window while that fits beside the menus, otherwise
    /// in the room between the menus and the window controls.
    fn title_area(&self, menus_right: f32) -> Option<Rect> {
        let inset = menus_right - self.rect.left() + TITLE_GAP;
        let centered = self.rect.shrink2(vec2(inset, 0.0));
        if centered.width() >= MIN_CENTERED_TITLE {
            return Some(centered);
        }
        let beside = Rect::from_min_max(
            pos2(menus_right + TITLE_GAP, self.rect.top()),
            pos2(self.controls_left() - TITLE_GAP, self.rect.bottom()),
        );
        (beside.width() > 0.0).then_some(beside)
    }

    fn paint_title(&self, ui: &Ui, title: &str, menus_right: f32) {
        let Some(area) = self.title_area(menus_right) else {
            return;
        };
        let font = FontId::proportional(TITLE_SIZE);
        let mut job = LayoutJob::simple_singleline(title.to_owned(), font, Color32::PLACEHOLDER);
        job.wrap = TextWrapping::truncate_at_width(area.width());
        let galley = ui.painter().layout_job(job);
        let pos = area.center() - galley.size() / 2.0;
        let color = color32(self.theme.ui.text_secondary);
        ui.painter().galley(pos, galley, color);
    }

    /// Between the menus and the window controls, below the top resize band.
    fn drag_area(&self, ui: &Ui, menus_right: f32) -> Rect {
        let rect = Rect::from_min_max(
            pos2(menus_right, self.rect.top() + window_frame::EDGE),
            pos2(self.controls_left(), self.rect.bottom()),
        );
        let response = ui.interact(rect, ui.scope_id().with(DRAG_ID), Sense::click_and_drag());
        if response.double_clicked() {
            window_controls::perform(ui.ctx(), Control::Maximize);
        } else if response.drag_started_by(PointerButton::Primary) {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        rect
    }
}

/// Flat, full-height buttons so each menu opens right under the bar.
fn bar_style(style: &mut Style) {
    menu_style(style);
    style.spacing.button_padding = vec2(MENU_PADDING, 0.0);
    style.spacing.item_spacing.x = 0.0;
    let widgets = &mut style.visuals.widgets;
    for state in [&mut widgets.hovered, &mut widgets.active, &mut widgets.open] {
        state.corner_radius = CornerRadius::ZERO;
    }
}

fn menu_buttons(ui: &mut Ui, theme: &Theme, layout: &mut BarLayout) -> Option<TitleAction> {
    let mut chosen = None;
    for menu in &MENUS {
        let action = match menu {
            Menu::Entries(title, entries) => entries_menu(ui, theme, layout, title, entries),
            Menu::Themes => theme_menu(ui, theme, layout),
        };
        chosen = chosen.or(action);
    }
    chosen
}

fn entries_menu(
    ui: &mut Ui,
    theme: &Theme,
    layout: &mut BarLayout,
    title: &str,
    entries: &[Entry],
) -> Option<TitleAction> {
    let BarLayout { menus, items, .. } = layout;
    menu_button(ui, title, menus, |ui| entry_rows(ui, theme, entries, items)).map(TitleAction::Menu)
}

fn theme_menu(ui: &mut Ui, theme: &Theme, layout: &mut BarLayout) -> Option<TitleAction> {
    let BarLayout { menus, items, .. } = layout;
    menu_button(ui, THEME_MENU, menus, |ui| {
        menu::theme_items(ui, theme, items)
    })
    .map(TitleAction::Theme)
}

fn menu_button<R>(
    ui: &mut Ui,
    title: &str,
    menus: &mut Vec<(String, Rect)>,
    rows: impl FnOnce(&mut Ui) -> Option<R>,
) -> Option<R> {
    let button = Button::new(RichText::new(title).size(MENU_TEXT_SIZE));
    let (response, popup) = MenuButton::from_button(button).ui(ui, |ui| {
        menu::begin(ui, MENU_WIDTH);
        rows(ui)
    });
    menus.push((title.to_owned(), response.rect));
    popup.and_then(|popup| popup.inner)
}

fn entry_rows(
    ui: &mut Ui,
    theme: &Theme,
    entries: &[Entry],
    items: &mut Vec<(String, Rect)>,
) -> Option<MenuAction> {
    let mut chosen = None;
    for entry in entries {
        match entry {
            Entry::Separator => {
                ui.separator();
            }
            Entry::Item(label, action) => {
                let shortcut = shortcut_label(ui.ctx(), *action);
                let response = menu::item(ui, theme, label, &shortcut, false);
                items.push((label.to_string(), response.rect));
                if response.clicked() {
                    chosen = Some(*action);
                }
            }
        }
    }
    chosen
}

fn shortcut_label(ctx: &Context, action: MenuAction) -> String {
    let shortcut = match action {
        MenuAction::Command(command) => commands::shortcut(command),
        MenuAction::SelectAll => Some(SELECT_ALL),
        MenuAction::ClearSelection | MenuAction::Quit => None,
    };
    shortcut
        .map(|shortcut| ctx.format_shortcut(&shortcut))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Event, PointerButton, Popup, Pos2, ViewportId};

    use super::*;
    use crate::fonts;
    use crate::test_support::raw_input;

    const TITLE: &str = "notes.txt — Silk";

    fn press(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    fn click_events(pos: Pos2) -> Vec<Event> {
        vec![
            Event::PointerMoved(pos),
            press(pos, true),
            press(pos, false),
        ]
    }

    struct Frame {
        action: Option<TitleAction>,
        layout: BarLayout,
        commands: Vec<ViewportCommand>,
    }

    fn new_context() -> Context {
        let ctx = Context::default();
        fonts::install(&ctx);
        ctx
    }

    fn run_bar(ctx: &Context, theme: &Theme, events: Vec<Event>) -> Frame {
        let mut outcome = None;
        let output = ctx.run_ui(raw_input(events), |ui| {
            outcome = Some(show_inner(ui, theme, TITLE));
        });
        let commands = output.viewport_output[&ViewportId::ROOT].commands.clone();
        output.drop_without_applying_deltas();
        let Outcome { action, layout } = outcome.expect("the bar ran");
        Frame {
            action,
            layout,
            commands,
        }
    }

    fn rect_of(rects: &[(String, Rect)], name: &str) -> Rect {
        let found = rects.iter().find(|(label, _)| label == name);
        let (_, rect) = found.unwrap_or_else(|| panic!("no {name:?} among {rects:?}"));
        *rect
    }

    fn open_menu(ctx: &Context, theme: &Theme, name: &str) -> BarLayout {
        let initial = run_bar(ctx, theme, vec![]);
        let trigger = rect_of(&initial.layout.menus, name).center();
        run_bar(ctx, theme, click_events(trigger));
        run_bar(ctx, theme, vec![]);
        run_bar(ctx, theme, vec![]).layout
    }

    fn choose(menu: &str, label: &str) -> Option<TitleAction> {
        let (ctx, theme) = (new_context(), Theme::default());
        let layout = open_menu(&ctx, &theme, menu);
        let row = rect_of(&layout.items, label).center();
        run_bar(&ctx, &theme, click_events(row)).action
    }

    fn menu(action: MenuAction) -> Option<TitleAction> {
        Some(TitleAction::Menu(action))
    }

    #[test]
    fn command_menu_entries_use_the_command_labels() {
        for entries in [&FILE[..], &SELECTION[..], &VIEW[..]] {
            for entry in entries {
                if let Entry::Item(label, MenuAction::Command(command)) = entry {
                    assert_eq!(*label, command.label());
                }
            }
        }
    }

    #[test]
    fn the_menus_are_in_order_and_end_before_the_window_controls() {
        let (ctx, theme) = (new_context(), Theme::default());
        let layout = run_bar(&ctx, &theme, vec![]).layout;
        let names: Vec<_> = layout.menus.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["File", "Selection", "Theme", "View"]);
        assert!(rect_of(&layout.menus, "View").right() <= 800.0 - window_controls::WIDTH);
        assert!(
            layout
                .menus
                .windows(2)
                .all(|pair| pair[0].1.right() <= pair[1].1.left() + 0.5)
        );
    }

    #[test]
    fn the_window_controls_sit_at_the_right_end_of_the_bar() {
        let (ctx, theme) = (new_context(), Theme::default());
        let bar = Rect::from_min_size(Pos2::ZERO, vec2(800.0, HEIGHT));
        run_bar(&ctx, &theme, vec![]);
        let close = window_controls::rect(bar, Control::Close).center();
        let frame = run_bar(&ctx, &theme, click_events(close));
        assert_eq!(frame.commands, [ViewportCommand::Close]);
    }

    #[test]
    fn menu_buttons_fill_the_bar_so_menus_open_right_below_it() {
        let (ctx, theme) = (new_context(), Theme::default());
        let layout = run_bar(&ctx, &theme, vec![]).layout;
        for (name, rect) in &layout.menus {
            assert_eq!((rect.top(), rect.bottom()), (0.0, HEIGHT), "{name}");
        }
    }

    #[test]
    fn menu_rows_are_as_wide_as_the_menu_and_start_below_the_bar() {
        let (ctx, theme) = (new_context(), Theme::default());
        let layout = open_menu(&ctx, &theme, "File");
        for (name, rect) in &layout.items {
            assert_eq!(rect.width(), MENU_WIDTH, "{name}");
            assert!(rect.top() >= HEIGHT, "{name}");
        }
    }

    #[test]
    fn menu_items_return_their_actions() {
        let cases = [
            ("File", "New File", MenuAction::Command(Command::NewFile)),
            (
                "File",
                "Open File...",
                MenuAction::Command(Command::OpenFile),
            ),
            (
                "File",
                "Open Folder...",
                MenuAction::Command(Command::OpenFolder),
            ),
            ("File", "Save", MenuAction::Command(Command::Save)),
            ("File", "Save As...", MenuAction::Command(Command::SaveAs)),
            ("File", "Close Tab", MenuAction::Command(Command::CloseTab)),
            ("File", "Quit", MenuAction::Quit),
            ("Selection", "Select All", MenuAction::SelectAll),
            ("Selection", "Clear Selection", MenuAction::ClearSelection),
            ("Selection", "Find", MenuAction::Command(Command::Find)),
            (
                "Selection",
                "Replace",
                MenuAction::Command(Command::Replace),
            ),
            (
                "View",
                "Toggle Sidebar",
                MenuAction::Command(Command::ToggleSidebar),
            ),
            (
                "View",
                "Command Palette...",
                MenuAction::Command(Command::ShowCommands),
            ),
            (
                "View",
                "Toggle Bottom Panel",
                MenuAction::Command(Command::ToggleBottomPanel),
            ),
            (
                "View",
                "Increase Font Size",
                MenuAction::Command(Command::IncreaseFontSize),
            ),
            (
                "View",
                "Decrease Font Size",
                MenuAction::Command(Command::DecreaseFontSize),
            ),
            (
                "View",
                "Reset Font Size",
                MenuAction::Command(Command::ResetFontSize),
            ),
            ("View", "Next Tab", MenuAction::Command(Command::NextTab)),
            (
                "View",
                "Previous Tab",
                MenuAction::Command(Command::PreviousTab),
            ),
        ];
        for (menu_name, label, action) in cases {
            assert_eq!(
                choose(menu_name, label),
                menu(action),
                "{menu_name} > {label}"
            );
        }
    }

    #[test]
    fn choosing_an_item_closes_the_menu() {
        let (ctx, theme) = (new_context(), Theme::default());
        let layout = open_menu(&ctx, &theme, "File");
        assert!(Popup::is_any_open(&ctx));
        let row = rect_of(&layout.items, "Save").center();
        run_bar(&ctx, &theme, click_events(row));
        run_bar(&ctx, &theme, vec![]);
        assert!(!Popup::is_any_open(&ctx));
    }

    #[test]
    fn closing_a_menu_leaves_no_widget_focused_so_the_editor_takes_focus_back() {
        let (ctx, theme) = (new_context(), Theme::default());
        let layout = open_menu(&ctx, &theme, "File");
        let row = rect_of(&layout.items, "Save").center();
        run_bar(&ctx, &theme, click_events(row));
        run_bar(&ctx, &theme, vec![]);
        run_bar(&ctx, &theme, vec![]);
        assert!(ctx.memory(|memory| memory.focused().is_none()));
    }

    #[test]
    fn hovering_a_neighbouring_menu_switches_to_it_while_one_is_open() {
        let (ctx, theme) = (new_context(), Theme::default());
        let file = open_menu(&ctx, &theme, "File");
        assert!(file.items.iter().any(|(label, _)| label == "Save"));

        let view = rect_of(&file.menus, "View").center();
        run_bar(&ctx, &theme, vec![Event::PointerMoved(view)]);
        run_bar(&ctx, &theme, vec![]);
        let switched = run_bar(&ctx, &theme, vec![]).layout;
        assert!(
            switched
                .items
                .iter()
                .any(|(label, _)| label == "Toggle Sidebar")
        );
        assert!(!switched.items.iter().any(|(label, _)| label == "Save"));
    }

    #[test]
    fn the_theme_menu_lists_every_built_in_theme_and_selects_one() {
        let (ctx, theme) = (new_context(), Theme::default());
        let layout = open_menu(&ctx, &theme, "Theme");
        let names: Vec<_> = layout.items.iter().map(|(name, _)| name.clone()).collect();
        let mut expected: Vec<_> = Theme::builtins().into_iter().map(|t| t.name).collect();
        expected.push("Open Theme File...".to_string());
        assert_eq!(names, expected);

        let row = rect_of(&layout.items, "Obsidian Light").center();
        let action = run_bar(&ctx, &theme, click_events(row)).action;
        let selected = ThemeAction::Select(Theme::obsidian_light());
        assert_eq!(action, Some(TitleAction::Theme(selected)));
    }

    #[test]
    fn open_theme_file_asks_the_app_to_pick_a_file() {
        assert_eq!(
            choose("Theme", "Open Theme File..."),
            Some(TitleAction::Theme(ThemeAction::OpenFile))
        );
    }

    #[test]
    fn dragging_the_empty_bar_starts_a_window_drag() {
        let (ctx, theme) = (new_context(), Theme::default());
        let start = run_bar(&ctx, &theme, vec![]).layout.drag.center();
        run_bar(
            &ctx,
            &theme,
            vec![Event::PointerMoved(start), press(start, true)],
        );
        let moved = Event::PointerMoved(start + vec2(30.0, 0.0));
        let frame = run_bar(&ctx, &theme, vec![moved]);
        assert!(
            frame.commands.contains(&ViewportCommand::StartDrag),
            "{:?}",
            frame.commands
        );
    }

    #[test]
    fn dragging_from_a_menu_button_does_not_move_the_window() {
        let (ctx, theme) = (new_context(), Theme::default());
        let layout = run_bar(&ctx, &theme, vec![]).layout;
        let start = rect_of(&layout.menus, "File").center();
        run_bar(
            &ctx,
            &theme,
            vec![Event::PointerMoved(start), press(start, true)],
        );
        let moved = Event::PointerMoved(layout.drag.center());
        let frame = run_bar(&ctx, &theme, vec![moved]);
        assert!(!frame.commands.contains(&ViewportCommand::StartDrag));
    }

    #[test]
    fn double_clicking_the_empty_bar_toggles_maximize() {
        let (ctx, theme) = (new_context(), Theme::default());
        let pos = run_bar(&ctx, &theme, vec![]).layout.drag.center();
        let events = vec![
            Event::PointerMoved(pos),
            press(pos, true),
            press(pos, false),
            press(pos, true),
            press(pos, false),
        ];
        let frame = run_bar(&ctx, &theme, events);
        assert_eq!(frame.commands, [ViewportCommand::Maximized(true)]);
    }

    #[test]
    fn the_drag_area_keeps_clear_of_the_resize_band_and_the_window_controls() {
        let (ctx, theme) = (new_context(), Theme::default());
        let drag = run_bar(&ctx, &theme, vec![]).layout.drag;
        assert!(drag.top() >= window_frame::EDGE);
        assert!(drag.right() <= 800.0 - window_controls::WIDTH);
    }

    fn title_area(width: f32, menus_right: f32) -> Option<Rect> {
        let theme = Theme::default();
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(width, HEIGHT));
        Bar {
            theme: &theme,
            rect,
        }
        .title_area(menus_right)
    }

    #[test]
    fn the_title_is_centered_on_a_wide_window() {
        let area = title_area(1100.0, 340.0).expect("room for the title");
        assert_eq!(area.center().x, 550.0);
        assert!(area.left() > 340.0);
        assert!(area.right() <= 1100.0 - window_controls::WIDTH);
    }

    #[test]
    fn the_title_moves_beside_the_menus_on_a_narrow_window() {
        let area = title_area(520.0, 340.0).expect("room beside the menus");
        assert_eq!(area.left(), 340.0 + TITLE_GAP);
        assert_eq!(area.right(), 520.0 - window_controls::WIDTH - TITLE_GAP);
    }

    #[test]
    fn the_title_is_dropped_when_the_menus_and_controls_leave_no_room() {
        assert_eq!(title_area(350.0, 340.0), None);
        assert_eq!(title_area(440.0, 340.0), None);
    }

    #[test]
    fn every_command_entry_shows_its_shortcut() {
        let ctx = Context::default();
        let entries = FILE.iter().chain(&SELECTION).chain(&VIEW);
        for entry in entries {
            let Entry::Item(label, action) = entry else {
                continue;
            };
            let has_shortcut = !matches!(action, MenuAction::ClearSelection | MenuAction::Quit);
            let shown = !shortcut_label(&ctx, *action).is_empty();
            assert_eq!(shown, has_shortcut, "{label}");
        }
    }

    #[test]
    fn select_all_shows_the_shortcut_the_editor_listens_to() {
        let ctx = Context::default();
        assert_eq!(
            shortcut_label(&ctx, MenuAction::SelectAll),
            ctx.format_shortcut(&SELECT_ALL)
        );
    }

    #[test]
    fn title_bar_text_is_legible_on_every_surface_it_is_drawn_on() {
        for theme in Theme::builtins() {
            let ui = &theme.ui;
            let pairs = [
                ("title on panel", ui.text_secondary, ui.panel),
                ("menu title on panel", ui.text, ui.panel),
                ("menu title when hovered", ui.text, ui.hover),
                ("menu title when open", ui.text, ui.elevated),
                ("row on menu", ui.text_secondary, ui.elevated),
                ("row when hovered", ui.text, ui.hover),
                ("shortcut when hovered", ui.text_secondary, ui.hover),
                ("marked row", ui.text, ui.selection),
            ];
            for (label, text, surface) in pairs {
                let ratio = text.contrast_ratio(surface);
                assert!(ratio >= 4.5, "{}: {label} {ratio:.2}", theme.name);
            }
        }
    }
}
