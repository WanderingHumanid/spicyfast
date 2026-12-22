//! Lucid, the Spicetify theme by Sachu, as one optional feature.
//!
//! The theme has two halves that only make sense together: the tonal palette
//! built in `palette`, and the floating chrome painted in `chrome`. They are
//! compiled together under the `lucid` Cargo feature and reached through this
//! module alone, so the rest of the app names one surface (`enabled`, `card`,
//! `page_frame`, `glass`, `palette`) instead of two module trees.
//!
//! With the feature off, `unavailable` provides the same surface: nothing is
//! enabled, every frame is the plain one, and the palette falls back to
//! Spotifast's own Light or Dark. A settings file that still says Lucid then
//! opens in the default theme instead of failing.

#[cfg(feature = "lucid")]
mod chrome;
#[cfg(feature = "lucid")]
mod palette;

#[cfg(feature = "lucid")]
pub use chrome::{
    GAP, PLAYER_CARD_HEIGHT, PLAYER_RADIUS, RADIUS, RAIL_WIDTH, SEARCH_HEIGHT, TOPBAR_HEIGHT,
    backdrop, border, card, card_chrome, cover_uv, enabled, glass, library_frame, page_frame,
    player_frame, shadow, under_main_view,
};
#[cfg(feature = "lucid")]
pub use palette::{SEED, clean_palette, palette, palette_from_tint};

#[cfg(not(feature = "lucid"))]
mod unavailable;
#[cfg(not(feature = "lucid"))]
pub use unavailable::*;

/// Whether this build carries the theme. The settings screen offers Lucid only
/// when it is true.
pub const AVAILABLE: bool = cfg!(feature = "lucid");
