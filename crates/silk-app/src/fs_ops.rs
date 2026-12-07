use std::ffi::OsStr;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use crate::file_tree;

const MAX_NAME_BYTES: usize = 255;
const FORBIDDEN: [char; 9] = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Why a name cannot be used. The rules are those of the strictest system
/// (Windows), so a project made here opens everywhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameError {
    Empty,
    Dots,
    TooLong,
    InvalidChar(char),
    Edge,
    Reserved,
}

impl fmt::Display for NameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "Enter a name."),
            Self::Dots => write!(f, "\".\" and \"..\" are not names."),
            Self::TooLong => write!(f, "That name is too long."),
            Self::InvalidChar(c) if c.is_control() => {
                write!(f, "A name can't contain control characters.")
            }
            Self::InvalidChar(c) => write!(f, "A name can't contain '{c}'."),
            Self::Edge => write!(
                f,
                "A name can't start or end with a space, or end with a dot."
            ),
            Self::Reserved => write!(f, "That name is reserved by Windows."),
        }
    }
}

#[derive(Debug)]
pub enum FsError {
    Name(NameError),
    Hidden(String),
    Exists(String),
    Outside,
    Missing,
    Io(io::Error),
}

impl fmt::Display for FsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name(error) => error.fmt(f),
            Self::Hidden(name) => write!(f, "Silk hides \"{name}\" in the file tree."),
            Self::Exists(name) => write!(f, "\"{name}\" already exists here."),
            Self::Outside => write!(f, "That location is outside the open folder."),
            Self::Missing => write!(f, "That file or folder no longer exists."),
            Self::Io(error) => error.fmt(f),
        }
    }
}

impl From<NameError> for FsError {
    fn from(error: NameError) -> Self {
        Self::Name(error)
    }
}

impl From<io::Error> for FsError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

pub fn validate_name(name: &str) -> Result<(), NameError> {
    if name.trim().is_empty() {
        return Err(NameError::Empty);
    }
    if name == "." || name == ".." {
        return Err(NameError::Dots);
    }
    if name.len() > MAX_NAME_BYTES {
        return Err(NameError::TooLong);
    }
    if let Some(bad) = name
        .chars()
        .find(|c| c.is_control() || FORBIDDEN.contains(c))
    {
        return Err(NameError::InvalidChar(bad));
    }
    let spaced = name.starts_with(char::is_whitespace) || name.ends_with(char::is_whitespace);
    if spaced || name.ends_with('.') {
        return Err(NameError::Edge);
    }
    if is_reserved(name) {
        return Err(NameError::Reserved);
    }
    Ok(())
}

/// Windows reserves these device names with or without an extension.
fn is_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name);
    RESERVED
        .iter()
        .any(|reserved| stem.eq_ignore_ascii_case(reserved))
}

/// Everything that can be said about a name before touching the disk, and
/// whether it is free in `dir`. `current` is the entry being renamed.
pub fn check_name(dir: &Path, name: &str, current: Option<&str>) -> Result<(), FsError> {
    validate_name(name)?;
    if current == Some(name) {
        return Ok(());
    }
    if file_tree::is_hidden_name(name) {
        return Err(FsError::Hidden(name.to_owned()));
    }
    if is_taken(dir, name, current) {
        return Err(FsError::Exists(name.to_owned()));
    }
    Ok(())
}

fn is_taken(dir: &Path, name: &str, current: Option<&str>) -> bool {
    let case_only = current.is_some_and(|current| differs_only_by_case(current, name));
    if case_only {
        // A disk that ignores case "has" the new spelling already: it is the
        // file being renamed. Only an entry spelled exactly so is in the way.
        return listed(dir, name);
    }
    fs::symlink_metadata(dir.join(name)).is_ok()
}

fn differs_only_by_case(a: &str, b: &str) -> bool {
    a != b && a.to_lowercase() == b.to_lowercase()
}

fn listed(dir: &Path, name: &str) -> bool {
    fs::read_dir(dir).is_ok_and(|entries| {
        entries
            .filter_map(Result::ok)
            .any(|entry| entry.file_name() == OsStr::new(name))
    })
}

/// An existing folder inside `root`. Links are resolved first, so a link that
/// leads out of the open folder does not count as inside it.
fn scoped_dir(root: &Path, dir: &Path) -> Result<(), FsError> {
    let resolved = fs::canonicalize(dir).map_err(missing_or_io)?;
    if !resolved.starts_with(root) {
        return Err(FsError::Outside);
    }
    if !resolved.is_dir() {
        return Err(FsError::Missing);
    }
    Ok(())
}

fn missing_or_io(error: io::Error) -> FsError {
    match error.kind() {
        io::ErrorKind::NotFound => FsError::Missing,
        _ => FsError::Io(error),
    }
}

