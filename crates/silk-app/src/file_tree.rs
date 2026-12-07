use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const HIDDEN: [&str; 2] = ["target", ".git"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub path: PathBuf,
    pub name: String,
    pub depth: usize,
    pub is_folder: bool,
    pub expanded: bool,
}

struct Folder {
    expanded: bool,
    /// `None` until the folder is first expanded.
    children: Option<Vec<Node>>,
}

struct Node {
    path: PathBuf,
    name: String,
    folder: Option<Folder>,
}

impl Node {
    fn new(path: PathBuf) -> Self {
        let folder = path.is_dir().then_some(Folder {
            expanded: false,
            children: None,
        });
        Self {
            name: display_name(&path),
            path,
            folder,
        }
    }

    fn children(&self) -> Option<&[Node]> {
        self.folder.as_ref()?.children.as_deref()
    }

    fn children_mut(&mut self) -> Option<&mut Vec<Node>> {
        self.folder.as_mut()?.children.as_mut()
    }

    fn set_expanded(&mut self, expanded: bool) {
        let Some(folder) = &mut self.folder else {
            return;
        };
        if expanded && folder.children.is_none() {
            folder.children = Some(read_children(&self.path));
        }
        folder.expanded = expanded;
    }

    fn is_expanded(&self) -> bool {
        self.folder.as_ref().is_some_and(|folder| folder.expanded)
    }

    /// Moves the node, and whatever is read below it, to `to` after a rename.
    fn rebase(&mut self, to: &Path) {
        self.path = to.to_path_buf();
        self.name = display_name(to);
        let Some(children) = self.children_mut() else {
            return;
        };
        for child in children {
            let Some(name) = child.path.file_name().map(ToOwned::to_owned) else {
                continue;
            };
            child.rebase(&to.join(name));
        }
    }
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn is_hidden(name: &std::ffi::OsStr) -> bool {
    name.to_str().is_some_and(is_hidden_name)
}

/// Whether the tree leaves out an entry with this name.
pub fn is_hidden_name(name: &str) -> bool {
    HIDDEN.contains(&name)
}

fn read_children(path: &Path) -> Vec<Node> {
    let Ok(entries) = fs::read_dir(path) else {
        return Vec::new();
    };
    let mut nodes: Vec<Node> = entries
        .filter_map(Result::ok)
        .filter(|entry| !is_hidden(&entry.file_name()))
        .map(|entry| Node::new(entry.path()))
        .collect();
    nodes.sort_by_key(|node| {
        (
            node.folder.is_none(),
            node.name.to_lowercase(),
            node.name.clone(),
        )
    });
    nodes
}

/// Reads a folder again if it was ever read. Entries that are still there
/// keep their open or closed state; new ones appear and removed ones go.
fn refresh_node(node: &mut Node) {
    let Some(folder) = node.folder.as_mut() else {
        return;
    };
    let Some(mut known) = folder.children.take() else {
        return;
    };
    let mut fresh = read_children(&node.path);
    for entry in &mut fresh {
        let same =
            |old: &Node| old.path == entry.path && old.folder.is_some() == entry.folder.is_some();
        if let Some(index) = known.iter().position(same) {
            *entry = known.swap_remove(index);
        }
    }
    fresh.iter_mut().for_each(refresh_node);
    folder.children = Some(fresh);
}

fn collect_rows(nodes: &[Node], depth: usize, rows: &mut Vec<Row>) {
    for node in nodes {
        rows.push(Row {
            path: node.path.clone(),
            name: node.name.clone(),
            depth,
            is_folder: node.folder.is_some(),
            expanded: node.is_expanded(),
        });
        if let Some(children) = node.children().filter(|_| node.is_expanded()) {
            collect_rows(children, depth + 1, rows);
        }
    }
}

/// A folder shown as a tree whose subfolders are read only when expanded.
pub struct FileTree {
    root: Node,
}

impl FileTree {
    pub fn open(root: impl AsRef<Path>) -> io::Result<Self> {
        let path = fs::canonicalize(root)?;
        fs::read_dir(&path)?;
        let mut root = Node::new(path);
        root.set_expanded(true);
        Ok(Self { root })
    }

