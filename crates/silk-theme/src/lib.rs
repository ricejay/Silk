mod builtin;
mod color;
mod document;
mod error;
mod groups;
mod theme;

pub use color::Color;
pub use error::ThemeError;
pub use groups::{StatusColors, SyntaxColors, TerminalColors, UiColors};
pub use theme::{ContrastWarning, Theme};
