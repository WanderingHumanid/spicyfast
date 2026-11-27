//! Spicy Lyrics' surface for a build without the `spicy-lyrics` feature.
//!
//! The view draws nothing, so the ordinary line lyrics stay in place. The
//! provider's request answers with no timings in [`crate::spicy::word_sync`],
//! which is compiled either way because its key handling is shared.

use egui::Ui;

use crate::app::App;
use crate::theme::Palette;

pub fn side_panel(_: &mut App, _: &mut Ui) {}

pub fn fullscreen(_: &mut App, _: &mut Ui) {}

pub fn now_playing(_: &mut App, _: &mut Ui, _: &Palette) {}
