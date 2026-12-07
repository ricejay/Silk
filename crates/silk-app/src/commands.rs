use eframe::egui::{Context, Key, KeyboardShortcut, Modifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    NewFile,
    OpenFile,
    OpenFolder,
    Save,
    SaveAs,
    CloseTab,
    NextTab,
    PreviousTab,
    ToggleSidebar,
    ToggleBottomPanel,
    SplitEditor,
    Find,
    Replace,
    IncreaseFontSize,
    DecreaseFontSize,
    ResetFontSize,
    ShowCommands,
}

impl Command {
    /// The commands the palette lists, in menu order. It leaves out the
    /// palette itself.
    pub const PALETTE: [Command; 16] = [
        Command::NewFile,
        Command::OpenFile,
        Command::OpenFolder,
        Command::Save,
        Command::SaveAs,
        Command::CloseTab,
        Command::Find,
        Command::Replace,
        Command::ToggleSidebar,
        Command::ToggleBottomPanel,
        Command::SplitEditor,
        Command::IncreaseFontSize,
        Command::DecreaseFontSize,
        Command::ResetFontSize,
        Command::NextTab,
        Command::PreviousTab,
    ];

    /// The name shown in menus and in the palette.
    pub const fn label(self) -> &'static str {
        match self {
            Command::NewFile => "New File",
            Command::OpenFile => "Open File...",
            Command::OpenFolder => "Open Folder...",
            Command::Save => "Save",
            Command::SaveAs => "Save As...",
            Command::CloseTab => "Close Tab",
            Command::NextTab => "Next Tab",
            Command::PreviousTab => "Previous Tab",
            Command::ToggleSidebar => "Toggle Sidebar",
            Command::ToggleBottomPanel => "Toggle Bottom Panel",
            Command::SplitEditor => "Split Editor",
            Command::Find => "Find",
            Command::Replace => "Replace",
            Command::IncreaseFontSize => "Increase Font Size",
            Command::DecreaseFontSize => "Decrease Font Size",
            Command::ResetFontSize => "Reset Font Size",
            Command::ShowCommands => "Command Palette...",
        }
    }
}

const COMMAND: Modifiers = Modifiers::COMMAND;
const COMMAND_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

/// Shortcuts with Shift come first: a Shift-less shortcut also matches
/// when Shift is held, so the specific ones must claim the key press first.
const KEYMAP: [(KeyboardShortcut, Command); 18] = [
    (
        KeyboardShortcut::new(COMMAND_SHIFT, Key::S),
        Command::SaveAs,
    ),
    (
        KeyboardShortcut::new(COMMAND_SHIFT, Key::O),
        Command::OpenFolder,
    ),
    (
        KeyboardShortcut::new(COMMAND_SHIFT, Key::Tab),
        Command::PreviousTab,
    ),
    (
        KeyboardShortcut::new(COMMAND_SHIFT, Key::P),
        Command::ShowCommands,
    ),
    (KeyboardShortcut::new(COMMAND, Key::F), Command::Find),
    (KeyboardShortcut::new(COMMAND, Key::R), Command::Replace),
    (KeyboardShortcut::new(COMMAND, Key::N), Command::NewFile),
    (KeyboardShortcut::new(COMMAND, Key::O), Command::OpenFile),
    (KeyboardShortcut::new(COMMAND, Key::S), Command::Save),
    (KeyboardShortcut::new(COMMAND, Key::W), Command::CloseTab),
    (KeyboardShortcut::new(COMMAND, Key::Tab), Command::NextTab),
    (
        KeyboardShortcut::new(COMMAND, Key::B),
        Command::ToggleSidebar,
    ),
    (
        KeyboardShortcut::new(COMMAND, Key::Backtick),
        Command::ToggleBottomPanel,
    ),
    (
        KeyboardShortcut::new(COMMAND, Key::Backslash),
        Command::SplitEditor,
    ),
    (
        KeyboardShortcut::new(COMMAND, Key::Equals),
        Command::IncreaseFontSize,
    ),
    (
        KeyboardShortcut::new(COMMAND, Key::Plus),
        Command::IncreaseFontSize,
    ),
    (
        KeyboardShortcut::new(COMMAND, Key::Minus),
        Command::DecreaseFontSize,
    ),
    (
        KeyboardShortcut::new(COMMAND, Key::Num0),
        Command::ResetFontSize,
    ),
];

