use std::path::{Path, PathBuf};

use crate::file_dialog::{Answer, Dialog, NameKind};
use crate::fs_ops::{self, FsError};
use crate::sidebar::Sidebar;
use crate::workspace::Workspace;

/// What the app still has to do after an answer was carried out.
#[derive(Debug, PartialEq, Eq)]
pub enum Done {
    Nothing,
    /// A new file was created and should open in a tab.
    Open(PathBuf),
}

/// Carries out the user's answer to a file dialog: changes the disk, then
/// brings the tree and the open tabs in line. An error is meant for the
/// dialog, which stays open with it.
pub fn apply(
    sidebar: &mut Sidebar,
    workspaces: &mut [&mut Workspace],
    dialog: &Dialog,
    answer: Answer,
) -> Result<Done, String> {
    let root = sidebar.root().map(Path::to_path_buf);
    let result = match (root, dialog, answer) {
        (None, ..) => Err(FsError::Outside),
        (Some(root), Dialog::Name(name), Answer::Name(text)) => {
            let path = dialog.path();
            match name.kind() {
                NameKind::Rename => rename(sidebar, workspaces, &root, path, &text),
                kind => create(sidebar, &root, path, &text, kind),
            }
        }
        (Some(root), Dialog::Delete(_), Answer::Delete) => {
            delete(sidebar, workspaces, &root, dialog.path())
        }
        _ => Ok(Done::Nothing),
    };
    result.map_err(|error| {
        if matches!(error, FsError::Missing) {
            // Whatever the tree still shows of it is out of date.
            sidebar.refresh();
        }
        error.to_string()
    })
}

fn create(
    sidebar: &mut Sidebar,
    root: &Path,
    folder: &Path,
    name: &str,
    kind: NameKind,
) -> Result<Done, FsError> {
    let is_file = kind == NameKind::NewFile;
    let made = if is_file {
        fs_ops::create_file(root, folder, name)?
    } else {
        fs_ops::create_folder(root, folder, name)?
    };
    sidebar.created(folder, &made);
    Ok(if is_file {
        Done::Open(made)
    } else {
        Done::Nothing
    })
}

fn rename(
    sidebar: &mut Sidebar,
    workspaces: &mut [&mut Workspace],
    root: &Path,
    path: &Path,
    name: &str,
) -> Result<Done, FsError> {
    let renamed = fs_ops::rename(root, path, name)?;
    for workspace in workspaces.iter_mut() {
        workspace.relocate(path, &renamed);
    }
    sidebar.renamed(path, &renamed);
    Ok(Done::Nothing)
}

