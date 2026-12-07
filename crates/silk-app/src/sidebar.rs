use std::io;
use std::path::{Path, PathBuf};

use eframe::egui::{
    Align2, EventFilter, FontId, Frame, Key, Label, Margin, Modifiers, Painter, Panel, Rect,
    Response, RichText, ScrollArea, Sense, Shape, Stroke, Ui, pos2, vec2,
};
use silk_theme::Theme;

use crate::activity_bar::{self, SidePanel};
use crate::file_tree::{FileTree, Row};
use crate::theming::{blend, color32, primary_button};
use crate::tree_menu::{Item, Menu, Target};

const DEFAULT_WIDTH: f32 = 240.0;
const MIN_WIDTH: f32 = 160.0;
const MAX_WIDTH: f32 = 480.0;
/// Shares of the window width, so a small window keeps room for the editor.
const DEFAULT_SHARE: f32 = 0.4;
const MAX_SHARE: f32 = 0.5;
/// The editor keeps at least this much beside the activity bar and the panel.
const MIN_EDITOR_WIDTH: f32 = 240.0;
pub const SEARCH_PLACEHOLDER: &str = "Search in files is not available yet.";
const ROW_HEIGHT: f32 = 28.0;
const INDENT: f32 = 16.0;
const SIDE_PADDING: f32 = 12.0;
const HEADER_PADDING: f32 = 12.0;
const CHEVRON_SLOT: f32 = 16.0;
const CHEVRON_RADIUS: f32 = 3.0;
const ICON_SIZE: f32 = 14.0;
const ICON_SLOT: f32 = 24.0;
const NAME_SIZE: f32 = 14.0;
const UNFOCUSED_SELECTION: f32 = 0.5;

const FOLDER_ICON: char = '\u{f07b}';
const FOLDER_OPEN_ICON: char = '\u{f07c}';
const FILE_ICON: char = '\u{f15b}';
const TEXT_ICON: char = '\u{f15c}';
const RUST_ICON: char = '\u{e7a8}';
const CONFIG_ICON: char = '\u{e615}';
const MARKDOWN_ICON: char = '\u{e73e}';
const JSON_ICON: char = '\u{e60b}';
const LOCK_ICON: char = '\u{f023}';
const GIT_ICON: char = '\u{e702}';

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SidebarAction {
    Open(PathBuf),
    OpenFolder,
    /// The folder to create the file in.
    NewFile(PathBuf),
    /// The folder to create the folder in.
    NewFolder(PathBuf),
    Rename(PathBuf),
    Delete(PathBuf),
    CopyPath(PathBuf),
    Reveal(PathBuf),
}

pub struct Sidebar {
    tree: Option<FileTree>,
    visible: bool,
    selected: Option<PathBuf>,
    wants_focus: bool,
    menu: Menu,
}

impl Default for Sidebar {
    fn default() -> Self {
        Self::new()
    }
}

impl Sidebar {
    pub fn new() -> Self {
        Self {
            tree: None,
            visible: false,
            selected: None,
            wants_focus: false,
            menu: Menu::default(),
        }
    }

    pub fn open_folder(&mut self, path: impl AsRef<Path>) -> io::Result<()> {
        self.tree = Some(FileTree::open(path)?);
        self.selected = None;
        self.visible = true;
        Ok(())
    }

