use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use eframe::egui::{
    Align2, CentralPanel, Context, FontId, Frame, Ui, UiBuilder, ViewportCommand, vec2,
};
use silk_syntax::Language;
use silk_theme::Theme;

use crate::activity_bar::{self, SidePanel};
use crate::bottom_panel::BottomPanel;
use crate::commands::{self, Command};
use crate::dialogs;
use crate::editor_view::{CaretBlink, EditorView, Focus};
use crate::explorer::{self, Done};
use crate::file_dialog::{Answer, DeleteDialog, Dialog, NameDialog, NameKind};
use crate::find_bar::FindBar;
use crate::fs_ops::display_path;
use crate::menu::ThemeAction;
use crate::palette::Palette;
use crate::settings::{Settings, ThemeChoice};
use crate::sidebar::{Sidebar, SidebarAction};
use crate::split;
use crate::status_bar;
use crate::tab_bar::{self, Strip, TabAction};
use crate::theming::color32;
use crate::title_bar::{self, MenuAction, TitleAction};
use crate::unsaved::{self, Choice, Prompt};
use crate::window_frame;
use crate::workspace::{Tab, Workspace};
use crate::{fonts, reveal, theming};

const APP_NAME: &str = "Silk";
const EMPTY_HINT: &str = "Start typing, or open a file";
const DIRTY_MARK: &str = "●";

/// The two editor groups, as seen from the one that has the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Focused,
    Other,
}

pub struct SilkApp {
    /// The group that has the keyboard. Everything that acts on "the current
    /// tab" acts on this one.
    workspace: Workspace,
    /// The second group while the editor is split. Its tabs are separate
    /// copies: a file open in both groups is two documents.
    other: Option<Workspace>,
    /// Whether `other` is drawn left of `workspace`.
    other_on_left: bool,
    split_ratio: f32,
    /// Splits made so far; gives each new group its own tab numbers.
    splits: u64,
    /// The width the editor area had in the last frame.
    editor_width: f32,
    /// The focused group's editor takes keyboard focus in the next frame.
    refocus: bool,
    sidebar: Sidebar,
    side_panel: SidePanel,
    bottom: BottomPanel,
    palette: Palette,
    caret_blink: CaretBlink,
    find: FindBar,
    theme: Theme,
    settings: Settings,
    settings_path: Option<PathBuf>,
    window_title: String,
    prompt: Option<Prompt>,
    file_dialog: Option<Dialog>,
    quit_approved: bool,
}

impl SilkApp {
    /// Folders among `paths` fill the sidebar, files open as tabs.
    /// An app that neither reads nor writes settings.
    #[cfg(test)]
    pub fn new(ctx: &Context, paths: Vec<PathBuf>) -> Self {
        Self::with_settings(ctx, paths, None)
    }

    /// An app that starts from the settings saved at `settings_path` and
    /// saves changes there. With no path, settings are not kept.
    pub fn with_settings(
        ctx: &Context,
        paths: Vec<PathBuf>,
        settings_path: Option<PathBuf>,
    ) -> Self {
        let settings = settings_path
            .as_deref()
            .map(Settings::load)
            .unwrap_or_default();
        let theme = resolve_theme(&settings.theme);
        fonts::install(ctx);
        // Ctrl+plus, Ctrl+minus and Ctrl+0 resize the editor text, not the whole window.
        ctx.options_mut(|options| options.zoom_with_keyboard = false);
        theming::apply(ctx, &theme);
        let mut app = Self {
            workspace: Workspace::new(),
            other: None,
            other_on_left: false,
            split_ratio: split::DEFAULT_RATIO,
            splits: 0,
            editor_width: 0.0,
            refocus: false,
            sidebar: Sidebar::new(),
            side_panel: SidePanel::Explorer,
            bottom: BottomPanel::new(),
            palette: Palette::new(),
            caret_blink: CaretBlink::default(),
            find: FindBar::default(),
            theme,
            settings,
            settings_path,
            window_title: String::new(),
            prompt: None,
            file_dialog: None,
            quit_approved: false,
        };
        for path in paths {
            app.open_path(path);
        }
        app
    }

    fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if self.prompt.is_none() && self.file_dialog.is_none() {
            for command in commands::consume(&ctx) {
                // Behind the open palette only its own shortcut works.
                if !self.palette.is_open() || command == Command::ShowCommands {
                    self.run(command);
                }
            }
        }
        self.guard_close(&ctx);
        self.sync_window_title(&ctx);

        let title_action = title_bar::show(ui, &self.theme, &self.window_title);
        let theme_action = status_bar::show(
            ui,
            self.workspace.active().document().editor(),
            &self.theme,
            self.workspace
                .active()
                .document()
                .path()
                .and_then(Language::from_path)
                .map_or("Plain text", Language::name),
        );
        let panel_action =
            activity_bar::show(ui, &self.theme, self.side_panel, self.sidebar.is_visible());
        let sidebar_action = self.sidebar.show(ui, &self.theme, self.side_panel);
        self.editor_width = ui.available_width();
        let shown = self.shown_sides();
        let tab_action = {
            let strips: Vec<Strip> = shown
                .iter()
                .map(|&side| Strip {
                    workspace: self.group(side),
                    focused: side == Side::Focused,
                })
                .collect();
            tab_bar::show(ui, &strips, self.split_ratio, &self.theme)
        };
        self.bottom.show(ui, &self.theme);
        self.show_editor(ui, &shown);
        let chosen = self.palette.show(&ctx, &self.theme);

