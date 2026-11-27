//! Spicy Lyrics, the animated lyrics view, as one optional feature.
//!
//! The view in `view` and the timings its provider in `word_sync` answers
//! belong together: the view is what the timings are for, and the provider is
//! what gives it character times. The view is compiled under the
//! `spicy-lyrics` Cargo feature and reached through this module alone, so the
//! app names `side_panel`, `fullscreen` and `now_playing`, and nothing else.
//!
//! With the feature off, `unavailable` provides the same surface as no-ops, and
//! `enabled` is always false, so no column, no full-screen view and no request
//! to the catalogue is ever made. The Lyrics panel and line-level lyrics stay
//! exactly as they are.
//!
//! [`word_sync`] is compiled either way: its key handling belongs to Settings
//! as much as to the view, so only its request is behind the feature.

use crate::app::App;

#[cfg(feature = "spicy-lyrics")]
mod view;
pub mod word_sync;

#[cfg(feature = "spicy-lyrics")]
pub use view::{fullscreen, now_playing, side_panel};

#[cfg(not(feature = "spicy-lyrics"))]
mod unavailable;
#[cfg(not(feature = "spicy-lyrics"))]
pub use unavailable::{fullscreen, now_playing, side_panel};

/// Whether this build carries the view. The settings screen offers Spicy
/// Lyrics only when it is true.
pub const AVAILABLE: bool = cfg!(feature = "spicy-lyrics");

/// Whether the animated view should take the window right now. The stored
/// choice is ignored in a build without the feature, so a settings file that
/// still has it open does not leave an empty column behind.
pub fn enabled(app: &App) -> bool {
    AVAILABLE && app.spicy_lyrics
}
