use std::path::{Path, PathBuf};

use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{Context, Id, Key, Response, RichText, TextEdit, Ui};
use silk_theme::Theme;

use crate::fs_ops;
use crate::modal;
use crate::theming::{color32, danger_button, primary_button, ring};

const FIELD_GAP: f32 = 12.0;
const NOTE_GAP: f32 = 8.0;
const MAX_LISTED: usize = 3;
/// Keeps the line for a problem in place, so the dialog does not jump when a
/// problem appears or goes away.
const NO_MESSAGE: &str = "\u{a0}";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameKind {
    NewFile,
    NewFolder,
    Rename,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Cancel,
    Name(String),
    Delete,
}

/// A question about the file tree that needs the user's answer first.
#[derive(Debug)]
pub enum Dialog {
    Name(NameDialog),
    Delete(DeleteDialog),
}

impl Dialog {
    pub fn show(&mut self, ctx: &Context, theme: &Theme) -> Option<Answer> {
        match self {
            Self::Name(dialog) => dialog.show(ctx, theme),
            Self::Delete(dialog) => dialog.show(ctx, theme),
        }
    }

    /// The file or folder the dialog is about: the folder a new entry goes
    /// into, or the entry that is renamed or deleted.
    pub fn path(&self) -> &Path {
        match self {
            Self::Name(dialog) => &dialog.path,
            Self::Delete(dialog) => &dialog.path,
        }
    }

    /// Keeps the dialog open and tells the user why the action failed.
    pub fn fail(&mut self, message: String) {
        match self {
            Self::Name(dialog) => dialog.error = Some(message),
            Self::Delete(dialog) => dialog.error = Some(message),
        }
    }
}

/// Asks for the name of a new file or folder, or a new name for an entry.
#[derive(Debug)]
pub struct NameDialog {
    kind: NameKind,
    path: PathBuf,
    /// The name being replaced, when renaming.
    current: Option<String>,
    text: String,
    /// How much of the starting text is selected, in characters.
    selected: usize,
    error: Option<String>,
    fresh: bool,
}

impl NameDialog {
    pub fn new_entry(kind: NameKind, folder: PathBuf) -> Self {
        Self {
            kind,
            path: folder,
            current: None,
            text: String::new(),
            selected: 0,
            error: None,
            fresh: true,
        }
    }

    /// Starts with the current name, its base name selected so typing
    /// replaces it and keeps the extension.
    pub fn rename(path: PathBuf) -> Self {
        let name = name_of(&path);
        let selected = base_name_length(&name, path.is_dir());
        Self {
            kind: NameKind::Rename,
            path,
            current: Some(name.clone()),
            text: name,
            selected,
            error: None,
            fresh: true,
        }
    }

    pub fn kind(&self) -> NameKind {
        self.kind
    }

    fn folder(&self) -> &Path {
        match self.kind {
            NameKind::Rename => self.path.parent().unwrap_or(&self.path),
            _ => &self.path,
        }
    }

    fn show(&mut self, ctx: &Context, theme: &Theme) -> Option<Answer> {
        let id = Id::NULL.with(("file-dialog", "name"));
        let response = modal::show(ctx, id, |ui| self.content(ui, theme));
        let dismissed = response.should_close();
        response.inner.or(dismissed.then_some(Answer::Cancel))
    }

    fn content(&mut self, ui: &mut Ui, theme: &Theme) -> Option<Answer> {
        modal::title(ui, self.title());
        if let Some(place) = self.place() {
            ui.label(RichText::new(place).color(color32(theme.ui.text_secondary)));
        }
        ui.add_space(FIELD_GAP);
        let field = self.field(ui);
        if field.changed() {
            self.error = None;
        }
        let problem = self.problem();
        let message = problem.clone().or_else(|| self.error.clone());
        message_line(ui, theme, message.as_deref());
        ui.add_space(modal::SECTION_GAP);
        let ready = !self.text.is_empty() && problem.is_none();
        let entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        let clicked = self.buttons(ui, theme, ready, &field);
        match clicked {
            Some(answer) => Some(answer),
            None if entered && ready => Some(Answer::Name(self.text.clone())),
            None => None,
        }
    }

