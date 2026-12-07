pub mod buffer;
pub mod document;
pub mod editor;
pub mod fuzzy;
mod indent;
pub mod search;
mod words;

pub use buffer::{Buffer, Pos, end_pos};
pub use document::{Document, LineEnding};
pub use editor::Editor;
pub use indent::IndentRules;