    pub fn root(&self) -> Option<&Path> {
        self.tree.as_ref().map(FileTree::root_path)
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    #[cfg(test)]
    pub fn names(&self) -> Vec<String> {
        let rows = self.tree.as_ref().map(FileTree::rows);
        rows.unwrap_or_default()
            .into_iter()
            .map(|row| row.name)
            .collect()
    }

    #[cfg(test)]
    pub fn selection(&self) -> Option<&Path> {
        self.selected.as_deref()
    }

    /// Showing the sidebar also gives it the keyboard.
    pub fn toggle(&mut self) {
        self.visible = !self.visible;
        self.wants_focus = self.visible;
    }

    pub fn show(&mut self, ui: &mut Ui, theme: &Theme, panel: SidePanel) -> Option<SidebarAction> {
        let frame = Frame::NONE.fill(color32(theme.ui.panel));
        let mut visible = self.visible;
        let (default, range) = width_limits(ui.ctx().content_rect().width());
        let shown = Panel::left("sidebar")
            .default_size(default)
            .size_range(range)
            .resizable(true)
            .frame(frame)
            .show_collapsible(ui, &mut visible, |ui| {
                // Fill the panel: it is stored at the size of its content, so a
                // narrow panel would otherwise shrink the next one too.
                ui.set_min_width(ui.available_width());
                match panel {
                    SidePanel::Explorer => self.contents(ui, theme),
                    SidePanel::Search => search_placeholder(ui),
                }
            });
        self.visible = visible;
        shown.and_then(|response| response.inner)
    }

    fn contents(&mut self, ui: &mut Ui, theme: &Theme) -> Option<SidebarAction> {
        let Some(tree) = self.tree.as_mut() else {
            return empty_state(ui, theme);
        };
        header(ui, tree.root_name());
        let rows = tree.rows();
        let list = List {
            rows: &rows,
            selected: self.selected.as_deref(),
            theme,
            menu: self.menu.current(ui.ctx()),
        };
        let take_focus = std::mem::take(&mut self.wants_focus);
        let (outcome, blank) = ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                (list.show(ui, take_focus), blank_area(ui))
            })
            .inner;
        let ListOutcome {
            step,
            context,
            response,
        } = outcome;
        #[cfg(test)]
        probe::set(response.rect, blank.rect);
        self.open_menu(context, &blank);
        let chosen = self.menu.show(&response, &blank, theme);
        let from_step = self.apply(step);
        chosen
            .and_then(|(target, item)| self.run_item(target, item))
            .or(from_step)
    }

    /// A right click on a row selects it and opens a menu for it; one on
    /// empty space opens the menu for the open folder.
    fn open_menu(&mut self, context: Option<Target>, blank: &Response) {
        let target = match context {
            Some(target) => target,
            None if blank.secondary_clicked() => Target::Blank,
            None => return,
        };
        if let Target::Folder(path) | Target::File(path) = &target {
            self.selected = Some(path.clone());
        }
        self.menu.open(target);
    }

    /// Menu rows act on the target they were opened for, never on the
    /// selection, so they cannot hit a neighbour by accident.
    fn run_item(&mut self, target: Target, item: Item) -> Option<SidebarAction> {
        let path = match target {
            Target::Folder(path) | Target::File(path) => path,
            Target::Blank => self.root()?.to_path_buf(),
        };
        match item {
            Item::Open => Some(SidebarAction::Open(path)),
            Item::NewFile => Some(SidebarAction::NewFile(path)),
            Item::NewFolder => Some(SidebarAction::NewFolder(path)),
            Item::Rename => Some(SidebarAction::Rename(path)),
            Item::Delete => Some(SidebarAction::Delete(path)),
            Item::CopyPath => Some(SidebarAction::CopyPath(path)),
            Item::Reveal => Some(SidebarAction::Reveal(path)),
            Item::Refresh => {
                self.refresh();
                None
            }
        }
    }

    fn apply(&mut self, step: Step) -> Option<SidebarAction> {
        let tree = self.tree.as_mut()?;
        match step {
            Step::Select(path) => self.selected = Some(path),
            Step::Toggle(path) => {
                tree.toggle(&path);
                self.selected = Some(path);
            }
            Step::Expand(path) => {
                tree.expand(&path);
                self.selected = Some(path);
            }
            Step::Open(path) => {
                self.selected = Some(path.clone());
                return Some(SidebarAction::Open(path));
            }
            Step::Nothing => {}
        }
        None
    }

    /// Reads the open folders again, so changes made on disk show up.
    pub fn refresh(&mut self) {
        if let Some(tree) = self.tree.as_mut() {
            tree.refresh();
        }
    }

    /// Shows a new file or folder: its folder opens and the entry is selected.
    pub fn created(&mut self, folder: &Path, path: &Path) {
        if let Some(tree) = self.tree.as_mut() {
            tree.refresh();
            tree.expand(folder);
            self.selected = Some(path.to_path_buf());
        }
    }

    /// Follows an entry to its new path, keeping the folders below it open.
    pub fn renamed(&mut self, from: &Path, to: &Path) {
        if let Some(tree) = self.tree.as_mut() {
            tree.rebase(from, to);
            tree.refresh();
            self.selected = Some(to.to_path_buf());
        }
    }

    /// Drops a deleted entry, and the selection if it was in there.
    pub fn removed(&mut self, path: &Path) {
        self.refresh();
        if self
            .selected
            .as_deref()
            .is_some_and(|it| it.starts_with(path))
        {
            self.selected = None;
        }
    }
}

/// The default width and the allowed range of the panel in a window this wide.
/// Shares of the window keep the editor usable in a small one.
fn width_limits(window: f32) -> (f32, std::ops::RangeInclusive<f32>) {
    let room = window - activity_bar::WIDTH - MIN_EDITOR_WIDTH;
    let max = MAX_WIDTH.min(window * MAX_SHARE).min(room).max(MIN_WIDTH);
    let default = DEFAULT_WIDTH.min(window * DEFAULT_SHARE).min(max);
    (default, MIN_WIDTH..=max)
}

fn search_placeholder(ui: &mut Ui) -> Option<SidebarAction> {
    header(ui, SidePanel::Search.label());
    Frame::NONE
        .inner_margin(Margin::symmetric(SIDE_PADDING as i8, 0))
        .show(ui, |ui| {
            ui.add(Label::new(RichText::new(SEARCH_PLACEHOLDER).weak()).wrap());
        });
    None
}

fn empty_state(ui: &mut Ui, theme: &Theme) -> Option<SidebarAction> {
    ui.add_space(HEADER_PADDING);
    ui.vertical_centered(|ui| primary_button(ui, theme, "Open Folder").clicked())
        .inner
        .then_some(SidebarAction::OpenFolder)
}

fn header(ui: &mut Ui, name: &str) {
    ui.add_space(HEADER_PADDING);
    ui.horizontal(|ui| {
        ui.add_space(SIDE_PADDING);
        ui.label(RichText::new(name).small().weak());
    });
    ui.add_space(HEADER_PADDING / 2.0);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavKey {
    Up,
    Down,
    Left,
    Right,
    Enter,
}

const NAV_KEYS: [(Key, NavKey); 5] = [
    (Key::ArrowUp, NavKey::Up),
    (Key::ArrowDown, NavKey::Down),
    (Key::ArrowLeft, NavKey::Left),
    (Key::ArrowRight, NavKey::Right),
    (Key::Enter, NavKey::Enter),
];

#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    Select(PathBuf),
    Toggle(PathBuf),
    Expand(PathBuf),
    Open(PathBuf),
    Nothing,
}