    fn field(&mut self, ui: &mut Ui) -> Response {
        let id = field_id();
        if self.fresh {
            select_start(ui.ctx(), id, self.selected);
            ui.memory_mut(|memory| memory.request_focus(id));
            self.fresh = false;
        }
        let hint = self.hint();
        ui.add(
            TextEdit::singleline(&mut self.text)
                .id(id)
                .hint_text(hint)
                .desired_width(f32::INFINITY),
        )
    }

    /// Keeps keyboard focus inside the dialog, on the name unless the user
    /// moved it to a button.
    fn buttons(&self, ui: &mut Ui, theme: &Theme, ready: bool, field: &Response) -> Option<Answer> {
        ui.columns_const(|[cancel, confirm]| {
            let cancel = modal::stretched(cancel, |ui| {
                let button = ui.button("Cancel");
                ring(theme, button)
            });
            let confirm = modal::stretched(confirm, |ui| {
                ui.add_enabled_ui(ready, |ui| primary_button(ui, theme, self.verb()))
                    .inner
            });
            let focused = [&cancel, &confirm, field]
                .iter()
                .any(|widget| widget.has_focus());
            if !focused {
                field.request_focus();
            }
            if cancel.clicked() {
                Some(Answer::Cancel)
            } else if confirm.clicked() {
                Some(Answer::Name(self.text.clone()))
            } else {
                None
            }
        })
    }

    /// What is wrong with the name as typed. Nothing is said about an empty
    /// field; the button just stays off.
    fn problem(&self) -> Option<String> {
        if self.text.is_empty() {
            return None;
        }
        fs_ops::check_name(self.folder(), &self.text, self.current.as_deref())
            .err()
            .map(|error| error.to_string())
    }

    fn title(&self) -> &'static str {
        match self.kind {
            NameKind::NewFile => "New File",
            NameKind::NewFolder => "New Folder",
            NameKind::Rename => "Rename",
        }
    }

    fn verb(&self) -> &'static str {
        match self.kind {
            NameKind::Rename => "Rename",
            _ => "Create",
        }
    }

    fn hint(&self) -> &'static str {
        match self.kind {
            NameKind::NewFile => "File name",
            NameKind::NewFolder => "Folder name",
            NameKind::Rename => "Name",
        }
    }

    /// Where a new entry will be created.
    fn place(&self) -> Option<String> {
        (self.kind != NameKind::Rename).then(|| format!("In \"{}\"", name_of(&self.path)))
    }
}

/// Asks before a file or folder, with everything in it, is deleted for good.
#[derive(Debug)]
pub struct DeleteDialog {
    path: PathBuf,
    is_folder: bool,
    /// Tabs with unsaved changes inside what is deleted. They stay open.
    unsaved: Vec<String>,
    error: Option<String>,
}

impl DeleteDialog {
    pub fn new(path: PathBuf, unsaved: Vec<String>) -> Self {
        let is_folder = path.is_dir();
        Self {
            path,
            is_folder,
            unsaved,
            error: None,
        }
    }

    fn show(&mut self, ctx: &Context, theme: &Theme) -> Option<Answer> {
        let id = Id::NULL.with(("file-dialog", "delete"));
        let response = modal::show(ctx, id, |ui| self.content(ui, theme));
        let dismissed = response.should_close();
        response.inner.or(dismissed.then_some(Answer::Cancel))
    }

    fn content(&self, ui: &mut Ui, theme: &Theme) -> Option<Answer> {
        let kind = if self.is_folder { "folder" } else { "file" };
        modal::title(ui, &format!("Delete {kind}?"));
        ui.label(self.warning());
        if let Some(note) = unsaved_note(&self.unsaved) {
            ui.add_space(NOTE_GAP);
            ui.label(RichText::new(note).color(color32(theme.ui.text_secondary)));
        }
        ui.add_space(NOTE_GAP);
        message_line(ui, theme, self.error.as_deref());
        ui.add_space(modal::SECTION_GAP);
        buttons_for_delete(ui, theme)
    }

    fn warning(&self) -> String {
        let name = name_of(&self.path);
        let what = if self.is_folder {
            "and everything in it will be permanently deleted"
        } else {
            "will be permanently deleted"
        };
        format!("\"{name}\" {what}. This can't be undone.")
    }
}

