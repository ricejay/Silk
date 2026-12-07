use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use silk_core::{Document, Editor};

use crate::syntax::Syntax;

const UNTITLED: &str = "Untitled";

pub struct Tab {
    id: u64,
    document: Document,
    syntax: Option<Syntax>,
}

impl Tab {
    fn new(id: u64, document: Document) -> Self {
        let syntax = document.path().and_then(Syntax::for_path);
        Self {
            id,
            document,
            syntax,
        }
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn title(&self) -> String {
        self.document.path().and_then(Path::file_name).map_or_else(
            || UNTITLED.to_string(),
            |name| name.to_string_lossy().into_owned(),
        )
    }

    pub fn has_path(&self) -> bool {
        self.document.path().is_some()
    }

    pub fn editing(&mut self) -> (&mut Editor, Option<&mut Syntax>) {
        (self.document.editor_mut(), self.syntax.as_mut())
    }

    pub fn save(&mut self) -> io::Result<()> {
        self.document.save()
    }

    pub fn save_as(&mut self, path: PathBuf) -> io::Result<()> {
        self.document.save_as(path)?;
        // Named the way `open` and the file tree name files, so renames and
        // deletes in the tree find this tab.
        let canonical = self.document.path().map(fs::canonicalize);
        if let Some(Ok(canonical)) = canonical {
            self.document.set_path(canonical);
        }
        self.syntax = self.document.path().and_then(Syntax::for_path);
        Ok(())
    }

    fn is_pristine(&self) -> bool {
        !self.has_path() && !self.document.is_dirty()
    }

    fn is_under(&self, path: &Path) -> bool {
        self.document
            .path()
            .is_some_and(|own| own.starts_with(path))
    }

    /// Follows the file to its new path. The text and its unsaved state stay.
    fn follow(&mut self, path: PathBuf) {
        self.document.set_path(path);
        self.syntax = self.document.path().and_then(Syntax::for_path);
    }
}

/// The open documents. There is always at least one tab.
pub struct Workspace {
    tabs: Vec<Tab>,
    active: usize,
    next_id: u64,
}

impl Default for Workspace {
    fn default() -> Self {
        Self::new()
    }
}

impl Workspace {
    pub fn new() -> Self {
        let mut workspace = Self {
            tabs: Vec::new(),
            active: 0,
            next_id: 0,
        };
        let tab = workspace.fresh_tab(Document::new());
        workspace.tabs.push(tab);
        workspace
    }

    /// A workspace whose only tab shows `document`. Tab numbers start at
    /// `first_id`, so tabs of two workspaces never share one.
    pub fn with_document(first_id: u64, document: Document) -> Self {
        let mut workspace = Self {
            tabs: Vec::new(),
            active: 0,
            next_id: first_id,
        };
        let tab = workspace.fresh_tab(document);
        workspace.tabs.push(tab);
        workspace
    }

    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    pub fn tab(&self, index: usize) -> Option<&Tab> {
        self.tabs.get(index)
    }

    pub fn tab_mut(&mut self, index: usize) -> Option<&mut Tab> {
        self.tabs.get_mut(index)
    }

    pub fn active_index(&self) -> usize {
        self.active
    }

    pub fn active(&self) -> &Tab {
        &self.tabs[self.active]
    }

    pub fn active_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    pub fn any_dirty(&self) -> bool {
        self.tabs.iter().any(|tab| tab.document.is_dirty())
    }

    pub fn dirty_ids(&self) -> Vec<u64> {
        self.tabs
            .iter()
            .filter(|tab| tab.document.is_dirty())
            .map(Tab::id)
            .collect()
    }