/// Decides what a key press does, given the visible rows and the selection.
fn navigate(rows: &[Row], selected: Option<&Path>, key: NavKey) -> Step {
    let Some(current) = selected.and_then(|path| rows.iter().position(|row| row.path == path))
    else {
        return first_row(rows, key);
    };
    let row = &rows[current];
    let select = |index: usize| Step::Select(rows[index].path.clone());
    match key {
        NavKey::Up => select(current.saturating_sub(1)),
        NavKey::Down => select((current + 1).min(rows.len() - 1)),
        NavKey::Right if row.is_folder && !row.expanded => Step::Expand(row.path.clone()),
        NavKey::Right => match rows.get(current + 1) {
            Some(next) if next.depth > row.depth => select(current + 1),
            _ => Step::Nothing,
        },
        NavKey::Left if row.is_folder && row.expanded => Step::Toggle(row.path.clone()),
        NavKey::Left => parent_index(rows, current).map_or(Step::Nothing, select),
        NavKey::Enter if row.is_folder => Step::Toggle(row.path.clone()),
        NavKey::Enter => Step::Open(row.path.clone()),
    }
}

fn first_row(rows: &[Row], key: NavKey) -> Step {
    match (rows.first(), key) {
        (Some(row), NavKey::Up | NavKey::Down) => Step::Select(row.path.clone()),
        _ => Step::Nothing,
    }
}

fn parent_index(rows: &[Row], index: usize) -> Option<usize> {
    let depth = rows[index].depth.checked_sub(1)?;
    rows[..index].iter().rposition(|row| row.depth == depth)
}

struct ListOutcome {
    step: Step,
    /// The row that was right-clicked.
    context: Option<Target>,
    response: Response,
}

struct List<'a> {
    rows: &'a [Row],
    selected: Option<&'a Path>,
    theme: &'a Theme,
    /// What the open context menu is about. While one is open, the list
    /// leaves clicks and keys to it.
    menu: Option<&'a Target>,
}

impl List<'_> {
    fn show(&self, ui: &mut Ui, take_focus: bool) -> ListOutcome {
        let size = vec2(ui.available_width(), self.rows.len() as f32 * ROW_HEIGHT);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, arrow_keys()));
        if take_focus {
            response.request_focus();
        }
        let row_under_pointer = || {
            let point = response.interact_pointer_pos()?;
            self.row_at(rect, point.y)
        };
        let context = response
            .secondary_clicked()
            .then(row_under_pointer)
            .flatten()
            .map(|index| self.target_at(index));
        let mut step = Step::Nothing;
        if context.is_some() {
            // The menu that opens gets the arrow keys.
            response.surrender_focus();
        } else if self.menu.is_some() {
            // The click that dismisses a menu does nothing else.
        } else if let Some(index) = response.clicked().then(row_under_pointer).flatten() {
            response.request_focus();
            step = self.click_step(index);
        } else if response.has_focus() {
            step = self.key_step(ui);
            if matches!(step, Step::Open(_)) {
                response.surrender_focus();
            }
        }
        let hovered = response
            .hover_pos()
            .and_then(|point| self.row_at(rect, point.y));
        let focused = response.has_focus() || self.menu_is_for_selection();
        self.paint(&ui.painter_at(rect), rect, hovered, focused);
        ListOutcome {
            step,
            context,
            response,
        }
    }

    /// The row a menu is open for shows as selected as when it has focus.
    fn menu_is_for_selection(&self) -> bool {
        matches!(self.menu, Some(Target::Folder(path) | Target::File(path))
            if Some(path.as_path()) == self.selected)
    }

    fn target_at(&self, index: usize) -> Target {
        let row = &self.rows[index];
        if row.is_folder {
            Target::Folder(row.path.clone())
        } else {
            Target::File(row.path.clone())
        }
    }

    fn row_at(&self, rect: Rect, y: f32) -> Option<usize> {
        let index = ((y - rect.top()) / ROW_HEIGHT).floor();
        (index >= 0.0 && (index as usize) < self.rows.len()).then_some(index as usize)
    }

    fn click_step(&self, index: usize) -> Step {
        let row = &self.rows[index];
        if row.is_folder {
            Step::Toggle(row.path.clone())
        } else {
            Step::Open(row.path.clone())
        }
    }

    fn key_step(&self, ui: &mut Ui) -> Step {
        let pressed = ui.input_mut(|input| {
            NAV_KEYS
                .iter()
                .find(|(key, _)| input.consume_key(Modifiers::NONE, *key))
                .map(|&(_, nav)| nav)
        });
        pressed.map_or(Step::Nothing, |key| navigate(self.rows, self.selected, key))
    }

    fn paint(&self, painter: &Painter, rect: Rect, hovered: Option<usize>, focused: bool) {
        let ui_colors = &self.theme.ui;
        let panel = color32(ui_colors.panel);
        let clip = painter.clip_rect();
        let first = (((clip.top() - rect.top()) / ROW_HEIGHT).floor().max(0.0)) as usize;
        let last = ((((clip.bottom() - rect.top()) / ROW_HEIGHT).ceil().max(0.0)) as usize)
            .min(self.rows.len());
        for index in first..last {
            let row = &self.rows[index];
            let top = rect.top() + index as f32 * ROW_HEIGHT;
            let band = Rect::from_min_size(pos2(rect.left(), top), vec2(rect.width(), ROW_HEIGHT));
            let is_selected = self.selected == Some(row.path.as_path());
            if is_selected {
                let amount = if focused { 1.0 } else { UNFOCUSED_SELECTION };
                let fill = blend(panel, color32(ui_colors.selection), amount);
                painter.rect_filled(band, 0.0, fill);
            } else if hovered == Some(index) {
                let fill = color32(ui_colors.hover);
                painter.rect_filled(band, 0.0, fill);
            }
            self.paint_row(painter, row, band);
        }
    }

    fn paint_row(&self, painter: &Painter, row: &Row, band: Rect) {
        let ui_colors = &self.theme.ui;
        let middle = band.center().y;
        let mut x = band.left() + SIDE_PADDING + row.depth as f32 * INDENT;
        if row.is_folder {
            paint_chevron(
                painter,
                pos2(x + CHEVRON_SLOT / 2.0, middle),
                row.expanded,
                color32(ui_colors.text_muted),
            );
        }
        x += CHEVRON_SLOT;
        let icon_color = ui_colors.text_muted;
        painter.text(
            pos2(x + ICON_SLOT / 2.0, middle),
            Align2::CENTER_CENTER,
            icon_for(row),
            FontId::monospace(ICON_SIZE),
            color32(icon_color),
        );
        painter.text(
            pos2(x + ICON_SLOT, middle),
            Align2::LEFT_CENTER,
            &row.name,
            FontId::proportional(NAME_SIZE),
            color32(ui_colors.text),
        );
    }
}