fn delete(
    sidebar: &mut Sidebar,
    workspaces: &mut [&mut Workspace],
    root: &Path,
    path: &Path,
) -> Result<Done, FsError> {
    fs_ops::delete(root, path)?;
    for workspace in workspaces.iter_mut() {
        workspace.close_deleted(path);
    }
    sidebar.removed(path);
    Ok(Done::Nothing)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::file_dialog::{DeleteDialog, NameDialog};
    use crate::test_support::TempDir;
    use crate::workspace::Tab;

    /// An open folder holding `src/lib.rs`, `a.txt` and `b.txt`.
    struct Fixture {
        root: PathBuf,
        sidebar: Sidebar,
        workspace: Workspace,
        _dir: TempDir,
    }

    impl Fixture {
        fn new(name: &str) -> Self {
            let dir = TempDir::new(name);
            dir.write("src/lib.rs", "lib");
            dir.write("a.txt", "keep a");
            dir.write("b.txt", "keep b");
            let mut sidebar = Sidebar::new();
            sidebar.open_folder(dir.path()).unwrap();
            Self {
                root: fs::canonicalize(dir.path()).unwrap(),
                sidebar,
                workspace: Workspace::new(),
                _dir: dir,
            }
        }

        fn path(&self, relative: &str) -> PathBuf {
            self.root.join(relative)
        }

        fn names(&self) -> Vec<String> {
            self.sidebar.names()
        }

        fn titles(&self) -> Vec<String> {
            self.workspace.tabs().iter().map(Tab::title).collect()
        }

        fn open_tab(&mut self, relative: &str) {
            self.workspace.open(self.path(relative)).unwrap();
        }

        fn type_into_active_tab(&mut self, text: &str) {
            self.workspace.active_mut().editing().0.insert_str(text);
        }

        fn create(&mut self, kind: NameKind, folder: &Path, name: &str) -> Result<Done, String> {
            let dialog = Dialog::Name(NameDialog::new_entry(kind, folder.to_path_buf()));
            let answer = Answer::Name(name.to_owned());
            apply(
                &mut self.sidebar,
                &mut [&mut self.workspace],
                &dialog,
                answer,
            )
        }

        fn rename(&mut self, relative: &str, name: &str) -> Result<Done, String> {
            let dialog = Dialog::Name(NameDialog::rename(self.path(relative)));
            let answer = Answer::Name(name.to_owned());
            apply(
                &mut self.sidebar,
                &mut [&mut self.workspace],
                &dialog,
                answer,
            )
        }

        fn delete(&mut self, path: &Path) -> Result<Done, String> {
            let dialog = Dialog::Delete(DeleteDialog::new(path.to_path_buf(), vec![]));
            apply(
                &mut self.sidebar,
                &mut [&mut self.workspace],
                &dialog,
                Answer::Delete,
            )
        }
    }

    #[test]
    fn a_new_file_is_created_shown_selected_and_handed_back_to_open() {
        let mut fixture = Fixture::new("explorer-new-file");
        let root = fixture.root.clone();
        let done = fixture.create(NameKind::NewFile, &root, "c.txt");
        assert_eq!(done, Ok(Done::Open(fixture.path("c.txt"))));
        assert_eq!(fs::read_to_string(fixture.path("c.txt")).unwrap(), "");
        assert_eq!(fixture.names(), ["src", "a.txt", "b.txt", "c.txt"]);
        assert_eq!(
            fixture.sidebar.selection(),
            Some(fixture.path("c.txt").as_path())
        );
    }

    #[test]
    fn a_new_folder_is_created_shown_and_selected_without_opening_anything() {
        let mut fixture = Fixture::new("explorer-new-folder");
        let root = fixture.root.clone();
        let done = fixture.create(NameKind::NewFolder, &root, "docs");
        assert_eq!(done, Ok(Done::Nothing));
        assert!(fixture.path("docs").is_dir());
        assert_eq!(fixture.names(), ["docs", "src", "a.txt", "b.txt"]);
        assert_eq!(
            fixture.sidebar.selection(),
            Some(fixture.path("docs").as_path())
        );
    }

    #[test]
    fn a_new_entry_goes_into_the_folder_that_was_chosen_and_opens_it() {
        let mut fixture = Fixture::new("explorer-nested");
        let src = fixture.path("src");
        fixture.create(NameKind::NewFile, &src, "new.rs").unwrap();
        assert!(fixture.path("src/new.rs").is_file());
        assert!(!fixture.path("new.rs").exists());
        assert_eq!(
            fixture.names(),
            ["src", "lib.rs", "new.rs", "a.txt", "b.txt"]
        );
        fixture.create(NameKind::NewFolder, &src, "deep").unwrap();
        assert!(fixture.path("src/deep").is_dir());
    }

    #[test]
    fn an_existing_name_is_refused_and_nothing_is_overwritten() {
        let mut fixture = Fixture::new("explorer-exists");
        let root = fixture.root.clone();
        let error = fixture
            .create(NameKind::NewFile, &root, "a.txt")
            .unwrap_err();
        assert_eq!(error, "\"a.txt\" already exists here.");
        assert_eq!(fs::read_to_string(fixture.path("a.txt")).unwrap(), "keep a");
        let error = fixture
            .create(NameKind::NewFolder, &root, "src")
            .unwrap_err();
        assert_eq!(error, "\"src\" already exists here.");
        assert!(fixture.path("src/lib.rs").is_file());
    }

    #[test]
    fn invalid_names_are_refused_and_nothing_is_created() {
        let mut fixture = Fixture::new("explorer-invalid");
        let root = fixture.root.clone();
        for name in [
            "",
            "..",
            "a/b",
            "a\\b",
            "what?",
            "con",
            "trailing.",
            " padded",
            "x:y",
        ] {
            let result = fixture.create(NameKind::NewFile, &root, name);
            assert!(result.is_err(), "{name:?} was accepted");
        }
        assert_eq!(fixture.names(), ["src", "a.txt", "b.txt"]);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 3);
        assert!(!fixture.path("a/b").exists());
    }

    #[test]
    fn renaming_moves_the_entry_on_disk_and_in_the_tree() {
        let mut fixture = Fixture::new("explorer-rename");
        assert_eq!(fixture.rename("a.txt", "z.txt"), Ok(Done::Nothing));
        assert!(!fixture.path("a.txt").exists());
        assert_eq!(fs::read_to_string(fixture.path("z.txt")).unwrap(), "keep a");
        assert_eq!(fixture.names(), ["src", "b.txt", "z.txt"]);
        assert_eq!(
            fixture.sidebar.selection(),
            Some(fixture.path("z.txt").as_path())
        );
    }

    #[test]
    fn renaming_keeps_the_tab_and_its_unsaved_edits() {
        let mut fixture = Fixture::new("explorer-rename-tab");
        fixture.open_tab("a.txt");
        fixture.type_into_active_tab("edited ");
        fixture.rename("a.txt", "z.txt").unwrap();
        assert_eq!(fixture.titles(), ["z.txt"]);
        let tab = fixture.workspace.active();
        assert!(tab.document().is_dirty());
        assert_eq!(tab.document().editor().text(), "edited keep a");
        fixture.workspace.active_mut().save().unwrap();
        assert_eq!(
            fs::read_to_string(fixture.path("z.txt")).unwrap(),
            "edited keep a"
        );
        assert!(!fixture.path("a.txt").exists());
    }

    #[test]
    fn renaming_a_folder_moves_the_tabs_inside_it_and_keeps_it_open() {
        let mut fixture = Fixture::new("explorer-rename-folder");
        let src = fixture.path("src");
        fixture.sidebar.created(&src, &src);
        fixture.open_tab("src/lib.rs");
        fixture.open_tab("a.txt");
        fixture.rename("src", "code").unwrap();
        assert_eq!(fixture.titles(), ["lib.rs", "a.txt"]);
        let moved = fixture
            .workspace
            .tab(0)
            .unwrap()
            .document()
            .path()
            .unwrap()
            .to_path_buf();
        assert_eq!(moved, fixture.path("code/lib.rs"));
        assert_eq!(fixture.names(), ["code", "lib.rs", "a.txt", "b.txt"]);
    }

    #[test]
    fn renaming_to_a_taken_name_is_refused_and_changes_nothing() {
        let mut fixture = Fixture::new("explorer-rename-taken");
        fixture.open_tab("a.txt");
        let error = fixture.rename("a.txt", "b.txt").unwrap_err();
        assert_eq!(error, "\"b.txt\" already exists here.");
        assert_eq!(fs::read_to_string(fixture.path("a.txt")).unwrap(), "keep a");
        assert_eq!(fs::read_to_string(fixture.path("b.txt")).unwrap(), "keep b");
        assert_eq!(fixture.titles(), ["a.txt"]);
        assert_eq!(fixture.names(), ["src", "a.txt", "b.txt"]);
    }

    #[test]
    fn renaming_to_the_same_name_changes_nothing() {
        let mut fixture = Fixture::new("explorer-rename-same");
        fixture.open_tab("a.txt");
        assert_eq!(fixture.rename("a.txt", "a.txt"), Ok(Done::Nothing));
        assert_eq!(fixture.titles(), ["a.txt"]);
        assert_eq!(fixture.names(), ["src", "a.txt", "b.txt"]);
    }

    #[test]
    fn deleting_removes_the_file_from_disk_and_tree_and_closes_its_clean_tab() {
        let mut fixture = Fixture::new("explorer-delete");
        fixture.open_tab("a.txt");
        fixture.open_tab("b.txt");
        let a = fixture.path("a.txt");
        assert_eq!(fixture.delete(&a), Ok(Done::Nothing));
        assert!(!a.exists());
        assert_eq!(fixture.names(), ["src", "b.txt"]);
        assert_eq!(fixture.titles(), ["b.txt"]);
        assert!(fixture.path("b.txt").exists());
    }

    #[test]
    fn deleting_a_file_keeps_a_tab_with_unsaved_edits_so_nothing_is_lost() {
        let mut fixture = Fixture::new("explorer-delete-dirty");
        fixture.open_tab("a.txt");
        fixture.type_into_active_tab("precious ");
        let a = fixture.path("a.txt");
        fixture.delete(&a).unwrap();
        assert!(!a.exists());
        assert_eq!(fixture.titles(), ["a.txt"]);
        let tab = fixture.workspace.active();
        assert!(tab.document().is_dirty());
        assert_eq!(tab.document().editor().text(), "precious keep a");
    }

    #[test]
    fn deleting_a_folder_removes_everything_in_it_and_the_tabs_of_its_files() {
        let mut fixture = Fixture::new("explorer-delete-folder");
        fixture.open_tab("src/lib.rs");
        fixture.open_tab("a.txt");
        let src = fixture.path("src");
        fixture.delete(&src).unwrap();
        assert!(!src.exists());
        assert_eq!(fixture.names(), ["a.txt", "b.txt"]);
        assert_eq!(fixture.titles(), ["a.txt"]);
        assert!(fixture.path("a.txt").exists());
    }

    #[test]
    fn deleting_forgets_the_selection_only_when_it_was_inside() {
        let mut fixture = Fixture::new("explorer-delete-selection");
        let a = fixture.path("a.txt");
        fixture.sidebar.created(&fixture.root.clone(), &a);
        fixture.delete(&a).unwrap();
        assert_eq!(fixture.sidebar.selection(), None);
    }

    #[test]
    fn an_entry_that_vanished_is_reported_and_the_tree_catches_up() {
        let mut fixture = Fixture::new("explorer-vanished");
        fs::remove_file(fixture.path("a.txt")).unwrap();
        assert_eq!(fixture.names(), ["src", "a.txt", "b.txt"]);
        let error = fixture.rename("a.txt", "z.txt").unwrap_err();
        assert_eq!(error, "That file or folder no longer exists.");
        assert_eq!(fixture.names(), ["src", "b.txt"]);
    }

    #[test]
    fn nothing_outside_the_open_folder_can_be_changed() {
        let mut fixture = Fixture::new("explorer-outside");
        let outside = fixture
            .root
            .parent()
            .unwrap()
            .join("explorer-outside-victim");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("keep.txt"), "safe").unwrap();
        assert!(fixture.delete(&outside).is_err());
        assert!(fixture.delete(&fixture.root.clone()).is_err());
        assert!(
            fixture
                .create(NameKind::NewFile, &outside, "x.txt")
                .is_err()
        );
        let dialog = Dialog::Name(NameDialog::rename(outside.join("keep.txt")));
        let answer = Answer::Name("moved.txt".into());
        assert!(
            apply(
                &mut fixture.sidebar,
                &mut [&mut fixture.workspace],
                &dialog,
                answer
            )
            .is_err()
        );
        assert_eq!(
            fs::read_to_string(outside.join("keep.txt")).unwrap(),
            "safe"
        );
        assert!(!outside.join("x.txt").exists());
        fs::remove_dir_all(&outside).unwrap();
    }

    #[test]
    fn a_folder_that_is_gone_cannot_receive_new_entries() {
        let mut fixture = Fixture::new("explorer-gone-folder");
        let src = fixture.path("src");
        fs::remove_dir_all(&src).unwrap();
        let error = fixture.create(NameKind::NewFile, &src, "x.rs").unwrap_err();
        assert_eq!(error, "That file or folder no longer exists.");
        assert!(!src.exists());
    }

    #[test]
    fn without_an_open_folder_nothing_is_touched() {
        let dir = TempDir::new("explorer-no-folder");
        let file = dir.write("a.txt", "keep");
        let mut sidebar = Sidebar::new();
        let mut workspace = Workspace::new();
        let dialog = Dialog::Delete(DeleteDialog::new(file.clone(), vec![]));
        let result = apply(&mut sidebar, &mut [&mut workspace], &dialog, Answer::Delete);
        assert!(result.is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "keep");
    }

    #[test]
    fn an_answer_that_does_not_fit_the_dialog_does_nothing() {
        let mut fixture = Fixture::new("explorer-mismatch");
        let dialog = Dialog::Delete(DeleteDialog::new(fixture.path("a.txt"), vec![]));
        let answer = Answer::Name("x".into());
        let done = apply(
            &mut fixture.sidebar,
            &mut [&mut fixture.workspace],
            &dialog,
            answer,
        );
        assert_eq!(done, Ok(Done::Nothing));
        assert!(fixture.path("a.txt").exists());
    }

    #[test]
    fn a_rename_and_a_delete_reach_every_workspace() {
        let mut fixture = Fixture::new("explorer-two-groups");
        fixture.open_tab("a.txt");
        let mut other = Workspace::new();
        other.open(fixture.path("a.txt")).unwrap();
        other.active_mut().editing().0.insert_str("kept ");

        let rename = Dialog::Name(NameDialog::rename(fixture.path("a.txt")));
        let mut groups = [&mut fixture.workspace, &mut other];
        apply(
            &mut fixture.sidebar,
            &mut groups,
            &rename,
            Answer::Name("c.txt".into()),
        )
        .unwrap();
        assert_eq!(fixture.titles(), ["c.txt"]);
        assert_eq!(other.active().title(), "c.txt");

        let delete = Dialog::Delete(DeleteDialog::new(fixture.path("c.txt"), vec![]));
        apply(
            &mut fixture.sidebar,
            &mut [&mut fixture.workspace, &mut other],
            &delete,
            Answer::Delete,
        )
        .unwrap();
        assert_eq!(fixture.titles(), ["Untitled"]);
        // The group with unsaved edits keeps its tab, so nothing is lost.
        assert_eq!(other.active().title(), "c.txt");
    }
}
