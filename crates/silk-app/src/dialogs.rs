use std::path::{Path, PathBuf};

use rfd::FileDialog;

fn file_dialog(start: Option<&Path>) -> FileDialog {
    match start {
        Some(directory) => FileDialog::new().set_directory(directory),
        None => FileDialog::new(),
    }
}

pub fn pick_file(start: Option<&Path>) -> Option<PathBuf> {
    file_dialog(start).set_title("Open file").pick_file()
}

pub fn pick_folder(start: Option<&Path>) -> Option<PathBuf> {
    file_dialog(start).set_title("Open folder").pick_folder()
}

pub fn pick_theme_file(start: Option<&Path>) -> Option<PathBuf> {
    file_dialog(start)
        .set_title("Open theme file")
        .add_filter("Silk theme", &["toml"])
        .pick_file()
}

#[cfg(not(test))]
pub fn pick_save_path(suggested_name: &str) -> Option<PathBuf> {
    FileDialog::new()
        .set_title("Save as")
        .set_file_name(suggested_name)
        .save_file()
}

#[cfg(test)]
thread_local! {
    static SAVE_ANSWER: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Tests choose what the next "Save as" dialog returns; `None` is Cancel.
#[cfg(test)]
pub fn answer_save_dialog(path: Option<PathBuf>) {
    SAVE_ANSWER.with_borrow_mut(|answer| *answer = path);
}

#[cfg(test)]
pub fn pick_save_path(_suggested_name: &str) -> Option<PathBuf> {
    SAVE_ANSWER.with_borrow_mut(Option::take)
}

/// Tests must never open a native window.
#[cfg(test)]
pub fn show_error(_message: &str) {}

#[cfg(not(test))]
pub fn show_error(message: &str) {
    use rfd::{MessageButtons, MessageDialog, MessageLevel};

    MessageDialog::new()
        .set_level(MessageLevel::Error)
        .set_title("Silk")
        .set_description(message)
        .set_buttons(MessageButtons::Ok)
        .show();
}
