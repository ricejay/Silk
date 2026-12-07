//! Settings that survive a restart: the selected theme and the editor text size.
//!
//! The file is `settings.toml` in Silk's folder inside the system config
//! folder (`%APPDATA%\silk` on Windows, `~/Library/Application Support/silk`
//! on macOS, `$XDG_CONFIG_HOME/silk` or `~/.config/silk` elsewhere):
//!
//! ```toml
//! version = 1
//! theme = "Obsidian Dark"          # a built-in theme, by name
//! theme_file = "C:\\themes\\x.toml" # or a theme file; wins over `theme`
//! editor_font_size = 16            # 8 to 32; left out when it is the default
//! ```
//!
//! A missing, unreadable, malformed or newer file means defaults. Unknown
//! keys and bad lines are ignored. Silk only ever writes this one file.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::fonts;

const VERSION: u32 = 1;
const FILE_NAME: &str = "settings.toml";

#[derive(Clone, Debug, Default, PartialEq)]
pub enum ThemeChoice {
    /// The default theme (Mocha Dark).
    #[default]
    Default,
    BuiltIn(String),
    File(PathBuf),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub theme: ThemeChoice,
    pub editor_font_size: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::default(),
            editor_font_size: fonts::EDITOR_SIZE_DEFAULT,
        }
    }
}

impl Settings {
    pub fn parse(text: &str) -> Self {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut version = None;
        let (mut theme, mut theme_file) = (None, None);
        let mut font_size = None;
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "version" => version = value.parse::<u32>().ok(),
                "theme" => theme = unquote(value),
                "theme_file" => theme_file = unquote(value),
                "editor_font_size" => font_size = number(value),
                _ => {}
            }
        }
        if version != Some(VERSION) {
            return Self::default();
        }
        let theme = match (theme_file, theme) {
            (Some(path), _) if !path.is_empty() => ThemeChoice::File(PathBuf::from(path)),
            (_, Some(name)) if !name.is_empty() => ThemeChoice::BuiltIn(name),
            _ => ThemeChoice::Default,
        };
        let editor_font_size = font_size
            .map(fonts::clamp_editor_size)
            .unwrap_or(fonts::EDITOR_SIZE_DEFAULT);
        Self {
            theme,
            editor_font_size,
        }
    }

    pub fn to_text(&self) -> String {
        let mut out = format!("version = {VERSION}\n");
        match &self.theme {
            ThemeChoice::Default => {}
            ThemeChoice::BuiltIn(name) => out.push_str(&format!("theme = {}\n", quote(name))),
            ThemeChoice::File(path) => out.push_str(&format!(
                "theme_file = {}\n",
                quote(&path.to_string_lossy())
            )),
        }
        if self.editor_font_size != fonts::EDITOR_SIZE_DEFAULT {
            out.push_str(&format!("editor_font_size = {}\n", self.editor_font_size));
        }
        out
    }

    /// Reads the file; anything wrong with it gives the defaults.
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    /// Writes `path` through a temporary sibling and a rename, creating the
    /// folder if needed. No other file is touched.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let temp = path.with_extension("toml.tmp");
        fs::write(&temp, self.to_text())?;
        fs::rename(&temp, path).inspect_err(|_| {
            let _ = fs::remove_file(&temp);
        })
    }
}

/// Where this system keeps the settings file, if it can be worked out.
pub fn default_path() -> Option<PathBuf> {
    path_for(std::env::consts::OS, |name| std::env::var_os(name))
}

