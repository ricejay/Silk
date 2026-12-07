use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::editor::Editor;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineEnding {
    #[default]
    Lf,
    CrLf,
}

impl LineEnding {
    /// The ending most line breaks in `text` use; `Lf` on a tie or without breaks.
    pub fn detect(text: &str) -> Self {
        let breaks = text.matches('\n').count();
        let crlf = text.matches("\r\n").count();
        if crlf * 2 > breaks {
            Self::CrLf
        } else {
            Self::Lf
        }
    }

    fn encode(self, text: String) -> String {
        match self {
            Self::Lf => text,
            Self::CrLf => text.replace('\n', "\r\n"),
        }
    }
}

/// An editor bound to an optional file on disk.
pub struct Document {
    editor: Editor,
    path: Option<PathBuf>,
    line_ending: LineEnding,
    saved_revision: u64,
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    pub fn new() -> Self {
        Self::loaded(Editor::new(), None, LineEnding::default())
    }

    pub fn open(path: impl Into<PathBuf>) -> io::Result<Self> {
        let path = path.into();
        let text = fs::read_to_string(&path)?;
        let editor = Editor::from_text(&text);
        Ok(Self::loaded(editor, Some(path), LineEnding::detect(&text)))
    }

    fn loaded(editor: Editor, path: Option<PathBuf>, line_ending: LineEnding) -> Self {
        Self {
            saved_revision: editor.revision(),
            editor,
            path,
            line_ending,
        }
    }

    /// An independent copy: same text, cursor, path, line endings and unsaved
    /// state, but its own history. Edits to one never reach the other.
    pub fn duplicate(&self) -> Self {
        let mut editor = Editor::from_text(&self.editor.text());
        editor.set_cursor(self.editor.cursor());
        let saved_revision = if self.is_dirty() {
            // Any value other than the revision keeps the copy unsaved.
            editor.revision().wrapping_add(1)
        } else {
            editor.revision()
        };
        Self {
            editor,
            path: self.path.clone(),
            line_ending: self.line_ending,
            saved_revision,
        }
    }

    pub fn editor(&self) -> &Editor {
        &self.editor
    }

