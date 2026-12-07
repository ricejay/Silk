use std::io;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use crate::fs_ops::display_path;

/// The menu label, in the words each system uses for its file manager.
pub const LABEL: &str = if cfg!(target_os = "macos") {
    "Reveal in Finder"
} else if cfg!(windows) {
    "Reveal in File Explorer"
} else {
    "Show in File Manager"
};

/// Windows and macOS always have a file manager. Elsewhere `xdg-open` has to
/// be installed.
pub fn is_supported() -> bool {
    if cfg!(any(windows, target_os = "macos")) {
        return true;
    }
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| on_path("xdg-open"))
}

fn on_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
}

pub fn reveal(path: &Path) -> io::Result<()> {
    let mut child = command_for(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    // Collect the exit status so the child does not linger as a zombie.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn command_for(path: &Path) -> Command {
    let shown = display_path(path);
    if cfg!(windows) {
        let mut command = Command::new("explorer");
        command.arg("/select,").arg(shown);
        command
    } else if cfg!(target_os = "macos") {
        let mut command = Command::new("open");
        command.arg("-R").arg(shown);
        command
    } else {
        // A plain file manager can only open a folder, so open the one that
        // holds the item.
        let mut command = Command::new("xdg-open");
        command.arg(path.parent().unwrap_or(path));
        command
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn linux_opens_the_folder_that_holds_the_item() {
        use std::ffi::OsStr;

        let command = command_for(Path::new("/home/me/project/src/main.rs"));
        assert_eq!(command.get_program(), "xdg-open");
        let args: Vec<&OsStr> = command.get_args().collect();
        assert_eq!(args, [OsStr::new("/home/me/project/src")]);
    }

    #[test]
    fn a_missing_program_is_not_found_on_the_path() {
        assert!(!on_path("definitely-not-a-real-program-silk"));
    }

    #[test]
    fn the_label_names_the_file_manager() {
        assert!(LABEL.starts_with("Reveal") || LABEL.starts_with("Show"));
    }
}