/// The empty space below the rows, one row tall at least so a long list
/// still ends in some. It is not a tab stop.
fn blank_area(ui: &mut Ui) -> Response {
    let height = (ui.clip_rect().bottom() - ui.cursor().top()).max(ROW_HEIGHT);
    let size = vec2(ui.available_width(), height);
    ui.allocate_exact_size(size, Sense::CLICK).1
}

fn arrow_keys() -> EventFilter {
    EventFilter {
        horizontal_arrows: true,
        vertical_arrows: true,
        ..Default::default()
    }
}

fn paint_chevron(
    painter: &Painter,
    center: eframe::egui::Pos2,
    expanded: bool,
    color: eframe::egui::Color32,
) {
    let r = CHEVRON_RADIUS;
    let points = if expanded {
        vec![
            center + vec2(-r, -r / 2.0),
            center + vec2(0.0, r / 2.0),
            center + vec2(r, -r / 2.0),
        ]
    } else {
        vec![
            center + vec2(-r / 2.0, -r),
            center + vec2(r / 2.0, 0.0),
            center + vec2(-r / 2.0, r),
        ]
    };
    painter.add(Shape::line(points, Stroke::new(1.3, color)));
}

fn icon_for(row: &Row) -> char {
    if row.is_folder {
        return if row.expanded {
            FOLDER_OPEN_ICON
        } else {
            FOLDER_ICON
        };
    }
    let extension = Path::new(&row.name)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_lowercase);
    match (row.name.as_str(), extension.as_deref()) {
        (".gitignore" | ".gitattributes", _) => GIT_ICON,
        (_, Some("rs")) => RUST_ICON,
        (_, Some("toml" | "yaml" | "yml" | "ini")) => CONFIG_ICON,
        (_, Some("md")) => MARKDOWN_ICON,
        (_, Some("json")) => JSON_ICON,
        (_, Some("lock")) => LOCK_ICON,
        (_, Some("txt")) => TEXT_ICON,
        _ => FILE_ICON,
    }
}

/// Where the list and the empty space below it were drawn, for tests.
#[cfg(test)]
pub mod probe {
    use std::cell::Cell;

    use eframe::egui::Rect;

    thread_local! {
        static RECTS: Cell<(Rect, Rect)> = const { Cell::new((Rect::NOTHING, Rect::NOTHING)) };
    }

    pub fn set(list: Rect, blank: Rect) {
        RECTS.set((list, blank));
    }

    pub fn list() -> Rect {
        RECTS.get().0
    }