fn exists_or_io(error: io::Error, name: &str) -> FsError {
    match error.kind() {
        io::ErrorKind::AlreadyExists => FsError::Exists(name.to_owned()),
        _ => FsError::Io(error),
    }
}

/// Creates an empty file. The file is created exclusively, so an existing
/// file is never truncated, even if it appears after the name was checked.
pub fn create_file(root: &Path, parent: &Path, name: &str) -> Result<PathBuf, FsError> {
    let path = prepare_new(root, parent, name)?;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|error| exists_or_io(error, name))?;
    Ok(path)
}

pub fn create_folder(root: &Path, parent: &Path, name: &str) -> Result<PathBuf, FsError> {
    let path = prepare_new(root, parent, name)?;
    fs::create_dir(&path).map_err(|error| exists_or_io(error, name))?;
    Ok(path)
}

fn prepare_new(root: &Path, parent: &Path, name: &str) -> Result<PathBuf, FsError> {
    scoped_dir(root, parent)?;
    check_name(parent, name, None)?;
    Ok(parent.join(name))
}

/// Renames `path` within its folder and returns the new path. Nothing is
/// replaced: a name that is taken is an error.
pub fn rename(root: &Path, path: &Path, name: &str) -> Result<PathBuf, FsError> {
    let parent = path.parent().ok_or(FsError::Outside)?;
    scoped_dir(root, parent)?;
    fs::symlink_metadata(path).map_err(missing_or_io)?;
    let current = path
        .file_name()
        .map(|current| current.to_string_lossy().into_owned());
    check_name(parent, name, current.as_deref())?;
    let target = parent.join(name);
    if target != path {
        fs::rename(path, &target)?;
    }
    Ok(target)
}

/// Deletes a file or a folder with everything in it. A link is removed
/// itself; what it points to is left alone. The open folder cannot be
/// deleted, because its own parent is not inside it.
pub fn delete(root: &Path, path: &Path) -> Result<(), FsError> {
    let parent = path.parent().ok_or(FsError::Outside)?;
    scoped_dir(root, parent)?;
    let kind = fs::symlink_metadata(path)
        .map_err(missing_or_io)?
        .file_type();
    if kind.is_dir() {
        fs::remove_dir_all(path)?;
    } else {
        remove_file_or_link(path, kind.is_symlink())?;
    }
    Ok(())
}

fn remove_file_or_link(path: &Path, is_link: bool) -> io::Result<()> {
    match fs::remove_file(path) {
        // Windows removes a link to a folder the way it removes a folder.
        Err(_) if is_link => fs::remove_dir(path),
        result => result,
    }
}

/// A path as people and other programs expect it. Resolving a path on
/// Windows gives `\\?\C:\dir`; the prefix is not something to show or copy.
pub fn display_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}");
    }
    match text.strip_prefix(r"\\?\") {
        Some(rest) if is_drive_path(rest) => rest.to_owned(),
        _ => text.into_owned(),
    }
}

