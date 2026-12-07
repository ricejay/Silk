# Silk

A lightweight code editor/IDE written entirely in Rust. Side project, not for production.

## Crates

- `silk-core`: text buffer, cursor and selection, undo/redo, documents with file I/O. No dependencies.
- `silk-theme`: theme files (TOML subset), built-in Mocha Dark (default), Mocha Light, Silk Dark, Silk Light, Obsidian Dark and Obsidian Light, contrast checks. No dependencies.
- `silk-syntax`: tree-sitter highlighting. Turns source text into highlight runs, re-parsing incrementally. Files with other extensions stay plain text.
- `silk-app`: `egui`/`eframe` window and UI, wired to `silk-core` and `silk-theme`.

## Fonts (`assets/fonts`)

- Outfit (Regular, Medium, Bold, Black): all UI text (sidebar, tabs, status bar, menus).
- JetBrains Mono Nerd Font (Regular, Medium, Bold, Italic): editor and terminal. The editor font is meant to be a setting.

## Window

Silk draws its own title bar instead of the system frame: File, Selection, Theme and View menus, the open file's name in the middle, and macOS-style close, minimize and maximize controls on the right, colored from the active theme. Drag the bar to move the window, double-click it to maximize or restore, drag the edges to resize.

## File explorer

Right-click in the file tree:

- A folder: New File, New Folder, Rename, Delete, Copy Path, Show in File Manager.
- A file: Open, Rename, Delete, Copy Path, Show in File Manager.
- Empty space: New File and New Folder (in the open folder), Refresh.

The menu opens at the cursor and closes on a click elsewhere or Escape. New File, New Folder and Rename ask for a name in a small dialog; Delete asks first, and deletes for good (no recycle bin). Nothing is overwritten, and names Windows would refuse (`\ / : * ? " < > |`, reserved names such as `con`, a trailing dot or space) are refused on every system. Open tabs follow a rename; a tab with unsaved changes stays open after its file is deleted. "Show in File Manager" appears when the system can do it (on Linux, when `xdg-open` is installed).

## Roadmap

1. Core editing (done): word jumps, Home/End, paging, auto-indent, Tab/Shift+Tab on lines, double-click word and triple-click line selection
2. Theme system, app window and font loading (done)
3. Files, tabs, sidebar (done)
4. Syntax highlighting (`tree-sitter`): Stage 1 done, Stage 2 (web, markup, config) next
5. Integrated terminal (`portable-pty` + `vte`)
6. Find/replace
7. LSP (rust-analyzer)

## Syntax highlighting

| Language   | Extensions              |
| ---------- | ----------------------- |
| Rust       | `.rs`                   |
| TOML       | `.toml`                 |
| JSON       | `.json`                 |
| Python     | `.py`                   |
| JavaScript | `.js`, `.mjs`, `.cjs`   |

Detection is by file extension, case-insensitive. Colors come from the active theme.

## Settings

Silk keeps the selected theme and the editor text size between runs in one small file, `settings.toml`, in Silk's folder inside the system config folder: `%APPDATA%\silk` on Windows, `~/Library/Application Support/silk` on macOS, `$XDG_CONFIG_HOME/silk` or `~/.config/silk` elsewhere. Silk writes only this file.

```toml
version = 1
theme = "Obsidian Dark"           # a built-in theme, by name
theme_file = "C:\\themes\\x.toml"  # or a theme file; wins over `theme`
editor_font_size = 16             # 8 to 32; left out when it is the default (14)
```

Ctrl+Shift+P opens the command palette: type to narrow the list, Up and Down to move, Enter to run, Escape to close.

Ctrl+\ splits the editor: the current tab is copied into a second group on the right. Press it again to move between the two groups. The groups hold separate copies of a file; saving one refreshes an unedited copy in the other, but an edited copy is never overwritten, so the last save wins. Closing the last tab of a group closes the group. The split needs 560 px of editor width. Drag the line between the groups to resize them.

Ctrl+`=` (or Ctrl+`+`) makes the editor text larger, Ctrl+`-` smaller and Ctrl+`0` resets it; the same entries are in the View menu. Only the editor changes, not the menus or tabs.

A missing, unreadable, malformed, unknown or newer file means the defaults (Mocha Dark). Unknown keys and bad lines are ignored. A font size outside 8 to 32 is clamped, and one that is not a number means 14. Line wrapping is off and is not a setting.

## Accessibility

Silk has not been tried with a screen reader, so treat these as known limits, not as solved:

- The editor text, caret and line numbers are painted by hand and are not exposed to assistive technology.
- File tree rows are painted inside one list widget and are not exposed one by one.
- Tabs and their close buttons are labeled, but they cannot take keyboard focus one by one; use Ctrl+Tab, Ctrl+Shift+Tab and Ctrl+W.
- The title bar and the window controls are custom and unverified.
- Disabled buttons use egui's fade; the theme's `ui.disabled_text` is not used yet. Disabled text is exempt from the 4.5:1 contrast target; all other text is checked in every built-in theme.
- The smallest window is 480 x 320. The sidebar takes at most half the width, and the find bar wraps onto more lines.

## Develop

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
```

Code style: small single-purpose functions, guard clauses, clear names, no filler comments.

## Build and run

```
cargo run -p silk-app --release
cargo test --workspace --locked
```

Needs a recent stable Rust (edition 2024). Tested on Linux only; Windows and macOS are untried. On Linux, `xdg-open` enables "Show in File Manager".

## Known limits

- Editor text and caret are not exposed to screen readers.
- Files of about 100,000 lines are slow to edit with highlighting on.

## License

MIT, see `LICENSE`. Fonts keep their own licences, see `THIRD_PARTY.md`.