/// Focus starts on Cancel, so a stray Enter never deletes anything.
fn buttons_for_delete(ui: &mut Ui, theme: &Theme) -> Option<Answer> {
    ui.columns_const(|[cancel, delete]| {
        let cancel = modal::stretched(cancel, |ui| {
            let button = ui.button("Cancel");
            ring(theme, button)
        });
        let delete = modal::stretched(delete, |ui| danger_button(ui, theme, "Delete"));
        if !(cancel.has_focus() || delete.has_focus()) {
            cancel.request_focus();
        }
        if delete.clicked() {
            Some(Answer::Delete)
        } else if cancel.clicked() {
            Some(Answer::Cancel)
        } else {
            None
        }
    })
}

fn message_line(ui: &mut Ui, theme: &Theme, message: Option<&str>) {
    let text = RichText::new(message.unwrap_or(NO_MESSAGE)).color(color32(theme.status.error));
    ui.label(text);
}

fn field_id() -> Id {
    Id::NULL.with(("file-dialog", "name-field"))
}

fn select_start(ctx: &Context, id: Id, length: usize) {
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    let range = CCursorRange::two(CCursor::default(), CCursor::new(length));
    state.cursor.set_char_range(Some(range));
    state.store(ctx, id);
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

/// The part of a file name before its extension. A folder, or a name that is
/// only an extension like ".gitignore", counts whole.
fn base_name_length(name: &str, is_folder: bool) -> usize {
    let whole = name.chars().count();
    if is_folder {
        return whole;
    }
    match name.rfind('.') {
        Some(dot) if dot > 0 => name[..dot].chars().count(),
        _ => whole,
    }
}

fn unsaved_note(titles: &[String]) -> Option<String> {
    let (first, rest) = titles.split_first()?;
    let listed = titles.len().min(MAX_LISTED);
    let hidden = titles.len() - listed;
    let names = match (rest.is_empty(), hidden) {
        (true, _) => first.clone(),
        (false, 0) => format!(
            "{} and {}",
            titles[..listed - 1].join(", "),
            titles[listed - 1]
        ),
        (false, _) => format!("{} and {hidden} more", titles[..listed].join(", ")),
    };
    let (verb, tabs) = if titles.len() == 1 {
        ("has", "Its tab stays")
    } else {
        ("have", "Their tabs stay")
    };
    Some(format!(
        "{names} {verb} unsaved changes. {tabs} open, so nothing is lost."
    ))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use eframe::egui::{Event, Modifiers};

    use super::*;
    use crate::test_support::{TempDir, raw_input};

    fn press(key: Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    fn frame(ctx: &Context, dialog: &mut Dialog, events: Vec<Event>) -> Option<Answer> {
        let theme = Theme::default();
        let mut answer = None;
        ctx.run_ui(raw_input(events), |ui| {
            answer = dialog.show(ui.ctx(), &theme);
        })
        .drop_without_applying_deltas();
        answer
    }

    fn settled(dialog: &mut Dialog) -> Context {
        let ctx = Context::default();
        for _ in 0..3 {
            assert_eq!(frame(&ctx, dialog, vec![]), None);
        }
        ctx
    }

    fn typed(ctx: &Context, dialog: &mut Dialog, text: &str) {
        frame(ctx, dialog, vec![Event::Text(text.to_owned())]);
        frame(ctx, dialog, vec![]);
    }

    fn new_file(dir: &TempDir) -> Dialog {
        Dialog::Name(NameDialog::new_entry(
            NameKind::NewFile,
            dir.path().to_path_buf(),
        ))
    }

    fn name_text(dialog: &Dialog) -> &str {
        match dialog {
            Dialog::Name(dialog) => &dialog.text,
            Dialog::Delete(_) => panic!("not a name dialog"),
        }
    }

    #[test]
    fn a_new_name_starts_empty_and_enter_does_nothing_yet() {
        let dir = TempDir::new("dialog-empty");
        let mut dialog = new_file(&dir);
        let ctx = settled(&mut dialog);
        assert_eq!(name_text(&dialog), "");
        assert_eq!(frame(&ctx, &mut dialog, vec![press(Key::Enter)]), None);
    }

    #[test]
    fn typing_a_name_and_pressing_enter_submits_it() {
        let dir = TempDir::new("dialog-submit");
        let mut dialog = new_file(&dir);
        let ctx = settled(&mut dialog);
        typed(&ctx, &mut dialog, "main.rs");
        assert_eq!(name_text(&dialog), "main.rs");
        let answer = frame(&ctx, &mut dialog, vec![press(Key::Enter)]);
        assert_eq!(answer, Some(Answer::Name("main.rs".into())));
    }

    #[test]
    fn a_taken_or_invalid_name_cannot_be_submitted() {
        let dir = TempDir::new("dialog-blocked");
        dir.write("a.txt", "");
        let mut dialog = new_file(&dir);
        let ctx = settled(&mut dialog);
        typed(&ctx, &mut dialog, "a.txt");
        assert_eq!(frame(&ctx, &mut dialog, vec![press(Key::Enter)]), None);
        let Dialog::Name(name) = &dialog else {
            panic!()
        };
        assert_eq!(
            name.problem().as_deref(),
            Some("\"a.txt\" already exists here.")
        );

        // The field keeps focus, so the name can be corrected right away.
        typed(&ctx, &mut dialog, "?");
        let Dialog::Name(name) = &dialog else {
            panic!()
        };
        assert_eq!(name.problem().as_deref(), Some("A name can't contain '?'."));
        assert_eq!(frame(&ctx, &mut dialog, vec![press(Key::Enter)]), None);
    }

    #[test]
    fn escape_cancels() {
        let dir = TempDir::new("dialog-escape");
        let mut dialog = new_file(&dir);
        let ctx = settled(&mut dialog);
        typed(&ctx, &mut dialog, "half");
        let answer = frame(&ctx, &mut dialog, vec![press(Key::Escape)]);
        assert_eq!(answer, Some(Answer::Cancel));
    }

    #[test]
    fn renaming_starts_with_the_current_name_and_selects_the_base_name() {
        let dir = TempDir::new("dialog-rename");
        let path = dir.write("main.rs", "");
        let mut dialog = Dialog::Name(NameDialog::rename(path));
        let ctx = settled(&mut dialog);
        assert_eq!(name_text(&dialog), "main.rs");
        let state = TextEditState::load(&ctx, field_id()).unwrap();
        let range = state.cursor.char_range().unwrap().as_sorted_char_range();
        assert_eq!((range.start.0, range.end.0), (0, 4));
    }

    #[test]
    fn typing_over_the_selection_keeps_the_extension() {
        let dir = TempDir::new("dialog-rename-type");
        let path = dir.write("main.rs", "");
        let mut dialog = Dialog::Name(NameDialog::rename(path));
        let ctx = settled(&mut dialog);
        typed(&ctx, &mut dialog, "lib");
        assert_eq!(name_text(&dialog), "lib.rs");
        let answer = frame(&ctx, &mut dialog, vec![press(Key::Enter)]);
        assert_eq!(answer, Some(Answer::Name("lib.rs".into())));
    }

    #[test]
    fn folders_and_dotfiles_select_their_whole_name() {
        assert_eq!(base_name_length("main.rs", false), 4);
        assert_eq!(base_name_length("archive.tar.gz", false), 11);
        assert_eq!(base_name_length(".gitignore", false), 10);
        assert_eq!(base_name_length("Makefile", false), 8);
        assert_eq!(base_name_length("v1.2", true), 4);
        assert_eq!(base_name_length("名前.md", false), 2);
    }

    #[test]
    fn keeping_the_same_name_is_not_a_conflict() {
        let dir = TempDir::new("dialog-same");
        let path = dir.write("a.txt", "");
        let mut dialog = Dialog::Name(NameDialog::rename(path));
        let ctx = settled(&mut dialog);
        let answer = frame(&ctx, &mut dialog, vec![press(Key::Enter)]);
        assert_eq!(answer, Some(Answer::Name("a.txt".into())));
    }

    #[test]
    fn a_failure_is_shown_until_the_name_is_edited() {
        let dir = TempDir::new("dialog-fail");
        let mut dialog = new_file(&dir);
        let ctx = settled(&mut dialog);
        typed(&ctx, &mut dialog, "a.txt");
        dialog.fail("Permission denied".into());
        let Dialog::Name(name) = &dialog else {
            panic!()
        };
        assert_eq!(name.error.as_deref(), Some("Permission denied"));
        typed(&ctx, &mut dialog, "b");
        let Dialog::Name(name) = &dialog else {
            panic!()
        };
        assert_eq!(name.error, None);
    }

    #[test]
    fn the_dialog_knows_where_it_acts() {
        let dir = TempDir::new("dialog-where");
        let file = dir.write("src/a.txt", "");
        let folder = dir.path().join("src");
        let adding = Dialog::Name(NameDialog::new_entry(NameKind::NewFolder, folder.clone()));
        assert_eq!(adding.path(), folder);
        let renaming = NameDialog::rename(file.clone());
        assert_eq!(renaming.folder(), folder);
        assert_eq!(Dialog::Name(renaming).path(), file);
        assert_eq!(
            NameDialog::new_entry(NameKind::NewFile, folder)
                .place()
                .as_deref(),
            Some("In \"src\"")
        );
    }

    fn delete_dialog(dir: &TempDir, unsaved: Vec<String>) -> Dialog {
        let path = dir.write("notes.txt", "");
        Dialog::Delete(DeleteDialog::new(path, unsaved))
    }

    #[test]
    fn enter_on_a_delete_dialog_cancels_because_cancel_has_focus() {
        let dir = TempDir::new("dialog-delete-enter");
        let mut dialog = delete_dialog(&dir, vec![]);
        let ctx = settled(&mut dialog);
        let answer = frame(&ctx, &mut dialog, vec![press(Key::Enter)]);
        assert_eq!(answer, Some(Answer::Cancel));
        assert!(dir.path().join("notes.txt").exists());
    }

    #[test]
    fn tab_then_enter_confirms_the_delete() {
        let dir = TempDir::new("dialog-delete-tab");
        let mut dialog = delete_dialog(&dir, vec![]);
        let ctx = settled(&mut dialog);
        frame(&ctx, &mut dialog, vec![press(Key::Tab)]);
        frame(&ctx, &mut dialog, vec![]);
        let answer = frame(&ctx, &mut dialog, vec![press(Key::Enter)]);
        assert_eq!(answer, Some(Answer::Delete));
    }

    #[test]
    fn escape_cancels_a_delete() {
        let dir = TempDir::new("dialog-delete-escape");
        let mut dialog = delete_dialog(&dir, vec![]);
        let ctx = settled(&mut dialog);
        let answer = frame(&ctx, &mut dialog, vec![press(Key::Escape)]);
        assert_eq!(answer, Some(Answer::Cancel));
    }

    #[test]
    fn the_warning_names_the_item_and_says_it_is_permanent() {
        let dir = TempDir::new("dialog-warning");
        let file = dir.write("notes.txt", "");
        let folder = dir.path().join("src");
        fs::create_dir(&folder).unwrap();
        assert_eq!(
            DeleteDialog::new(file, vec![]).warning(),
            "\"notes.txt\" will be permanently deleted. This can't be undone."
        );
        assert_eq!(
            DeleteDialog::new(folder, vec![]).warning(),
            "\"src\" and everything in it will be permanently deleted. This can't be undone."
        );
    }

    #[test]
    fn unsaved_tabs_are_named_and_reassured() {
        let titles = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
        assert_eq!(unsaved_note(&[]), None);
        assert_eq!(
            unsaved_note(&titles(&["a.rs"])).as_deref(),
            Some("a.rs has unsaved changes. Its tab stays open, so nothing is lost.")
        );
        assert_eq!(
            unsaved_note(&titles(&["a.rs", "b.rs"])).as_deref(),
            Some("a.rs and b.rs have unsaved changes. Their tabs stay open, so nothing is lost.")
        );
        assert_eq!(
            unsaved_note(&titles(&["a", "b", "c"])).as_deref(),
            Some("a, b and c have unsaved changes. Their tabs stay open, so nothing is lost.")
        );
        assert_eq!(
            unsaved_note(&titles(&["a", "b", "c", "d", "e"])).as_deref(),
            Some(
                "a, b, c and 2 more have unsaved changes. Their tabs stay open, so nothing is lost."
            )
        );
    }

    #[test]
    fn a_problem_is_readable_on_the_dialog_background_in_every_theme() {
        for theme in Theme::builtins() {
            let ratio = theme.status.error.contrast_ratio(theme.ui.elevated);
            assert!(ratio >= 4.5, "{}: {ratio:.2}", theme.name);
        }
    }
}