    pub fn index_of(&self, id: u64) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.id == id)
    }

    pub fn new_tab(&mut self) {
        let tab = self.fresh_tab(Document::new());
        self.push_and_activate(tab);
    }

    /// Focuses the tab already showing `path`, or opens it. An untouched
    /// untitled tab is replaced instead of kept next to the new file.
    pub fn open(&mut self, path: impl AsRef<Path>) -> io::Result<()> {
        let path = fs::canonicalize(path)?;
        if let Some(index) = self.position_of(&path) {
            self.active = index;
            return Ok(());
        }
        let tab = self.fresh_tab(Document::open(path)?);
        if self.active().is_pristine() {
            self.tabs[self.active] = tab;
        } else {
            self.push_and_activate(tab);
        }
        Ok(())
    }

    /// Whether a tab other than `index` already shows the file at `path`.
    pub fn shown_elsewhere(&self, path: &Path, index: usize) -> bool {
        self.find_path(path).is_some_and(|found| found != index)
    }

    /// The tab showing the file at `path`, if any.
    pub fn find_path(&self, path: &Path) -> Option<usize> {
        let path = fs::canonicalize(path).ok()?;
        self.position_of(&path)
    }

    /// The file at `path` was saved from another group: tabs here that show
    /// it and have no unsaved edits read it again. Edited ones are left alone.
    pub fn reload_clean(&mut self, path: &Path) {
        let Some(path) = fs::canonicalize(path).ok() else {
            return;
        };
        for tab in &mut self.tabs {
            if tab.document.path() != Some(path.as_path()) || tab.document.is_dirty() {
                continue;
            }
            let Ok(mut document) = Document::open(&path) else {
                continue;
            };
            document
                .editor_mut()
                .set_cursor(tab.document.editor().cursor());
            tab.document = document;
            tab.syntax = tab.document.path().and_then(Syntax::for_path);
        }
    }

    pub fn activate(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.active = index;
        }
    }

    pub fn close(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            let tab = self.fresh_tab(Document::new());
            self.tabs.push(tab);
        } else if index < self.active {
            self.active -= 1;
        }
        self.active = self.active.min(self.tabs.len() - 1);
    }

    /// A file or folder was renamed: tabs showing it, or a file inside it,
    /// now point at the new location. Unsaved edits are kept.
    pub fn relocate(&mut self, from: &Path, to: &Path) {
        for tab in &mut self.tabs {
            let Some(path) = tab.document.path() else {
                continue;
            };
            let Ok(rest) = path.strip_prefix(from) else {
                continue;
            };
            let moved = if rest.as_os_str().is_empty() {
                to.to_path_buf()
            } else {
                to.join(rest)
            };
            tab.follow(moved);
        }
    }

    /// Titles of the tabs with unsaved changes in `path` or below it.
    pub fn unsaved_titles_under(&self, path: &Path) -> Vec<String> {
        self.tabs
            .iter()
            .filter(|tab| tab.document.is_dirty() && tab.is_under(path))
            .map(Tab::title)
            .collect()
    }

    /// A file or folder was deleted: its tabs close. Those with unsaved
    /// changes stay open, so no edit is lost with the file.
    pub fn close_deleted(&mut self, path: &Path) {
        let ids: Vec<u64> = self
            .tabs
            .iter()
            .filter(|tab| !tab.document.is_dirty() && tab.is_under(path))
            .map(Tab::id)
            .collect();
        for id in ids {
            if let Some(index) = self.index_of(id) {
                self.close(index);
            }
        }
    }

    pub fn next(&mut self) {
        self.active = (self.active + 1) % self.tabs.len();
    }

    pub fn previous(&mut self) {
        self.active = (self.active + self.tabs.len() - 1) % self.tabs.len();
    }

    fn fresh_tab(&mut self, document: Document) -> Tab {
        let id = self.next_id;
        self.next_id += 1;
        Tab::new(id, document)
    }

    fn push_and_activate(&mut self, tab: Tab) {
        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
    }

    fn position_of(&self, path: &Path) -> Option<usize> {
        self.tabs
            .iter()
            .position(|tab| tab.document.path() == Some(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    fn titles(workspace: &Workspace) -> Vec<String> {
        workspace.tabs().iter().map(Tab::title).collect()
    }

    fn workspace_with(dir: &TempDir, names: &[&str]) -> Workspace {
        let mut workspace = Workspace::new();
        for name in names {
            workspace.open(dir.write(name, name)).unwrap();
        }
        workspace
    }

    #[test]
    fn starts_with_one_untitled_tab() {
        let workspace = Workspace::new();
        assert_eq!(titles(&workspace), ["Untitled"]);
        assert_eq!(workspace.active_index(), 0);
        assert!(!workspace.any_dirty());
    }

    #[test]
    fn opening_a_file_replaces_the_untouched_untitled_tab() {
        let dir = TempDir::new("open-replaces");
        let workspace = workspace_with(&dir, &["a.txt"]);
        assert_eq!(titles(&workspace), ["a.txt"]);
        assert_eq!(workspace.active().document().editor().text(), "a.txt");
    }

    #[test]
    fn opening_more_files_adds_tabs_and_activates_the_newest() {
        let dir = TempDir::new("open-more");
        let workspace = workspace_with(&dir, &["a.txt", "b.txt", "c.txt"]);
        assert_eq!(titles(&workspace), ["a.txt", "b.txt", "c.txt"]);
        assert_eq!(workspace.active_index(), 2);
    }

    #[test]
    fn an_edited_untitled_tab_is_kept_when_opening_a_file() {
        let dir = TempDir::new("open-keeps");
        let mut workspace = Workspace::new();
        workspace.active_mut().editing().0.insert_str("draft");
        workspace.open(dir.write("a.txt", "")).unwrap();
        assert_eq!(titles(&workspace), ["Untitled", "a.txt"]);
    }

    #[test]
    fn reopening_a_file_focuses_its_tab() {
        let dir = TempDir::new("reopen");
        let mut workspace = workspace_with(&dir, &["a.txt", "b.txt"]);
        workspace.open(dir.path().join("a.txt")).unwrap();
        assert_eq!(titles(&workspace), ["a.txt", "b.txt"]);
        assert_eq!(workspace.active_index(), 0);
    }

    #[test]
    fn opening_a_missing_file_fails_and_changes_nothing() {
        let dir = TempDir::new("open-missing");
        let mut workspace = Workspace::new();
        assert!(workspace.open(dir.path().join("nope.rs")).is_err());
        assert_eq!(titles(&workspace), ["Untitled"]);
    }

    #[test]
    fn closing_keeps_the_active_tab_sensible() {
        let dir = TempDir::new("close");
        let mut workspace = workspace_with(&dir, &["a.txt", "b.txt", "c.txt"]);
        workspace.close(0);
        assert_eq!(titles(&workspace), ["b.txt", "c.txt"]);
        assert_eq!(workspace.active().title(), "c.txt");

        workspace.activate(0);
        workspace.close(0);
        assert_eq!(workspace.active().title(), "c.txt");

        workspace.close(5);
        assert_eq!(titles(&workspace), ["c.txt"]);
    }

    #[test]
    fn closing_the_last_tab_leaves_a_fresh_untitled_one() {
        let mut workspace = Workspace::new();
        workspace.close(0);
        assert_eq!(titles(&workspace), ["Untitled"]);
        assert_eq!(workspace.active_index(), 0);
    }

    #[test]
    fn next_and_previous_wrap_around() {
        let dir = TempDir::new("wrap");
        let mut workspace = workspace_with(&dir, &["a.txt", "b.txt", "c.txt"]);
        workspace.next();
        assert_eq!(workspace.active_index(), 0);
        workspace.previous();
        assert_eq!(workspace.active_index(), 2);
    }

    #[test]
    fn typing_marks_the_workspace_dirty() {
        let mut workspace = Workspace::new();
        workspace.active_mut().editing().0.insert_str("x");
        assert!(workspace.any_dirty());
    }

    #[test]
    fn dirty_ids_lists_the_edited_tabs_in_tab_order() {
        let dir = TempDir::new("dirty-ids");
        let mut workspace = workspace_with(&dir, &["a.txt", "b.txt", "c.txt"]);
        workspace.tab_mut(2).unwrap().editing().0.insert_str("x");
        workspace.tab_mut(0).unwrap().editing().0.insert_str("x");
        let expected = vec![workspace.tabs()[0].id(), workspace.tabs()[2].id()];
        assert_eq!(workspace.dirty_ids(), expected);
    }

    #[test]
    fn index_of_follows_a_tab_when_earlier_tabs_close() {
        let dir = TempDir::new("index-of");
        let mut workspace = workspace_with(&dir, &["a.txt", "b.txt", "c.txt"]);
        let id = workspace.tabs()[2].id();
        workspace.close(0);
        assert_eq!(workspace.index_of(id), Some(1));
        workspace.close(1);
        assert_eq!(workspace.index_of(id), None);
    }

    #[test]
    fn tab_ids_are_never_reused() {
        let mut workspace = Workspace::new();
        let first = workspace.active().id();
        workspace.new_tab();
        workspace.close(1);
        workspace.new_tab();
        assert_ne!(workspace.active().id(), first);
        assert_ne!(workspace.active().id(), workspace.tabs()[0].id());
    }

    #[test]
    fn save_as_switches_on_highlighting_for_known_languages() {
        let dir = TempDir::new("save-as-language");
        let mut workspace = Workspace::new();
        assert!(workspace.active_mut().editing().1.is_none());
        workspace
            .active_mut()
            .save_as(dir.path().join("a.rs"))
            .unwrap();
        assert!(workspace.active_mut().editing().1.is_some());
    }

    #[test]
    fn each_tab_highlights_by_its_own_file_type() {
        let dir = TempDir::new("tab-languages");
        let mut workspace = Workspace::new();
        for name in ["a.rs", "b.toml", "c.json", "d.py", "e.mjs", "f.txt"] {
            workspace.open(dir.write(name, "")).unwrap();
        }
        let has_syntax: Vec<bool> = (0..6)
            .map(|index| workspace.tab_mut(index).unwrap().editing().1.is_some())
            .collect();
        assert_eq!(has_syntax, [true, true, true, true, true, false]);
    }

    fn base(dir: &TempDir) -> PathBuf {
        fs::canonicalize(dir.path()).unwrap()
    }

    fn path_of(workspace: &Workspace, index: usize) -> PathBuf {
        let tab = workspace.tab(index).unwrap();
        tab.document().path().unwrap().to_path_buf()
    }

    #[test]
    fn renaming_a_file_moves_its_tab_and_keeps_unsaved_edits() {
        let dir = TempDir::new("relocate-file");
        let mut workspace = workspace_with(&dir, &["a.txt"]);
        workspace.tab_mut(0).unwrap().editing().0.insert_str("x");
        let (old, new) = (base(&dir).join("a.txt"), base(&dir).join("b.txt"));
        fs::rename(&old, &new).unwrap();

        workspace.relocate(&old, &new);

        assert_eq!(titles(&workspace), ["b.txt"]);
        assert_eq!(path_of(&workspace, 0), new);
        assert!(workspace.tab(0).unwrap().document().is_dirty());
        workspace.tab_mut(0).unwrap().save().unwrap();
        assert_eq!(fs::read_to_string(&new).unwrap(), "xa.txt");
        assert!(!old.exists());
    }

    #[test]
    fn renaming_a_folder_moves_the_tabs_inside_it_and_no_others() {
        let dir = TempDir::new("relocate-folder");
        let mut workspace = workspace_with(
            &dir,
            &["src/a.txt", "src/deep/b.txt", "other.txt", "srcs.txt"],
        );
        let (old, new) = (base(&dir).join("src"), base(&dir).join("lib"));
        fs::rename(&old, &new).unwrap();

        workspace.relocate(&old, &new);

        assert_eq!(path_of(&workspace, 0), new.join("a.txt"));
        assert_eq!(path_of(&workspace, 1), new.join("deep").join("b.txt"));
        assert_eq!(path_of(&workspace, 2), base(&dir).join("other.txt"));
        assert_eq!(path_of(&workspace, 3), base(&dir).join("srcs.txt"));
    }

    #[test]
    fn a_renamed_file_gets_the_highlighting_of_its_new_type() {
        let dir = TempDir::new("relocate-syntax");
        let mut workspace = workspace_with(&dir, &["a.txt"]);
        assert!(workspace.tab_mut(0).unwrap().editing().1.is_none());
        let (old, new) = (base(&dir).join("a.txt"), base(&dir).join("a.rs"));
        fs::rename(&old, &new).unwrap();
        workspace.relocate(&old, &new);
        assert!(workspace.tab_mut(0).unwrap().editing().1.is_some());
    }

    #[test]
    fn unsaved_titles_lists_only_edited_tabs_inside_the_path() {
        let dir = TempDir::new("unsaved-under");
        let mut workspace = workspace_with(&dir, &["src/a.txt", "src/b.txt", "c.txt"]);
        workspace.tab_mut(0).unwrap().editing().0.insert_str("x");
        workspace.tab_mut(2).unwrap().editing().0.insert_str("x");
        let src = base(&dir).join("src");
        assert_eq!(workspace.unsaved_titles_under(&src), ["a.txt"]);
        let everything = base(&dir);
        assert_eq!(
            workspace.unsaved_titles_under(&everything),
            ["a.txt", "c.txt"]
        );
    }

    #[test]
    fn deleting_closes_clean_tabs_but_keeps_ones_with_unsaved_edits() {
        let dir = TempDir::new("close-deleted");
        let mut workspace = workspace_with(&dir, &["src/a.txt", "src/b.txt", "c.txt"]);
        workspace.tab_mut(1).unwrap().editing().0.insert_str("x");

        workspace.close_deleted(&base(&dir).join("src"));

        assert_eq!(titles(&workspace), ["b.txt", "c.txt"]);
        assert!(workspace.tab(0).unwrap().document().is_dirty());
        assert_eq!(
            workspace.tab(0).unwrap().document().editor().text(),
            "xsrc/b.txt"
        );
    }

    #[test]
    fn deleting_the_only_open_file_leaves_a_fresh_untitled_tab() {
        let dir = TempDir::new("close-deleted-last");
        let mut workspace = workspace_with(&dir, &["a.txt"]);
        workspace.close_deleted(&base(&dir).join("a.txt"));
        assert_eq!(titles(&workspace), ["Untitled"]);
    }

    #[test]
    fn save_as_names_the_file_by_its_canonical_path_like_the_tree_does() {
        let dir = TempDir::new("save-as-canonical");
        dir.write("sub/keep.txt", "");
        let mut workspace = Workspace::new();
        let winding = dir.path().join("sub").join("..").join("note.txt");
        workspace.active_mut().save_as(winding).unwrap();
        assert_eq!(path_of(&workspace, 0), base(&dir).join("note.txt"));
        workspace.relocate(&base(&dir).join("note.txt"), &base(&dir).join("moved.txt"));
        assert_eq!(path_of(&workspace, 0), base(&dir).join("moved.txt"));
    }

    #[test]
    fn a_workspace_for_a_second_group_numbers_its_tabs_apart() {
        let dir = TempDir::new("second-group");
        let first = workspace_with(&dir, &["a.txt"]);
        let copy = first.active().document().duplicate();
        let mut second = Workspace::with_document(1 << 32, copy);
        second.new_tab();
        assert_eq!(titles(&second), ["a.txt", "Untitled"]);
        let ids: Vec<u64> = second.tabs().iter().map(Tab::id).collect();
        assert_eq!(ids, [1 << 32, (1 << 32) + 1]);
        assert!(first.tabs().iter().all(|tab| !ids.contains(&tab.id())));
    }

    #[test]
    fn find_path_names_the_tab_showing_a_file() {
        let dir = TempDir::new("find-path");
        let workspace = workspace_with(&dir, &["a.txt", "b.txt"]);
        assert_eq!(workspace.find_path(&dir.path().join("b.txt")), Some(1));
        assert_eq!(workspace.find_path(&dir.path().join("nope.txt")), None);
    }

    #[test]
    fn reload_clean_refreshes_unedited_tabs_and_leaves_edited_ones() {
        let dir = TempDir::new("reload-clean");
        let path = dir.write("a.txt", "old");
        let mut clean = Workspace::new();
        clean.open(&path).unwrap();
        let mut edited = Workspace::new();
        edited.open(&path).unwrap();
        edited.active_mut().editing().0.insert_str("mine ");

        fs::write(&path, "new").unwrap();
        clean.reload_clean(&path);
        edited.reload_clean(&path);

        assert_eq!(clean.active().document().editor().text(), "new");
        assert!(!clean.any_dirty());
        assert_eq!(edited.active().document().editor().text(), "mine old");
        assert!(edited.any_dirty());
    }
}