    pub fn root_path(&self) -> &Path {
        &self.root.path
    }

    pub fn root_name(&self) -> &str {
        &self.root.name
    }

    /// The visible rows in display order, not including the root itself.
    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        collect_rows(self.root.children().unwrap_or_default(), 0, &mut rows);
        rows
    }

    pub fn expand(&mut self, path: &Path) {
        self.set_expanded(path, true);
    }

    /// Reads every folder that was opened again, so changes made on disk
    /// show up without closing and reopening folders.
    pub fn refresh(&mut self) {
        refresh_node(&mut self.root);
    }

    /// After a rename on disk: the entry, and whatever is open below it,
    /// moves to the new path and stays open.
    pub fn rebase(&mut self, from: &Path, to: &Path) {
        if let Some(node) = self.find_mut(from) {
            node.rebase(to);
        }
    }

    #[cfg(test)]
    pub fn collapse(&mut self, path: &Path) {
        self.set_expanded(path, false);
    }

    pub fn toggle(&mut self, path: &Path) {
        let expanded = self.find_mut(path).is_some_and(|node| node.is_expanded());
        self.set_expanded(path, !expanded);
    }

    fn set_expanded(&mut self, path: &Path, expanded: bool) {
        if let Some(node) = self.find_mut(path) {
            node.set_expanded(expanded);
        }
    }