    pub fn blank() -> Rect {
        RECTS.get().1
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use eframe::egui::{Context, Event, PointerButton, Pos2, RawInput, vec2 as v2};

    use super::*;
    use crate::fonts;
    use crate::reveal;
    use crate::test_support::TempDir;

    fn row(path: &str, depth: usize, is_folder: bool, expanded: bool) -> Row {
        Row {
            path: PathBuf::from(path),
            name: path.rsplit('/').next().unwrap().to_string(),
            depth,
            is_folder,
            expanded,
        }
    }

    fn sample_rows() -> Vec<Row> {
        vec![
            row("/p/src", 0, true, true),
            row("/p/src/util", 1, true, false),
            row("/p/src/main.rs", 1, false, false),
            row("/p/Cargo.toml", 0, false, false),
        ]
    }

    fn step(selected: &str, key: NavKey) -> Step {
        navigate(&sample_rows(), Some(Path::new(selected)), key)
    }

    fn select(path: &str) -> Step {
        Step::Select(PathBuf::from(path))
    }

    #[test]
    fn up_and_down_stay_within_the_list() {
        assert_eq!(step("/p/src", NavKey::Down), select("/p/src/util"));
        assert_eq!(step("/p/src/util", NavKey::Up), select("/p/src"));
        assert_eq!(step("/p/src", NavKey::Up), select("/p/src"));
        assert_eq!(step("/p/Cargo.toml", NavKey::Down), select("/p/Cargo.toml"));
    }

    #[test]
    fn with_no_selection_arrows_pick_the_first_row() {
        assert_eq!(
            navigate(&sample_rows(), None, NavKey::Down),
            select("/p/src")
        );
        assert_eq!(navigate(&sample_rows(), None, NavKey::Enter), Step::Nothing);
        assert_eq!(navigate(&[], None, NavKey::Down), Step::Nothing);
    }

    #[test]
    fn right_expands_then_descends() {
        assert_eq!(
            step("/p/src/util", NavKey::Right),
            Step::Expand(PathBuf::from("/p/src/util"))
        );
        assert_eq!(step("/p/src", NavKey::Right), select("/p/src/util"));
        assert_eq!(step("/p/Cargo.toml", NavKey::Right), Step::Nothing);
    }

    #[test]
    fn left_collapses_then_climbs_to_the_parent() {
        assert_eq!(
            step("/p/src", NavKey::Left),
            Step::Toggle(PathBuf::from("/p/src"))
        );
        assert_eq!(step("/p/src/main.rs", NavKey::Left), select("/p/src"));
        assert_eq!(step("/p/Cargo.toml", NavKey::Left), Step::Nothing);
    }

    #[test]
    fn enter_toggles_folders_and_opens_files() {
        assert_eq!(
            step("/p/src", NavKey::Enter),
            Step::Toggle(PathBuf::from("/p/src"))
        );
        assert_eq!(
            step("/p/Cargo.toml", NavKey::Enter),
            Step::Open(PathBuf::from("/p/Cargo.toml"))
        );
    }

    #[test]
    fn icons_follow_the_kind_of_file() {
        let icon = |name: &str| icon_for(&row(name, 0, false, false));
        assert_eq!(icon("main.rs"), RUST_ICON);
        assert_eq!(icon("Cargo.toml"), CONFIG_ICON);
        assert_eq!(icon("Cargo.lock"), LOCK_ICON);
        assert_eq!(icon("README.MD"), MARKDOWN_ICON);
        assert_eq!(icon(".gitignore"), GIT_ICON);
        assert_eq!(icon("mystery"), FILE_ICON);
        assert_eq!(icon_for(&row("src", 0, true, false)), FOLDER_ICON);
        assert_eq!(icon_for(&row("src", 0, true, true)), FOLDER_OPEN_ICON);
    }

    #[test]
    fn the_panel_never_squeezes_the_editor_below_its_minimum() {
        for window in [480.0, 560.0, 800.0, 1200.0, 2400.0] {
            let (default, range) = width_limits(window);
            let (min, max) = (*range.start(), *range.end());
            assert!(default <= max && min <= max, "{window}");
            assert!(
                activity_bar::WIDTH + max + MIN_EDITOR_WIDTH <= window,
                "{window}: {max}"
            );
        }
        let (default, range) = width_limits(1200.0);
        assert_eq!((default, *range.end()), (240.0, 480.0));
        // A window too small for the rule still gets the smallest usable panel.
        assert_eq!(*width_limits(300.0).1.end(), MIN_WIDTH);
    }

    #[test]
    fn every_icon_exists_in_the_editor_font() {
        let ctx = Context::default();
        fonts::install(&ctx);
        for _ in 0..2 {
            ctx.run_ui(RawInput::default(), |_| {})
                .drop_without_applying_deltas();
        }
        let font = FontId::monospace(ICON_SIZE);
        let icons = [
            FOLDER_ICON,
            FOLDER_OPEN_ICON,
            FILE_ICON,
            TEXT_ICON,
            RUST_ICON,
            CONFIG_ICON,
            MARKDOWN_ICON,
            JSON_ICON,
            LOCK_ICON,
            GIT_ICON,
        ];
        for icon in icons {
            assert!(
                ctx.fonts_mut(|fonts| fonts.has_glyph(&font, icon)),
                "missing {icon:?}"
            );
        }
    }

    #[test]
    fn toggling_shows_the_sidebar_and_asks_for_focus() {
        let mut sidebar = Sidebar::new();
        assert!(!sidebar.is_visible());
        sidebar.toggle();
        assert!(sidebar.is_visible() && sidebar.wants_focus);
        sidebar.toggle();
        assert!(!sidebar.is_visible() && !sidebar.wants_focus);
    }

    #[test]
    fn opening_a_folder_shows_it_and_failures_change_nothing() {
        let dir = TempDir::new("sidebar-open");
        dir.write("a.txt", "");
        let mut sidebar = Sidebar::new();
        assert!(sidebar.open_folder(dir.path().join("missing")).is_err());
        assert!(sidebar.root().is_none() && !sidebar.is_visible());
        sidebar.open_folder(dir.path()).unwrap();
        assert!(sidebar.root().is_some() && sidebar.is_visible());
    }

    #[test]
    fn renders_with_and_without_a_folder() {
        let dir = TempDir::new("sidebar-render");
        dir.write("src/main.rs", "");
        let ctx = Context::default();
        fonts::install(&ctx);
        let theme = Theme::dark();
        let mut sidebar = Sidebar::new();
        let frame = |sidebar: &mut Sidebar| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, v2(800.0, 600.0))),
                ..Default::default()
            };
            let mut action = None;
            ctx.run_ui(input, |ui| {
                action = sidebar.show(ui, &theme, SidePanel::Explorer)
            })
            .drop_without_applying_deltas();
            action
        };
        sidebar.toggle();
        assert_eq!(frame(&mut sidebar), None);
        sidebar.open_folder(dir.path()).unwrap();
        assert_eq!(frame(&mut sidebar), None);
    }

    use crate::test_support::raw_input;
    use crate::tree_menu::{Menu, probe as menu_probe};

    fn pointer(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    fn click_events(pos: Pos2, button: PointerButton) -> Vec<Event> {
        vec![
            Event::PointerMoved(pos),
            pointer(pos, button, true),
            pointer(pos, button, false),
        ]
    }

    fn key_press(key: Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    /// A sidebar on an 800 x 600 screen. The folder holds `src/lib.rs`,
    /// `a.txt` and `b.txt`, so the rows are `src`, `a.txt`, `b.txt`.
    struct Frames {
        ctx: Context,
        sidebar: Sidebar,
        theme: Theme,
        _dir: TempDir,
    }

    impl Frames {
        fn new(name: &str) -> Self {
            let dir = TempDir::new(name);
            dir.write("src/lib.rs", "");
            dir.write("a.txt", "");
            dir.write("b.txt", "");
            Self::over(dir)
        }

        fn over(dir: TempDir) -> Self {
            let ctx = Context::default();
            fonts::install(&ctx);
            let mut sidebar = Sidebar::new();
            sidebar.toggle();
            sidebar.open_folder(dir.path()).unwrap();
            let mut frames = Self {
                ctx,
                sidebar,
                theme: Theme::dark(),
                _dir: dir,
            };
            frames.settle();
            frames
        }

        fn run(&mut self, events: Vec<Event>) -> Option<SidebarAction> {
            let mut action = None;
            let (sidebar, theme) = (&mut self.sidebar, &self.theme);
            self.ctx
                .run_ui(raw_input(events), |ui| {
                    action = sidebar.show(ui, theme, SidePanel::Explorer)
                })
                .drop_without_applying_deltas();
            action
        }

        /// Quiet frames, so layouts and popups settle.
        fn settle(&mut self) {
            for _ in 0..3 {
                assert_eq!(self.run(vec![]), None);
            }
        }

        fn click(&mut self, pos: Pos2, button: PointerButton) -> Option<SidebarAction> {
            let action = self.run(click_events(pos, button));
            self.settle();
            action
        }

        fn row_at(&self, index: usize, x: f32) -> Pos2 {
            let list = probe::list();
            Pos2::new(
                list.left() + x,
                list.top() + (index as f32 + 0.5) * ROW_HEIGHT,
            )
        }

        fn right_click_row(&mut self, index: usize, x: f32) {
            let at = self.row_at(index, x);
            assert_eq!(self.click(at, PointerButton::Secondary), None);
        }

        fn right_click_blank(&mut self) {
            let at = probe::blank().center();
            assert_eq!(self.click(at, PointerButton::Secondary), None);
        }

        fn choose(&mut self, item: Item) -> Option<SidebarAction> {
            let at = menu_probe::rect_of(item).center();
            self.click(at, PointerButton::Primary)
        }

        fn menu(&self) -> Option<&Target> {
            self.sidebar.menu.current(&self.ctx)
        }

        fn items(&self) -> Vec<Item> {
            menu_probe::rows()
                .into_iter()
                .map(|(item, _)| item)
                .collect()
        }

        fn path(&self, relative: &str) -> PathBuf {
            self.sidebar.root().unwrap().join(relative)
        }
    }

    /// Far enough right that the menu opens clear of the left part of the rows.
    const RIGHT: f32 = 200.0;
    const LEFT: f32 = 20.0;

    #[test]
    fn right_clicking_a_folder_selects_it_and_opens_its_menu_at_the_cursor() {
        let mut frames = Frames::new("menu-folder");
        frames.right_click_row(0, RIGHT);
        let src = frames.path("src");
        assert_eq!(frames.menu(), Some(&Target::Folder(src.clone())));
        assert_eq!(frames.sidebar.selection(), Some(src.as_path()));
        let items = frames.items();
        assert_eq!(
            &items[..4],
            [Item::NewFile, Item::NewFolder, Item::Rename, Item::Delete]
        );
        assert_eq!(items[4], Item::CopyPath);
        let cursor = frames.row_at(0, RIGHT);
        let first = menu_probe::rect_of(Item::NewFile);
        assert!(
            (first.left() - cursor.x).abs() < 16.0,
            "{first:?} vs {cursor:?}"
        );
        assert!(
            (first.top() - cursor.y).abs() < 16.0,
            "{first:?} vs {cursor:?}"
        );
    }

    #[test]
    fn a_file_menu_leads_with_open_and_open_opens_that_file() {
        let mut frames = Frames::new("menu-file");
        frames.right_click_row(1, RIGHT);
        assert_eq!(frames.menu(), Some(&Target::File(frames.path("a.txt"))));
        assert_eq!(frames.items()[0], Item::Open);
        assert!(!frames.items().contains(&Item::NewFile));
        let action = frames.choose(Item::Open);
        assert_eq!(action, Some(SidebarAction::Open(frames.path("a.txt"))));
        assert_eq!(frames.menu(), None);
    }

    #[test]
    fn every_row_acts_on_the_entry_that_was_right_clicked_not_the_selection() {
        let cases = [
            (
                Item::NewFile,
                SidebarAction::NewFile as fn(PathBuf) -> SidebarAction,
            ),
            (Item::NewFolder, SidebarAction::NewFolder),
            (Item::Rename, SidebarAction::Rename),
            (Item::Delete, SidebarAction::Delete),
            (Item::CopyPath, SidebarAction::CopyPath),
        ];
        for (item, action) in cases {
            let mut frames = Frames::new("menu-target");
            frames.click(frames.row_at(2, LEFT), PointerButton::Primary);
            assert_eq!(
                frames.sidebar.selection(),
                Some(frames.path("b.txt").as_path())
            );
            frames.right_click_row(0, RIGHT);
            let chosen = frames.choose(item);
            assert_eq!(chosen, Some(action(frames.path("src"))), "{item:?}");
        }
    }

    #[test]
    fn a_folder_that_is_not_selected_still_gets_its_own_new_entries() {
        let mut frames = Frames::new("menu-unselected");
        frames.right_click_row(0, RIGHT);
        frames.click(frames.row_at(0, LEFT), PointerButton::Primary);
        frames.click(frames.row_at(2, LEFT), PointerButton::Primary);
        assert_eq!(
            frames.sidebar.selection(),
            Some(frames.path("b.txt").as_path())
        );
        frames.right_click_row(0, RIGHT);
        let chosen = frames.choose(Item::NewFile);
        assert_eq!(chosen, Some(SidebarAction::NewFile(frames.path("src"))));
    }

    #[test]
    fn reveal_is_offered_only_where_the_system_can_do_it() {
        let mut frames = Frames::new("menu-reveal");
        frames.right_click_row(1, RIGHT);
        assert_eq!(
            frames.items().contains(&Item::Reveal),
            reveal::is_supported()
        );
    }

    #[test]
    fn empty_space_offers_new_entries_for_the_open_folder_and_refresh() {
        let mut frames = Frames::new("menu-blank");
        frames.right_click_blank();
        assert_eq!(frames.menu(), Some(&Target::Blank));
        assert_eq!(
            frames.items(),
            [Item::NewFile, Item::NewFolder, Item::Refresh]
        );
        let root = frames.sidebar.root().unwrap().to_path_buf();
        assert_eq!(
            frames.choose(Item::NewFile),
            Some(SidebarAction::NewFile(root.clone()))
        );
        frames.right_click_blank();
        assert_eq!(
            frames.choose(Item::NewFolder),
            Some(SidebarAction::NewFolder(root))
        );
    }

    #[test]
    fn right_clicking_empty_space_leaves_the_selection_alone() {
        let mut frames = Frames::new("menu-blank-selection");
        frames.click(frames.row_at(1, LEFT), PointerButton::Primary);
        let selected = frames.sidebar.selection().map(Path::to_path_buf);
        frames.right_click_blank();
        assert_eq!(frames.sidebar.selection().map(Path::to_path_buf), selected);
    }

    #[test]
    fn refresh_shows_what_changed_on_disk_and_asks_the_app_for_nothing() {
        let mut frames = Frames::new("menu-refresh");
        assert_eq!(frames.sidebar.names(), ["src", "a.txt", "b.txt"]);
        fs::write(frames.path("c.txt"), "").unwrap();
        fs::remove_file(frames.path("a.txt")).unwrap();
        frames.right_click_blank();
        assert_eq!(frames.choose(Item::Refresh), None);
        assert_eq!(frames.sidebar.names(), ["src", "b.txt", "c.txt"]);
    }

    #[test]
    fn escape_closes_the_menu_without_doing_anything() {
        let mut frames = Frames::new("menu-escape");
        frames.right_click_row(1, RIGHT);
        assert!(frames.menu().is_some());
        assert_eq!(frames.run(vec![key_press(Key::Escape)]), None);
        frames.settle();
        assert_eq!(frames.menu(), None);
    }

    #[test]
    fn a_click_outside_only_closes_the_menu() {
        let mut frames = Frames::new("menu-outside");
        frames.right_click_row(1, RIGHT);
        // Row 0 is a closed folder: a normal click would open it.
        assert_eq!(
            frames.click(frames.row_at(0, LEFT), PointerButton::Primary),
            None
        );
        assert_eq!(frames.menu(), None);
        assert_eq!(frames.sidebar.names(), ["src", "a.txt", "b.txt"]);
        // The next click works as usual again.
        frames.click(frames.row_at(0, LEFT), PointerButton::Primary);
        assert_eq!(frames.sidebar.names(), ["src", "lib.rs", "a.txt", "b.txt"]);
    }

    #[test]
    fn a_click_on_empty_space_closes_the_menu_too() {
        let mut frames = Frames::new("menu-outside-blank");
        frames.right_click_row(1, RIGHT);
        assert_eq!(
            frames.click(probe::blank().center(), PointerButton::Primary),
            None
        );
        assert_eq!(frames.menu(), None);
    }

    #[test]
    fn a_right_click_elsewhere_moves_the_menu_to_what_was_clicked() {
        let mut frames = Frames::new("menu-moves");
        frames.right_click_row(0, RIGHT);
        frames.right_click_row(1, LEFT);
        assert_eq!(frames.menu(), Some(&Target::File(frames.path("a.txt"))));
        assert_eq!(
            frames.sidebar.selection(),
            Some(frames.path("a.txt").as_path())
        );
        assert_eq!(frames.items()[0], Item::Open);
        frames.right_click_blank();
        assert_eq!(frames.menu(), Some(&Target::Blank));
        assert_eq!(
            frames.items(),
            [Item::NewFile, Item::NewFolder, Item::Refresh]
        );
        frames.right_click_row(0, RIGHT);
        assert_eq!(frames.menu(), Some(&Target::Folder(frames.path("src"))));
    }

    #[test]
    fn right_clicking_the_same_row_again_reopens_the_menu_at_the_new_spot() {
        let mut frames = Frames::new("menu-same-row");
        frames.right_click_row(1, RIGHT);
        let first = menu_probe::rect_of(Item::Open);
        frames.right_click_row(1, LEFT);
        let second = menu_probe::rect_of(Item::Open);
        assert!(second.left() < first.left() - 100.0, "{first:?} {second:?}");
    }

    #[test]
    fn the_arrow_keys_drive_the_open_menu_and_leave_the_selection_alone() {
        let mut frames = Frames::new("menu-keys");
        frames.right_click_row(1, RIGHT);
        let selected = frames.sidebar.selection().map(Path::to_path_buf);
        frames.run(vec![key_press(Key::ArrowDown)]);
        frames.settle();
        assert_eq!(frames.sidebar.selection().map(Path::to_path_buf), selected);
        let action = frames.run(vec![key_press(Key::Enter)]);
        assert_eq!(action, Some(SidebarAction::Open(frames.path("a.txt"))));
    }

    #[test]
    fn there_is_empty_space_under_a_short_list_and_a_row_of_it_under_a_long_one() {
        let _short = Frames::new("blank-short");
        let (list, blank) = (probe::list(), probe::blank());
        assert_eq!(blank.top(), list.bottom());
        assert!(blank.height() > 5.0 * ROW_HEIGHT, "{blank:?}");

        let dir = TempDir::new("blank-long");
        for index in 0..60 {
            dir.write(&format!("file{index:02}.txt"), "");
        }
        let _long = Frames::over(dir);
        let (list, blank) = (probe::list(), probe::blank());
        assert!(list.height() > 600.0);
        assert_eq!(blank.height(), ROW_HEIGHT);
    }

    #[test]
    fn the_sidebar_keeps_its_own_menu_state_when_there_is_no_folder() {
        let menu = Menu::default();
        let ctx = Context::default();
        assert_eq!(menu.current(&ctx), None);
    }

    #[test]
    fn created_entries_are_shown_selected_and_their_folder_is_open() {
        let mut frames = Frames::new("sidebar-created");
        let src = frames.path("src");
        let made = src.join("new.rs");
        fs::write(&made, "").unwrap();
        frames.sidebar.created(&src, &made);
        assert_eq!(
            frames.sidebar.names(),
            ["src", "lib.rs", "new.rs", "a.txt", "b.txt"]
        );
        assert_eq!(frames.sidebar.selection(), Some(made.as_path()));
    }

    #[test]
    fn a_removed_entry_leaves_the_tree_and_the_selection() {
        let mut frames = Frames::new("sidebar-removed");
        frames.click(frames.row_at(1, LEFT), PointerButton::Primary);
        let gone = frames.path("a.txt");
        fs::remove_file(&gone).unwrap();
        frames.sidebar.removed(&gone);
        assert_eq!(frames.sidebar.names(), ["src", "b.txt"]);
        assert_eq!(frames.sidebar.selection(), None);
    }

    #[test]
    fn a_removed_entry_keeps_an_unrelated_selection() {
        let mut frames = Frames::new("sidebar-removed-other");
        frames.click(frames.row_at(2, LEFT), PointerButton::Primary);
        let gone = frames.path("a.txt");
        fs::remove_file(&gone).unwrap();
        frames.sidebar.removed(&gone);
        assert_eq!(
            frames.sidebar.selection(),
            Some(frames.path("b.txt").as_path())
        );
    }

    #[test]
    fn a_renamed_entry_is_shown_under_its_new_name_and_selected() {
        let mut frames = Frames::new("sidebar-renamed");
        let (old, new) = (frames.path("a.txt"), frames.path("z.txt"));
        fs::rename(&old, &new).unwrap();
        frames.sidebar.renamed(&old, &new);
        assert_eq!(frames.sidebar.names(), ["src", "b.txt", "z.txt"]);
        assert_eq!(frames.sidebar.selection(), Some(new.as_path()));
    }
}