pub fn shortcut(command: Command) -> Option<KeyboardShortcut> {
    KEYMAP
        .iter()
        .find(|(_, mapped)| *mapped == command)
        .map(|&(shortcut, _)| shortcut)
}

/// Takes the pressed command shortcuts out of this frame's input.
pub fn consume(ctx: &Context) -> Vec<Command> {
    ctx.input_mut(|input| {
        KEYMAP
            .iter()
            .filter(|(shortcut, _)| input.consume_shortcut(shortcut))
            .map(|&(_, command)| command)
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Event, Pos2, RawInput, Rect, vec2};

    use super::*;

    fn press(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn commands_for(event: Event) -> Vec<Command> {
        let ctx = Context::default();
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(100.0, 100.0))),
            events: vec![event],
            ..Default::default()
        };
        let mut found = Vec::new();
        ctx.run_ui(input, |ui| found = consume(ui.ctx()))
            .drop_without_applying_deltas();
        found
    }

    #[test]
    fn the_palette_lists_every_command_with_a_shortcut_once_except_itself() {
        let mut listed: Vec<Command> = Command::PALETTE.to_vec();
        let mut mapped: Vec<Command> = KEYMAP
            .iter()
            .map(|&(_, command)| command)
            .filter(|&command| command != Command::ShowCommands)
            .collect();
        mapped.dedup();
        let key = |command: &Command| command.label();
        listed.sort_by_key(key);
        mapped.sort_by_key(key);
        mapped.dedup();
        assert_eq!(listed, mapped);
        let mut labels = Command::PALETTE.map(Command::label).to_vec();
        labels.sort_unstable();
        labels.dedup();
        assert_eq!(labels.len(), Command::PALETTE.len(), "labels are unique");
    }

    #[test]
    fn shortcuts_map_to_commands() {
        assert_eq!(commands_for(press(Key::S, COMMAND)), [Command::Save]);
        assert_eq!(commands_for(press(Key::N, COMMAND)), [Command::NewFile]);
        assert_eq!(
            commands_for(press(Key::B, COMMAND)),
            [Command::ToggleSidebar]
        );
        assert_eq!(
            commands_for(press(Key::Backtick, COMMAND)),
            [Command::ToggleBottomPanel]
        );
        assert_eq!(commands_for(press(Key::Tab, COMMAND)), [Command::NextTab]);
        assert_eq!(
            commands_for(press(Key::P, COMMAND_SHIFT)),
            [Command::ShowCommands]
        );
        assert!(commands_for(press(Key::P, COMMAND)).is_empty());
        assert_eq!(commands_for(press(Key::F, COMMAND)), [Command::Find]);
        assert_eq!(commands_for(press(Key::R, COMMAND)), [Command::Replace]);
        assert_eq!(
            commands_for(press(Key::Equals, COMMAND)),
            [Command::IncreaseFontSize]
        );
        assert_eq!(
            commands_for(press(Key::Plus, COMMAND)),
            [Command::IncreaseFontSize]
        );
        assert_eq!(
            commands_for(press(Key::Minus, COMMAND)),
            [Command::DecreaseFontSize]
        );
        assert_eq!(
            commands_for(press(Key::Num0, COMMAND)),
            [Command::ResetFontSize]
        );
    }

    #[test]
    fn shift_selects_the_specific_command_only() {
        assert_eq!(
            commands_for(press(Key::S, COMMAND_SHIFT)),
            [Command::SaveAs]
        );
        assert_eq!(
            commands_for(press(Key::O, COMMAND_SHIFT)),
            [Command::OpenFolder]
        );
        assert_eq!(
            commands_for(press(Key::Tab, COMMAND_SHIFT)),
            [Command::PreviousTab]
        );
    }

    #[test]
    fn plain_keys_are_not_commands() {
        assert!(commands_for(press(Key::S, Modifiers::NONE)).is_empty());
    }
}
