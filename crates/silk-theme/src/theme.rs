use crate::color::Color;
use crate::document::{Document, Section};
use crate::error::ThemeError;
use crate::groups::{ColorGroup, StatusColors, SyntaxColors, TerminalColors, UiColors};

/// Minimum WCAG contrast ratio for normal text.
const MIN_CONTRAST: f64 = 4.5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theme {
    pub name: String,
    pub ui: UiColors,
    pub syntax: SyntaxColors,
    pub status: StatusColors,
    pub terminal: TerminalColors,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ContrastWarning {
    pub label: String,
    pub ratio: f64,
}

impl Default for Theme {
    fn default() -> Self {
        Self::mocha_dark()
    }
}

impl Theme {
    /// Reads a theme file. Missing keys fall back to the `base` theme
    /// (the default theme unless `[theme] base` names another: `"dark"`,
    /// `"light"`, `"mocha-dark"`, `"mocha-light"`, `"obsidian-dark"` or
    /// `"obsidian-light"`); unknown keys are errors.
    pub fn parse(text: &str) -> Result<Self, ThemeError> {
        let document = Document::parse(text)?;
        let mut theme = base_theme(&document)?;
        theme.name = "Custom".to_string();
        for section in &document.sections {
            match section.name.as_str() {
                "theme" => apply_meta(&mut theme, section)?,
                UiColors::SECTION => apply_colors(&mut theme.ui, section)?,
                SyntaxColors::SECTION => apply_colors(&mut theme.syntax, section)?,
                StatusColors::SECTION => apply_colors(&mut theme.status, section)?,
                TerminalColors::SECTION => apply_colors(&mut theme.terminal, section)?,
                other => {
                    return Err(ThemeError::new(
                        section.line,
                        format!("unknown section [{other}]"),
                    ));
                }
            }
        }
        Ok(theme)
    }

    /// Complete theme file, usable as a starting point for a custom theme.
    pub fn to_toml(&self) -> String {
        let mut out = format!("[theme]\nname = \"{}\"\n", self.name.replace('"', ""));
        write_colors(&mut out, &self.ui);
        write_colors(&mut out, &self.syntax);
        write_colors(&mut out, &self.status);
        write_colors(&mut out, &self.terminal);
        out
    }

    /// Color pairs that fall below the WCAG minimum for readable text.
    pub fn contrast_warnings(&self) -> Vec<ContrastWarning> {
        let ui = &self.ui;
        let status = &self.status;
        let ui_pairs = [
            ("text on background", ui.text, ui.background),
            (
                "secondary text on background",
                ui.text_secondary,
                ui.background,
            ),
            ("muted text on background", ui.text_muted, ui.background),
            ("accent on background", ui.accent, ui.background),
            ("text on selection", ui.text, ui.selection),
            ("text on line highlight", ui.text, ui.line_highlight),
            ("text on panel", ui.text, ui.panel),
            ("secondary text on panel", ui.text_secondary, ui.panel),
            ("muted text on panel", ui.text_muted, ui.panel),
            ("text on elevated", ui.text, ui.elevated),
            ("text on hover", ui.text, ui.hover),
            ("text on active", ui.text, ui.active),
            ("accent text on accent", ui.accent_text, ui.accent),
            (
                "accent text on accent hover",
                ui.accent_text,
                ui.accent_hover,
            ),
            (
                "accent text on accent pressed",
                ui.accent_text,
                ui.accent_pressed,
            ),
            ("error on background", status.error, ui.background),
            ("warning on background", status.warning, ui.background),
            ("success on background", status.success, ui.background),
            ("info on background", status.info, ui.background),
            ("error on panel", status.error, ui.panel),
            ("warning on panel", status.warning, ui.panel),
            ("debug on background", status.debug, ui.background),
            (
                "disabled text on background",
                ui.disabled_text,
                ui.background,
            ),
            ("disabled text on panel", ui.disabled_text, ui.panel),
            ("text on diff added", ui.text, status.diff_added_bg),
            ("text on diff removed", ui.text, status.diff_removed_bg),
            ("text on diff modified", ui.text, status.diff_modified_bg),
        ]
        .map(|(label, fg, bg)| (label.to_string(), fg, bg));
        let syntax_pairs = self.syntax.entries().into_iter().flat_map(|(key, fg)| {
            [
                (format!("syntax {key} on background"), fg, ui.background),
                (format!("syntax {key} on selection"), fg, ui.selection),
                (
                    format!("syntax {key} on line highlight"),
                    fg,
                    ui.line_highlight,
                ),
                (
                    format!("syntax {key} on diff added"),
                    fg,
                    status.diff_added_bg,
                ),
                (
                    format!("syntax {key} on diff removed"),
                    fg,
                    status.diff_removed_bg,
                ),
                (
                    format!("syntax {key} on diff modified"),
                    fg,
                    status.diff_modified_bg,
                ),
            ]
        });

        ui_pairs
            .into_iter()
            .chain(syntax_pairs)
            .filter_map(|(label, fg, bg)| {
                let ratio = fg.contrast_ratio(bg);
                (ratio < MIN_CONTRAST).then_some(ContrastWarning { label, ratio })
            })
            .collect()
    }
}

fn base_theme(document: &Document) -> Result<Theme, ThemeError> {
    let Some(entry) = document.find("theme", "base") else {
        return Ok(Theme::default());
    };
    match entry.value.as_str() {
        "dark" => Ok(Theme::dark()),
        "light" => Ok(Theme::light()),
        "mocha-dark" => Ok(Theme::mocha_dark()),
        "mocha-light" => Ok(Theme::mocha_light()),
        "obsidian-dark" => Ok(Theme::obsidian_dark()),
        "obsidian-light" => Ok(Theme::obsidian_light()),
        other => Err(ThemeError::new(
            entry.line,
            format!(
                "unknown base \"{other}\" (expected \"dark\", \"light\", \"mocha-dark\", \"mocha-light\", \"obsidian-dark\" or \"obsidian-light\")"
            ),
        )),
    }
}

fn apply_meta(theme: &mut Theme, section: &Section) -> Result<(), ThemeError> {
    for entry in &section.entries {
        match entry.key.as_str() {
            "name" => theme.name = entry.value.clone(),
            "base" => {}
            other => {
                return Err(ThemeError::new(
                    entry.line,
                    format!("unknown key `{other}` in [theme]"),
                ));
            }
        }
    }
    Ok(())
}

fn apply_colors<G: ColorGroup>(group: &mut G, section: &Section) -> Result<(), ThemeError> {
    for entry in &section.entries {
        let color = Color::parse_hex(&entry.value).ok_or_else(|| {
            ThemeError::new(
                entry.line,
                format!("invalid color \"{}\" (expected #rrggbb)", entry.value),
            )
        })?;
        if !group.set(&entry.key, color) {
            return Err(ThemeError::new(
                entry.line,
                format!("unknown key `{}` in [{}]", entry.key, G::SECTION),
            ));
        }
    }
    Ok(())
}

fn write_colors<G: ColorGroup>(out: &mut String, group: &G) {
    out.push_str(&format!("\n[{}]\n", G::SECTION));
    for (key, color) in group.entries() {
        out.push_str(&format!("{key} = \"{}\"\n", color.to_hex()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_builtins() -> [Theme; 6] {
        [
            Theme::dark(),
            Theme::light(),
            Theme::mocha_dark(),
            Theme::mocha_light(),
            Theme::obsidian_dark(),
            Theme::obsidian_light(),
        ]
    }

    fn parse_error(text: &str) -> ThemeError {
        Theme::parse(text).expect_err("theme should be rejected")
    }

    #[test]
    fn mocha_and_silk_dark_meet_every_contrast_check() {
        for theme in [
            Theme::mocha_dark(),
            Theme::mocha_light(),
            Theme::dark(),
            Theme::light(),
        ] {
            let warnings = theme.contrast_warnings();
            assert!(warnings.is_empty(), "{}: {warnings:?}", theme.name);
        }
    }

    #[test]
    fn obsidian_themes_meet_every_contrast_check() {
        for theme in [Theme::obsidian_dark(), Theme::obsidian_light()] {
            let warnings = theme.contrast_warnings();
            assert!(warnings.is_empty(), "{}: {warnings:?}", theme.name);
        }
    }

    #[test]
    fn builtins_lists_every_theme_with_the_default_first() {
        let names: Vec<_> = Theme::builtins().iter().map(|t| t.name.clone()).collect();
        assert_eq!(names[0], Theme::default().name);
        assert_eq!(names.len(), 6);
        let mut unique = names.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), 6, "{names:?}");
    }

    #[test]
    fn obsidian_is_selectable_as_a_base() {
        for (base, expected) in [
            ("obsidian-dark", Theme::obsidian_dark()),
            ("obsidian-light", Theme::obsidian_light()),
        ] {
            let theme =
                Theme::parse(&format!("[theme]\nbase = \"{base}\"\n")).expect("valid theme");
            assert_eq!(theme.ui, expected.ui);
            assert_eq!(theme.syntax, expected.syntax);
            assert_eq!(theme.status, expected.status);
            assert_eq!(theme.terminal, expected.terminal);
        }
    }

    /// Colors the contrast checks forced us to adjust are listed on the
    /// constructors and left out here.
    #[test]
    fn obsidian_surfaces_text_and_status_follow_the_specification() {
        let (dark, light) = (Theme::obsidian_dark(), Theme::obsidian_light());
        let expected = [
            (dark.ui.background, 0x202124),
            (dark.ui.panel, 0x303136),
            (dark.ui.elevated, 0x3A3B41),
            (dark.ui.hover, 0x414249),
            (dark.ui.active, 0x414249),
            (dark.ui.border, 0x494A50),
            (dark.ui.selection, 0x494039),
            (dark.ui.line_highlight, 0x292A2E),
            (dark.ui.text, 0xF4F4F5),
            (dark.ui.text_secondary, 0xC4C4C8),
            (dark.ui.text_muted, 0xA7A8AE),
            (dark.ui.disabled_text, 0xB1B1B6),
            (dark.ui.accent, 0xF2B880),
            (dark.ui.accent_hover, 0xFFD0A0),
            (dark.ui.accent_pressed, 0xDFA36D),
            (dark.ui.accent_text, 0x302216),
            (dark.status.error, 0xFF928E),
            (dark.status.warning, 0xF2C477),
            (dark.status.success, 0xA8D5A0),
            (dark.status.info, 0xA5C9E8),
            (dark.status.debug, 0xD0B0E8),
            (dark.status.diff_added_bg, 0x293D31),
            (dark.status.diff_removed_bg, 0x482D30),
            (dark.status.diff_modified_bg, 0x443A29),
            (light.ui.background, 0xF5F3EF),
            (light.ui.panel, 0xE7E3DC),
            (light.ui.elevated, 0xFFFDF9),
            (light.ui.hover, 0xDDD8D0),
            (light.ui.active, 0xDDD8D0),
            (light.ui.border, 0xC8C3BA),
            (light.ui.selection, 0xE8D6C1),
            (light.ui.line_highlight, 0xEDEAE4),
            (light.ui.text, 0x242424),
            (light.ui.text_secondary, 0x505057),
            (light.ui.accent_hover, 0x8F592C),
            (light.ui.accent_pressed, 0x754722),
            (light.ui.accent_text, 0xFFFFFF),
            (light.status.error, 0xB4232D),
            (light.status.warning, 0x865500),
            (light.status.success, 0x28713D),
            (light.status.info, 0x285F8F),
            (light.status.debug, 0x76509B),
            (light.status.diff_added_bg, 0xDCEBDD),
            (light.status.diff_removed_bg, 0xF5DEDF),
            (light.status.diff_modified_bg, 0xF0E4C9),
        ];
        for (actual, value) in expected {
            assert_eq!(actual, Color::hex(value), "expected {value:06X}");
        }
    }

    #[test]
    fn cursor_accent_and_selection_stay_visible_in_every_builtin() {
        for theme in all_builtins() {
            let ui = &theme.ui;
            let checks = [
                ("cursor on background", ui.cursor, ui.background, 3.0),
                (
                    "cursor on line highlight",
                    ui.cursor,
                    ui.line_highlight,
                    3.0,
                ),
                ("accent on panel", ui.accent, ui.panel, 3.0),
                (
                    "selection against background",
                    ui.selection,
                    ui.background,
                    1.15,
                ),
            ];
            for (label, fg, bg, minimum) in checks {
                let ratio = fg.contrast_ratio(bg);
                assert!(ratio >= minimum, "{}: {label} {ratio:.2}", theme.name);
            }
        }
    }

    #[test]
    fn diff_overlays_and_disabled_text_are_contrast_checked() {
        let theme = Theme::parse(
            "[theme]\nbase = \"obsidian-dark\"\n\n[ui]\ndisabled_text = \"#202124\"\n\n[status]\ndiff_added_bg = \"#F4F4F5\"\n",
        )
        .expect("valid theme");
        let labels: Vec<_> = theme
            .contrast_warnings()
            .into_iter()
            .map(|w| w.label)
            .collect();
        for expected in [
            "disabled text on background",
            "text on diff added",
            "syntax keyword on diff added",
        ] {
            assert!(labels.contains(&expected.to_string()), "{labels:?}");
        }
    }

    #[test]
    fn new_tokens_can_be_overridden_by_name() {
        let theme = Theme::parse(
            "[ui]\ndisabled_text = \"#010203\"\n\n[status]\ndebug = \"#040506\"\ndiff_modified_bg = \"#070809\"\n",
        )
        .expect("valid theme");
        assert_eq!(theme.ui.disabled_text, Color::rgb(1, 2, 3));
        assert_eq!(theme.status.debug, Color::rgb(4, 5, 6));
        assert_eq!(theme.status.diff_modified_bg, Color::rgb(7, 8, 9));
        assert_eq!(theme.status.error, Theme::default().status.error);
    }

    /// Silk Light predates the selection, line-highlight and status checks.
    #[test]
    fn silk_light_meets_the_original_text_checks() {
        let original =
            |label: &str| label.ends_with("on background") || label.starts_with("text on");
        let warnings: Vec<_> = Theme::light()
            .contrast_warnings()
            .into_iter()
            .filter(|warning| original(&warning.label))
            .collect();
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn exported_theme_parses_back_identically() {
        for theme in all_builtins() {
            assert_eq!(Theme::parse(&theme.to_toml()), Ok(theme));
        }
    }

    #[test]
    fn partial_theme_inherits_from_its_base() {
        let theme = Theme::parse(
            "[theme]\nname = \"Mine\"\nbase = \"light\"\n\n[ui]\naccent = \"#FF0000\"\n",
        )
        .expect("valid theme");
        assert_eq!(theme.name, "Mine");
        assert_eq!(theme.ui.accent, Color::rgb(255, 0, 0));
        assert_eq!(theme.ui.background, Theme::light().ui.background);
        assert_eq!(theme.syntax, Theme::light().syntax);
    }

    #[test]
    fn empty_file_is_the_default_theme_named_custom() {
        let theme = Theme::parse("").expect("valid theme");
        assert_eq!(theme.name, "Custom");
        assert_eq!(theme.ui, Theme::default().ui);
    }

    #[test]
    fn mocha_is_the_default_and_selectable_as_a_base() {
        assert_eq!(Theme::default(), Theme::mocha_dark());
        let theme = Theme::parse("[theme]\nbase = \"mocha-light\"\n").expect("valid theme");
        assert_eq!(theme.ui, Theme::mocha_light().ui);
        assert_eq!(theme.status, Theme::mocha_light().status);
    }

    #[test]
    fn terminal_colors_can_be_overridden_by_name() {
        let theme = Theme::parse("[terminal]\nbright_cyan = \"#010203\"\n").expect("valid theme");
        assert_eq!(theme.terminal.ansi[14], Color::rgb(1, 2, 3));
        assert_eq!(theme.terminal.ansi[0], Theme::default().terminal.ansi[0]);
    }

    #[test]
    fn comments_are_allowed_everywhere() {
        let text = "# my theme\n[ui] # colors\ntext = \"#FFFFFF\" # white\n";
        assert_eq!(
            Theme::parse(text).expect("valid theme").ui.text,
            Color::rgb(255, 255, 255)
        );
    }

    #[test]
    fn rejects_typos_with_the_offending_line() {
        let unknown_key = parse_error("[ui]\nbackgroud = \"#000000\"\n");
        assert_eq!(unknown_key.line, 2);
        assert!(unknown_key.message.contains("backgroud"));

        let bad_color = parse_error("[ui]\n\ntext = \"red\"\n");
        assert_eq!(bad_color.line, 3);
        assert!(bad_color.message.contains("invalid color"));

        assert_eq!(parse_error("[ui]\n\n[colors]\n").line, 3);
        assert_eq!(parse_error("[theme]\nbase = \"blue\"\n").line, 2);
        assert_eq!(parse_error("[theme]\nauthor = \"me\"\n").line, 2);
        assert_eq!(parse_error("text = \"#FFFFFF\"\n").line, 1);
    }

    #[test]
    fn flags_unreadable_color_pairs() {
        let theme = Theme::parse("[ui]\ntext = \"#1E293B\"\n").expect("valid theme");
        let labels: Vec<_> = theme
            .contrast_warnings()
            .into_iter()
            .map(|w| w.label)
            .collect();
        assert!(
            labels.contains(&"text on background".to_string()),
            "{labels:?}"
        );
    }
}
