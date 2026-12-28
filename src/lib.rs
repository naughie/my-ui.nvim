//! Shared Neovim floats, focus management and batched buffer updates.

mod editor;
pub use editor::{Client, command, cursor, delete_buffer, lines, move_to, open_file, replace};

mod error;
pub use error::{Error, Result, report};

mod layout;
pub use layout::{Border, Geometry, Layout, Screen, Size};

mod render;
pub use render::Document;

mod windows;
pub use windows::{Event, Options, Panel, Ui, close_all};

pub use unicode_width::UnicodeWidthStr;