fn path_for(os: &str, env: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let absolute = |name: &str| env(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let base = match os {
        "windows" => absolute("APPDATA")?,
        "macos" => absolute("HOME")?
            .join("Library")
            .join("Application Support"),
        _ => absolute("XDG_CONFIG_HOME").or_else(|| absolute("HOME").map(|h| h.join(".config")))?,
    };
    Some(base.join("silk").join(FILE_NAME))
}

/// A number, with an optional trailing `# comment`.
fn number(value: &str) -> Option<f32> {
    value.split('#').next()?.trim().parse().ok()
}

fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The text inside a double-quoted value; `None` if it is not one.
fn unquote(value: &str) -> Option<String> {
    let inner = value.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = inner.chars();
    loop {
        match chars.next()? {
            '"' => {
                let rest = chars.as_str().trim();
                return (rest.is_empty() || rest.starts_with('#')).then_some(out);
            }
            '\\' => match chars.next()? {
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                _ => return None,
            },
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    fn builtin(name: &str) -> Settings {
        Settings {
            theme: ThemeChoice::BuiltIn(name.to_string()),
            ..Settings::default()
        }
    }

    #[test]
    fn a_built_in_theme_round_trips() {
        let settings = builtin("Obsidian Dark");
        assert_eq!(Settings::parse(&settings.to_text()), settings);
    }

    #[test]
    fn a_theme_file_path_round_trips_with_backslashes_and_quotes() {
        let settings = Settings {
            theme: ThemeChoice::File(PathBuf::from(r#"C:\my "themes"\x.toml"#)),
            ..Settings::default()
        };
        assert_eq!(Settings::parse(&settings.to_text()), settings);
    }

    #[test]
    fn the_default_theme_writes_only_the_version() {
        let text = Settings::default().to_text();
        assert_eq!(text, "version = 1\n");
        assert_eq!(Settings::parse(&text), Settings::default());
    }

    #[test]
    fn the_font_size_round_trips_and_stays_out_of_the_file_at_its_default() {
        let settings = Settings {
            editor_font_size: 18.5,
            ..Settings::default()
        };
        assert_eq!(Settings::parse(&settings.to_text()), settings);
        let text = Settings::default().to_text();
        assert!(!text.contains("editor_font_size"));
    }

    #[test]
    fn a_font_size_is_clamped_and_a_bad_one_is_the_default() {
        let size = |value: &str| {
            Settings::parse(&format!("version = 1\neditor_font_size = {value}\n")).editor_font_size
        };
        assert_eq!(size("20"), 20.0);
        assert_eq!(size("20 # large"), 20.0);
        assert_eq!(size("2"), fonts::EDITOR_SIZE_MIN);
        assert_eq!(size("500"), fonts::EDITOR_SIZE_MAX);
        for bad in ["big", "\"16\"", "nan", "inf", ""] {
            assert_eq!(size(bad), fonts::EDITOR_SIZE_DEFAULT, "{bad}");
        }
    }

    #[test]
    fn a_font_size_does_not_disturb_the_theme() {
        let text = "version = 1\ntheme = \"Silk Light\"\neditor_font_size = 16\n";
        let settings = Settings::parse(text);
        assert_eq!(
            settings.theme,
            ThemeChoice::BuiltIn("Silk Light".to_string())
        );
        assert_eq!(settings.editor_font_size, 16.0);
    }

    #[test]
    fn a_theme_file_wins_over_a_built_in_name() {
        let text = "version = 1\ntheme = \"Silk Dark\"\ntheme_file = \"/t.toml\"\n";
        assert_eq!(
            Settings::parse(text).theme,
            ThemeChoice::File(PathBuf::from("/t.toml"))
        );
    }

    #[test]
    fn comments_blank_lines_unknown_keys_and_a_bom_are_fine() {
        let text = "\u{feff}# Silk\n\nversion = 1\nfont = \"x\"\ntheme = \"Silk Light\" # mine\n";
        assert_eq!(Settings::parse(text), builtin("Silk Light"));
    }

    #[test]
    fn bad_files_fall_back_to_the_defaults() {
        for text in [
            "",
            "garbage\n\u{0}\u{1}",
            "theme = \"Silk Light\"\n",
            "version = 2\ntheme = \"Silk Light\"\n",
            "version = one\ntheme = \"Silk Light\"\n",
            "[theme]\nversion = 1\n=\n",
        ] {
            assert_eq!(Settings::parse(text), Settings::default(), "{text:?}");
        }
    }

    #[test]
    fn a_bad_theme_line_is_ignored_without_losing_the_rest() {
        let text = "version = 1\ntheme = Silk Light\ntheme_file = \"unterminated\n";
        assert_eq!(Settings::parse(text), Settings::default());
        let text = "version = 1\ntheme = \"Silk Light\"\ntheme_file = \"bad\\q\"\n";
        assert_eq!(Settings::parse(text), builtin("Silk Light"));
    }

    #[test]
    fn load_of_a_missing_file_gives_the_defaults() {
        let dir = TempDir::new("settings-missing");
        assert_eq!(
            Settings::load(&dir.path().join("none.toml")),
            Settings::default()
        );
    }

    #[test]
    fn save_creates_the_folder_and_replaces_the_file_without_leftovers() {
        let dir = TempDir::new("settings-save");
        let path = dir.path().join("config").join("silk").join(FILE_NAME);
        builtin("Silk Dark").save(&path).unwrap();
        assert_eq!(Settings::load(&path), builtin("Silk Dark"));
        builtin("Obsidian Light").save(&path).unwrap();
        assert_eq!(Settings::load(&path), builtin("Obsidian Light"));
        let names: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, [FILE_NAME]);
    }

    #[test]
    fn save_leaves_other_files_alone() {
        let dir = TempDir::new("settings-others");
        let other = dir.write("silk/notes.txt", "keep me");
        let path = dir.path().join("silk").join(FILE_NAME);
        builtin("Silk Dark").save(&path).unwrap();
        assert_eq!(fs::read_to_string(other).unwrap(), "keep me");
    }

    /// A path that is absolute on every system, Windows included.
    fn abs(path: &str) -> PathBuf {
        PathBuf::from(if cfg!(windows) {
            format!("C:{path}")
        } else {
            path.to_string()
        })
    }

    fn env(pairs: &[(&'static str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let pairs: Vec<_> = pairs
            .iter()
            .map(|(key, value)| (*key, abs(value).into_os_string()))
            .collect();
        move |name: &str| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.clone())
        }
    }

    #[test]
    fn the_settings_folder_follows_each_system() {
        let file = |base: &str, rest: &[&str]| {
            let mut path = abs(base);
            path.extend(rest);
            Some(path.join("silk").join("settings.toml"))
        };
        assert_eq!(
            path_for("linux", env(&[("HOME", "/home/a")])),
            file("/home/a", &[".config"])
        );
        assert_eq!(
            path_for(
                "linux",
                env(&[("XDG_CONFIG_HOME", "/x"), ("HOME", "/home/a")])
            ),
            file("/x", &[])
        );
        assert_eq!(
            path_for("macos", env(&[("HOME", "/Users/a")])),
            file("/Users/a", &["Library", "Application Support"])
        );
        assert_eq!(
            path_for("windows", env(&[("APPDATA", "/Users/a/Roaming")])),
            file("/Users/a/Roaming", &[])
        );
        assert_eq!(path_for("windows", env(&[("HOME", "/h")])), None);
        assert_eq!(path_for("linux", env(&[])), None);
        let relative = |name: &str| (name == "XDG_CONFIG_HOME").then(|| OsString::from("rel"));
        assert_eq!(path_for("linux", relative), None);
    }
}
