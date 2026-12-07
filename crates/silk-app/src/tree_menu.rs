use std::path::PathBuf;

use eframe::egui::{Context, Id, Popup, Response, Ui};
use silk_theme::Theme;

use crate::{menu, reveal};

const MENU_WIDTH: f32 = menu::WIDTH;

/// What a right click in the file tree landed on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Folder(PathBuf),
    File(PathBuf),
    /// Empty space in the tree: the actions apply to the open folder.
    Blank,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Open,
    NewFile,
    NewFolder,
    Rename,
    Delete,
    CopyPath,
    Reveal,
    Refresh,
}

impl Item {
    fn label(self) -> &'static str {
        match self {
            Self::Open => "Open",
            Self::NewFile => "New File",
            Self::NewFolder => "New Folder",
            Self::Rename => "Rename",
            Self::Delete => "Delete",
            Self::CopyPath => "Copy Path",
            Self::Reveal => reveal::LABEL,
            Self::Refresh => "Refresh",
        }
    }
}

/// The rows offered for a target, in groups that are drawn apart.
fn groups(target: &Target, can_reveal: bool) -> Vec<Vec<Item>> {
    let mut place = vec![Item::CopyPath];
    if can_reveal {
        place.push(Item::Reveal);
    }
    match target {
        Target::Folder(_) => vec![
            vec![Item::NewFile, Item::NewFolder],
            vec![Item::Rename, Item::Delete],
            place,
        ],
        Target::File(_) => vec![vec![Item::Open], vec![Item::Rename, Item::Delete], place],
        Target::Blank => vec![vec![Item::NewFile, Item::NewFolder], vec![Item::Refresh]],
    }
}

/// The file tree's context menu and what it is about.
#[derive(Debug, Default)]
pub struct Menu {
    target: Option<Target>,
    /// Every right click gets a popup of its own, so a right click while a
    /// menu is open moves the menu to the new spot instead of closing it.
    opened: u64,
}

impl Menu {
    /// Starts a fresh menu for `target`; egui puts it at the pointer.
    pub fn open(&mut self, target: Target) {
        self.opened += 1;
        self.target = Some(target);
    }

    /// What the menu on screen is about. egui closes a menu on any click and
    /// on Escape, so this is `None` as soon as it is gone.
    pub fn current(&self, ctx: &Context) -> Option<&Target> {
        self.target
            .as_ref()
            .filter(|_| Popup::is_id_open(ctx, self.id()))
    }

    /// Draws the menu if it is open and returns the row that was clicked,
    /// with the target it was clicked for. Rows for a file or folder belong to
    /// the tree's `list`, rows for empty space to its `blank` area.
    pub fn show(&self, list: &Response, blank: &Response, theme: &Theme) -> Option<(Target, Item)> {
        let target = self.target.as_ref()?;
        let owner = if *target == Target::Blank {
            blank
        } else {
            list
        };
        #[cfg(test)]
        probe::clear();
        let mut chosen = None;
        Popup::context_menu(owner).id(self.id()).show(|ui| {
            menu::begin(ui, MENU_WIDTH);
            chosen = rows(ui, theme, target);
        });
        chosen.map(|item| (target.clone(), item))
    }

    fn id(&self) -> Id {
        Id::NULL.with(("file-tree-menu", self.opened))
    }
}

fn rows(ui: &mut Ui, theme: &Theme, target: &Target) -> Option<Item> {
    let mut chosen = None;
    for (index, group) in groups(target, reveal::is_supported())
        .into_iter()
        .enumerate()
    {
        if index > 0 {
            ui.separator();
        }
        for item in group {
            let response = row(ui, theme, item);
            #[cfg(test)]
            probe::record(item, &response);
            if response.clicked() {
                chosen = Some(item);
            }
        }
    }
    chosen
}

fn row(ui: &mut Ui, theme: &Theme, item: Item) -> Response {
    if item == Item::Delete {
        menu::danger_item(ui, theme, item.label())
    } else {
        menu::item(ui, theme, item.label(), "", false)
    }
}

/// Where the rows of the menu on screen were drawn, for tests that click them.
#[cfg(test)]
pub mod probe {
    use std::cell::RefCell;

    use eframe::egui::{Rect, Response};

    use super::Item;

    thread_local! {
        static ROWS: RefCell<Vec<(Item, Rect)>> = const { RefCell::new(Vec::new()) };
    }

    pub fn clear() {
        ROWS.with_borrow_mut(Vec::clear);
    }

    pub fn record(item: Item, response: &Response) {
        ROWS.with_borrow_mut(|rows| rows.push((item, response.rect)));
    }

    pub fn rows() -> Vec<(Item, Rect)> {
        ROWS.with_borrow(Clone::clone)
    }

    pub fn rect_of(item: Item) -> Rect {
        let rows = rows();
        let found = rows.iter().find(|(candidate, _)| *candidate == item);
        found
            .unwrap_or_else(|| panic!("no {item:?} in the menu: {rows:?}"))
            .1
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn folder() -> Target {
        Target::Folder(PathBuf::from("/p/src"))
    }

    fn file() -> Target {
        Target::File(PathBuf::from("/p/main.rs"))
    }

    fn flat(target: &Target, can_reveal: bool) -> Vec<Item> {
        groups(target, can_reveal).concat()
    }

    #[test]
    fn a_folder_offers_what_the_spec_lists_in_order() {
        assert_eq!(
            flat(&folder(), true),
            [
                Item::NewFile,
                Item::NewFolder,
                Item::Rename,
                Item::Delete,
                Item::CopyPath,
                Item::Reveal
            ]
        );
    }

    #[test]
    fn a_file_offers_open_instead_of_the_new_entries() {
        assert_eq!(
            flat(&file(), true),
            [
                Item::Open,
                Item::Rename,
                Item::Delete,
                Item::CopyPath,
                Item::Reveal
            ]
        );
    }

    #[test]
    fn empty_space_offers_new_entries_and_refresh_only() {
        assert_eq!(
            flat(&Target::Blank, true),
            [Item::NewFile, Item::NewFolder, Item::Refresh]
        );
    }

    #[test]
    fn reveal_is_left_out_where_it_is_not_supported() {
        assert!(!flat(&folder(), false).contains(&Item::Reveal));
        assert!(!flat(&file(), false).contains(&Item::Reveal));
        assert_eq!(flat(&file(), false).last(), Some(&Item::CopyPath));
    }

    #[test]
    fn delete_is_set_apart_from_the_creating_and_copying_rows() {
        for target in [folder(), file()] {
            let groups = groups(&target, true);
            let delete = groups.iter().find(|group| group.contains(&Item::Delete));
            assert_eq!(delete.unwrap(), &[Item::Rename, Item::Delete]);
        }
    }

    #[test]
    fn a_fresh_menu_is_not_open_and_opening_it_changes_its_popup() {
        let ctx = Context::default();
        let mut menu = Menu::default();
        assert_eq!(menu.current(&ctx), None);
        let first = menu.id();
        menu.open(folder());
        assert_ne!(menu.id(), first);
        // Nothing opened the popup in egui yet.
        assert_eq!(menu.current(&ctx), None);
    }
}
