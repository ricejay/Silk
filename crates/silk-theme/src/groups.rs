use crate::color::Color;

/// A named set of colors that maps to one `[section]` of a theme file.
pub(crate) trait ColorGroup {
    const SECTION: &'static str;

    fn entries(&self) -> Vec<(&'static str, Color)>;

    /// Returns `false` when `key` does not belong to this group.
    fn set(&mut self, key: &str, color: Color) -> bool;
}

macro_rules! color_group {
    ($name:ident, $section:literal, [$($field:ident),+ $(,)?]) => {
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub struct $name {
            $(pub $field: Color,)+
        }

        impl ColorGroup for $name {
            const SECTION: &'static str = $section;

            fn entries(&self) -> Vec<(&'static str, Color)> {
                vec![$((stringify!($field), self.$field)),+]
            }

            fn set(&mut self, key: &str, color: Color) -> bool {
                $(
                    if key == stringify!($field) {
                        self.$field = color;
                        return true;
                    }
                )+
                false
            }
        }
    };
}

color_group!(
    UiColors,
    "ui",
    [
        background,
        panel,
        elevated,
        hover,
        active,
        border,
        text,
        text_secondary,
        text_muted,
        disabled_text,
        accent,
        accent_hover,
        accent_pressed,
        accent_text,
        selection,
        cursor,
        line_highlight
    ]
);

color_group!(
    StatusColors,
    "status",
    [
        error,
        warning,
        success,
        info,
        debug,
        diff_added_bg,
        diff_removed_bg,
        diff_modified_bg
    ]
);

color_group!(
    SyntaxColors,
    "syntax",
    [
        keyword, string, comment, function, type_name, number, constant, attribute, macro_name,
        operator
    ]
);

const ANSI_NAMES: [&str; 16] = [
    "black",
    "red",
    "green",
    "yellow",
    "blue",
    "magenta",
    "cyan",
    "white",
    "bright_black",
    "bright_red",
    "bright_green",
    "bright_yellow",
    "bright_blue",
    "bright_magenta",
    "bright_cyan",
    "bright_white",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalColors {
    pub ansi: [Color; 16],
}

impl ColorGroup for TerminalColors {
    const SECTION: &'static str = "terminal";

    fn entries(&self) -> Vec<(&'static str, Color)> {
        ANSI_NAMES.iter().copied().zip(self.ansi).collect()
    }

    fn set(&mut self, key: &str, color: Color) -> bool {
        let Some(index) = ANSI_NAMES.iter().position(|name| *name == key) else {
            return false;
        };
        self.ansi[index] = color;
        true
    }
}
