//! Lucid's surface for a build without the `lucid` feature.
//!
//! Every item matches its counterpart in `chrome` and `palette`, so the rest
//! of the app compiles unchanged: nothing is enabled, the frames painted here
//! are the plain ones, and the palette is Spotifast's own Light or Dark. The
//! geometry constants keep Lucid's values so a layout that measured them
//! before a rebuild without the theme does not collapse.

use egui::epaint::Shadow;
use egui::{Color32, Frame, Rect, Stroke, Ui};

use crate::app::App;
use crate::theme::Palette;

pub const GAP: f32 = 8.0;
pub const RADIUS: u8 = 16;
pub const PLAYER_RADIUS: u8 = 12;
pub const RAIL_WIDTH: f32 = 76.0;
pub const TOPBAR_HEIGHT: f32 = 56.0;
pub const SEARCH_HEIGHT: f32 = 34.0;
pub const PLAYER_CARD_HEIGHT: f32 = 72.0;

pub fn enabled(_: &App) -> bool {
    false
}

/// A plain surface: with no glass there is no transparency to apply.
pub fn glass(_: &App, color: Color32) -> Color32 {
    color
}

pub fn border(_: &App) -> Stroke {
    Stroke::NONE
}

pub fn shadow(_: &App) -> Shadow {
    Shadow::default()
}

pub fn card(_: &App, _: u8) -> Frame {
    Frame::new()
}

pub fn page_frame(_: &App) -> Frame {
    Frame::new()
}

pub fn library_frame(_: &App) -> Frame {
    Frame::new()
}

pub fn player_frame(_: &App) -> Frame {
    Frame::new()
}

/// No floating chrome, so the panels sit flush as a plain theme's do.
pub fn card_chrome(_: &App) -> f32 {
    0.0
}

pub fn backdrop(_: &mut App, _: &Ui) {}

pub fn under_main_view(_: &mut App, _: &Ui, _: Rect) {}

pub fn cover_uv(image: egui::Vec2, _: egui::Vec2) -> Rect {
    Rect::from_min_size(egui::Pos2::ZERO, image)
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette::dark()
    } else {
        Palette::light()
    }
}

pub fn clean_palette() -> Palette {
    Palette::dark()
}

pub fn palette_from_tint(dark: bool, _: Color32) -> Palette {
    palette(dark)
}