    pub fn editor_mut(&mut self) -> &mut Editor {
        &mut self.editor
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Points the document at another file after the file was moved on
    /// disk. The text and the saved state stay as they are.
    pub fn set_path(&mut self, path: impl Into<PathBuf>) {
        self.path = Some(path.into());
    }

    pub fn line_ending(&self) -> LineEnding {
        self.line_ending
    }

    pub fn is_dirty(&self) -> bool {
        self.editor.revision() != self.saved_revision
    }

    pub fn save(&mut self) -> io::Result<()> {
        let path = self.path.as_deref().ok_or_else(missing_path)?;
        self.write(path)?;
        self.mark_saved();
        Ok(())
    }

    pub fn save_as(&mut self, path: impl Into<PathBuf>) -> io::Result<()> {
        let path = path.into();
        self.write(&path)?;
        self.path = Some(path);
        self.mark_saved();
        Ok(())
    }

    fn write(&self, path: &Path) -> io::Result<()> {
        fs::write(path, self.line_ending.encode(self.editor.text()))
    }

    fn mark_saved(&mut self) {
        self.saved_revision = self.editor.revision();
    }
}

fn missing_path() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, "the document has no path yet")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("silk-core-{name}-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn file(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }

        fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let path = self.file(name);
            fs::write(&path, bytes).unwrap();
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn open_error(path: PathBuf) -> io::Error {
        Document::open(path).err().expect("opening should fail")
    }

    fn saved_after_typing(dir: &TempDir, original: &[u8]) -> Vec<u8> {
        let path = dir.write("file.txt", original);
        let mut doc = Document::open(&path).unwrap();
        doc.editor_mut().insert_str("x");
        doc.save().unwrap();
        fs::read(&path).unwrap()
    }

    #[test]
    fn a_new_document_is_untitled_and_clean() {
        let doc = Document::new();
        assert_eq!(doc.path(), None);
        assert_eq!(doc.line_ending(), LineEnding::Lf);
        assert!(!doc.is_dirty());
    }

    #[test]
    fn open_loads_the_text_and_remembers_the_path() {
        let dir = TempDir::new("open");
        let path = dir.write("main.rs", b"fn main() {}\n");
        let doc = Document::open(&path).unwrap();
        assert_eq!(doc.editor().text(), "fn main() {}\n");
        assert_eq!(doc.path(), Some(path.as_path()));
        assert!(!doc.is_dirty());
    }

    #[test]
    fn a_duplicate_is_independent_and_keeps_the_unsaved_state() {
        let dir = TempDir::new("duplicate");
        let path = dir.write("a.txt", b"one\r\ntwo\r\n");
        let mut doc = Document::open(&path).unwrap();
        let clean = doc.duplicate();
        assert!(!clean.is_dirty());
        assert_eq!(clean.path(), Some(path.as_path()));
        assert_eq!(clean.line_ending(), LineEnding::CrLf);

        doc.editor_mut().insert_str("x");
        let mut dirty = doc.duplicate();
        assert!(dirty.is_dirty());
        assert_eq!(dirty.editor().text(), doc.editor().text());
        assert_eq!(dirty.editor().cursor(), doc.editor().cursor());

        dirty.editor_mut().insert_str("y");
        assert_ne!(dirty.editor().text(), doc.editor().text());
        dirty.save().unwrap();
        assert!(!dirty.is_dirty());
        assert!(doc.is_dirty());
    }

    #[test]
    fn open_reports_a_missing_file() {
        let dir = TempDir::new("missing");
        let error = open_error(dir.file("nope.rs"));
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn open_rejects_files_that_are_not_utf8() {
        let dir = TempDir::new("binary");
        let error = open_error(dir.write("blob.bin", &[0xff, 0xfe, 0x00]));
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn set_path_keeps_the_text_and_the_unsaved_state() {
        let dir = TempDir::new("set-path");
        let old = dir.write("old.txt", b"hello");
        let mut doc = Document::open(&old).unwrap();
        doc.editor_mut().insert_str("x");
        let new = dir.file("new.txt");
        fs::rename(&old, &new).unwrap();
        doc.set_path(&new);
        assert_eq!(doc.path(), Some(new.as_path()));
        assert!(doc.is_dirty());
        doc.save().unwrap();
        assert_eq!(fs::read_to_string(&new).unwrap(), "xhello");
        assert!(!old.exists());
    }

    #[test]
    fn save_writes_the_edited_text_and_clears_the_dirty_flag() {
        let dir = TempDir::new("save");
        let path = dir.write("a.txt", b"hello");
        let mut doc = Document::open(&path).unwrap();
        doc.editor_mut().move_end(false);
        doc.editor_mut().insert_str(" world");
        assert!(doc.is_dirty());
        doc.save().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "hello world");
        assert!(!doc.is_dirty());
    }

    #[test]
    fn undoing_back_to_the_saved_text_is_clean_again() {
        let mut doc = Document::new();
        doc.editor_mut().insert_str("a");
        assert!(doc.is_dirty());
        doc.editor_mut().undo();
        assert!(!doc.is_dirty());
        doc.editor_mut().redo();
        assert!(doc.is_dirty());
    }

    #[test]
    fn a_different_text_with_the_same_edit_count_stays_dirty() {
        let dir = TempDir::new("same-count");
        let mut doc = Document::new();
        doc.editor_mut().insert_str("a");
        doc.save_as(dir.file("a.txt")).unwrap();
        doc.editor_mut().undo();
        doc.editor_mut().insert_str("b");
        assert!(doc.is_dirty());
    }

    #[test]
    fn saving_without_a_path_is_an_error() {
        let error = Document::new().save().unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn save_as_stores_the_file_and_adopts_its_path() {
        let dir = TempDir::new("save-as");
        let path = dir.file("new.rs");
        let mut doc = Document::new();
        doc.editor_mut().insert_str("fn main() {}");
        doc.save_as(&path).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "fn main() {}");
        assert_eq!(doc.path(), Some(path.as_path()));
        assert!(!doc.is_dirty());
    }

    #[test]
    fn a_failed_save_keeps_the_document_dirty_and_untitled() {
        let dir = TempDir::new("failed-save");
        let mut doc = Document::new();
        doc.editor_mut().insert_str("x");
        assert!(doc.save_as(dir.file("no-such-dir/file.txt")).is_err());
        assert!(doc.is_dirty());
        assert_eq!(doc.path(), None);
    }

    #[test]
    fn crlf_files_stay_crlf_on_save() {
        let dir = TempDir::new("crlf");
        let path = dir.write("win.txt", b"a\r\nb\r\n");
        let doc = Document::open(&path).unwrap();
        assert_eq!(doc.line_ending(), LineEnding::CrLf);
        assert_eq!(doc.editor().text(), "a\nb\n");
        assert_eq!(saved_after_typing(&dir, b"a\r\nb\r\n"), b"xa\r\nb\r\n");
    }

    #[test]
    fn lf_files_stay_lf_on_save() {
        let dir = TempDir::new("lf");
        assert_eq!(saved_after_typing(&dir, b"a\nb\n"), b"xa\nb\n");
    }

    #[test]
    fn unedited_files_round_trip_byte_for_byte() {
        let dir = TempDir::new("round-trip");
        let samples = ["", "a", "a\n", "a\r\nb\r\n", "ünï\n\n"];
        for (index, original) in samples.iter().enumerate() {
            let path = dir.write(&format!("{index}.txt"), original.as_bytes());
            Document::open(&path).unwrap().save().unwrap();
            assert_eq!(fs::read(&path).unwrap(), original.as_bytes());
        }
    }

    #[test]
    fn line_ending_detection_follows_the_majority() {
        assert_eq!(LineEnding::detect("a\r\nb\r\nc\n"), LineEnding::CrLf);
        assert_eq!(LineEnding::detect("a\nb\nc\r\n"), LineEnding::Lf);
        assert_eq!(LineEnding::detect("a\r\nb\nc"), LineEnding::Lf);
        assert_eq!(LineEnding::detect("no breaks"), LineEnding::Lf);
        assert_eq!(LineEnding::detect(""), LineEnding::Lf);
    }
}