        if let Some(command) = chosen {
            self.run(command);
        }
        if let Some(action) = title_action {
            self.run_title(&ctx, action);
        }
        if let Some(action) = theme_action {
            self.run_theme(&ctx, action);
        }
        if let Some(panel) = panel_action {
            self.choose_side_panel(panel);
        }
        if let Some(action) = sidebar_action {
            self.run_sidebar(&ctx, action);
        }
        if let Some((slot, action)) = tab_action {
            if shown[slot] == Side::Other {
                self.focus_other();
            }
            self.run_tab(action);
        }
        self.show_prompt(&ctx);
        self.show_file_dialog(&ctx);
        window_frame::show(&ctx, &self.theme);
    }

    /// The groups that fit in the editor area, left to right. A split that
    /// is too narrow stays open but only the focused group is drawn.
    fn shown_sides(&self) -> Vec<Side> {
        match &self.other {
            Some(_) if split::fits(self.editor_width) && self.other_on_left => {
                vec![Side::Other, Side::Focused]
            }
            Some(_) if split::fits(self.editor_width) => vec![Side::Focused, Side::Other],
            _ => vec![Side::Focused],
        }
    }

    fn group(&self, side: Side) -> &Workspace {
        match (side, &self.other) {
            (Side::Other, Some(other)) => other,
            _ => &self.workspace,
        }
    }

    fn show_editor(&mut self, ui: &mut Ui, shown: &[Side]) {
        let frame = Frame::NONE.fill(color32(self.theme.ui.background));
        CentralPanel::default().frame(frame).show(ui, |ui| {
            let area = ui.max_rect();
            let rects = match shown {
                [_, _] => {
                    let (left, right) = split::group_rects(area, self.split_ratio);
                    vec![left, right]
                }
                _ => vec![area],
            };
            for (slot, (&side, &rect)) in shown.iter().zip(&rects).enumerate() {
                let builder = UiBuilder::new().max_rect(rect).id_salt(slot);
                ui.scope_builder(builder, |ui| {
                    ui.set_clip_rect(rect.intersect(ui.clip_rect()));
                    self.show_group(ui, side);
                });
            }
            if shown.len() == 2 {
                if let Some(ratio) = split::divider(ui, &self.theme, area, self.split_ratio) {
                    self.split_ratio = ratio;
                }
                self.focus_group_under_press(ui, shown, &rects);
            }
        });
    }

    /// A press inside the group that does not have the keyboard gives it the
    /// keyboard. Dialogs and the palette sit on top, so their presses are not
    /// meant for the editor.
    fn focus_group_under_press(&mut self, ui: &Ui, shown: &[Side], rects: &[eframe::egui::Rect]) {
        if self.prompt.is_some() || self.file_dialog.is_some() || self.palette.is_open() {
            return;
        }
        let pressed = ui.input(|input| {
            input
                .pointer
                .any_pressed()
                .then(|| input.pointer.interact_pos())
                .flatten()
        });
        let Some(pos) = pressed else {
            return;
        };
        // The divider's grab area reaches into both groups.
        let margin = vec2(split::HIT_WIDTH / 2.0, 0.0);
        let on_other = shown
            .iter()
            .zip(rects)
            .any(|(&side, rect)| side == Side::Other && rect.shrink2(margin).contains(pos));
        if on_other {
            self.focus_other();
        }
    }

    fn show_group(&mut self, ui: &mut Ui, side: Side) {
        let focused = side == Side::Focused;
        let focus = if !focused {
            Focus::Click
        } else if std::mem::take(&mut self.refocus) {
            Focus::Take
        } else {
            Focus::Auto
        };
        let workspace = match (side, self.other.as_mut()) {
            (Side::Other, Some(other)) => other,
            _ => &mut self.workspace,
        };
        let tab = workspace.active_mut();
        let id = tab.id();
        let (editor, syntax) = tab.editing();
        let reveal = focused && self.find.show(ui, &self.theme, editor, id);
        let editor_area = ui.available_rect_before_wrap();
        let empty = editor.buffer().line_count() == 1 && editor.buffer().line_len(0) == 0;
        let (found, current) = if focused {
            (self.find.matches(), self.find.current())
        } else {
            (&[][..], None)
        };
        EditorView::new(&mut *editor, &self.theme, &mut self.caret_blink)
            .syntax(syntax)
            .id_salt(id)
            .matches(found, current)
            .reveal_caret(reveal)
            .font_size(self.settings.editor_font_size)
            .focus(focus)
            .show(ui);
        if focused {
            self.find.sync(ui.ctx(), editor, id);
        }
        if empty {
            ui.painter().text(
                editor_area.center(),
                Align2::CENTER_CENTER,
                EMPTY_HINT,
                FontId::proportional(14.0),
                color32(self.theme.ui.text_muted),
            );
        }
    }

    /// Splits the editor: the current tab is copied into a new group on the
    /// right, which takes the keyboard. With a split already open, moves the
    /// keyboard to the other group.
    fn split_editor(&mut self) {
        if self.other.is_some() {
            if split::fits(self.editor_width) {
                self.focus_other();
            }
            return;
        }
        if !split::fits(self.editor_width) {
            return;
        }
        self.splits += 1;
        let copy = self.workspace.active().document().duplicate();
        let created = Workspace::with_document(self.splits << 32, copy);
        self.other = Some(std::mem::replace(&mut self.workspace, created));
        self.other_on_left = true;
        self.refocus = true;
    }

    fn focus_other(&mut self) {
        if let Some(other) = &mut self.other {
            std::mem::swap(&mut self.workspace, other);
            self.other_on_left = !self.other_on_left;
            self.refocus = true;
        }
    }

    /// Closes a tab of the focused group. A group that loses its last tab
    /// closes, and the other one is all that is left.
    fn drop_tab(&mut self, index: usize) {
        if self.workspace.tabs().len() == 1
            && let Some(other) = self.other.take()
        {
            self.workspace = other;
            self.refocus = true;
        } else {
            self.workspace.close(index);
        }
    }

    fn find_tab(&self, id: u64) -> Option<&Tab> {
        fn in_group(workspace: &Workspace, id: u64) -> Option<&Tab> {
            workspace.tab(workspace.index_of(id)?)
        }
        in_group(&self.workspace, id)
            .or_else(|| self.other.as_ref().and_then(|other| in_group(other, id)))
    }

    /// The index of tab `id` in the focused group, after moving the keyboard
    /// to whichever group holds it.
    fn focus_tab(&mut self, id: u64) -> Option<usize> {
        if self.workspace.index_of(id).is_none()
            && self
                .other
                .as_ref()
                .is_some_and(|other| other.index_of(id).is_some())
        {
            self.focus_other();
        }
        self.workspace.index_of(id)
    }

    fn any_dirty(&self) -> bool {
        self.workspace.any_dirty() || self.other.as_ref().is_some_and(Workspace::any_dirty)
    }

    fn dirty_ids(&self) -> Vec<u64> {
        let mut ids = self.workspace.dirty_ids();
        ids.extend(self.other.iter().flat_map(Workspace::dirty_ids));
        ids
    }

    fn unsaved_titles_under(&self, path: &Path) -> Vec<String> {
        let mut titles = self.workspace.unsaved_titles_under(path);
        if let Some(other) = &self.other {
            titles.extend(other.unsaved_titles_under(path));
        }
        titles
    }

    fn run(&mut self, command: Command) {
        match command {
            Command::NewFile => self.workspace.new_tab(),
            Command::OpenFile => self.pick_and_open_file(),
            Command::OpenFolder => self.pick_and_open_folder(),
            Command::Save => {
                self.save_tab(self.workspace.active_index());
            }
            Command::SaveAs => {
                self.save_tab_as(self.workspace.active_index());
            }
            Command::CloseTab => self.close_tab(self.workspace.active_index()),
            Command::NextTab => self.workspace.next(),
            Command::PreviousTab => self.workspace.previous(),
            Command::ToggleSidebar => self.sidebar.toggle(),
            Command::ToggleBottomPanel => self.bottom.toggle(),
            Command::SplitEditor => self.split_editor(),
            Command::ShowCommands => self.palette.toggle(),
            Command::Find => {
                let selected = self.workspace.active().document().editor().selected_text();
                self.find.open(selected);
            }
            Command::Replace => {
                let selected = self.workspace.active().document().editor().selected_text();
                self.find.open_replace(selected);
            }
            Command::IncreaseFontSize => self.change_font_size(fonts::EDITOR_SIZE_STEP),
            Command::DecreaseFontSize => self.change_font_size(-fonts::EDITOR_SIZE_STEP),
            Command::ResetFontSize => self.set_font_size(fonts::EDITOR_SIZE_DEFAULT),
        }
    }

    /// A click on the active item shows or hides the panel; a click on
    /// another one switches to it and shows the panel.
    fn choose_side_panel(&mut self, panel: SidePanel) {
        if panel == self.side_panel {
            self.sidebar.toggle();
            return;
        }
        self.side_panel = panel;
        if !self.sidebar.is_visible() {
            self.sidebar.toggle();
        }
    }

    fn change_font_size(&mut self, delta: f32) {
        self.set_font_size(self.settings.editor_font_size + delta);
    }

    fn set_font_size(&mut self, size: f32) {
        let size = fonts::clamp_editor_size(size);
        if size != self.settings.editor_font_size {
            self.settings.editor_font_size = size;
            self.save_settings();
        }
    }

    fn run_sidebar(&mut self, ctx: &Context, action: SidebarAction) {
        match action {
            SidebarAction::Open(path) => self.open_path(path),
            SidebarAction::OpenFolder => self.pick_and_open_folder(),
            SidebarAction::NewFile(folder) => {
                self.ask(Dialog::Name(NameDialog::new_entry(
                    NameKind::NewFile,
                    folder,
                )));
            }
            SidebarAction::NewFolder(folder) => {
                self.ask(Dialog::Name(NameDialog::new_entry(
                    NameKind::NewFolder,
                    folder,
                )));
            }
            SidebarAction::Rename(path) => self.ask(Dialog::Name(NameDialog::rename(path))),
            SidebarAction::Delete(path) => {
                let unsaved = self.unsaved_titles_under(&path);
                self.ask(Dialog::Delete(DeleteDialog::new(path, unsaved)));
            }
            SidebarAction::CopyPath(path) => ctx.copy_text(display_path(&path)),
            SidebarAction::Reveal(path) => {
                let context = format!("Could not show {}", display_path(&path));
                report(reveal::reveal(&path), &context);
            }
        }
    }

    fn run_tab(&mut self, action: TabAction) {
        match action {
            TabAction::Activate(index) => self.workspace.activate(index),
            TabAction::Close(index) => self.close_tab(index),
        }
    }

    fn run_title(&mut self, ctx: &Context, action: TitleAction) {
        match action {
            TitleAction::Menu(action) => self.run_menu(ctx, action),
            TitleAction::Theme(action) => self.run_theme(ctx, action),
        }
    }

    fn run_menu(&mut self, ctx: &Context, action: MenuAction) {
        match action {
            MenuAction::Command(command) => self.run(command),
            MenuAction::SelectAll => self.workspace.active_mut().editing().0.select_all(),
            MenuAction::ClearSelection => {
                let editor = self.workspace.active_mut().editing().0;
                editor.set_cursor(editor.cursor());
            }
            MenuAction::Quit => ctx.send_viewport_cmd(ViewportCommand::Close),
        }
    }

    fn run_theme(&mut self, ctx: &Context, action: ThemeAction) {
        match action {
            ThemeAction::Select(theme) => {
                let choice = ThemeChoice::BuiltIn(theme.name.clone());
                self.set_theme(ctx, theme, choice);
            }
            ThemeAction::OpenFile => self.pick_and_load_theme(ctx),
        }
    }

    fn set_theme(&mut self, ctx: &Context, theme: Theme, choice: ThemeChoice) {
        self.theme = theme;
        theming::apply(ctx, &self.theme);
        ctx.request_repaint();
        self.settings.theme = choice;
        self.save_settings();
    }

    /// A failed save is not worth interrupting the user for; the theme is
    /// already applied and the next change tries again.
    fn save_settings(&self) {
        if let Some(path) = &self.settings_path
            && let Err(error) = self.settings.save(path)
        {
            eprintln!("silk: could not save {}: {error}", path.display());
        }
    }

    fn pick_and_load_theme(&mut self, ctx: &Context) {
        let Some(path) = dialogs::pick_theme_file(self.sidebar.root()) else {
            return;
        };
        match load_theme_file(&path) {
            Ok(theme) => self.set_theme(ctx, theme, ThemeChoice::File(path)),
            Err(error) => {
                dialogs::show_error(&format!("Could not load {}.\n\n{error}", path.display()))
            }
        }
    }

    fn open_path(&mut self, path: PathBuf) {
        let result = if path.is_dir() {
            self.sidebar.open_folder(&path)
        } else {
            self.open_file(&path)
        };
        report(result, &format!("Could not open {}", path.display()));
    }

    /// Shows the file in the focused group. A file the other group already
    /// shows is not opened again: that group takes the keyboard and shows it.
    fn open_file(&mut self, path: &Path) -> io::Result<()> {
        if self.workspace.find_path(path).is_none()
            && let Some(other) = &mut self.other
            && let Some(index) = other.find_path(path)
        {
            other.activate(index);
            self.focus_other();
            return Ok(());
        }
        self.workspace.open(path)
    }

    fn pick_and_open_file(&mut self) {
        let start = self.sidebar.root();
        if let Some(path) = dialogs::pick_file(start) {
            self.open_path(path);
        }
    }

    fn pick_and_open_folder(&mut self) {
        if let Some(path) = dialogs::pick_folder(self.sidebar.root()) {
            self.open_path(path);
        }
    }

    /// Returns whether the tab ended up saved.
    fn save_tab(&mut self, index: usize) -> bool {
        match self.workspace.tab(index) {
            Some(tab) if tab.has_path() => self.write_tab(index, None),
            Some(_) => self.save_tab_as(index),
            None => false,
        }
    }

    fn save_tab_as(&mut self, index: usize) -> bool {
        let Some(tab) = self.workspace.tab(index) else {
            return false;
        };
        match dialogs::pick_save_path(&tab.title()) {
            Some(path) => self.write_tab(index, Some(path)),
            None => false,
        }
    }

    fn write_tab(&mut self, index: usize, path: Option<PathBuf>) -> bool {
        let taken = path
            .as_ref()
            .is_some_and(|path| self.workspace.shown_elsewhere(path, index));
        let Some(tab) = self.workspace.tab_mut(index) else {
            return false;
        };
        if taken {
            let error = io::Error::new(
                io::ErrorKind::AlreadyExists,
                "that file is open in another tab; close that tab first",
            );
            report(Err(error), &format!("Could not save {}", tab.title()));
            return false;
        }
        let result = match path {
            Some(path) => tab.save_as(path),
            None => tab.save(),
        };
        let saved = result.is_ok();
        report(result, &format!("Could not save {}", tab.title()));
        // The other group may show the same file as a clean copy.
        if saved && let (Some(other), Some(path)) = (self.other.as_mut(), tab.document().path()) {
            other.reload_clean(path);
        }
        saved
    }

    fn close_tab(&mut self, index: usize) {
        if self.prompt.is_some() {
            return;
        }
        let Some(tab) = self.workspace.tab(index) else {
            return;
        };
        if tab.document().is_dirty() {
            self.prompt = Some(Prompt::close_tab(tab.id()));
        } else {
            self.drop_tab(index);
        }
    }

    /// A window close with unsaved changes is cancelled and turned into a
    /// prompt for each dirty tab. Once every tab is settled the app closes.
    fn guard_close(&mut self, ctx: &Context) {
        let closing = ctx.input(|input| input.viewport().close_requested());
        if !closing || self.quit_approved || !self.any_dirty() {
            return;
        }
        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        if !self.prompt.as_ref().is_some_and(Prompt::is_quit) {
            self.file_dialog = None;
            self.prompt = Some(Prompt::quit(self.dirty_ids()));
        }
    }

    /// Asks about the file tree, unless another question is on screen.
    fn ask(&mut self, dialog: Dialog) {
        if self.prompt.is_none() && self.file_dialog.is_none() {
            self.file_dialog = Some(dialog);
        }
    }

    /// Cancel drops the dialog. Anything else is carried out; if that fails
    /// the dialog stays open and says why.
    fn show_file_dialog(&mut self, ctx: &Context) {
        let dialog = self.file_dialog.as_mut();
        let Some(answer) = dialog.and_then(|dialog| dialog.show(ctx, &self.theme)) else {
            return;
        };
        ctx.request_repaint();
        let Some(mut dialog) = self.file_dialog.take() else {
            return;
        };
        if answer == Answer::Cancel {
            return;
        }
        let mut groups: Vec<&mut Workspace> = vec![&mut self.workspace];
        groups.extend(self.other.as_mut());
        let outcome = explorer::apply(&mut self.sidebar, &mut groups, &dialog, answer);
        match outcome {
            Ok(Done::Open(path)) => self.open_path(path),
            Ok(Done::Nothing) => {}
            Err(message) => {
                dialog.fail(message);
                self.file_dialog = Some(dialog);
            }
        }
    }

    fn show_prompt(&mut self, ctx: &Context) {
        let Some(prompt) = &self.prompt else {
            return;
        };
        let tab = prompt.current().and_then(|id| self.find_tab(id));
        let choice = match tab {
            Some(tab) => unsaved::show(ctx, &self.theme, prompt, &tab.title()),
            None => Some(Choice::Cancel),
        };
        if let Some(choice) = choice {
            self.resolve_prompt(ctx, choice);
        }
    }

    /// Cancel drops the prompt. Save settles the tab only if the write
    /// succeeded, otherwise the prompt stays so no edit is lost silently.
    fn resolve_prompt(&mut self, ctx: &Context, choice: Choice) {
        let current = self.prompt.as_ref().and_then(Prompt::current);
        let Some(index) = current.and_then(|id| self.focus_tab(id)) else {
            self.prompt = None;
            return;
        };
        match choice {
            Choice::Cancel => self.prompt = None,
            Choice::Discard => self.settle(ctx, index),
            Choice::Save if self.save_tab(index) => self.settle(ctx, index),
            Choice::Save => {}
        }
        ctx.request_repaint();
    }

    /// Closing one tab ends its prompt; quitting moves on to the next dirty
    /// tab and closes the window after the last one.
    fn settle(&mut self, ctx: &Context, index: usize) {
        let Some(prompt) = self.prompt.take() else {
            return;
        };
        if !prompt.is_quit() {
            self.drop_tab(index);
            return;
        }
        match prompt.advance() {
            Some(next) => self.prompt = Some(next),
            None => {
                self.quit_approved = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    fn sync_window_title(&mut self, ctx: &Context) {
        let title = window_title(&self.workspace);
        if title != self.window_title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
    }
}

fn window_title(workspace: &Workspace) -> String {
    let tab = workspace.active();
    let mark = if tab.document().is_dirty() {
        format!("{DIRTY_MARK} ")
    } else {
        String::new()
    };
    format!("{mark}{} — {APP_NAME}", tab.title())
}

/// The saved theme, or the default when it is gone or no longer loads.
fn resolve_theme(choice: &ThemeChoice) -> Theme {
    match choice {
        ThemeChoice::Default => Theme::default(),
        ThemeChoice::BuiltIn(name) => Theme::builtins()
            .into_iter()
            .find(|theme| &theme.name == name)
            .unwrap_or_default(),
        ThemeChoice::File(path) => load_theme_file(path).unwrap_or_default(),
    }
}

fn load_theme_file(path: &Path) -> Result<Theme, String> {
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    Theme::parse(&text).map_err(|error| error.to_string())
}

fn report(result: io::Result<()>, context: &str) {
    if let Err(error) = result {
        dialogs::show_error(&format!("{context}.\n\n{error}"));
    }
}

impl eframe::App for SilkApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use eframe::egui::{
        Event, Key, Modifiers, Pos2, RawInput, Rect, ViewportEvent, ViewportId, vec2,
    };

    use super::*;
    use crate::bottom_panel::{self, BottomTab};
    use crate::palette;
    use crate::test_support::{TempDir, raw_input};

    fn run_frame(ctx: &Context, app: &mut SilkApp, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
            events,
            ..Default::default()
        };
        ctx.run_ui(input, |ui| app.show(ui))
            .drop_without_applying_deltas();
    }

    fn active_text(app: &SilkApp) -> String {
        app.workspace.active().document().editor().text()
    }

    fn key(key: Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }
    }

    #[test]
    fn typing_reaches_the_editor_without_clicking_first() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        run_frame(&ctx, &mut app, vec![]);
        run_frame(&ctx, &mut app, vec![Event::Text("fn main".into())]);
        assert_eq!(active_text(&app), "fn main");
    }

    #[test]
    fn renders_with_the_light_theme_too() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        app.theme = Theme::mocha_light();
        theming::apply(&ctx, &app.theme);
        run_frame(&ctx, &mut app, vec![]);
        run_frame(&ctx, &mut app, vec![Event::Text("let x = 1;".into())]);
        assert_eq!(active_text(&app), "let x = 1;");
    }

    #[test]
    fn startup_paths_open_files_as_tabs_and_folders_in_the_sidebar() {
        let dir = TempDir::new("app-startup");
        let file = dir.write("main.rs", "fn main() {}");
        let ctx = Context::default();
        let app = SilkApp::new(&ctx, vec![dir.path().to_path_buf(), file]);
        assert_eq!(active_text(&app), "fn main() {}");
        assert!(app.sidebar.is_visible());
    }

    #[test]
    fn command_shortcuts_drive_the_workspace() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        run_frame(&ctx, &mut app, vec![]);
        run_frame(&ctx, &mut app, vec![key(Key::N)]);
        assert_eq!(app.workspace.tabs().len(), 2);
        run_frame(&ctx, &mut app, vec![key(Key::B)]);
        assert!(app.sidebar.is_visible());
    }

    #[test]
    fn the_title_shows_the_file_and_marks_unsaved_changes() {
        let dir = TempDir::new("app-title");
        let file = dir.write("notes.txt", "");
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![file]);
        assert_eq!(window_title(&app.workspace), "notes.txt — Silk");
        app.workspace.active_mut().editing().0.insert_str("x");
        assert_eq!(window_title(&app.workspace), "● notes.txt — Silk");
    }

    #[test]
    fn clicking_a_tab_close_button_is_routed_to_close_tab() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        app.workspace.new_tab();
        app.run_tab(TabAction::Close(1));
        assert_eq!(app.workspace.tabs().len(), 1);
    }

    fn key_with(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn open_app(dir: &TempDir, names: &[&str]) -> (Context, SilkApp) {
        let ctx = Context::default();
        let paths = names.iter().map(|name| dir.write(name, name)).collect();
        let mut app = SilkApp::new(&ctx, paths);
        run_frame(&ctx, &mut app, vec![]);
        (ctx, app)
    }

    fn edit(app: &mut SilkApp, index: usize) {
        let tab = app.workspace.tab_mut(index).unwrap();
        tab.editing().0.insert_str("!");
    }

    fn is_dirty(app: &SilkApp, index: usize) -> bool {
        app.workspace.tab(index).unwrap().document().is_dirty()
    }

    fn contents(dir: &TempDir, name: &str) -> String {
        fs::read_to_string(dir.path().join(name)).unwrap()
    }

    fn settle_prompt(ctx: &Context, app: &mut SilkApp) {
        for _ in 0..3 {
            run_frame(ctx, app, vec![]);
        }
    }

    /// Returns whether the app cancelled the close request.
    fn request_close(ctx: &Context, app: &mut SilkApp) -> bool {
        let mut input = raw_input(vec![]);
        let root = input.viewports.get_mut(&ViewportId::ROOT).unwrap();
        root.events.push(ViewportEvent::Close);
        let output = ctx.run_ui(input, |ui| app.show(ui));
        let commands = &output.viewport_output[&ViewportId::ROOT].commands;
        let cancelled = commands.contains(&ViewportCommand::CancelClose);
        output.drop_without_applying_deltas();
        cancelled
    }

    #[test]
    fn tab_with_a_selection_indents_without_deleting_text() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        run_frame(&ctx, &mut app, vec![]);
        let events = vec![
            Event::Text("hello".into()),
            key_with(Key::Home, Modifiers::NONE),
            key_with(Key::ArrowRight, Modifiers::SHIFT),
            key_with(Key::ArrowRight, Modifiers::SHIFT),
            key_with(Key::Tab, Modifiers::NONE),
        ];
        run_frame(&ctx, &mut app, events);
        assert_eq!(active_text(&app), "he    llo");
    }

    #[test]
    fn closing_a_dirty_tab_waits_for_a_decision() {
        let dir = TempDir::new("app-close-dirty");
        let (_ctx, mut app) = open_app(&dir, &["a.txt", "b.txt"]);
        edit(&mut app, 0);
        app.close_tab(0);
        assert!(app.prompt.is_some());
        assert_eq!(app.workspace.tabs().len(), 2);
    }

    #[test]
    fn cancel_keeps_the_dirty_tab_and_its_edits() {
        let dir = TempDir::new("app-cancel");
        let (ctx, mut app) = open_app(&dir, &["a.txt", "b.txt"]);
        edit(&mut app, 0);
        app.close_tab(0);
        app.resolve_prompt(&ctx, Choice::Cancel);
        assert!(app.prompt.is_none());
        assert_eq!(app.workspace.tabs().len(), 2);
        assert!(is_dirty(&app, 0));
        assert_eq!(contents(&dir, "a.txt"), "a.txt");
    }

    #[test]
    fn discard_closes_the_tab_without_writing() {
        let dir = TempDir::new("app-discard");
        let (ctx, mut app) = open_app(&dir, &["a.txt", "b.txt"]);
        edit(&mut app, 0);
        app.close_tab(0);
        app.resolve_prompt(&ctx, Choice::Discard);
        assert!(app.prompt.is_none());
        assert_eq!(app.workspace.tabs().len(), 1);
        assert_eq!(contents(&dir, "a.txt"), "a.txt");
    }

    #[test]
    fn save_writes_the_file_then_closes_the_tab() {
        let dir = TempDir::new("app-save");
        let (ctx, mut app) = open_app(&dir, &["a.txt", "b.txt"]);
        edit(&mut app, 0);
        app.close_tab(0);
        app.resolve_prompt(&ctx, Choice::Save);
        assert!(app.prompt.is_none());
        assert_eq!(app.workspace.tabs().len(), 1);
        assert_eq!(contents(&dir, "a.txt"), "!a.txt");
    }

    #[test]
    fn a_failed_save_keeps_the_tab_and_the_prompt() {
        let dir = TempDir::new("app-save-fails");
        let (ctx, mut app) = open_app(&dir, &["a.txt", "b.txt"]);
        edit(&mut app, 0);
        fs::remove_dir_all(dir.path()).unwrap();
        app.close_tab(0);
        app.resolve_prompt(&ctx, Choice::Save);
        assert!(app.prompt.is_some());
        assert_eq!(app.workspace.tabs().len(), 2);
        assert!(is_dirty(&app, 0));
    }

    #[test]
    fn closing_the_window_with_unsaved_changes_asks_first() {
        let dir = TempDir::new("app-quit-asks");
        let (ctx, mut app) = open_app(&dir, &["a.txt", "b.txt"]);
        edit(&mut app, 1);
        assert!(request_close(&ctx, &mut app));
        assert!(app.prompt.as_ref().is_some_and(Prompt::is_quit));
        assert!(!app.quit_approved);
    }

    #[test]
    fn closing_the_window_without_unsaved_changes_is_not_blocked() {
        let dir = TempDir::new("app-quit-clean");
        let (ctx, mut app) = open_app(&dir, &["a.txt"]);
        assert!(!request_close(&ctx, &mut app));
        assert!(app.prompt.is_none());
    }

    #[test]
    fn quitting_walks_through_every_dirty_tab_then_closes() {
        let dir = TempDir::new("app-quit-walk");
        let (ctx, mut app) = open_app(&dir, &["a.txt", "b.txt", "c.txt"]);
        edit(&mut app, 0);
        edit(&mut app, 2);
        assert!(request_close(&ctx, &mut app));

        app.resolve_prompt(&ctx, Choice::Discard);
        assert!(app.prompt.is_some());
        assert!(!app.quit_approved);

        app.resolve_prompt(&ctx, Choice::Save);
        assert!(app.prompt.is_none());
        assert!(app.quit_approved);
        assert_eq!(contents(&dir, "a.txt"), "a.txt");
        assert_eq!(contents(&dir, "c.txt"), "!c.txt");
        assert!(!request_close(&ctx, &mut app));
    }

    #[test]
    fn cancelling_while_quitting_keeps_the_app_open_and_every_edit() {
        let dir = TempDir::new("app-quit-cancel");
        let (ctx, mut app) = open_app(&dir, &["a.txt", "b.txt"]);
        edit(&mut app, 0);
        edit(&mut app, 1);
        assert!(request_close(&ctx, &mut app));
        app.resolve_prompt(&ctx, Choice::Cancel);
        assert!(app.prompt.is_none());
        assert!(!app.quit_approved);
        assert!(is_dirty(&app, 0) && is_dirty(&app, 1));
        assert!(request_close(&ctx, &mut app));
        assert!(app.prompt.is_some());
    }

    #[test]
    fn enter_in_the_prompt_saves_and_closes_the_tab() {
        let dir = TempDir::new("app-enter");
        let (ctx, mut app) = open_app(&dir, &["a.txt", "b.txt"]);
        edit(&mut app, 0);
        app.close_tab(0);
        settle_prompt(&ctx, &mut app);
        run_frame(&ctx, &mut app, vec![key_with(Key::Enter, Modifiers::NONE)]);
        assert!(app.prompt.is_none());
        assert_eq!(app.workspace.tabs().len(), 1);
        assert_eq!(contents(&dir, "a.txt"), "!a.txt");
    }

    #[test]
    fn escape_in_the_prompt_cancels_and_keeps_the_tab() {
        let dir = TempDir::new("app-escape");
        let (ctx, mut app) = open_app(&dir, &["a.txt", "b.txt"]);
        edit(&mut app, 0);
        app.close_tab(0);
        settle_prompt(&ctx, &mut app);
        run_frame(&ctx, &mut app, vec![key_with(Key::Escape, Modifiers::NONE)]);
        assert!(app.prompt.is_none());
        assert_eq!(app.workspace.tabs().len(), 2);
        assert!(is_dirty(&app, 0));
    }

    #[test]
    fn the_editor_ignores_typing_while_prompting_and_recovers_after() {
        let dir = TempDir::new("app-typing");
        let (ctx, mut app) = open_app(&dir, &["a.txt", "b.txt"]);
        edit(&mut app, 0);
        app.close_tab(0);
        settle_prompt(&ctx, &mut app);
        run_frame(&ctx, &mut app, vec![Event::Text("zzz".into())]);
        assert_eq!(active_text(&app), "b.txt");

        run_frame(&ctx, &mut app, vec![key_with(Key::Escape, Modifiers::NONE)]);
        settle_prompt(&ctx, &mut app);
        run_frame(&ctx, &mut app, vec![Event::Text("q".into())]);
        assert_eq!(active_text(&app), "qb.txt");
    }

    #[test]
    fn shortcuts_are_ignored_while_prompting() {
        let dir = TempDir::new("app-shortcuts");
        let (ctx, mut app) = open_app(&dir, &["a.txt", "b.txt"]);
        edit(&mut app, 0);
        app.close_tab(0);
        settle_prompt(&ctx, &mut app);
        run_frame(&ctx, &mut app, vec![key(Key::N)]);
        assert_eq!(app.workspace.tabs().len(), 2);
        assert!(app.prompt.is_some());
    }

    fn dirty_untitled_app() -> (Context, SilkApp) {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        edit(&mut app, 0);
        (ctx, app)
    }

    fn title(app: &SilkApp, index: usize) -> String {
        app.workspace.tab(index).unwrap().title()
    }

    #[test]
    fn save_as_names_an_untitled_tab_and_clears_its_unsaved_mark() {
        let dir = TempDir::new("app-save-as-untitled");
        let (_ctx, mut app) = dirty_untitled_app();
        dialogs::answer_save_dialog(Some(dir.path().join("new.txt")));
        assert!(app.save_tab(0));
        assert_eq!(contents(&dir, "new.txt"), "!");
        assert_eq!(title(&app, 0), "new.txt");
        assert!(!is_dirty(&app, 0));
    }

    #[test]
    fn cancelling_save_as_keeps_the_untitled_tab_dirty_and_the_prompt_open() {
        let (ctx, mut app) = dirty_untitled_app();
        app.close_tab(0);
        dialogs::answer_save_dialog(None);
        app.resolve_prompt(&ctx, Choice::Save);
        assert!(app.prompt.is_some());
        assert!(is_dirty(&app, 0));
        assert!(!app.workspace.tab(0).unwrap().has_path());
    }

    #[test]
    fn saving_an_untitled_tab_from_the_prompt_names_it_then_closes_it() {
        let dir = TempDir::new("app-prompt-save-as");
        let (ctx, mut app) = dirty_untitled_app();
        app.close_tab(0);
        dialogs::answer_save_dialog(Some(dir.path().join("kept.txt")));
        app.resolve_prompt(&ctx, Choice::Save);
        assert!(app.prompt.is_none());
        assert_eq!(contents(&dir, "kept.txt"), "!");
        assert_eq!(title(&app, 0), "Untitled");
        assert!(!is_dirty(&app, 0));
    }

    #[test]
    fn a_failed_save_as_leaves_the_untitled_tab_untouched() {
        let dir = TempDir::new("app-save-as-fails");
        let (_ctx, mut app) = dirty_untitled_app();
        dialogs::answer_save_dialog(Some(dir.path().join("missing").join("x.txt")));
        assert!(!app.save_tab(0));
        assert!(is_dirty(&app, 0));
        assert!(!app.workspace.tab(0).unwrap().has_path());
    }

    #[test]
    fn save_as_writes_a_copy_and_the_tab_follows_it() {
        let dir = TempDir::new("app-save-as-copy");
        let (_ctx, mut app) = open_app(&dir, &["a.txt"]);
        edit(&mut app, 0);
        dialogs::answer_save_dialog(Some(dir.path().join("b.txt")));
        assert!(app.save_tab_as(0));
        assert_eq!(contents(&dir, "a.txt"), "a.txt");
        assert_eq!(contents(&dir, "b.txt"), "!a.txt");
        assert_eq!(title(&app, 0), "b.txt");
        assert!(!is_dirty(&app, 0));

        edit(&mut app, 0);
        assert!(app.save_tab(0));
        assert_eq!(contents(&dir, "a.txt"), "a.txt");
        assert_eq!(contents(&dir, "b.txt"), "!!a.txt");
    }

    #[test]
    fn save_as_onto_the_tabs_own_file_just_saves_it() {
        let dir = TempDir::new("app-save-as-self");
        let (_ctx, mut app) = open_app(&dir, &["a.txt"]);
        edit(&mut app, 0);
        dialogs::answer_save_dialog(Some(dir.path().join("a.txt")));
        assert!(app.save_tab_as(0));
        assert_eq!(contents(&dir, "a.txt"), "!a.txt");
        assert_eq!(app.workspace.tabs().len(), 1);
    }

    #[test]
    fn save_as_onto_a_file_open_in_another_tab_is_refused() {
        let dir = TempDir::new("app-save-as-open-elsewhere");
        let (_ctx, mut app) = open_app(&dir, &["a.txt", "b.txt"]);
        edit(&mut app, 0);
        dialogs::answer_save_dialog(Some(dir.path().join("b.txt")));
        assert!(!app.save_tab_as(0));
        assert_eq!(contents(&dir, "b.txt"), "b.txt");
        assert_eq!(title(&app, 0), "a.txt");
        assert!(is_dirty(&app, 0));
    }

    #[test]
    fn a_failed_save_while_quitting_keeps_the_walk_and_every_edit() {
        let dir = TempDir::new("app-quit-save-fails");
        let (ctx, mut app) = open_app(&dir, &["a.txt", "b.txt"]);
        edit(&mut app, 0);
        edit(&mut app, 1);
        fs::remove_file(dir.path().join("a.txt")).unwrap();
        fs::create_dir(dir.path().join("a.txt")).unwrap();
        assert!(request_close(&ctx, &mut app));

        app.resolve_prompt(&ctx, Choice::Save);
        assert!(app.prompt.is_some());
        assert!(!app.quit_approved);
        assert!(is_dirty(&app, 0));

        app.resolve_prompt(&ctx, Choice::Discard);
        app.resolve_prompt(&ctx, Choice::Save);
        assert!(app.quit_approved);
        assert_eq!(contents(&dir, "b.txt"), "!b.txt");
    }

    #[test]
    fn a_repeated_close_request_does_not_restart_the_quit_walk() {
        let dir = TempDir::new("app-quit-repeat");
        let (ctx, mut app) = open_app(&dir, &["a.txt", "b.txt"]);
        edit(&mut app, 0);
        edit(&mut app, 1);
        assert!(request_close(&ctx, &mut app));
        app.resolve_prompt(&ctx, Choice::Discard);
        let second = app.workspace.tab(1).unwrap().id();

        assert!(request_close(&ctx, &mut app));
        assert_eq!(app.prompt.as_ref().and_then(Prompt::current), Some(second));
    }

    #[test]
    fn closing_the_window_turns_a_close_tab_prompt_into_the_quit_prompt() {
        let dir = TempDir::new("app-close-then-quit");
        let (ctx, mut app) = open_app(&dir, &["a.txt", "b.txt"]);
        edit(&mut app, 0);
        edit(&mut app, 1);
        app.close_tab(0);
        assert!(request_close(&ctx, &mut app));
        assert!(app.prompt.as_ref().is_some_and(Prompt::is_quit));

        app.resolve_prompt(&ctx, Choice::Cancel);
        assert!(app.prompt.is_none());
        assert!(is_dirty(&app, 0) && is_dirty(&app, 1));
        assert_eq!(app.workspace.tabs().len(), 2);
    }

    #[test]
    fn a_second_tab_close_cannot_replace_the_open_prompt() {
        let dir = TempDir::new("app-close-twice");
        let (_ctx, mut app) = open_app(&dir, &["a.txt", "b.txt"]);
        edit(&mut app, 0);
        edit(&mut app, 1);
        app.close_tab(0);
        let first = app.workspace.tab(0).unwrap().id();
        app.close_tab(1);
        assert_eq!(app.prompt.as_ref().and_then(Prompt::current), Some(first));
        assert_eq!(app.workspace.tabs().len(), 2);
    }

    #[test]
    fn closing_a_clean_tab_beside_a_dirty_one_does_not_ask() {
        let dir = TempDir::new("app-close-clean");
        let (_ctx, mut app) = open_app(&dir, &["a.txt", "b.txt"]);
        edit(&mut app, 1);
        app.close_tab(0);
        assert!(app.prompt.is_none());
        assert_eq!(app.workspace.tabs().len(), 1);
        assert!(is_dirty(&app, 0));
    }

    #[test]
    fn undoing_back_to_the_saved_text_closes_without_asking() {
        let dir = TempDir::new("app-close-after-undo");
        let (_ctx, mut app) = open_app(&dir, &["a.txt", "b.txt"]);
        edit(&mut app, 0);
        assert!(app.workspace.tab_mut(0).unwrap().editing().0.undo());
        app.close_tab(0);
        assert!(app.prompt.is_none());
        assert_eq!(app.workspace.tabs().len(), 1);
    }

    #[test]
    fn switching_themes_updates_the_active_theme_and_egui_visuals() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        assert_eq!(app.theme, Theme::mocha_dark());
        assert_eq!(ctx.theme(), eframe::egui::Theme::Dark);

        app.run_theme(&ctx, ThemeAction::Select(Theme::mocha_light()));
        assert_eq!(app.theme, Theme::mocha_light());
        assert_eq!(ctx.theme(), eframe::egui::Theme::Light);

        run_frame(&ctx, &mut app, vec![Event::Text("hi".into())]);
        assert_eq!(active_text(&app), "hi");
    }

    #[test]
    fn title_bar_menu_actions_drive_the_editor_and_the_workspace() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        run_frame(&ctx, &mut app, vec![]);
        run_frame(&ctx, &mut app, vec![Event::Text("hello".into())]);
        let selected = |app: &SilkApp| app.workspace.active().document().editor().selected_text();

        app.run_title(&ctx, TitleAction::Menu(MenuAction::SelectAll));
        assert_eq!(selected(&app).as_deref(), Some("hello"));

        app.run_title(&ctx, TitleAction::Menu(MenuAction::ClearSelection));
        assert_eq!(selected(&app), None);
        assert_eq!(active_text(&app), "hello");

        app.run_title(
            &ctx,
            TitleAction::Menu(MenuAction::Command(Command::NewFile)),
        );
        assert_eq!(app.workspace.tabs().len(), 2);
    }

    #[test]
    fn the_title_bar_theme_menu_switches_the_theme() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        let action = ThemeAction::Select(Theme::obsidian_light());
        app.run_title(&ctx, TitleAction::Theme(action));
        assert_eq!(app.theme, Theme::obsidian_light());
        assert_eq!(ctx.theme(), eframe::egui::Theme::Light);
    }

    #[test]
    fn quit_from_the_menu_asks_the_window_to_close() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        let output = ctx.run_ui(raw_input(vec![]), |ui| {
            app.run_menu(ui.ctx(), MenuAction::Quit);
        });
        let commands = &output.viewport_output[&ViewportId::ROOT].commands;
        assert!(commands.contains(&ViewportCommand::Close), "{commands:?}");
        output.drop_without_applying_deltas();
    }

    #[test]
    fn loading_a_theme_file_parses_valid_files_and_rejects_broken_ones() {
        let dir = TempDir::new("app-theme-file");
        let valid = dir.write(
            "espresso.toml",
            "[theme]\nname = \"Espresso\"\nbase = \"dark\"\n\n[ui]\naccent = \"#FF5500\"\n",
        );
        let invalid = dir.write("broken.toml", "[ui]\naccent = \"not-a-hex-color\"\n");

        let loaded = load_theme_file(&valid).unwrap();
        assert_eq!(loaded.name, "Espresso");
        assert_eq!(loaded.ui.accent, silk_theme::Color::rgb(255, 85, 0));
        assert!(load_theme_file(&invalid).is_err());
        assert!(load_theme_file(&dir.path().join("missing.toml")).is_err());
    }

    // --- file tree context menu, driven like a user would -------------

    use eframe::egui::{OutputCommand, PointerButton};

    use crate::sidebar::probe as tree_probe;
    use crate::tree_menu::{Item, probe as menu_probe};

    fn click_at(pos: Pos2, button: PointerButton) -> Vec<Event> {
        let at = |pressed| Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        vec![Event::PointerMoved(pos), at(true), at(false)]
    }

    /// An app on a folder holding `src/lib.rs`, `a.txt` and `b.txt` (rows in
    /// that order), with `a.txt` open in the only tab.
    fn tree_app(name: &str) -> (TempDir, Context, SilkApp) {
        let dir = TempDir::new(name);
        dir.write("src/lib.rs", "lib");
        let file = dir.write("a.txt", "a.txt");
        dir.write("b.txt", "b.txt");
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![dir.path().to_path_buf(), file]);
        settle_prompt(&ctx, &mut app);
        (dir, ctx, app)
    }

    fn row_pos(index: usize, x: f32) -> Pos2 {
        let list = tree_probe::list();
        Pos2::new(list.left() + x, list.top() + (index as f32 + 0.5) * 26.0)
    }

    fn right_click_row(ctx: &Context, app: &mut SilkApp, index: usize) {
        run_frame(
            ctx,
            app,
            click_at(row_pos(index, 200.0), PointerButton::Secondary),
        );
        settle_prompt(ctx, app);
    }

    fn choose(ctx: &Context, app: &mut SilkApp, item: Item) {
        let at = menu_probe::rect_of(item).center();
        run_frame(ctx, app, click_at(at, PointerButton::Primary));
        settle_prompt(ctx, app);
    }

    fn type_text(ctx: &Context, app: &mut SilkApp, text: &str) {
        run_frame(ctx, app, vec![Event::Text(text.to_owned())]);
        settle_prompt(ctx, app);
    }

    fn press(ctx: &Context, app: &mut SilkApp, key: Key) {
        run_frame(ctx, app, vec![key_with(key, Modifiers::NONE)]);
        settle_prompt(ctx, app);
    }

    fn tree_names(app: &SilkApp) -> Vec<String> {
        app.sidebar.names()
    }

    fn has_name_dialog(app: &SilkApp) -> bool {
        matches!(app.file_dialog, Some(Dialog::Name(_)))
    }

    fn tab_titles(app: &SilkApp) -> Vec<String> {
        app.workspace.tabs().iter().map(|tab| tab.title()).collect()
    }

    #[test]
    fn new_file_from_a_folder_menu_creates_it_in_that_folder_and_opens_it() {
        let (dir, ctx, mut app) = tree_app("tree-new-file");
        // The open tab is a.txt in the top folder; the menu is for src.
        right_click_row(&ctx, &mut app, 0);
        choose(&ctx, &mut app, Item::NewFile);
        assert!(has_name_dialog(&app));
        type_text(&ctx, &mut app, "main.rs");
        press(&ctx, &mut app, Key::Enter);
        assert!(app.file_dialog.is_none());
        assert!(dir.path().join("src").join("main.rs").is_file());
        assert!(!dir.path().join("main.rs").exists());
        assert_eq!(tab_titles(&app), ["a.txt", "main.rs"]);
        assert_eq!(app.workspace.active().title(), "main.rs");
        assert_eq!(
            tree_names(&app),
            ["src", "lib.rs", "main.rs", "a.txt", "b.txt"]
        );
    }

    #[test]
    fn new_entries_nest_in_the_folder_that_was_right_clicked_not_its_parent() {
        let (dir, ctx, mut app) = tree_app("tree-nested");
        right_click_row(&ctx, &mut app, 0);
        choose(&ctx, &mut app, Item::NewFolder);
        type_text(&ctx, &mut app, "deep");
        press(&ctx, &mut app, Key::Enter);
        assert_eq!(
            tree_names(&app),
            ["src", "deep", "lib.rs", "a.txt", "b.txt"]
        );
        right_click_row(&ctx, &mut app, 1);
        choose(&ctx, &mut app, Item::NewFile);
        type_text(&ctx, &mut app, "x.txt");
        press(&ctx, &mut app, Key::Enter);
        assert!(dir.path().join("src/deep/x.txt").is_file());
        assert!(!dir.path().join("src/x.txt").exists());
    }

    #[test]
    fn empty_space_creates_in_the_open_folder_whatever_is_selected() {
        let (dir, ctx, mut app) = tree_app("tree-blank-create");
        run_frame(
            &ctx,
            &mut app,
            click_at(row_pos(0, 20.0), PointerButton::Primary),
        );
        settle_prompt(&ctx, &mut app);
        let blank = tree_probe::blank().center();
        run_frame(&ctx, &mut app, click_at(blank, PointerButton::Secondary));
        settle_prompt(&ctx, &mut app);
        choose(&ctx, &mut app, Item::NewFile);
        type_text(&ctx, &mut app, "top.txt");
        press(&ctx, &mut app, Key::Enter);
        assert!(dir.path().join("top.txt").is_file());
        assert!(!dir.path().join("src").join("top.txt").exists());
    }

    #[test]
    fn a_taken_name_keeps_the_dialog_open_and_overwrites_nothing() {
        let (dir, ctx, mut app) = tree_app("tree-taken");
        let blank = tree_probe::blank().center();
        run_frame(&ctx, &mut app, click_at(blank, PointerButton::Secondary));
        settle_prompt(&ctx, &mut app);
        choose(&ctx, &mut app, Item::NewFile);
        type_text(&ctx, &mut app, "b.txt");
        press(&ctx, &mut app, Key::Enter);
        assert!(has_name_dialog(&app));
        assert_eq!(contents(&dir, "b.txt"), "b.txt");
        press(&ctx, &mut app, Key::Escape);
        assert!(app.file_dialog.is_none());
        assert_eq!(tree_names(&app), ["src", "a.txt", "b.txt"]);
    }

    #[test]
    fn cancelling_a_new_file_dialog_creates_nothing() {
        let (dir, ctx, mut app) = tree_app("tree-cancel-new");
        right_click_row(&ctx, &mut app, 0);
        choose(&ctx, &mut app, Item::NewFile);
        type_text(&ctx, &mut app, "ghost.txt");
        press(&ctx, &mut app, Key::Escape);
        assert!(app.file_dialog.is_none());
        assert!(!dir.path().join("src").join("ghost.txt").exists());
        assert_eq!(tree_names(&app), ["src", "a.txt", "b.txt"]);
    }

    #[test]
    fn renaming_from_the_menu_prefills_the_name_and_keeps_unsaved_edits() {
        let (dir, ctx, mut app) = tree_app("tree-rename");
        edit(&mut app, 0);
        right_click_row(&ctx, &mut app, 1);
        choose(&ctx, &mut app, Item::Rename);
        assert!(has_name_dialog(&app));
        // The name before the extension is selected, so typing replaces it.
        type_text(&ctx, &mut app, "renamed");
        press(&ctx, &mut app, Key::Enter);
        assert!(app.file_dialog.is_none());
        assert!(!dir.path().join("a.txt").exists());
        assert_eq!(contents(&dir, "renamed.txt"), "a.txt");
        assert_eq!(tab_titles(&app), ["renamed.txt"]);
        assert!(is_dirty(&app, 0));
        assert_eq!(active_text(&app), "!a.txt");
        assert_eq!(window_title(&app.workspace), "● renamed.txt — Silk");
        assert_eq!(tree_names(&app), ["src", "b.txt", "renamed.txt"]);
    }

    #[test]
    fn a_rename_that_collides_is_refused_in_the_dialog() {
        let (dir, ctx, mut app) = tree_app("tree-rename-collide");
        right_click_row(&ctx, &mut app, 1);
        choose(&ctx, &mut app, Item::Rename);
        type_text(&ctx, &mut app, "b");
        press(&ctx, &mut app, Key::Enter);
        assert!(has_name_dialog(&app));
        assert_eq!(contents(&dir, "a.txt"), "a.txt");
        assert_eq!(contents(&dir, "b.txt"), "b.txt");
        assert_eq!(tab_titles(&app), ["a.txt"]);
    }

    #[test]
    fn delete_asks_first_and_a_stray_enter_does_not_delete() {
        let (dir, ctx, mut app) = tree_app("tree-delete-cancel");
        right_click_row(&ctx, &mut app, 2);
        choose(&ctx, &mut app, Item::Delete);
        assert!(matches!(app.file_dialog, Some(Dialog::Delete(_))));
        assert!(dir.path().join("b.txt").exists());
        press(&ctx, &mut app, Key::Enter);
        assert!(app.file_dialog.is_none());
        assert!(dir.path().join("b.txt").exists());
        right_click_row(&ctx, &mut app, 2);
        choose(&ctx, &mut app, Item::Delete);
        press(&ctx, &mut app, Key::Escape);
        assert!(app.file_dialog.is_none());
        assert!(dir.path().join("b.txt").exists());
    }

    #[test]
    fn confirming_a_delete_removes_the_file_and_closes_its_clean_tab() {
        let (dir, ctx, mut app) = tree_app("tree-delete");
        right_click_row(&ctx, &mut app, 1);
        choose(&ctx, &mut app, Item::Delete);
        press(&ctx, &mut app, Key::Tab);
        press(&ctx, &mut app, Key::Enter);
        assert!(app.file_dialog.is_none());
        assert!(!dir.path().join("a.txt").exists());
        assert_eq!(tree_names(&app), ["src", "b.txt"]);
        assert_eq!(tab_titles(&app), ["Untitled"]);
        assert!(dir.path().join("b.txt").exists());
    }

    #[test]
    fn deleting_a_file_with_unsaved_edits_keeps_its_tab_open() {
        let (dir, ctx, mut app) = tree_app("tree-delete-dirty");
        edit(&mut app, 0);
        right_click_row(&ctx, &mut app, 1);
        choose(&ctx, &mut app, Item::Delete);
        press(&ctx, &mut app, Key::Tab);
        press(&ctx, &mut app, Key::Enter);
        assert!(!dir.path().join("a.txt").exists());
        assert_eq!(tab_titles(&app), ["a.txt"]);
        assert!(is_dirty(&app, 0));
        assert_eq!(active_text(&app), "!a.txt");
    }

    #[test]
    fn copy_path_puts_the_full_path_of_the_right_clicked_entry_on_the_clipboard() {
        let (dir, ctx, mut app) = tree_app("tree-copy");
        right_click_row(&ctx, &mut app, 2);
        let at = menu_probe::rect_of(Item::CopyPath).center();
        let mut input = raw_input(click_at(at, PointerButton::Primary));
        input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0)));
        let output = ctx.run_ui(input, |ui| app.show(ui));
        let copied: Vec<String> = output
            .platform_output
            .commands
            .iter()
            .filter_map(|command| match command {
                OutputCommand::CopyText(text) => Some(text.clone()),
                _ => None,
            })
            .collect();
        output.drop_without_applying_deltas();
        let expected = fs::canonicalize(dir.path().join("b.txt")).unwrap();
        assert_eq!(copied, [crate::fs_ops::display_path(&expected)]);
    }

    #[test]
    fn menu_open_opens_the_right_clicked_file_in_a_tab() {
        let (_dir, ctx, mut app) = tree_app("tree-open");
        right_click_row(&ctx, &mut app, 2);
        choose(&ctx, &mut app, Item::Open);
        assert_eq!(tab_titles(&app), ["a.txt", "b.txt"]);
        assert_eq!(app.workspace.active().title(), "b.txt");
    }

    #[test]
    fn refresh_from_the_menu_shows_files_made_outside_silk() {
        let (dir, ctx, mut app) = tree_app("tree-refresh");
        dir.write("later.txt", "");
        assert_eq!(tree_names(&app), ["src", "a.txt", "b.txt"]);
        let blank = tree_probe::blank().center();
        run_frame(&ctx, &mut app, click_at(blank, PointerButton::Secondary));
        settle_prompt(&ctx, &mut app);
        choose(&ctx, &mut app, Item::Refresh);
        assert_eq!(tree_names(&app), ["src", "a.txt", "b.txt", "later.txt"]);
    }

    #[test]
    fn shortcuts_do_nothing_while_a_file_dialog_is_open() {
        let (_dir, ctx, mut app) = tree_app("tree-dialog-shortcuts");
        right_click_row(&ctx, &mut app, 0);
        choose(&ctx, &mut app, Item::NewFile);
        run_frame(&ctx, &mut app, vec![key(Key::N)]);
        assert_eq!(tab_titles(&app), ["a.txt"]);
        run_frame(&ctx, &mut app, vec![key(Key::W)]);
        assert_eq!(tab_titles(&app), ["a.txt"]);
        assert!(has_name_dialog(&app));
    }

    #[test]
    fn closing_the_window_with_unsaved_edits_replaces_the_file_dialog_with_the_prompt() {
        let (_dir, ctx, mut app) = tree_app("tree-dialog-close");
        edit(&mut app, 0);
        right_click_row(&ctx, &mut app, 0);
        choose(&ctx, &mut app, Item::NewFile);
        assert!(request_close(&ctx, &mut app));
        assert!(app.file_dialog.is_none());
        assert!(app.prompt.is_some());
    }

    #[test]
    fn a_menu_row_never_stacks_a_second_dialog_on_the_prompt() {
        let (_dir, ctx, mut app) = tree_app("tree-prompt-first");
        app.prompt = Some(Prompt::close_tab(0));
        app.run_sidebar(
            &ctx,
            SidebarAction::Delete(app.sidebar.root().unwrap().join("b.txt")),
        );
        assert!(app.file_dialog.is_none());
    }

    fn app_with_text(text: &str) -> (Context, SilkApp) {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        run_frame(&ctx, &mut app, vec![]);
        type_text(&ctx, &mut app, text);
        (ctx, app)
    }

    fn open_find(ctx: &Context, app: &mut SilkApp) {
        run_frame(ctx, app, vec![key_with(Key::F, Modifiers::COMMAND)]);
        run_frame(ctx, app, vec![]);
        run_frame(ctx, app, vec![]);
    }

    fn selection(app: &SilkApp) -> Option<(silk_core::Pos, silk_core::Pos)> {
        app.workspace.active().document().editor().selection()
    }

    fn found(line: usize, start: usize, end: usize) -> Option<(silk_core::Pos, silk_core::Pos)> {
        Some((
            silk_core::Pos::new(line, start),
            silk_core::Pos::new(line, end),
        ))
    }

    #[test]
    fn find_opens_with_the_shortcut_and_selects_the_first_match_while_typing() {
        let (ctx, mut app) = app_with_text("foo bar foo");
        open_find(&ctx, &mut app);
        assert!(app.find.is_open());
        type_text(&ctx, &mut app, "foo");
        assert_eq!(app.find.matches().len(), 2);
        assert_eq!(app.find.current(), Some(0));
        assert_eq!(selection(&app), found(0, 0, 3));
        assert_eq!(active_text(&app), "foo bar foo");
    }

    #[test]
    fn enter_and_shift_enter_walk_the_matches_and_wrap_around() {
        let (ctx, mut app) = app_with_text("foo bar foo");
        open_find(&ctx, &mut app);
        type_text(&ctx, &mut app, "foo");
        press(&ctx, &mut app, Key::Enter);
        assert_eq!(selection(&app), found(0, 8, 11));
        press(&ctx, &mut app, Key::Enter);
        assert_eq!(selection(&app), found(0, 0, 3));
        run_frame(&ctx, &mut app, vec![key_with(Key::Enter, Modifiers::SHIFT)]);
        assert_eq!(selection(&app), found(0, 8, 11));
        assert_eq!(active_text(&app), "foo bar foo");
    }

    #[test]
    fn an_empty_query_and_a_query_without_matches_change_nothing() {
        let (ctx, mut app) = app_with_text("foo bar");
        open_find(&ctx, &mut app);
        press(&ctx, &mut app, Key::Enter);
        assert!(app.find.matches().is_empty());
        assert_eq!(selection(&app), None);
        type_text(&ctx, &mut app, "zzz");
        press(&ctx, &mut app, Key::Enter);
        assert!(app.find.matches().is_empty());
        assert_eq!(app.find.current(), None);
        assert_eq!(selection(&app), None);
    }

    #[test]
    fn a_one_line_selection_becomes_the_query() {
        let (ctx, mut app) = app_with_text("foo bar foo");
        app.workspace
            .active_mut()
            .editing()
            .0
            .select_range(silk_core::Pos::new(0, 4), silk_core::Pos::new(0, 7));
        open_find(&ctx, &mut app);
        assert_eq!(app.find.matches().len(), 1);
        assert_eq!(selection(&app), found(0, 4, 7));
    }

    #[test]
    fn escape_closes_the_bar_and_drops_the_matches() {
        let (ctx, mut app) = app_with_text("foo bar foo");
        open_find(&ctx, &mut app);
        type_text(&ctx, &mut app, "foo");
        assert!(!app.find.matches().is_empty());
        press(&ctx, &mut app, Key::Escape);
        assert!(!app.find.is_open());
        assert!(app.find.matches().is_empty());
        assert_eq!(app.find.current(), None);
    }

    #[test]
    fn editing_the_text_refreshes_the_matches() {
        let (ctx, mut app) = app_with_text("foo");
        open_find(&ctx, &mut app);
        type_text(&ctx, &mut app, "foo");
        assert_eq!(app.find.matches().len(), 1);
        app.workspace
            .active_mut()
            .editing()
            .0
            .move_document_end(false);
        app.workspace.active_mut().editing().0.insert_str(" foo");
        run_frame(&ctx, &mut app, vec![]);
        assert_eq!(app.find.matches().len(), 2);
    }

    fn open_replace(ctx: &Context, app: &mut SilkApp) {
        run_frame(ctx, app, vec![key_with(Key::R, Modifiers::COMMAND)]);
        run_frame(ctx, app, vec![]);
        run_frame(ctx, app, vec![]);
    }

    /// Finds `query` in `text`, then types `replacement` into the replace field.
    fn find_and_prepare(text: &str, query: &str, replacement: &str) -> (Context, SilkApp) {
        let (ctx, mut app) = app_with_text(text);
        open_find(&ctx, &mut app);
        type_text(&ctx, &mut app, query);
        open_replace(&ctx, &mut app);
        type_text(&ctx, &mut app, replacement);
        (ctx, app)
    }

    /// Runs a frame with `modifiers` held, as a real keyboard reports them.
    fn run_frame_holding(ctx: &Context, app: &mut SilkApp, events: Vec<Event>, held: Modifiers) {
        let mut all = vec![Event::ModifiersChanged(held)];
        all.extend(events);
        run_frame(ctx, app, all);
        run_frame(ctx, app, vec![Event::ModifiersChanged(Modifiers::NONE)]);
    }

    fn replace_all_keys(ctx: &Context, app: &mut SilkApp) {
        let held = Modifiers::COMMAND.plus(Modifiers::SHIFT);
        run_frame_holding(ctx, app, vec![key_with(Key::Enter, held)], held);
    }

    #[test]
    fn shift_enter_goes_to_the_previous_match() {
        let (ctx, mut app) = app_with_text("foo foo foo");
        open_find(&ctx, &mut app);
        type_text(&ctx, &mut app, "foo");
        press(&ctx, &mut app, Key::Enter);
        assert_eq!(app.find.current(), Some(1));
        let held = Modifiers::SHIFT;
        run_frame_holding(&ctx, &mut app, vec![key_with(Key::Enter, held)], held);
        assert_eq!(app.find.current(), Some(0));
        assert_eq!(selection(&app), found(0, 0, 3));
    }

    #[test]
    fn enter_in_the_replace_field_replaces_the_current_match_and_moves_on() {
        let (ctx, mut app) = find_and_prepare("foo bar foo", "foo", "x");
        press(&ctx, &mut app, Key::Enter);
        assert_eq!(active_text(&app), "x bar foo");
        assert_eq!(selection(&app), found(0, 6, 9));
        assert_eq!(app.find.current(), Some(0));
        assert!(is_dirty(&app, 0));
        press(&ctx, &mut app, Key::Enter);
        assert_eq!(active_text(&app), "x bar x");
        assert_eq!(selection(&app), None);
        assert_eq!(app.find.status(), "No results");
    }

    #[test]
    fn replacing_with_text_that_contains_the_query_does_not_loop_or_skip() {
        let (ctx, mut app) = find_and_prepare("a a", "a", "aa");
        press(&ctx, &mut app, Key::Enter);
        assert_eq!(active_text(&app), "aa a");
        assert_eq!(selection(&app), found(0, 3, 4));
    }

    #[test]
    fn replace_all_changes_every_match_reports_the_count_and_undoes_in_one_step() {
        let (ctx, mut app) = find_and_prepare("foo bar foo\nfoo", "foo", "quux");
        replace_all_keys(&ctx, &mut app);
        assert_eq!(active_text(&app), "quux bar quux\nquux");
        assert_eq!(app.find.status(), "Replaced 3 matches");
        assert!(app.workspace.active_mut().editing().0.undo());
        assert_eq!(active_text(&app), "foo bar foo\nfoo");
    }

    #[test]
    fn replacing_with_nothing_removes_the_match() {
        let (ctx, mut app) = find_and_prepare("foo bar foo", "foo", "");
        press(&ctx, &mut app, Key::Enter);
        assert_eq!(active_text(&app), " bar foo");
    }

    #[test]
    fn replacing_without_matches_changes_nothing_and_says_so() {
        let (ctx, mut app) = find_and_prepare("foo bar", "zzz", "x");
        press(&ctx, &mut app, Key::Enter);
        assert_eq!(active_text(&app), "foo bar");
        replace_all_keys(&ctx, &mut app);
        assert_eq!(active_text(&app), "foo bar");
        assert_eq!(app.find.status(), "No matches");
    }

    #[test]
    fn replace_all_only_touches_the_active_document() {
        let dir = TempDir::new("app-replace-active");
        let (ctx, mut app) = open_app(&dir, &["a.txt", "b.txt"]);
        run_frame(&ctx, &mut app, vec![]);
        open_find(&ctx, &mut app);
        type_text(&ctx, &mut app, ".txt");
        open_replace(&ctx, &mut app);
        type_text(&ctx, &mut app, "!");
        replace_all_keys(&ctx, &mut app);
        assert_eq!(active_text(&app), "b!");
        app.workspace.previous();
        assert_eq!(active_text(&app), "a.txt");
    }

    #[test]
    fn mocha_dark_is_the_default_theme() {
        let (_ctx, app) = app_with_text("");
        assert_eq!(app.theme.name, "Mocha Dark");
        assert_eq!(Theme::builtins()[0].name, "Mocha Dark");
    }

    #[test]
    fn every_builtin_theme_can_be_selected_without_touching_the_document() {
        let (ctx, mut app) = app_with_text("let x = 1;\nlet y = 2;");
        app.workspace
            .active_mut()
            .editing()
            .0
            .select_range(silk_core::Pos::new(1, 4), silk_core::Pos::new(1, 5));
        let before = (
            active_text(&app),
            selection(&app),
            app.workspace.active().document().editor().revision(),
            is_dirty(&app, 0),
        );
        for theme in Theme::builtins() {
            let name = theme.name.clone();
            app.run_theme(&ctx, ThemeAction::Select(theme));
            run_frame(&ctx, &mut app, vec![]);
            assert_eq!(app.theme.name, name);
            let after = (
                active_text(&app),
                selection(&app),
                app.workspace.active().document().editor().revision(),
                is_dirty(&app, 0),
            );
            assert_eq!(after, before, "{name}");
        }
    }

    #[test]
    fn switching_theme_keeps_the_open_tabs_and_the_find_bar() {
        let dir = TempDir::new("app-theme-switch");
        let (ctx, mut app) = open_app(&dir, &["a.txt", "b.txt"]);
        run_frame(&ctx, &mut app, vec![]);
        open_find(&ctx, &mut app);
        type_text(&ctx, &mut app, "txt");
        let tabs = app.workspace.tabs().len();
        app.run_theme(&ctx, ThemeAction::Select(Theme::light()));
        run_frame(&ctx, &mut app, vec![]);
        assert_eq!(app.workspace.tabs().len(), tabs);
        assert!(app.find.is_open());
        assert_eq!(app.find.matches().len(), 1);
    }

    fn app_with_settings(path: &Path) -> (Context, SilkApp) {
        let ctx = Context::default();
        let app = SilkApp::with_settings(&ctx, vec![], Some(path.to_path_buf()));
        (ctx, app)
    }

    #[test]
    fn the_saved_built_in_theme_is_used_at_start() {
        let dir = TempDir::new("settings-start");
        let path = dir.path().join("settings.toml");
        let saved = Settings {
            theme: ThemeChoice::BuiltIn("Obsidian Light".to_string()),
            ..Settings::default()
        };
        saved.save(&path).unwrap();
        let (_ctx, app) = app_with_settings(&path);
        assert_eq!(app.theme.name, "Obsidian Light");
    }

    #[test]
    fn choosing_a_theme_saves_it_for_the_next_start() {
        let dir = TempDir::new("settings-choose");
        let path = dir.path().join("config").join("settings.toml");
        let (ctx, mut app) = app_with_settings(&path);
        assert_eq!(app.theme.name, "Mocha Dark");
        app.run_theme(&ctx, ThemeAction::Select(Theme::light()));
        let (_ctx, restarted) = app_with_settings(&path);
        assert_eq!(restarted.theme.name, "Silk Light");
    }

    fn click_activity(ctx: &Context, app: &mut SilkApp, panel: SidePanel) {
        click_item(ctx, app, activity_bar::item_id(panel));
    }

    fn click_item(ctx: &Context, app: &mut SilkApp, id: eframe::egui::Id) {
        run_frame(ctx, app, vec![]);
        let center = ctx
            .read_response(id)
            .expect("the item was drawn")
            .rect
            .center();
        let button = |pressed| Event::PointerButton {
            pos: center,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        run_frame(
            ctx,
            app,
            vec![Event::PointerMoved(center), button(true), button(false)],
        );
    }

    fn drawn_texts(ctx: &Context, app: &mut SilkApp) -> Vec<String> {
        drawn_text_positions(ctx, app)
            .into_iter()
            .map(|(text, _)| text)
            .collect()
    }

    fn drawn_text_positions(ctx: &Context, app: &mut SilkApp) -> Vec<(String, Pos2)> {
        drawn_text_positions_in(ctx, app, vec2(800.0, 600.0))
    }

    fn drawn_text_positions_in(
        ctx: &Context,
        app: &mut SilkApp,
        size: eframe::egui::Vec2,
    ) -> Vec<(String, Pos2)> {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| app.show(ui));
        let texts = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                eframe::egui::Shape::Text(text) => Some((text.galley.text().to_string(), text.pos)),
                _ => None,
            })
            .collect();
        output.drop_without_applying_deltas();
        texts
    }

    #[test]
    fn the_activity_bar_switches_and_shows_or_hides_the_side_panel() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        run_frame(&ctx, &mut app, vec![]);
        assert!(!app.sidebar.is_visible());
        assert_eq!(app.side_panel, SidePanel::Explorer);

        click_activity(&ctx, &mut app, SidePanel::Search);
        assert!(app.sidebar.is_visible());
        assert_eq!(app.side_panel, SidePanel::Search);

        click_activity(&ctx, &mut app, SidePanel::Search);
        assert!(!app.sidebar.is_visible());
        assert_eq!(app.side_panel, SidePanel::Search);

        click_activity(&ctx, &mut app, SidePanel::Explorer);
        assert!(app.sidebar.is_visible());
        assert_eq!(app.side_panel, SidePanel::Explorer);

        click_activity(&ctx, &mut app, SidePanel::Search);
        assert!(app.sidebar.is_visible());
        assert_eq!(app.side_panel, SidePanel::Search);
    }

    #[test]
    fn the_search_panel_says_it_is_not_available_yet_and_the_explorer_does_not() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        run_frame(&ctx, &mut app, vec![]);
        click_activity(&ctx, &mut app, SidePanel::Search);
        for _ in 0..3 {
            run_frame(&ctx, &mut app, vec![]);
        }
        let placeholder = crate::sidebar::SEARCH_PLACEHOLDER;
        assert!(drawn_texts(&ctx, &mut app).iter().any(|t| t == placeholder));
        click_activity(&ctx, &mut app, SidePanel::Explorer);
        for _ in 0..3 {
            run_frame(&ctx, &mut app, vec![]);
        }
        assert!(!drawn_texts(&ctx, &mut app).iter().any(|t| t == placeholder));
    }

    #[test]
    fn switching_panels_keeps_the_panel_width() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        // The first tab's title starts a fixed distance inside the editor column.
        // Enough frames for the panel's slide animation to finish.
        let editor_left = |ctx: &Context, app: &mut SilkApp| {
            for _ in 0..40 {
                run_frame(ctx, app, vec![]);
            }
            let title = app.workspace.active().title();
            let found = drawn_text_positions(ctx, app)
                .into_iter()
                .find(|(text, _)| *text == title);
            found.expect("the tab title was drawn").1.x
        };
        click_activity(&ctx, &mut app, SidePanel::Explorer);
        let explorer = editor_left(&ctx, &mut app);
        click_activity(&ctx, &mut app, SidePanel::Search);
        let search = editor_left(&ctx, &mut app);
        click_activity(&ctx, &mut app, SidePanel::Explorer);
        let back = editor_left(&ctx, &mut app);
        assert!(explorer > activity_bar::WIDTH + 100.0, "{explorer}");
        assert_eq!(search, explorer);
        assert_eq!(back, explorer);
    }

    fn settle(ctx: &Context, app: &mut SilkApp) {
        for _ in 0..40 {
            run_frame(ctx, app, vec![]);
        }
    }

    fn drawn(ctx: &Context, app: &mut SilkApp, text: &str) -> Option<Pos2> {
        drawn_text_positions(ctx, app)
            .into_iter()
            .find(|(drawn, _)| drawn == text)
            .map(|(_, pos)| pos)
    }

    #[test]
    fn ctrl_backtick_shows_the_bottom_panel_under_the_editor_and_hides_it_again() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        let hint = BottomTab::Terminal.placeholder();
        settle(&ctx, &mut app);
        assert!(drawn(&ctx, &mut app, hint).is_none());

        run_frame(
            &ctx,
            &mut app,
            vec![key_with(Key::Backtick, Modifiers::COMMAND)],
        );
        settle(&ctx, &mut app);
        let pos = drawn(&ctx, &mut app, hint).expect("the panel is showing");
        // Under the editor: in the lower part of the window, above the status bar.
        assert!(
            pos.y > 600.0 - 28.0 - 200.0 - 1.0 && pos.y < 600.0 - 28.0,
            "{pos:?}"
        );

        run_frame(
            &ctx,
            &mut app,
            vec![key_with(Key::Backtick, Modifiers::COMMAND)],
        );
        settle(&ctx, &mut app);
        assert!(drawn(&ctx, &mut app, hint).is_none());
    }

    #[test]
    fn the_bottom_panel_tabs_switch_and_the_close_button_hides_it() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        run_frame(
            &ctx,
            &mut app,
            vec![key_with(Key::Backtick, Modifiers::COMMAND)],
        );
        settle(&ctx, &mut app);
        assert_eq!(app.bottom.active(), BottomTab::Terminal);

        click_item(&ctx, &mut app, bottom_panel::tab_id(BottomTab::Problems));
        settle(&ctx, &mut app);
        assert_eq!(app.bottom.active(), BottomTab::Problems);
        assert!(drawn(&ctx, &mut app, BottomTab::Problems.placeholder()).is_some());
        assert!(drawn(&ctx, &mut app, BottomTab::Terminal.placeholder()).is_none());

        click_item(&ctx, &mut app, bottom_panel::close_id());
        settle(&ctx, &mut app);
        assert!(!app.bottom.is_visible());
        assert!(drawn(&ctx, &mut app, BottomTab::Problems.placeholder()).is_none());
    }

    #[test]
    fn the_bottom_panel_steps_aside_when_the_window_is_too_short_and_returns() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        let hint = BottomTab::Terminal.placeholder();
        run_frame(
            &ctx,
            &mut app,
            vec![key_with(Key::Backtick, Modifiers::COMMAND)],
        );
        let shown = |ctx: &Context, app: &mut SilkApp, height: f32| {
            let size = vec2(800.0, height);
            for _ in 0..40 {
                drawn_text_positions_in(ctx, app, size);
            }
            drawn_text_positions_in(ctx, app, size)
                .iter()
                .any(|(text, _)| text == hint)
        };
        assert!(shown(&ctx, &mut app, 600.0));
        assert!(!shown(&ctx, &mut app, 260.0));
        assert!(app.bottom.is_visible(), "it was only hidden, not closed");
        assert!(shown(&ctx, &mut app, 600.0));
    }

    #[test]
    fn the_open_bottom_panel_fits_the_minimum_window() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        let size = vec2(480.0, 320.0);
        run_frame(
            &ctx,
            &mut app,
            vec![key_with(Key::Backtick, Modifiers::COMMAND)],
        );
        let mut texts = Vec::new();
        for _ in 0..40 {
            texts = drawn_text_positions_in(&ctx, &mut app, size);
        }
        let hint = texts
            .iter()
            .find(|(text, _)| text == BottomTab::Terminal.placeholder())
            .expect("the panel is showing at 480 x 320");
        assert!(hint.1.y < 320.0 - 28.0, "{:?}", hint.1);
        assert!(ctx.globally_used_rect().right() <= 480.5);
        assert!(ctx.globally_used_rect().bottom() <= 320.5);
    }

    const PALETTE_KEYS: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

    fn open_palette(ctx: &Context, app: &mut SilkApp) {
        run_frame(ctx, app, vec![key_with(Key::P, PALETTE_KEYS)]);
        for _ in 0..3 {
            run_frame(ctx, app, vec![]);
        }
    }

    fn type_into_palette(ctx: &Context, app: &mut SilkApp, text: &str) {
        run_frame(ctx, app, vec![Event::Text(text.to_string())]);
        run_frame(ctx, app, vec![]);
    }

    fn press_key(ctx: &Context, app: &mut SilkApp, key: Key) {
        run_frame(ctx, app, vec![key_with(key, Modifiers::NONE)]);
        run_frame(ctx, app, vec![]);
    }

    fn is_drawn(ctx: &Context, app: &mut SilkApp, text: &str) -> bool {
        drawn_texts(ctx, app).iter().any(|drawn| drawn == text)
    }

    #[test]
    fn the_palette_opens_with_every_command_and_escape_closes_it() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        settle(&ctx, &mut app);
        assert!(!is_drawn(&ctx, &mut app, "Toggle Sidebar"));

        open_palette(&ctx, &mut app);
        assert!(app.palette.is_open());
        for command in Command::PALETTE.iter().take(8) {
            assert!(is_drawn(&ctx, &mut app, command.label()), "{command:?}");
        }
        press_key(&ctx, &mut app, Key::Escape);
        assert!(!app.palette.is_open());
        assert!(!is_drawn(&ctx, &mut app, "Toggle Sidebar"));
    }

    #[test]
    fn typing_narrows_the_list_and_enter_runs_the_best_match() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        settle(&ctx, &mut app);
        open_palette(&ctx, &mut app);
        type_into_palette(&ctx, &mut app, "sidebar");
        assert!(is_drawn(&ctx, &mut app, "Toggle Sidebar"));
        assert!(!is_drawn(&ctx, &mut app, "Save As..."));

        assert!(!app.sidebar.is_visible());
        press_key(&ctx, &mut app, Key::Enter);
        assert!(app.sidebar.is_visible());
        assert!(!app.palette.is_open());
    }

    #[test]
    fn the_arrow_keys_move_the_selection_and_wrap_around() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        settle(&ctx, &mut app);
        // "font size" lists Reset, Increase and Decrease Font Size, in that order.
        open_palette(&ctx, &mut app);
        type_into_palette(&ctx, &mut app, "font size");
        press_key(&ctx, &mut app, Key::ArrowDown);
        press_key(&ctx, &mut app, Key::Enter);
        assert_eq!(app.settings.editor_font_size, 15.0);

        open_palette(&ctx, &mut app);
        type_into_palette(&ctx, &mut app, "font size");
        press_key(&ctx, &mut app, Key::ArrowUp);
        press_key(&ctx, &mut app, Key::Enter);
        assert_eq!(app.settings.editor_font_size, 14.0);
    }

    #[test]
    fn clicking_a_row_runs_it_and_clicking_outside_closes_the_palette() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        settle(&ctx, &mut app);
        open_palette(&ctx, &mut app);
        // Find is within the first eight rows, so it is on screen without scrolling.
        click_item(&ctx, &mut app, palette::row_id(Command::Find));
        assert!(app.find.is_open());
        assert!(!app.palette.is_open());

        open_palette(&ctx, &mut app);
        let outside = Pos2::new(700.0, 560.0);
        let button = |pressed| Event::PointerButton {
            pos: outside,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        run_frame(
            &ctx,
            &mut app,
            vec![Event::PointerMoved(outside), button(true), button(false)],
        );
        assert!(!app.palette.is_open());
    }

    #[test]
    fn behind_the_open_palette_only_its_own_shortcut_works_and_typing_stays_out_of_the_editor() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        settle(&ctx, &mut app);
        open_palette(&ctx, &mut app);
        run_frame(&ctx, &mut app, vec![key_with(Key::B, Modifiers::COMMAND)]);
        assert!(!app.sidebar.is_visible());
        type_into_palette(&ctx, &mut app, "zzz");
        assert_eq!(app.workspace.active().document().editor().text(), "");

        run_frame(&ctx, &mut app, vec![key_with(Key::P, PALETTE_KEYS)]);
        assert!(!app.palette.is_open());
        settle(&ctx, &mut app);
        type_into_palette(&ctx, &mut app, "a");
        assert_eq!(app.workspace.active().document().editor().text(), "a");
    }

    #[test]
    fn the_palette_is_five_sixty_wide_and_at_most_eight_rows_tall_and_fits_a_small_window() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        run_frame(&ctx, &mut app, vec![key_with(Key::P, PALETTE_KEYS)]);
        let size_in = |ctx: &Context, app: &mut SilkApp, window: eframe::egui::Vec2| {
            for _ in 0..4 {
                drawn_text_positions_in(ctx, app, window);
            }
            ctx.memory(|memory| memory.area_rect(palette::area_id()))
                .expect("the palette is drawn")
        };
        let wide = size_in(&ctx, &mut app, vec2(800.0, 600.0));
        assert_eq!(wide.width(), 560.0 + 2.0 * 1.0);
        // Border, input row, divider and eight rows of 28.
        assert_eq!(wide.height(), 2.0 + 40.0 + 1.0 + 8.0 * 28.0);
        assert_eq!(wide.top(), 64.0);

        let narrow = size_in(&ctx, &mut app, vec2(480.0, 320.0));
        assert!(narrow.width() <= 480.0 - 2.0 * 16.0 + 2.0, "{narrow:?}");
        assert!(narrow.left() >= 0.0 && narrow.right() <= 480.0);
        assert!(narrow.bottom() <= 320.0, "{narrow:?}");
        assert!(
            narrow.height() > 2.0 + 40.0 + 1.0 + 3.0 * 28.0,
            "{narrow:?}"
        );
    }

    #[test]
    fn ctrl_b_still_toggles_the_panel_that_is_selected() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        click_activity(&ctx, &mut app, SidePanel::Search);
        run_frame(&ctx, &mut app, vec![key_with(Key::B, Modifiers::COMMAND)]);
        assert!(!app.sidebar.is_visible());
        run_frame(&ctx, &mut app, vec![key_with(Key::B, Modifiers::COMMAND)]);
        assert!(app.sidebar.is_visible());
        assert_eq!(app.side_panel, SidePanel::Search);
    }

    fn zoom(ctx: &Context, app: &mut SilkApp, key: Key) {
        run_frame(ctx, app, vec![key_with(key, Modifiers::COMMAND)]);
    }

    #[test]
    fn the_font_size_keys_step_clamp_and_reset_the_editor_text() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        run_frame(&ctx, &mut app, vec![]);
        assert_eq!(app.settings.editor_font_size, 14.0);
        zoom(&ctx, &mut app, Key::Equals);
        zoom(&ctx, &mut app, Key::Plus);
        assert_eq!(app.settings.editor_font_size, 16.0);
        zoom(&ctx, &mut app, Key::Minus);
        assert_eq!(app.settings.editor_font_size, 15.0);
        zoom(&ctx, &mut app, Key::Num0);
        assert_eq!(app.settings.editor_font_size, 14.0);
        for _ in 0..40 {
            zoom(&ctx, &mut app, Key::Equals);
        }
        assert_eq!(app.settings.editor_font_size, fonts::EDITOR_SIZE_MAX);
        for _ in 0..40 {
            zoom(&ctx, &mut app, Key::Minus);
        }
        assert_eq!(app.settings.editor_font_size, fonts::EDITOR_SIZE_MIN);
    }

    #[test]
    fn the_font_size_keys_leave_the_window_zoom_alone() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        run_frame(&ctx, &mut app, vec![]);
        let before = ctx.zoom_factor();
        zoom(&ctx, &mut app, Key::Equals);
        zoom(&ctx, &mut app, Key::Minus);
        zoom(&ctx, &mut app, Key::Num0);
        assert_eq!(ctx.zoom_factor(), before);
    }

    #[test]
    fn the_font_size_is_kept_for_the_next_start_and_next_to_the_theme() {
        let dir = TempDir::new("settings-font");
        let path = dir.path().join("settings.toml");
        let (ctx, mut app) = app_with_settings(&path);
        run_frame(&ctx, &mut app, vec![]);
        zoom(&ctx, &mut app, Key::Equals);
        zoom(&ctx, &mut app, Key::Equals);
        app.run_theme(&ctx, ThemeAction::Select(Theme::light()));
        let (_ctx, restarted) = app_with_settings(&path);
        assert_eq!(restarted.settings.editor_font_size, 16.0);
        assert_eq!(restarted.theme.name, "Silk Light");
    }

    #[test]
    fn resetting_the_font_size_writes_the_default_back() {
        let dir = TempDir::new("settings-font-reset");
        let path = dir.path().join("settings.toml");
        let (ctx, mut app) = app_with_settings(&path);
        run_frame(&ctx, &mut app, vec![]);
        zoom(&ctx, &mut app, Key::Equals);
        zoom(&ctx, &mut app, Key::Num0);
        let (_ctx, restarted) = app_with_settings(&path);
        assert_eq!(restarted.settings.editor_font_size, 14.0);
    }

    #[test]
    fn a_saved_theme_file_is_loaded_at_start() {
        let dir = TempDir::new("settings-file");
        let theme_path = dir.write(
            "mine.toml",
            "[theme]\nname = \"Espresso\"\nbase = \"dark\"\n",
        );
        let path = dir.path().join("settings.toml");
        let (ctx, mut app) = app_with_settings(&path);
        let theme = load_theme_file(&theme_path).unwrap();
        app.set_theme(&ctx, theme, ThemeChoice::File(theme_path));
        let (_ctx, restarted) = app_with_settings(&path);
        assert_eq!(restarted.theme.name, "Espresso");
    }

    #[test]
    fn unusable_settings_start_with_the_default_theme() {
        let dir = TempDir::new("settings-bad");
        let path = dir.path().join("settings.toml");
        let cases = [
            "version = 1\ntheme = \"No Such Theme\"\n".to_string(),
            "version = 1\ntheme_file = \"/no/such/file.toml\"\n".to_string(),
            "this is not a settings file".to_string(),
            "version = 9\ntheme = \"Silk Light\"\n".to_string(),
        ];
        for text in cases {
            fs::write(&path, &text).unwrap();
            let (_ctx, app) = app_with_settings(&path);
            assert_eq!(app.theme.name, "Mocha Dark", "{text}");
        }
    }

    #[test]
    fn a_theme_file_that_no_longer_parses_falls_back() {
        let dir = TempDir::new("settings-broken-theme");
        let theme_path = dir.write("mine.toml", "[ui]\naccent = \"not a color\"\n");
        let path = dir.path().join("settings.toml");
        let saved = Settings {
            theme: ThemeChoice::File(theme_path),
            ..Settings::default()
        };
        saved.save(&path).unwrap();
        let (_ctx, app) = app_with_settings(&path);
        assert_eq!(app.theme.name, "Mocha Dark");
    }

    #[test]
    fn a_settings_file_that_cannot_be_written_does_not_stop_the_theme_change() {
        let dir = TempDir::new("settings-unwritable");
        let blocker = dir.write("blocker", "a file, not a folder");
        let path = blocker.join("settings.toml");
        let (ctx, mut app) = app_with_settings(&path);
        app.run_theme(&ctx, ThemeAction::Select(Theme::obsidian_dark()));
        assert_eq!(app.theme.name, "Obsidian Dark");
        assert!(!path.exists());
    }

    #[test]
    fn find_bar_controls_do_not_overlap_when_the_bar_wraps() {
        use eframe::egui::Shape;
        const LABELS: [&str; 8] = [
            "Find",
            "Previous",
            "Next",
            "Match case",
            "Replace...",
            "Close",
            "Replace",
            "Replace all",
        ];
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        let mut frame = |events: Vec<Event>| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(670.0, 320.0))),
                events,
                ..Default::default()
            };
            let output = ctx.run_ui(input, |ui| app.show(ui));
            let mut rects = Vec::new();
            for clipped in &output.shapes {
                if let Shape::Text(text) = &clipped.shape
                    && LABELS.contains(&text.galley.text())
                {
                    rects.push((
                        text.galley.text().to_string(),
                        text.galley.rect.translate(text.pos.to_vec2()),
                    ));
                }
            }
            output.drop_without_applying_deltas();
            rects
        };
        frame(vec![]);
        frame(vec![key_with(Key::F, Modifiers::COMMAND)]);
        frame(vec![]);
        let rects = frame(vec![]);
        assert!(rects.len() >= 6, "found only {rects:?}");
        for (a, (name_a, rect_a)) in rects.iter().enumerate() {
            for (name_b, rect_b) in &rects[a + 1..] {
                assert!(
                    !rect_a.intersects(*rect_b),
                    "{name_a} overlaps {name_b}: {rect_a:?} {rect_b:?}"
                );
            }
        }
    }

    #[test]
    fn the_find_bar_fits_the_minimum_window_width() {
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![]);
        let mut frame = |events: Vec<Event>| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(480.0, 320.0))),
                events,
                ..Default::default()
            };
            ctx.run_ui(input, |ui| app.show(ui))
                .drop_without_applying_deltas();
            ctx.globally_used_rect().right()
        };
        frame(vec![]);
        frame(vec![key_with(Key::F, Modifiers::COMMAND)]);
        frame(vec![]);
        frame(vec![Event::Text("foo".to_string())]);
        frame(vec![key_with(Key::R, Modifiers::COMMAND)]);
        frame(vec![]);
        for _ in 0..3 {
            let right = frame(vec![]);
            assert!(right <= 480.5, "content reaches {right}");
        }
    }
    const WIDE: eframe::egui::Vec2 = vec2(1280.0, 720.0);

    fn frame_in(ctx: &Context, app: &mut SilkApp, size: eframe::egui::Vec2, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            events,
            ..Default::default()
        };
        ctx.run_ui(input, |ui| app.show(ui))
            .drop_without_applying_deltas();
    }

    fn wide(ctx: &Context, app: &mut SilkApp, events: Vec<Event>) {
        frame_in(ctx, app, WIDE, events);
    }

    fn click_wide(ctx: &Context, app: &mut SilkApp, at: Pos2) {
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: eframe::egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        wide(ctx, app, vec![Event::PointerMoved(at)]);
        wide(ctx, app, vec![button(true)]);
        wide(ctx, app, vec![button(false)]);
        wide(ctx, app, vec![]);
    }

    fn split_app(dir: &TempDir, names: &[&str]) -> (Context, SilkApp) {
        let ctx = Context::default();
        let paths = names.iter().map(|name| dir.write(name, name)).collect();
        let mut app = SilkApp::new(&ctx, paths);
        wide(&ctx, &mut app, vec![]);
        wide(&ctx, &mut app, vec![]);
        wide(
            &ctx,
            &mut app,
            vec![key_with(Key::Backslash, Modifiers::COMMAND)],
        );
        wide(&ctx, &mut app, vec![]);
        (ctx, app)
    }

    fn other_text(app: &SilkApp) -> String {
        app.other
            .as_ref()
            .unwrap()
            .active()
            .document()
            .editor()
            .text()
    }

    /// The tab bar is the strip under the 32 px title bar.
    fn in_tab_bar(pos: Pos2) -> bool {
        (32.0..68.0).contains(&pos.y)
    }

    fn titles_drawn(ctx: &Context, app: &mut SilkApp, title: &str) -> Vec<Pos2> {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WIDE)),
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| app.show(ui));
        let mut found: Vec<Pos2> = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                eframe::egui::Shape::Text(text)
                    if text.galley.text() == title && in_tab_bar(text.pos) =>
                {
                    Some(text.pos)
                }
                _ => None,
            })
            .collect();
        output.drop_without_applying_deltas();
        found.sort_by(|a, b| a.x.total_cmp(&b.x));
        found
    }

    #[test]
    fn splitting_copies_the_tab_into_a_new_group_on_the_right_that_has_the_keyboard() {
        let dir = TempDir::new("split-copy");
        let (ctx, mut app) = split_app(&dir, &["a.txt"]);
        assert!(app.other.is_some());
        assert!(app.other_on_left);
        assert_eq!(active_text(&app), "a.txt");
        assert_eq!(other_text(&app), "a.txt");
        let ids = (
            app.workspace.active().id(),
            app.other.as_ref().unwrap().active().id(),
        );
        assert_ne!(ids.0, ids.1);

        wide(&ctx, &mut app, vec![Event::Text("x".into())]);
        assert_eq!(active_text(&app), "xa.txt");
        assert_eq!(other_text(&app), "a.txt");
        let titles = titles_drawn(&ctx, &mut app, "a.txt");
        assert_eq!(titles.len(), 2, "{titles:?}");
        assert!(titles[1].x - titles[0].x >= split::MIN_GROUP);
    }

    #[test]
    fn a_dirty_tab_is_copied_with_its_unsaved_edits() {
        let dir = TempDir::new("split-dirty");
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![dir.write("a.txt", "a.txt")]);
        wide(&ctx, &mut app, vec![]);
        wide(&ctx, &mut app, vec![]);
        edit(&mut app, 0);
        wide(
            &ctx,
            &mut app,
            vec![key_with(Key::Backslash, Modifiers::COMMAND)],
        );
        assert_eq!(active_text(&app), "!a.txt");
        assert!(is_dirty(&app, 0));
        assert!(app.any_dirty());
        assert_eq!(app.dirty_ids().len(), 2);
    }

    #[test]
    fn ctrl_backslash_again_moves_the_keyboard_to_the_other_group_and_back() {
        let dir = TempDir::new("split-focus");
        let (ctx, mut app) = split_app(&dir, &["a.txt"]);
        let right = app.workspace.active().id();
        wide(
            &ctx,
            &mut app,
            vec![key_with(Key::Backslash, Modifiers::COMMAND)],
        );
        wide(&ctx, &mut app, vec![]);
        assert_ne!(app.workspace.active().id(), right);
        assert!(!app.other_on_left);
        wide(&ctx, &mut app, vec![Event::Text("l".into())]);
        assert_eq!(active_text(&app), "la.txt");
        assert_eq!(other_text(&app), "a.txt");
        wide(
            &ctx,
            &mut app,
            vec![key_with(Key::Backslash, Modifiers::COMMAND)],
        );
        assert_eq!(app.workspace.active().id(), right);
        assert!(app.other.is_some());
    }

    #[test]
    fn clicking_in_the_other_group_gives_it_the_keyboard() {
        let dir = TempDir::new("split-click");
        let (ctx, mut app) = split_app(&dir, &["a.txt"]);
        let right = app.workspace.active().id();
        let left_title = titles_drawn(&ctx, &mut app, "a.txt")[0];
        click_wide(&ctx, &mut app, Pos2::new(left_title.x + 40.0, 300.0));
        assert_ne!(app.workspace.active().id(), right);
        wide(&ctx, &mut app, vec![Event::Text("l".into())]);
        assert_eq!(active_text(&app), "la.txt");
        assert_eq!(other_text(&app), "a.txt");
    }

    #[test]
    fn clicking_a_tab_in_the_other_group_focuses_that_group() {
        let dir = TempDir::new("split-tab-click");
        let (ctx, mut app) = split_app(&dir, &["a.txt"]);
        let right = app.workspace.active().id();
        let left_title = titles_drawn(&ctx, &mut app, "a.txt")[0];
        click_wide(
            &ctx,
            &mut app,
            Pos2::new(left_title.x + 4.0, left_title.y + 4.0),
        );
        assert_ne!(app.workspace.active().id(), right);
    }

    #[test]
    fn closing_the_last_tab_of_a_group_closes_the_group() {
        let dir = TempDir::new("split-close");
        let (ctx, mut app) = split_app(&dir, &["a.txt"]);
        let left = app.other.as_ref().unwrap().active().id();
        wide(&ctx, &mut app, vec![key_with(Key::W, Modifiers::COMMAND)]);
        assert!(app.other.is_none());
        assert_eq!(app.workspace.active().id(), left);
        assert_eq!(app.workspace.tabs().len(), 1);
        wide(&ctx, &mut app, vec![]);
        assert_eq!(titles_drawn(&ctx, &mut app, "a.txt").len(), 1);
    }

    #[test]
    fn a_group_with_other_tabs_only_loses_the_closed_one() {
        let dir = TempDir::new("split-close-one");
        let (ctx, mut app) = split_app(&dir, &["a.txt", "b.txt"]);
        // The copy holds b.txt; open a.txt there too, then close it again.
        app.open_path(dir.path().join("a.txt"));
        assert_eq!(app.workspace.tabs().len(), 2);
        wide(&ctx, &mut app, vec![key_with(Key::W, Modifiers::COMMAND)]);
        assert!(app.other.is_some());
        assert_eq!(app.workspace.tabs().len(), 1);
    }

    #[test]
    fn a_file_the_other_group_shows_is_focused_there_not_opened_twice() {
        let dir = TempDir::new("split-open");
        let (ctx, mut app) = split_app(&dir, &["a.txt"]);
        let b = dir.write("b.txt", "b.txt");
        app.open_path(b.clone());
        assert_eq!(app.workspace.tabs().len(), 2);
        // The keyboard moves left, where only a.txt is open.
        wide(
            &ctx,
            &mut app,
            vec![key_with(Key::Backslash, Modifiers::COMMAND)],
        );
        assert_eq!(app.workspace.tabs().len(), 1);
        app.open_path(b);
        assert_eq!(app.workspace.tabs().len(), 2);
        assert_eq!(app.workspace.active().title(), "b.txt");
        assert_eq!(app.other.as_ref().unwrap().tabs().len(), 1);
    }

    #[test]
    fn saving_refreshes_a_clean_copy_but_not_an_edited_one() {
        let dir = TempDir::new("split-save");
        let (ctx, mut app) = split_app(&dir, &["a.txt"]);
        wide(&ctx, &mut app, vec![Event::Text("x".into())]);
        wide(&ctx, &mut app, vec![key_with(Key::S, Modifiers::COMMAND)]);
        assert_eq!(contents(&dir, "a.txt"), "xa.txt");
        assert_eq!(other_text(&app), "xa.txt");
        assert!(!app.other.as_ref().unwrap().any_dirty());

        // Now the copy on the left has edits of its own: a save on the right
        // leaves them alone.
        wide(
            &ctx,
            &mut app,
            vec![key_with(Key::Backslash, Modifiers::COMMAND)],
        );
        wide(&ctx, &mut app, vec![Event::Text("l".into())]);
        wide(
            &ctx,
            &mut app,
            vec![key_with(Key::Backslash, Modifiers::COMMAND)],
        );
        wide(&ctx, &mut app, vec![Event::Text("r".into())]);
        wide(&ctx, &mut app, vec![key_with(Key::S, Modifiers::COMMAND)]);
        assert_eq!(contents(&dir, "a.txt"), "xra.txt");
        assert_eq!(other_text(&app), "lxa.txt");
        assert!(app.other.as_ref().unwrap().any_dirty());
    }

    #[test]
    fn quitting_asks_about_the_unsaved_tabs_of_both_groups() {
        let dir = TempDir::new("split-quit");
        let (ctx, mut app) = split_app(&dir, &["a.txt"]);
        wide(&ctx, &mut app, vec![Event::Text("x".into())]);
        wide(
            &ctx,
            &mut app,
            vec![key_with(Key::Backslash, Modifiers::COMMAND)],
        );
        wide(&ctx, &mut app, vec![Event::Text("y".into())]);
        assert!(request_close(&ctx, &mut app));
        assert!(app.prompt.as_ref().is_some_and(Prompt::is_quit));
        app.resolve_prompt(&ctx, Choice::Discard);
        assert!(
            app.prompt.is_some(),
            "the second group's tab is still asked about"
        );
        app.resolve_prompt(&ctx, Choice::Discard);
        assert!(app.prompt.is_none());
        assert!(app.quit_approved);
    }

    #[test]
    fn a_rename_and_a_delete_reach_the_tabs_of_both_groups() {
        let dir = TempDir::new("split-rename");
        let (ctx, mut app) = split_app(&dir, &["a.txt"]);
        let root = fs::canonicalize(dir.path()).unwrap();
        let old = root.join("a.txt");
        let new = root.join("c.txt");
        fs::rename(&old, &new).unwrap();
        app.workspace.relocate(&old, &new);
        app.other.as_mut().unwrap().relocate(&old, &new);
        assert_eq!(app.workspace.active().title(), "c.txt");
        assert_eq!(app.other.as_ref().unwrap().active().title(), "c.txt");
        wide(&ctx, &mut app, vec![]);
        assert_eq!(titles_drawn(&ctx, &mut app, "c.txt").len(), 2);
    }

    #[test]
    fn the_file_dialog_asks_about_unsaved_tabs_in_both_groups() {
        let dir = TempDir::new("split-delete-warning");
        let (ctx, mut app) = split_app(&dir, &["a.txt"]);
        wide(&ctx, &mut app, vec![Event::Text("x".into())]);
        wide(
            &ctx,
            &mut app,
            vec![key_with(Key::Backslash, Modifiers::COMMAND)],
        );
        wide(&ctx, &mut app, vec![Event::Text("y".into())]);
        let root = fs::canonicalize(dir.path()).unwrap();
        let titles = app.unsaved_titles_under(&root);
        assert_eq!(titles, ["a.txt"; 2]);
    }

    #[test]
    fn a_window_too_narrow_for_two_groups_cannot_split_and_shows_one_group() {
        let dir = TempDir::new("split-narrow");
        let ctx = Context::default();
        let mut app = SilkApp::new(&ctx, vec![dir.write("a.txt", "a.txt")]);
        let small = vec2(480.0, 320.0);
        frame_in(&ctx, &mut app, small, vec![]);
        frame_in(
            &ctx,
            &mut app,
            small,
            vec![key_with(Key::Backslash, Modifiers::COMMAND)],
        );
        assert!(app.other.is_none());

        // A split made in a wide window stays, but only one group is drawn
        // when the window shrinks, and it comes back when it grows.
        wide(&ctx, &mut app, vec![]);
        wide(
            &ctx,
            &mut app,
            vec![key_with(Key::Backslash, Modifiers::COMMAND)],
        );
        assert!(app.other.is_some());
        frame_in(&ctx, &mut app, small, vec![]);
        frame_in(&ctx, &mut app, small, vec![]);
        assert_eq!(app.shown_sides(), [Side::Focused]);
        wide(&ctx, &mut app, vec![]);
        wide(&ctx, &mut app, vec![]);
        assert_eq!(app.shown_sides().len(), 2);
    }

    #[test]
    fn the_split_layout_keeps_labels_apart_and_inside_the_window() {
        let dir = TempDir::new("split-overlap");
        let (ctx, mut app) = split_app(&dir, &["a.txt", "b.txt"]);
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WIDE)),
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| app.show(ui));
        let mut rects = Vec::new();
        for clipped in &output.shapes {
            if let eframe::egui::Shape::Text(text) = &clipped.shape {
                let label = text.galley.text();
                if (label == "a.txt" || label == "b.txt") && in_tab_bar(text.pos) {
                    rects.push(Rect::from_min_size(text.pos, text.galley.size()));
                }
            }
        }
        output.drop_without_applying_deltas();
        assert_eq!(
            rects.len(),
            3,
            "two tabs on the left, the copy on the right"
        );
        for (i, a) in rects.iter().enumerate() {
            assert!(a.right() <= WIDE.x, "{a:?}");
            for b in &rects[i + 1..] {
                assert!(!a.intersects(*b), "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn dragging_the_divider_resizes_the_groups_within_their_minimum() {
        let dir = TempDir::new("split-drag");
        let (ctx, mut app) = split_app(&dir, &["a.txt"]);
        wide(&ctx, &mut app, vec![]);
        let line = ctx.read_response(split::divider_id()).expect("drawn").rect;
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: eframe::egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let from = line.center();
        wide(&ctx, &mut app, vec![Event::PointerMoved(from)]);
        wide(&ctx, &mut app, vec![button(from, true)]);
        let to = Pos2::new(from.x - 200.0, from.y);
        wide(&ctx, &mut app, vec![Event::PointerMoved(to)]);
        wide(&ctx, &mut app, vec![Event::PointerMoved(to)]);
        wide(&ctx, &mut app, vec![button(to, false)]);
        assert!(
            app.split_ratio < split::DEFAULT_RATIO,
            "{}",
            app.split_ratio
        );

        // Far past the left edge: the left group still keeps its minimum.
        let far = Pos2::new(0.0, from.y);
        let line = ctx.read_response(split::divider_id()).unwrap().rect;
        wide(&ctx, &mut app, vec![Event::PointerMoved(line.center())]);
        wide(&ctx, &mut app, vec![button(line.center(), true)]);
        wide(&ctx, &mut app, vec![Event::PointerMoved(far)]);
        wide(&ctx, &mut app, vec![Event::PointerMoved(far)]);
        wide(&ctx, &mut app, vec![button(far, false)]);
        let titles = titles_drawn(&ctx, &mut app, "a.txt");
        assert!(titles[1].x - titles[0].x >= split::MIN_GROUP, "{titles:?}");
    }

    #[test]
    fn the_smallest_window_with_every_surface_open_keeps_labels_apart_and_inside() {
        use eframe::egui::Shape;
        let dir = TempDir::new("smallest-all");
        dir.write("alpha.txt", "alpha");
        dir.write("beta.txt", "beta");
        let ctx = Context::default();
        let mut app = SilkApp::new(
            &ctx,
            vec![dir.path().to_path_buf(), dir.path().join("alpha.txt")],
        );
        let window = Rect::from_min_size(Pos2::ZERO, vec2(480.0, 320.0));
        let mut frame = |events: Vec<Event>| {
            let input = RawInput {
                screen_rect: Some(window),
                events,
                ..Default::default()
            };
            let output = ctx.run_ui(input, |ui| app.show(ui));
            let mut labels = Vec::new();
            for clipped in &output.shapes {
                if let Shape::Text(text) = &clipped.shape {
                    let rect = text.galley.rect.translate(text.pos.to_vec2());
                    let visible = rect.intersect(clipped.clip_rect);
                    if !text.galley.text().trim().is_empty() && visible.is_positive() {
                        labels.push((text.galley.text().to_string(), visible));
                    }
                }
            }
            output.drop_without_applying_deltas();
            labels
        };
        frame(vec![]);
        frame(vec![key_with(Key::Backtick, Modifiers::COMMAND)]);
        frame(vec![key_with(Key::F, Modifiers::COMMAND)]);
        frame(vec![key_with(Key::Backslash, Modifiers::COMMAND)]);
        frame(vec![]);
        let labels = frame(vec![]);
        for expected in ["beta.txt", "Find", "Ln 1, Col 1"] {
            assert!(
                labels.iter().any(|(name, _)| name == expected),
                "{expected} was not drawn: {labels:?}"
            );
        }
        for (a, (name_a, rect_a)) in labels.iter().enumerate() {
            assert!(
                window.contains_rect(*rect_a),
                "{name_a} leaves the window: {rect_a:?}"
            );
            for (name_b, rect_b) in &labels[a + 1..] {
                assert!(
                    !rect_a.intersects(*rect_b),
                    "{name_a} overlaps {name_b}: {rect_a:?} {rect_b:?}"
                );
            }
        }
        assert!(app.other.is_none(), "a window this narrow cannot split");
    }
}
