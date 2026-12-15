//! ytcut: a terminal music player with a YouTube downloader that keeps the
//! part of a song you want.
//!
//! `app`, `queue` and `ui` hold the program's behaviour and drawing without
//! any I/O, so that the same code runs in the terminal and in a browser.
//! Everything that needs an operating system lives in `native`.

pub mod app;
pub mod field;
pub mod keys;
#[cfg(feature = "native")]
pub mod native;
pub mod queue;
pub mod text;
pub mod ui;