fn is_drive_path(text: &str) -> bool {
    let mut chars = text.chars();
    matches!(
        (chars.next(), chars.next()),
        (Some(letter), Some(':')) if letter.is_ascii_alphabetic()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    fn project(name: &str) -> (TempDir, PathBuf) {
        let dir = TempDir::new(name);
        let root = fs::canonicalize(dir.path()).unwrap();
        (dir, root)
    }

    #[test]
    fn ordinary_names_are_valid() {
        for name in [
            "a.txt",
            ".gitignore",
            "my file.rs",
            "Cargo.toml",
            "名前.md",
            "a",
        ] {
            assert_eq!(validate_name(name), Ok(()), "{name}");
        }
    }

    #[test]
    fn invalid_names_say_why() {
        let long = "x".repeat(MAX_NAME_BYTES + 1);
        let cases = [
            ("", NameError::Empty),
            ("   ", NameError::Empty),
            (".", NameError::Dots),
            ("..", NameError::Dots),
            (long.as_str(), NameError::TooLong),
            ("a/b", NameError::InvalidChar('/')),
            ("a\\b", NameError::InvalidChar('\\')),
            ("a:b", NameError::InvalidChar(':')),
            ("a*b", NameError::InvalidChar('*')),
            ("a\u{1}b", NameError::InvalidChar('\u{1}')),
            (" a", NameError::Edge),
            ("a ", NameError::Edge),
            ("a.", NameError::Edge),
            ("CON", NameError::Reserved),
            ("nul.txt", NameError::Reserved),
            ("com1.log", NameError::Reserved),
        ];
        for (name, expected) in cases {
            assert_eq!(validate_name(name), Err(expected), "{name:?}");
        }
    }

    #[test]
    fn names_that_only_resemble_reserved_ones_are_fine() {
        for name in ["console.log", "auxiliary", "COM10", "nullable.rs"] {
            assert_eq!(validate_name(name), Ok(()), "{name}");
        }
    }

    #[test]
    fn a_name_cannot_climb_out_of_its_folder() {
        let (_dir, root) = project("ops-climb");
        for name in ["../x", "..\\x", "a/../x", "/etc/x"] {
            assert!(create_file(&root, &root, name).is_err(), "{name}");
        }
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
    }

    #[test]
    fn creating_a_file_makes_it_empty_and_never_overwrites() {
        let (_dir, root) = project("ops-create-file");
        let path = create_file(&root, &root, "a.txt").unwrap();
        assert_eq!(path, root.join("a.txt"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "");

        fs::write(&path, "keep me").unwrap();
        let error = create_file(&root, &root, "a.txt").unwrap_err();
        assert!(matches!(error, FsError::Exists(name) if name == "a.txt"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "keep me");
    }

    #[test]
    fn creating_a_folder_makes_a_folder_and_refuses_a_taken_name() {
        let (_dir, root) = project("ops-create-folder");
        let path = create_folder(&root, &root, "src").unwrap();
        assert!(path.is_dir());
        assert!(matches!(
            create_folder(&root, &root, "src"),
            Err(FsError::Exists(_))
        ));
        assert!(matches!(
            create_file(&root, &root, "src"),
            Err(FsError::Exists(_))
        ));
    }

    #[test]
    fn new_entries_go_into_the_chosen_folder() {
        let (_dir, root) = project("ops-nested");
        let src = create_folder(&root, &root, "src").unwrap();
        let file = create_file(&root, &src, "main.rs").unwrap();
        assert_eq!(file, src.join("main.rs"));
        assert!(!root.join("main.rs").exists());
    }

    #[test]
    fn a_missing_or_foreign_folder_is_refused() {
        let (_dir, root) = project("ops-scope");
        let elsewhere = TempDir::new("ops-scope-elsewhere");
        let file = root.join("a.txt");
        fs::write(&file, "").unwrap();
        assert!(matches!(
            create_file(&root, &root.join("gone"), "x"),
            Err(FsError::Missing)
        ));
        assert!(matches!(
            create_file(&root, &file, "x"),
            Err(FsError::Missing)
        ));
        assert!(matches!(
            create_file(&root, elsewhere.path(), "x"),
            Err(FsError::Outside)
        ));
        assert_eq!(fs::read_dir(elsewhere.path()).unwrap().count(), 0);
    }

    #[test]
    fn hidden_names_are_refused_because_the_tree_would_not_show_them() {
        let (_dir, root) = project("ops-hidden");
        for name in ["target", ".git"] {
            assert!(matches!(
                create_folder(&root, &root, name),
                Err(FsError::Hidden(_))
            ));
        }
    }

    #[test]
    fn renaming_moves_a_file_with_its_content() {
        let (_dir, root) = project("ops-rename-file");
        let old = root.join("a.txt");
        fs::write(&old, "hello").unwrap();
        let new = rename(&root, &old, "b.txt").unwrap();
        assert_eq!(new, root.join("b.txt"));
        assert!(!old.exists());
        assert_eq!(fs::read_to_string(new).unwrap(), "hello");
    }

    #[test]
    fn renaming_a_folder_takes_its_children_along() {
        let (_dir, root) = project("ops-rename-folder");
        let old = create_folder(&root, &root, "src").unwrap();
        create_file(&root, &old, "main.rs").unwrap();
        let new = rename(&root, &old, "lib").unwrap();
        assert!(new.join("main.rs").is_file());
        assert!(!old.exists());
    }

    #[test]
    fn renaming_never_replaces_an_existing_entry() {
        let (_dir, root) = project("ops-rename-taken");
        let a = root.join("a.txt");
        let b = root.join("b.txt");
        fs::write(&a, "A").unwrap();
        fs::write(&b, "B").unwrap();
        assert!(matches!(
            rename(&root, &a, "b.txt"),
            Err(FsError::Exists(_))
        ));
        assert_eq!(fs::read_to_string(&a).unwrap(), "A");
        assert_eq!(fs::read_to_string(&b).unwrap(), "B");
    }

    #[test]
    fn renaming_to_the_same_name_changes_nothing() {
        let (_dir, root) = project("ops-rename-same");
        let a = root.join("a.txt");
        fs::write(&a, "A").unwrap();
        assert_eq!(rename(&root, &a, "a.txt").unwrap(), a);
        assert_eq!(fs::read_to_string(&a).unwrap(), "A");
    }

    #[test]
    fn renaming_only_the_case_is_allowed() {
        let (_dir, root) = project("ops-rename-case");
        let old = root.join("readme.md");
        fs::write(&old, "R").unwrap();
        let new = rename(&root, &old, "README.md").unwrap();
        let names: Vec<_> = fs::read_dir(&root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, [new.file_name().unwrap()]);
        assert!(differs_only_by_case("readme.md", "README.md"));
        assert!(!differs_only_by_case("readme.md", "readme.md"));
        assert!(!differs_only_by_case("readme.md", "notes.md"));
    }

    #[test]
    fn the_open_folder_and_missing_entries_cannot_be_renamed() {
        let (_dir, root) = project("ops-rename-scope");
        assert!(matches!(rename(&root, &root, "x"), Err(FsError::Outside)));
        let missing = root.join("gone.txt");
        assert!(matches!(
            rename(&root, &missing, "x"),
            Err(FsError::Missing)
        ));
    }

    #[test]
    fn deleting_removes_files_and_whole_folders() {
        let (_dir, root) = project("ops-delete");
        let file = root.join("a.txt");
        fs::write(&file, "").unwrap();
        let folder = create_folder(&root, &root, "src").unwrap();
        create_file(&root, &folder, "main.rs").unwrap();
        let deeper = create_folder(&root, &folder, "util").unwrap();
        create_file(&root, &deeper, "mod.rs").unwrap();

        delete(&root, &file).unwrap();
        delete(&root, &folder).unwrap();
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
    }

    #[test]
    fn the_open_folder_cannot_be_deleted_and_missing_entries_are_reported() {
        let (_dir, root) = project("ops-delete-scope");
        assert!(matches!(delete(&root, &root), Err(FsError::Outside)));
        assert!(root.is_dir());
        assert!(matches!(
            delete(&root, &root.join("gone")),
            Err(FsError::Missing)
        ));
    }

    #[cfg(unix)]
    #[test]
    fn deleting_a_link_leaves_what_it_points_to_alone() {
        use std::os::unix::fs::symlink;

        let (_dir, root) = project("ops-link-delete");
        let outside = TempDir::new("ops-link-delete-outside");
        let precious = outside.write("precious.txt", "keep");
        symlink(outside.path(), root.join("link")).unwrap();
        symlink(&precious, root.join("file-link")).unwrap();

        delete(&root, &root.join("link")).unwrap();
        delete(&root, &root.join("file-link")).unwrap();
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
        assert_eq!(fs::read_to_string(precious).unwrap(), "keep");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_folder_is_not_a_way_to_act_outside_it() {
        use std::os::unix::fs::symlink;

        let (_dir, root) = project("ops-link-scope");
        let outside = TempDir::new("ops-link-scope-outside");
        let victim = outside.write("victim.txt", "keep");
        let link = root.join("link");
        symlink(outside.path(), &link).unwrap();

        assert!(matches!(
            create_file(&root, &link, "new.txt"),
            Err(FsError::Outside)
        ));
        let through = link.join("victim.txt");
        assert!(matches!(
            rename(&root, &through, "x.txt"),
            Err(FsError::Outside)
        ));
        assert!(matches!(delete(&root, &through), Err(FsError::Outside)));
        assert_eq!(fs::read_to_string(victim).unwrap(), "keep");
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 1);
    }

    #[test]
    fn check_name_reports_a_taken_name_while_typing() {
        let (_dir, root) = project("ops-check");
        fs::write(root.join("a.txt"), "").unwrap();
        assert!(matches!(
            check_name(&root, "a.txt", None),
            Err(FsError::Exists(_))
        ));
        assert!(check_name(&root, "b.txt", None).is_ok());
        assert!(check_name(&root, "a.txt", Some("a.txt")).is_ok());
        assert!(matches!(
            check_name(&root, "a?.txt", None),
            Err(FsError::Name(NameError::InvalidChar('?')))
        ));
    }

    #[test]
    fn messages_are_plain_sentences() {
        assert_eq!(
            FsError::Exists("a.txt".into()).to_string(),
            "\"a.txt\" already exists here."
        );
        assert_eq!(
            FsError::Name(NameError::InvalidChar('?')).to_string(),
            "A name can't contain '?'."
        );
        assert_eq!(
            FsError::Name(NameError::InvalidChar('\u{7}')).to_string(),
            "A name can't contain control characters."
        );
    }

    #[test]
    fn windows_verbatim_prefixes_are_not_shown() {
        let shown = |text: &str| display_path(Path::new(text));
        assert_eq!(shown(r"\\?\C:\Users\me\a.txt"), r"C:\Users\me\a.txt");
        assert_eq!(
            shown(r"\\?\UNC\server\share\a.txt"),
            r"\\server\share\a.txt"
        );
        assert_eq!(shown(r"\\?\Volume{1}\a.txt"), r"\\?\Volume{1}\a.txt");
        assert_eq!(shown("/home/me/a.txt"), "/home/me/a.txt");
        assert_eq!(shown(r"C:\Users\me"), r"C:\Users\me");
    }
}