    fn find_mut(&mut self, path: &Path) -> Option<&mut Node> {
        let relative = path.strip_prefix(&self.root.path).ok()?;
        let mut node = &mut self.root;
        for component in relative.components() {
            let name = component.as_os_str();
            node = node
                .children_mut()?
                .iter_mut()
                .find(|child| child.path.file_name() == Some(name))?;
        }
        Some(node)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    fn names(tree: &FileTree) -> Vec<String> {
        tree.rows().into_iter().map(|row| row.name).collect()
    }

    fn sample(name: &str) -> (TempDir, FileTree) {
        let dir = TempDir::new(name);
        dir.write("src/main.rs", "");
        dir.write("src/util/mod.rs", "");
        dir.write("Cargo.toml", "");
        dir.write("README.md", "");
        dir.write("target/debug/out", "");
        dir.write(".git/HEAD", "");
        let tree = FileTree::open(dir.path()).unwrap();
        (dir, tree)
    }

    #[test]
    fn lists_folders_first_then_files_ignoring_case() {
        let (_dir, tree) = sample("tree-order");
        assert_eq!(names(&tree), ["src", "Cargo.toml", "README.md"]);
    }

    #[test]
    fn hides_build_output_and_git_metadata() {
        let (_dir, tree) = sample("tree-hidden");
        assert!(
            !names(&tree)
                .iter()
                .any(|name| name == "target" || name == ".git")
        );
    }

    #[test]
    fn folders_open_lazily_and_indent_their_children() {
        let (dir, mut tree) = sample("tree-expand");
        let src = tree.root_path().join("src");
        assert!(tree.rows()[0].is_folder && !tree.rows()[0].expanded);

        tree.expand(&src);
        let rows = tree.rows();
        assert_eq!(
            names(&tree),
            ["src", "util", "main.rs", "Cargo.toml", "README.md"]
        );
        assert_eq!((rows[1].depth, rows[2].depth), (1, 1));
        assert!(rows[0].expanded);
        drop(dir);
    }

    #[test]
    fn collapsing_hides_children_and_expanding_again_remembers_nested_state() {
        let (_dir, mut tree) = sample("tree-collapse");
        let src = tree.root_path().join("src");
        let util = src.join("util");
        tree.expand(&src);
        tree.expand(&util);
        assert!(names(&tree).contains(&"mod.rs".to_string()));

        tree.collapse(&src);
        assert_eq!(names(&tree), ["src", "Cargo.toml", "README.md"]);
        tree.expand(&src);
        assert!(names(&tree).contains(&"mod.rs".to_string()));
    }

    #[test]
    fn toggle_flips_a_folder_and_ignores_files_and_strangers() {
        let (_dir, mut tree) = sample("tree-toggle");
        let src = tree.root_path().join("src");
        tree.toggle(&src);
        assert!(tree.rows()[0].expanded);
        tree.toggle(&src);
        assert!(!tree.rows()[0].expanded);

        let before = names(&tree);
        tree.toggle(&tree.root_path().join("Cargo.toml"));
        tree.toggle(Path::new("/definitely/elsewhere"));
        assert_eq!(names(&tree), before);
    }

    #[test]
    fn opening_something_that_is_not_a_folder_fails() {
        let dir = TempDir::new("tree-not-folder");
        let file = dir.write("a.txt", "");
        assert!(FileTree::open(&file).is_err());
        assert!(FileTree::open(dir.path().join("missing")).is_err());
    }

    #[test]
    fn refreshing_shows_new_entries_and_drops_removed_ones() {
        let (dir, mut tree) = sample("tree-refresh");
        dir.write("notes.txt", "");
        fs::remove_file(dir.path().join("README.md")).unwrap();
        tree.refresh();
        assert_eq!(names(&tree), ["src", "Cargo.toml", "notes.txt"]);
    }

    #[test]
    fn refreshing_keeps_open_folders_open() {
        let (dir, mut tree) = sample("tree-refresh-open");
        let src = tree.root_path().join("src");
        tree.expand(&src);
        tree.expand(&src.join("util"));
        dir.write("src/lib.rs", "");
        dir.write("src/util/extra.rs", "");
        tree.refresh();
        assert_eq!(
            names(&tree),
            [
                "src",
                "util",
                "extra.rs",
                "mod.rs",
                "lib.rs",
                "main.rs",
                "Cargo.toml",
                "README.md"
            ]
        );
        assert!(tree.rows()[0].expanded && tree.rows()[1].expanded);
    }

    #[test]
    fn refreshing_follows_an_entry_that_changed_kind() {
        let (dir, mut tree) = sample("tree-refresh-kind");
        fs::remove_file(dir.path().join("README.md")).unwrap();
        dir.write("README.md/inside.txt", "");
        tree.refresh();
        let readme = tree.rows().into_iter().find(|row| row.name == "README.md");
        assert!(readme.is_some_and(|row| row.is_folder && !row.expanded));
    }

    #[test]
    fn a_renamed_folder_keeps_what_was_open_inside_it() {
        let (dir, mut tree) = sample("tree-rebase");
        let src = tree.root_path().join("src");
        let lib = tree.root_path().join("lib");
        tree.expand(&src);
        tree.expand(&src.join("util"));
        fs::rename(&src, &lib).unwrap();
        tree.rebase(&src, &lib);
        tree.refresh();
        assert_eq!(
            names(&tree),
            [
                "lib",
                "util",
                "mod.rs",
                "main.rs",
                "Cargo.toml",
                "README.md"
            ]
        );
        assert!(tree.rows()[0].expanded && tree.rows()[1].expanded);
        drop(dir);
    }

    #[test]
    fn rebasing_something_the_tree_never_read_does_nothing() {
        let (_dir, mut tree) = sample("tree-rebase-unknown");
        let before = names(&tree);
        tree.rebase(Path::new("/definitely/elsewhere"), Path::new("/x"));
        let deep = tree.root_path().join("src/util");
        tree.rebase(&deep, &tree.root_path().join("src/other"));
        assert_eq!(names(&tree), before);
    }

    #[test]
    fn the_root_is_named_after_its_folder() {
        let (dir, tree) = sample("tree-root-name");
        let expected = dir
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert_eq!(tree.root_name(), expected);
    }
}
