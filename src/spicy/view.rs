//! Spicy Lyrics: the animated lyrics view, in the right column or full screen.
//!
//! The motion follows Spicy Lyrics' own renderer: a word held for at least a
//! second splits into letters, and each letter swells, lifts and glows as it is
//! sung, while a soft edge sweeps across the active word. Those timings are
//! used only when a source carries them: Spotify's colour lyrics syllables or
//! enhanced LRC word stamps. A line-synced source has no word or letter times,
//! so the line is swept as a whole at the line's own pace instead of inventing
//! a time for every character.
//!
//! Everything is drawn from glyphs and shapes. There is no browser engine and
//! no per-frame work proportional to the whole lyric sheet.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Align, Color32, FontId, Frame, Layout, Pos2, Rect, Sense, UiBuilder, pos2, vec2};

use crate::app::App;
use crate::i18n::gettext;
use crate::lyrics::Lyrics;
use crate::model::{Action, Loadable, Page};
use crate::theme::{self, Icon};

use crate::ui::widgets;

/// Where the line being sung sits in the view: the vertical centre of the
/// words column, pushed this far above it, as the reference's centre scroll
/// offset does (60 points in every Spring view: its scroll target subtracts
/// the offset, putting the sung line above centre).
const SUNG_LINE_AT: f32 = 0.5;
const SUNG_LINE_OFFSET: f32 = 60.0;
/// Clicking a line seeks to its start less this much: Spotify fades the
/// audio in after a seek, so landing exactly on the start swallows the
/// first syllable. The reference compensates by default.
const SEEK_COMPENSATION_MS: u32 = 300;
/// How often the view repaints while a song plays but nothing is moving.
/// While springs run, it asks for the next frame immediately, so the
/// compositor's own clock paces the motion instead of a timer racing vsync.
const FRAME_MS: u64 = 16;
/// Spicy's `--lyrics-line-height`, and the gap it bakes into each line as a
/// percentage of the lyrics container: `1cqw` for static or word-synced words
/// and `2cqw` for a line-synced line.
const LINE_LEADING: f32 = 1.181_818_2;
const WORD_LINE_GAP: f32 = 0.01;
const SYNCED_LINE_GAP: f32 = 0.02;
/// How opaque a sung line and a line still to come are: 0.497 and 0.51 in
/// every view, page and sidebar alike. What the eye finally sees also
/// carries the karaoke gradient's own alphas (see `gradient_factor`).
const PAGE_SUNG_ALPHA: u8 = 127;
const PAGE_UNSUNG_ALPHA: u8 = 130;
/// Depth of field is a text shadow, not a dimming: lines away from the sung
/// one gain a soft shadow halo growing 1.25 points per line of distance,
/// capped where 5.465 lines would reach 6.83 points. The glyphs themselves
/// stay sharp and at the alphas above.
const BLUR_PER_LINE: f32 = 1.25;
const BLUR_CAP: f32 = 6.831_25;
/// The gradient alphas at the two ends of the karaoke sweep: fully sung
/// words reach 0.85 of the line's opacity, untouched ones sit at the
/// gradient's end alpha (0.5 for word-synced, 0.35 for a line-synced line).
const GRADIENT_SUNG: f32 = 0.85;
const GRADIENT_WORD_END: f32 = 0.5;
const GRADIENT_LINE_END: f32 = 0.35;
/// The karaoke fill. Words run from 0.5 to 0.85 white across their own box;
/// a line-synced line runs from 0.35 to 0.85 down the whole line. The
/// resting glyphs are painted at these alphas (times the line's fade) and
/// the overlay on top is solved per frame so the composite lands on the
/// lit end at every fade (see `overlay_alpha`).
const WORD_REST_ALPHA: u8 = 128;
const LINE_REST_ALPHA: u8 = 89;
/// The fill stop starts before the box and crosses it a little past the end,
/// so the words are fully unsung at 0 and fully sung at 1. The visible edge is
/// a 20% soft band, not a hard wipe.
const FILL_START: f32 = -0.20;
const FILL_WIDTH: f32 = 1.20;
const FILL_BAND: f32 = 0.20;
/// A natural cubic spline through a handful of animation points, with its
/// second derivatives solved once at compile time. The curves below are read
/// several times per word per frame; solving the tridiagonal system on stack
/// arrays here keeps that to a lookup, where the old per-call solve allocated
/// seven vectors per reading.
#[derive(Clone, Copy)]
struct Spline {
    points: [(f32, f32); 8],
    second: [f32; 8],
    len: usize,
}

impl Spline {
    const fn new(points: &[(f32, f32)]) -> Self {
        assert!(points.len() <= 8, "animation curves stay tiny");
        let mut pts = [(0.0, 0.0); 8];
        let mut i = 0;
        while i < points.len() {
            pts[i] = points[i];
            i += 1;
        }
        let n = points.len();
        let mut second = [0.0; 8];
        if n > 2 {
            // Interior unknowns M[1..n-1]: h[i-1] M[i-1] + 2(h[i-1]+h[i]) M[i]
            // + h[i] M[i+1] = 6 * slope[i] - 6 * slope[i-1], endpoints zero.
            let mut h = [0.0f32; 8];
            let mut i = 0;
            while i + 1 < n {
                let step = pts[i + 1].0 - pts[i].0;
                h[i] = if step > f32::EPSILON {
                    step
                } else {
                    f32::EPSILON
                };
                i += 1;
            }
            let m = n - 2;
            let mut lower = [0.0; 8];
            let mut diag = [0.0; 8];
            let mut upper = [0.0; 8];
            let mut rhs = [0.0; 8];
            let mut k = 0;
            while k < m {
                let i = k + 1;
                lower[k] = h[i - 1];
                diag[k] = 2.0 * (h[i - 1] + h[i]);
                upper[k] = h[i];
                let slope_before = (pts[i].1 - pts[i - 1].1) / h[i - 1];
                let slope_after = (pts[i + 1].1 - pts[i].1) / h[i];
                rhs[k] = 6.0 * (slope_after - slope_before);
                k += 1;
            }
            // Thomas algorithm.
            let mut k = 1;
            while k < m {
                let factor = lower[k] / diag[k - 1];
                diag[k] -= factor * upper[k - 1];
                rhs[k] -= factor * rhs[k - 1];
                k += 1;
            }
            let mut solution = [0.0; 8];
            if m > 0 {
                solution[m - 1] = rhs[m - 1] / diag[m - 1];
                let mut k = m - 1;
                while k > 0 {
                    k -= 1;
                    solution[k] = (rhs[k] - upper[k] * solution[k + 1]) / diag[k];
                }
            }
            let mut i = 0;
            while i < m {
                second[i + 1] = solution[i];
                i += 1;
            }
        }
        Spline {
            points: pts,
            second,
            len: n,
        }
    }

    /// The knots the curve was built from.
    fn knots(&self) -> &[(f32, f32)] {
        &self.points[..self.len]
    }

    /// The curve at `t`: the knots exactly, a natural cubic between them,
    /// with room to overshoot slightly. With two points it is a straight
    /// line.
    fn at(&self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        let points = self.knots();
        if points.len() < 2 {
            return points.first().map_or(0.0, |point| point.1);
        }
        if t <= points[0].0 {
            return points[0].1;
        }
        if t >= points.last().map_or(0.0, |point| point.0) {
            return points.last().map_or(0.0, |point| point.1);
        }
        let segment = points
            .windows(2)
            .position(|pair| t <= pair[1].0)
            .unwrap_or(points.len() - 2);
        let (x0, y0) = points[segment];
        let (x1, y1) = points[segment + 1];
        let h = (x1 - x0).max(f32::EPSILON);
        let a = (x1 - t) / h;
        let b = (t - x0) / h;
        a * y0
            + b * y1
            + ((a * a * a - a) * self.second[segment] + (b * b * b - b) * self.second[segment + 1])
                * h
                * h
                / 6.0
    }
}

/// A line-synced line gets one glow for the whole line.
const LINE_GLOW: Spline = Spline::new(&[(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)]);
const LINE_GLOW_HZ: f32 = 1.0;
const LINE_GLOW_DAMPING: f32 = 0.50;
/// The letter and word animation curves, copied from Spicy Lyrics'
/// `LetterScaleRange`, `YOffsetRange` and `GlowRange`.
const LETTER_SCALE: Spline = Spline::new(&[(0.0, 0.95), (0.7, 1.175), (1.0, 1.0)]);
const WORD_SCALE: Spline = Spline::new(&[(0.0, 0.95), (0.7, 1.04), (1.0, 1.0)]);
const LETTER_LIFT: Spline = Spline::new(&[(0.0, 0.01), (0.9, -1.0 / 56.0), (1.0, 0.0)]);
const WORD_LIFT: Spline = Spline::new(&[(0.0, 0.01), (0.9, -1.0 / 60.0), (1.0, 0.0)]);
const GLOW: Spline = Spline::new(&[(0.0, 0.0), (0.15, 1.0), (0.6, 1.0), (1.0, 0.0)]);
/// Spicy Lyrics chases those curves with damped springs rather than reading
/// them directly. These are its exact Spring settings: one frequency per
/// channel, and word letters damped differently from split letters (a
/// letter's swell and lift settle steadier than a whole word's).
const SCALE_HZ: f32 = 0.88;
const WORD_SCALE_DAMPING: f32 = 0.64;
const LETTER_SCALE_DAMPING: f32 = 0.8;
const LIFT_HZ: f32 = 1.45;
const WORD_LIFT_DAMPING: f32 = 0.52;
const LETTER_LIFT_DAMPING: f32 = 0.75;
const GLOW_HZ: f32 = 1.18;
const GLOW_DAMPING: f32 = 0.56;
/// A pause in the vocals at least this long becomes Spicy's interlude: three
/// dots that swell and lift in turn while only the music plays.
const INTERLUDE_GAP_MS: u32 = 3_000;
/// The dot line fades out this long before the next vocal, so the words never
/// arrive on top of it. Spicy's `preHiddenDotLineMs` plus its own padding.
const DOT_PRE_HIDDEN_MS: u32 = 500;
/// The dots' own curves and springs, from Spicy's dot renderer. Each dot takes
/// its turn across a third of the interlude.
const DOT_SCALE: Spline = Spline::new(&[(0.0, 0.75), (0.7, 1.05), (1.0, 1.0)]);
const DOT_LIFT: Spline = Spline::new(&[(0.0, 0.0), (0.9, -0.12), (1.0, 0.0)]);
const DOT_GLOW: Spline = Spline::new(&[(0.0, 0.0), (0.6, 1.0), (1.0, 1.0)]);
const DOT_OPACITY: Spline = Spline::new(&[(0.0, 0.35), (0.6, 1.0), (1.0, 1.0)]);
const DOT_SCALE_HZ: f32 = 0.70;
const DOT_SCALE_DAMPING: f32 = 0.60;
const DOT_LIFT_HZ: f32 = 1.25;
const DOT_LIFT_DAMPING: f32 = 0.40;
const DOT_GLOW_HZ: f32 = 1.00;
const DOT_GLOW_DAMPING: f32 = 0.50;
const DOT_OPACITY_HZ: f32 = 1.00;
const DOT_OPACITY_DAMPING: f32 = 0.50;
/// A line's own fade in and out, and the 1.05 swell a line-synced line wears
/// while it is sung. Spicy transitions those with CSS; springs keep them off
/// the frame grid, so a line arrives and leaves instead of switching.
const LINE_ALPHA_HZ: f32 = 1.80;
const LINE_ALPHA_DAMPING: f32 = 0.86;
const LINE_SCALE_HZ: f32 = 2.00;
const LINE_SCALE_DAMPING: f32 = 0.85;

/// Spicy Lyrics' page view: it takes the main page's place, with the left
/// rail, the Now Playing column and the player bar still around it, as
/// Spotify's Spicy Lyrics page does. The blurred cover fills the page card
/// and the words sit on the right of an inset column.
pub fn page(app: &mut App, ui: &mut egui::Ui) {
    let palette = theme::Palette::dark();
    let frame = if crate::lucid::enabled(app) {
        crate::lucid::page_frame(app)
    } else {
        Frame::new().fill(palette.window)
    };
    egui::CentralPanel::default().frame(frame).show(ui, |ui| {
        theme::apply_local(ui, &palette);
        let rect = ui.max_rect();
        paint_backdrop(app, ui, rect, 15.0);
        let inset = (rect.width() * 0.18)
            .clamp(18.0, 240.0)
            .min((rect.width() - 300.0).max(0.0) * 0.5);
        let lyrics = rect.shrink2(vec2(inset, 8.0));
        contents(app, ui, lyrics, 0.0, true);
        if app.now_playing().is_some() {
            page_toolbar(app, ui, rect);
        }
    });
}

/// The floating pill at the top of the Spicy Lyrics page: page view, now
/// playing, full screen, settings and close, as Spotify's page toolbar has.
fn page_toolbar(app: &mut App, ui: &mut egui::Ui, rect: Rect) {
    let visible = ui.input(|i| i.pointer.hover_pos().is_some_and(|p| rect.contains(p)));
    let opacity = ui
        .ctx()
        .animate_bool(egui::Id::unique("spicy-page-toolbar"), visible);
    if opacity <= 0.0 {
        return;
    }
    let width = rect.width().min(235.0);
    let pill = Rect::from_center_size(pos2(rect.center().x, rect.top() + 48.0), vec2(width, 48.0));
    let mut row = ui.new_child(UiBuilder::new().max_rect(pill));
    row.set_opacity(opacity);
    row.painter()
        .rect_filled(pill, 24.0, Color32::from_black_alpha(115));
    row.painter().rect_stroke(
        pill,
        24.0,
        egui::Stroke::new(1.0, Color32::from_white_alpha(45)),
        egui::StrokeKind::Inside,
    );
    let buttons = [
        (
            Icon::Expand,
            gettext(app.locale, "Full screen lyrics"),
            Action::SetLyricsFullscreen(true),
        ),
        (
            Icon::PanelLeft,
            gettext(app.locale, "Toggle Now Playing panel"),
            Action::ToggleNowPlayingPanel,
        ),
        (
            Icon::Mic,
            gettext(app.locale, "Lyrics"),
            Action::ToggleLyricsPanel,
        ),
        (
            Icon::Settings,
            gettext(app.locale, "Settings"),
            Action::Open(Page::Settings),
        ),
        (
            Icon::X,
            gettext(app.locale, "Close"),
            Action::ToggleSpicyLyrics,
        ),
    ];
    let step = width / buttons.len() as f32;
    for (index, (icon, label, action)) in buttons.into_iter().enumerate() {
        let cell = Rect::from_center_size(
            pos2(pill.left() + (index as f32 + 0.5) * step, pill.center().y),
            vec2(step, 44.0),
        );
        if theme::icon_button_in_cell(
            &row,
            egui::Id::unique(("spicy-page-button", index)),
            cell,
            icon,
            17.0,
            Color32::from_white_alpha(220),
            Color32::WHITE,
            false,
            &label,
        )
        .clicked()
        {
            app.actions.push(action);
        }
    }
}

/// The whole window, entered only from the full screen button, F, or the
/// player bar's expand button. As Spotify's full-screen Spicy Lyrics, the
/// top bar, library, side columns and player bar are all absent: the cover
/// and its progress sit on the left with the words on the right, and the
/// controls appear over the cover while the pointer is near it.
pub fn fullscreen(app: &mut App, ui: &mut egui::Ui) {
    egui::CentralPanel::default()
        .frame(Frame::new().fill(Color32::BLACK))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            // Spicy's overlay is white on the cover, not the theme's accent.
            let overlay = theme::Palette {
                accent: Color32::WHITE,
                accent_hover: Color32::WHITE,
                ..theme::Palette::dark()
            };
            // MilkDrop behind the words when the existing opt-in asks for
            // it, exactly as behind the ordinary full-screen lyrics; the
            // cover backdrop (or black) is the fallback.
            #[cfg(feature = "milkdrop")]
            let milkdrop_backdrop = crate::ui::lyrics::milkdrop_backdrop(app, ui, rect);
            #[cfg(not(feature = "milkdrop"))]
            let milkdrop_backdrop = false;
            if !milkdrop_backdrop {
                if app.settings.spicy_fullscreen_backdrop {
                    paint_backdrop(app, ui, rect, 0.0);
                } else {
                    ui.painter().rect_filled(rect, 0.0, Color32::BLACK);
                }
            }
            theme::apply_local(ui, &overlay);
            // Clicking the empty backdrop is MilkDrop's switch, as it is
            // behind the ordinary full-screen lyrics. Everything drawn
            // after this (cover, words, controls) takes its own clicks first.
            #[cfg(feature = "milkdrop")]
            if ui
                .interact(
                    rect,
                    ui.scope_id().with("spicy-lyrics-backdrop"),
                    Sense::click(),
                )
                .clicked()
            {
                app.actions.push(Action::ToggleLyricsMilkdrop);
            }
            let Some(now) = app.now_playing() else {
                contents(app, ui, rect.shrink2(vec2(48.0, 40.0)), 0.0, true);
                return;
            };
            let width = rect.width();
            let side = (width / 3.0).min(rect.height() * 0.60).max(180.0);
            let left = rect.left() + (width / 12.0).max(24.0);
            let top = (rect.top() + rect.height() / 9.0)
                .max(rect.top() + 24.0 + theme::titlebar_inset(ui.ctx()));
            let cover = Rect::from_min_size(pos2(left, top), vec2(side, side));
            let gap = (width * 0.060).max(32.0);
            let lyrics_left = cover.right() + gap;
            let lyrics_right = rect.right() - (width * 0.055).max(24.0);
            if lyrics_right - lyrics_left < 220.0 {
                contents(app, ui, rect.shrink2(vec2(32.0, 32.0)), 0.0, true);
                return;
            }
            let wide = wide_art(ui);
            if wide {
                wide_panel(app, ui, &overlay, &now, rect, lyrics_left);
            } else {
                media_panel(app, ui, &overlay, &now, cover);
            }
            let lyrics = Rect::from_min_max(
                pos2(lyrics_left, rect.top() + 8.0),
                pos2(lyrics_right, rect.bottom() - 8.0),
            );
            contents(app, ui, lyrics, 0.0, true);
            let pointer = ui.ctx().input(|input| input.pointer.hover_pos());
            let over_cover = pointer.is_some_and(|p| {
                if wide {
                    return p.x < lyrics_left;
                }
                p.x >= cover.left() - 36.0
                    && p.x <= cover.right() + 36.0
                    && p.y >= cover.top() - 24.0
                    && p.y <= cover.bottom() + 24.0
            });
            let dragging_volume = ui
                .ctx()
                .is_being_dragged(egui::Id::unique("spicy-fullscreen-volume-slider"));
            let opacity = ui.ctx().animate_bool(
                egui::Id::unique("spicy-cover-controls"),
                over_cover || dragging_volume,
            );
            if opacity > 0.0 {
                let cover = if wide {
                    Rect::from_min_max(
                        rect.min + vec2(20.0, 0.0),
                        pos2((lyrics_left - 20.0).min(rect.left() + 480.0), rect.bottom()),
                    )
                } else {
                    cover
                };
                let mut controls = ui.new_child(UiBuilder::new().max_rect(cover));
                controls.set_opacity(opacity);
                overlay_controls(app, &mut controls, &overlay, &now, cover);
                if wide {
                    let slider = Rect::from_center_size(
                        pos2(cover.right() - 40.0, cover.bottom() - 42.0),
                        vec2(72.0, 20.0),
                    );
                    match widgets::thin_slider_at(
                        &controls,
                        &overlay,
                        egui::Id::unique("spicy-fullscreen-volume-slider"),
                        &gettext(app.locale, "Volume"),
                        f32::from(now.volume_percent) / 100.0,
                        slider,
                        Some(0.05),
                    ) {
                        widgets::SliderEvent::Dragging(v) => app
                            .actions
                            .push(Action::PreviewVolume((100.0 * v).round() as u8)),
                        widgets::SliderEvent::Committed(v) => app
                            .actions
                            .push(Action::SetVolume((100.0 * v).round() as u8)),
                        widgets::SliderEvent::None => {}
                    }
                } else {
                    volume_overlay(app, &mut controls, &overlay, cover);
                }
            }
        });
}

fn wide_art(ui: &egui::Ui) -> bool {
    ui.data(|d| {
        d.get_temp::<bool>(egui::Id::unique("spicy-wide-art"))
            .unwrap_or(false)
    })
}

/// The second layout fades one cached cover into the animated background.
/// The two triangles in each strip interpolate both opacity and texture UV.
fn wide_panel(
    app: &mut App,
    ui: &mut egui::Ui,
    palette: &theme::Palette,
    now: &crate::app::NowPlaying,
    rect: Rect,
    lyrics_left: f32,
) {
    let art = Rect::from_min_max(
        rect.min,
        pos2(lyrics_left + rect.width() * 0.10, rect.bottom()),
    );
    if let Some(url) = now.art_url.as_deref().or(now.art_small.as_deref())
        && let Some(texture) = widgets::cover_texture(ui, url, art, Some(app.backend.art()))
    {
        let uv = cover_uv(art.size(), texture.size);
        let mut mesh = egui::Mesh::with_texture(texture.id);
        for (x, alpha) in [(0.0, 215), (0.62, 210), (0.80, 105), (1.0, 0)] {
            let i = mesh.vertices.len() as u32;
            for y in [0.0, 1.0] {
                let p = vec2(x, y);
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: art.min + art.size() * p,
                    uv: uv.min + uv.size() * p,
                    color: Color32::from_rgba_unmultiplied(163, 163, 163, alpha),
                });
            }
            if i > 0 {
                mesh.add_triangle(i - 2, i - 1, i);
                mesh.add_triangle(i, i - 1, i + 1);
            }
        }
        ui.painter().add(mesh);
    }
    let left = rect.left() + 24.0;
    let width = (lyrics_left - left - 24.0).min(454.0);
    let y = rect.bottom() - 105.0;
    let mut info = ui.new_child(
        UiBuilder::new().max_rect(Rect::from_min_size(pos2(left, y - 70.0), vec2(width, 64.0))),
    );
    for (s, font) in [
        (&now.title, theme::bold(22.0)),
        (&now.subtitle, theme::regular(15.0)),
    ] {
        info.add(
            egui::Label::new(egui::RichText::new(s).font(font).color(Color32::WHITE)).truncate(),
        );
    }
    let slider = Rect::from_center_size(pos2(left + width * 0.5, y), vec2(width, 20.0));
    let duration = now.duration_ms.max(1);
    match widgets::thin_slider_at(
        ui,
        palette,
        egui::Id::unique("spicy-fullscreen-seek"),
        &gettext(app.locale, "Playback position (%)"),
        now.position_ms as f32 / duration as f32,
        slider,
        None,
    ) {
        widgets::SliderEvent::Dragging(v) => app.seek_preview = Some(v),
        widgets::SliderEvent::Committed(v) => {
            app.seek_preview = None;
            app.actions.push(Action::Seek((v * duration as f32) as u32));
        }
        widgets::SliderEvent::None => {}
    }
    let shown = app
        .seek_preview
        .map_or(now.position_ms, |v| (v * duration as f32) as u32);
    for (x, align, time) in [
        (left, egui::Align2::LEFT_TOP, shown),
        (left + width, egui::Align2::RIGHT_TOP, now.duration_ms),
    ] {
        ui.painter().text(
            pos2(x, y + 9.0),
            align,
            crate::util::format_duration_ms(time),
            theme::regular(12.0),
            Color32::from_white_alpha(210),
        );
    }
}

/// The cover, progress and song identity on the left of the full-screen
/// words. Spotify centres the title and artist under the progress bar and
/// puts the elapsed time left of the bar and the duration right of it.
fn media_panel(
    app: &mut App,
    ui: &mut egui::Ui,
    palette: &theme::Palette,
    now: &crate::app::NowPlaying,
    cover: Rect,
) {
    ui.painter().add(
        egui::epaint::Shadow {
            offset: [0, 18],
            blur: 48,
            spread: 0,
            color: Color32::from_black_alpha(115),
        }
        .as_shape(cover, 8.0),
    );
    widgets::playing_cover(
        ui,
        palette,
        app.backend.art(),
        "spicy-fullscreen",
        now.art_url.as_deref().or(now.art_small.as_deref()),
        cover,
        8.0,
    );
    let duration = now.duration_ms;
    let position = now.position_ms;
    let fraction = if duration > 0 {
        (position as f32 / duration as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let bar_y = cover.bottom() + 32.0;
    let time_room = 64.0_f32.min(cover.width() * 0.18);
    let track_left = cover.left() + time_room;
    let track_right = cover.right() - time_room;
    let slider_rect = Rect::from_min_max(
        pos2(track_left, bar_y - 8.0),
        pos2(track_right, bar_y + 8.0),
    );
    match widgets::thin_slider_at(
        ui,
        palette,
        egui::Id::unique("spicy-fullscreen-seek"),
        &gettext(app.locale, "Playback position (%)"),
        fraction,
        slider_rect,
        None,
    ) {
        widgets::SliderEvent::Dragging(value) => app.seek_preview = Some(value),
        widgets::SliderEvent::Committed(value) => {
            app.seek_preview = None;
            if duration > 0 {
                app.actions
                    .push(Action::Seek((value * duration as f32) as u32));
            }
        }
        widgets::SliderEvent::None => {}
    }
    let shown = match app.seek_preview {
        Some(fraction) => (fraction * duration as f32) as u32,
        None => position,
    };
    let painter = ui.painter();
    // Spicy's full-screen seek bar is thicker than the player bar's hairline.
    let bar = Rect::from_center_size(slider_rect.center(), vec2(slider_rect.width(), 10.0));
    painter.rect_filled(bar, 5.0, Color32::from_white_alpha(64));
    let filled = Rect::from_min_max(
        bar.min,
        pos2(
            bar.left() + bar.width() * app.seek_preview.unwrap_or(fraction).clamp(0.0, 1.0),
            bar.max.y,
        ),
    );
    painter.rect_filled(filled, 5.0, Color32::WHITE);
    let time_font = theme::regular(12.5);
    let time_color = Color32::from_white_alpha(190);
    painter.text(
        pos2(track_left - 10.0, bar_y),
        egui::Align2::RIGHT_CENTER,
        crate::util::format_duration_ms(shown),
        time_font.clone(),
        time_color,
    );
    painter.text(
        pos2(track_right + 10.0, bar_y),
        egui::Align2::LEFT_CENTER,
        crate::util::format_duration_ms(duration),
        time_font,
        time_color,
    );
    let text_rect = Rect::from_min_max(
        pos2(cover.left() - 24.0, bar_y + 24.0),
        pos2(cover.right() + 24.0, cover.bottom() + 190.0),
    );
    let mut text = ui.new_child(
        UiBuilder::new()
            .max_rect(text_rect)
            .layout(Layout::top_down(Align::Center)),
    );
    text.spacing_mut().item_spacing.y = 5.0;
    text.add(
        egui::Label::new(
            egui::RichText::new(&now.title)
                .font(theme::semibold(33.0))
                .color(Color32::WHITE),
        )
        .wrap(),
    );
    text.add(
        egui::Label::new(
            egui::RichText::new(&now.subtitle)
                .font(theme::regular(21.0))
                .color(Color32::from_white_alpha(200)),
        )
        .wrap(),
    );
}

/// The hover controls Spotify lays over the full-screen cover: the toolbar
/// along its top, save and play in the middle, and shuffle, previous, play,
/// next and repeat along its bottom.
fn overlay_controls(
    app: &mut App,
    ui: &mut egui::Ui,
    palette: &theme::Palette,
    now: &crate::app::NowPlaying,
    cover: Rect,
) {
    let wide = wide_art(ui);
    if !wide {
        ui.painter()
            .rect_filled(cover, 8.0, Color32::from_black_alpha(48));
    }
    // Top toolbar.
    let slot_width = ((cover.width() - 12.0) / 5.0).min(52.0);
    let bar_size = vec2(5.0 * slot_width + 12.0, 50.0);
    let bar = Rect::from_center_size(
        pos2(
            cover.center().x,
            cover.top()
                + if wide {
                    36.0
                } else {
                    (cover.height() * 0.12).max(28.0)
                },
        ),
        bar_size,
    );
    ui.painter()
        .rect_filled(bar, 18.0, Color32::from_black_alpha(126));
    let icon_size = 17.0;
    let mut x = bar.left() + 6.0;
    let mut slot = |width: f32| {
        let rect = Rect::from_center_size(pos2(x + width / 2.0, bar.center().y), vec2(width, 32.0));
        x += width;
        rect
    };
    let top_buttons: [(Icon, u64); 5] = [
        (Icon::PanelLeft, 0),
        (Icon::Square, 1),
        (Icon::Shrink, 2),
        (Icon::Settings, 3),
        (Icon::X, 4),
    ];
    for (icon, index) in top_buttons {
        let cell = slot(slot_width);
        let (label, action) = match index {
            0 => (gettext(app.locale, "Album cover"), None),
            1 => (
                gettext(app.locale, "Mini player"),
                Some(Action::ToggleWinampWindow),
            ),
            2 => (
                gettext(app.locale, "Leave full screen (Esc)"),
                Some(Action::SetLyricsFullscreen(false)),
            ),
            3 => (gettext(app.locale, "Settings"), None),
            _ => (
                gettext(app.locale, "Close Spicy Lyrics (Esc)"),
                Some(Action::ToggleSpicyLyrics),
            ),
        };
        if theme::icon_button_at(
            ui,
            egui::Id::unique(("spicy-fullscreen-top", index)),
            cell,
            icon,
            icon_size,
            Color32::from_white_alpha(225),
            Color32::WHITE,
            false,
            &label,
        )
        .clicked()
        {
            if index == 0 {
                ui.data_mut(|d| d.insert_temp(egui::Id::unique("spicy-wide-art"), !wide));
            } else if index == 3 {
                app.actions.push(Action::SetLyricsFullscreen(false));
                app.actions.push(Action::Open(Page::Settings));
            } else if index == 4 {
                app.actions.push(Action::SetLyricsFullscreen(false));
                app.actions.push(Action::ToggleSpicyLyrics);
            } else if let Some(action) = action {
                app.actions.push(action);
            }
        }
    }
    // One transport row leaves the centre for the saved state.
    if !now.is_episode {
        let saved = app.is_saved(&now.uri).unwrap_or(false);
        let side = if wide { 26.0 } else { cover.width() * 0.46 };
        let heart = Rect::from_center_size(
            if wide {
                pos2(cover.left() + 18.0, cover.bottom() - 42.0)
            } else {
                cover.center()
            },
            vec2(side, side),
        );
        let response = ui.interact(
            heart,
            egui::Id::unique("spicy-fullscreen-save"),
            Sense::click(),
        );
        let label = gettext(
            app.locale,
            if saved {
                "Remove from Liked Songs"
            } else {
                "Save to Liked Songs"
            },
        );
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &label));
        theme::paint_icon(
            ui,
            if saved {
                Icon::HeartFilled
            } else {
                Icon::Heart
            },
            heart,
            side,
            Color32::from_white_alpha(if response.hovered() { 255 } else { 218 }),
        );
        theme::focus_ring(ui, &response);
        if response.on_hover_text(label).clicked() {
            app.actions.push(Action::ToggleSaved(now.uri.clone()));
        }
    }
    // Bottom transport.
    let bottom_y = cover.bottom()
        - if wide {
            42.0
        } else {
            (cover.height() * 0.115).max(24.0)
        };
    let cell_w = if wide {
        ((cover.width() - 132.0) / 5.0).clamp(20.0, 50.0)
    } else {
        (cover.width() / 5.0).min(70.0)
    };
    let total = 5.0 * cell_w;
    let mut x = cover.center().x - total / 2.0 - if wide { 20.0 } else { 0.0 };
    let transport: [(Icon, &str, u8); 5] = [
        (Icon::Shuffle, "Shuffle", 0),
        (Icon::SkipBackFilled, "Previous", 1),
        (Icon::PlayFilled, "Play", 2),
        (Icon::SkipForwardFilled, "Next", 3),
        (Icon::Repeat, "Repeat", 4),
    ];
    let shuffle = now.shuffle;
    let repeat = now.repeat != crate::player::RepeatMode::Off;
    for (icon, label, action) in transport {
        let icon = match (action, repeat) {
            (2, _) if now.playing => Icon::PauseFilled,
            (4, true) if now.repeat == crate::player::RepeatMode::Track => Icon::Repeat1,
            _ => icon,
        };
        let cell = Rect::from_center_size(pos2(x + cell_w / 2.0, bottom_y), vec2(cell_w, 42.0));
        x += cell_w;
        let active = (action == 0 && shuffle) || (action == 4 && repeat);
        let color = if active {
            Color32::WHITE
        } else {
            Color32::from_white_alpha(190)
        };
        let label = if action == 2 && now.playing {
            "Pause"
        } else {
            label
        };
        let icon_size = if action == 2 {
            31.0
        } else if action == 1 || action == 3 {
            27.0
        } else {
            21.0
        };
        if theme::icon_button_at(
            ui,
            egui::Id::unique(("spicy-fullscreen-transport", action)),
            cell,
            icon,
            icon_size,
            color,
            Color32::WHITE,
            false,
            &gettext(app.locale, label),
        )
        .clicked()
        {
            match action {
                0 => app.actions.push(Action::ToggleShuffle),
                1 => app.actions.push(Action::Previous),
                2 => app.actions.push(Action::TogglePlay),
                3 => app.actions.push(Action::Next),
                _ => app.actions.push(Action::CycleRepeat),
            }
        }
    }
    let _ = palette;
}

/// The vertical volume pill Spotify shows along the right edge in full
/// screen. It appears while the pointer is near that edge or the cover.
fn volume_overlay(app: &mut App, ui: &mut egui::Ui, palette: &theme::Palette, rect: Rect) {
    let pill = Rect::from_center_size(
        pos2(rect.right() - 34.0, rect.center().y),
        vec2(32.0, (rect.height() * 0.43).clamp(104.0, 178.0)),
    );
    ui.painter()
        .rect_filled(pill, 20.0, Color32::from_black_alpha(96));
    let volume = app
        .now_playing()
        .map(|now| now.volume_percent)
        .unwrap_or_else(|| crate::app::volume_to_percent(app.local.volume));
    let shown = match app.volume_preview {
        Some(fraction) => (fraction * 100.0).round() as u8,
        None => volume,
    };
    let icon = match shown {
        0 => Icon::VolumeX,
        1..=33 => Icon::Volume,
        34..=66 => Icon::Volume1,
        _ => Icon::Volume2,
    };
    let icon_cell =
        Rect::from_center_size(pos2(pill.center().x, pill.top() + 24.0), vec2(32.0, 32.0));
    if theme::icon_button_at(
        ui,
        egui::Id::unique("spicy-fullscreen-volume-icon"),
        icon_cell,
        icon,
        17.0,
        Color32::from_white_alpha(220),
        Color32::WHITE,
        false,
        &if shown == 0 {
            gettext(app.locale, "Unmute")
        } else {
            gettext(app.locale, "Mute")
        },
    )
    .clicked()
    {
        app.actions.push(Action::ToggleMute);
    }
    let track = Rect::from_min_max(
        pos2(pill.center().x - 2.5, pill.top() + 46.0),
        pos2(pill.center().x + 2.5, pill.bottom() - 16.0),
    );
    ui.painter()
        .rect_filled(track, 3.0, Color32::from_white_alpha(60));
    let fraction = f32::from(shown) / 100.0;
    let filled_top = track.bottom() - track.height() * fraction;
    ui.painter().rect_filled(
        Rect::from_min_max(pos2(track.left(), filled_top), track.max),
        3.0,
        Color32::WHITE,
    );
    let hit = track.expand2(vec2(14.0, 4.0));
    let response = ui.interact(
        hit,
        egui::Id::unique("spicy-fullscreen-volume-slider"),
        Sense::click_and_drag(),
    );
    if response.is_pointer_button_down_on()
        && let Some(pos) = response.interact_pointer_pos()
    {
        let value = (1.0 - (pos.y - track.top()) / track.height()).clamp(0.0, 1.0);
        app.volume_preview = Some(value);
        app.actions
            .push(Action::PreviewVolume((value * 100.0).round() as u8));
    }
    if (response.drag_stopped() || response.clicked())
        && let Some(pos) = response.interact_pointer_pos()
    {
        let value = (1.0 - (pos.y - track.top()) / track.height()).clamp(0.0, 1.0);
        app.volume_preview = None;
        app.actions
            .push(Action::SetVolume((value * 100.0).round() as u8));
    }
    let _ = palette;
}

/// Two crops of the same cached blur drift in opposite directions.
/// Only texture coordinates change, never the decoded image.
fn drifting_crop(base: Rect, phase: f32) -> Rect {
    let size = base.size() * (0.69 + 0.08 * (phase * 0.71).cos());
    let travel = (vec2(1.0, 1.0) - size) * 0.47;
    let center = base.center() + travel * vec2(phase.sin(), (phase * 0.83).cos());
    Rect::from_center_size(center, size)
}

fn paint_backdrop(app: &mut App, ui: &mut egui::Ui, rect: Rect, radius: f32) {
    theme::apply_local(ui, &theme::Palette::dark());
    let now = app.now_playing();
    let moving = !crate::motion::reduced(ui.ctx()) && app.settings.spicy_motion.scale() > 0.0;
    let phase = if moving {
        now.as_ref().map_or(0.0, |n| n.position_ms as f32 * 0.00023)
    } else {
        0.0
    };
    let art = now
        .as_ref()
        .and_then(|n| n.art_url.as_deref().or(n.art_small.as_deref()));
    let seed = app
        .now_playing_palette()
        .and_then(|colors| colors.iter().copied().find(|c| crate::images::has_hue(*c)));
    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
    painter.rect_filled(rect, radius, Color32::from_rgb(13, 12, 18));
    if let Some(texture) = app
        .lyrics_backdrop
        .texture(ui.ctx(), app.backend.art(), art)
    {
        let base = cover_uv(rect.size(), texture.resolution_vec2());
        for (angle, alpha) in [(phase, 255), (-phase + 2.1, 119)] {
            egui::Image::new(texture)
                .uv(drifting_crop(base, angle))
                .corner_radius(radius)
                .tint(Color32::from_rgba_unmultiplied(165, 165, 165, alpha))
                .paint_at(ui, rect);
        }
        if moving && now.as_ref().is_some_and(|n| n.playing) {
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }
    }
    let wash = if let Some([r, g, b]) = seed {
        let scale = 146.0 / f32::from(r.max(g).max(b));
        let [r, g, b] = [r, g, b].map(|v| (f32::from(v) * scale) as u8);
        Color32::from_rgba_unmultiplied(r, g, b, 100)
    } else {
        Color32::from_black_alpha(55)
    };
    painter.rect_filled(rect, radius, wash);
}

/// The `uv` window that fills `view` with `image` without stretching it.
fn cover_uv(view: egui::Vec2, image: egui::Vec2) -> Rect {
    let ratio = (view.x / view.y.max(1.0)) / (image.x / image.y.max(1.0));
    let size = if ratio > 1.0 {
        vec2(1.0, 1.0 / ratio)
    } else {
        vec2(ratio, 1.0)
    };
    Rect::from_center_size(pos2(0.5, 0.5), size)
}

/// The room the lyrics and their messages take, below the header.
fn inner(rect: Rect) -> Rect {
    Rect::from_min_max(
        pos2(rect.left() + 40.0, rect.top() + 90.0),
        pos2(rect.right() - 40.0, rect.bottom() - 30.0),
    )
}

/// Spicy's type scale: 7cqw of the lyrics column, floored at 1.85rem and
/// capped at 3.5rem, in the sidebar and on the full page alike. Static
/// lyrics are deliberately smaller and lighter: 5cqw, clamped between 0.8
/// and 2.5rem.
fn lyric_size(width: f32, _fullscreen: bool, synced: bool) -> f32 {
    if !synced {
        return (width * 0.05).clamp(12.8, 40.0);
    }
    (width * 0.07).clamp(29.6, 56.0)
}

/// The space after each line, in the container-relative units Spicy uses.
/// A line-synced source gets 2cqw; static and word-synced lines get 1cqw.
fn line_gap(width: f32, synced: bool, word_synced: bool) -> f32 {
    width
        * if synced && !word_synced {
            SYNCED_LINE_GAP
        } else {
            WORD_LINE_GAP
        }
}

/// The shadow-halo radius for a line `distance` lines from the sung one:
/// 1.25 points per line, capped. Zero for the sung line itself.
fn blur_amount(distance: usize) -> f32 {
    (BLUR_PER_LINE * distance as f32).min(BLUR_CAP)
}

/// The scale a resting word is painted at. A word-synced line's words rest
/// where their own springs settle: unsung at the curve's start (0.95),
/// sung-through at its end (1.0), so a word keeps its size across
/// deactivation instead of shrinking 5% in a frame. A line-synced line
/// rides its line spring instead.
fn inactive_word_scale(precise: bool, sung_past: bool, line_scale: f32) -> f32 {
    if precise {
        if sung_past {
            spline(WORD_SCALE, 1.0)
        } else {
            spline(WORD_SCALE, 0.0)
        }
    } else {
        line_scale
    }
}

/// How far a duet row shifts right so its end hugs the column's right edge.
fn duet_shift(width: f32, row_end: f32) -> f32 {
    (width - row_end).max(0.0)
}

/// The gradient alpha a whole resting line is painted at, as a fraction of
/// the line's own opacity: a sung-through line's words all sit at the lit
/// end of the sweep, a coming line's at the sweep's resting end.
fn gradient_factor(precise: bool, sung: bool) -> f32 {
    if sung {
        GRADIENT_SUNG
    } else if precise {
        GRADIENT_WORD_END
    } else {
        GRADIENT_LINE_END
    }
}

/// The overlay alpha that, composited over a resting glyph at
/// `rest * fade`, lands exactly on the lit end `filled * fade` of the
/// sweep, at every point of the line's fade rather than only at its end:
/// `1 - (1 - a)(1 - b) = filled * fade` solved for `b`.
fn overlay_alpha(rest: f32, filled: f32, fade: f32) -> u8 {
    let under = (rest * fade).clamp(0.0, 1.0);
    let over = ((filled * fade - under) / (1.0 - under).max(0.01)).clamp(0.0, 1.0);
    (over * 255.0).round() as u8
}

/// Where a click on a line seeks: its start, less the seek-fade
/// compensation.
fn seek_target(at_ms: u32) -> u32 {
    at_ms.saturating_sub(SEEK_COMPENSATION_MS)
}

/// A stretch of music with no words: Spicy draws three dots through it, each
/// swelling in its turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Interlude {
    /// The line it follows; `None` for the intro before the first line.
    after: Option<usize>,
    start_ms: u32,
    end_ms: u32,
}

/// When the line at `index` stops being sung. A source with syllable end
/// times says so itself, and so does a source that ends the line: either
/// may leave a gap before the next line that only the music fills. A
/// line-synced source carrying neither runs to the next line, so it has no
/// gap to find and no interlude: there is nothing to tell a breath from a
/// long instrumental.
fn vocal_end(lyrics: &Lyrics, index: usize) -> Option<u32> {
    let line = lyrics.lines.get(index)?;
    let start = line.at_ms?;
    let syllable_end = line
        .syllables
        .iter()
        .filter_map(|syllable| syllable.end_ms)
        .max();
    let end = syllable_end.into_iter().chain(line.end_ms).max()?;
    (end > start).then_some(end)
}

/// The interludes of a lyric sheet, in order: the intro before the first line
/// and every pause between a line's last syllable and the next line's start
/// that lasts at least [`INTERLUDE_GAP_MS`].
fn interludes(lyrics: &Lyrics) -> Vec<Interlude> {
    let mut found = Vec::new();
    if !lyrics.synced {
        return found;
    }
    if let Some(first) = lyrics
        .lines
        .iter()
        .find_map(|line| line.at_ms)
        .filter(|start| *start >= INTERLUDE_GAP_MS)
    {
        found.push(Interlude {
            after: None,
            start_ms: 0,
            end_ms: first,
        });
    }
    for index in 0..lyrics.lines.len() {
        let Some(start_ms) = vocal_end(lyrics, index) else {
            continue;
        };
        let Some(end_ms) = lyrics
            .lines
            .iter()
            .skip(index + 1)
            .find_map(|line| line.at_ms)
        else {
            continue;
        };
        if end_ms.saturating_sub(start_ms) >= INTERLUDE_GAP_MS {
            found.push(Interlude {
                after: Some(index),
                start_ms,
                end_ms,
            });
        }
    }
    found
}

/// The three dots in turn across an interlude, as Spicy times them: an even
/// third each, with the group finishing [`DOT_PRE_HIDDEN_MS`] plus a little
/// before the next vocal so it can fade out first.
fn dot_spans(interlude: &Interlude) -> [(u32, u32); 3] {
    let start = f64::from(interlude.start_ms);
    let total = f64::from(interlude.end_ms.saturating_sub(interlude.start_ms));
    let base = total / 3.0;
    let padding = -f64::from(DOT_PRE_HIDDEN_MS) - 50.0;
    let first = (start + base + padding / 3.0).max(start) as u32;
    let second = (start + base * 2.0 + padding * 2.0 / 3.0).max(f64::from(first)) as u32;
    let third = (start + total + padding).max(f64::from(second)) as u32;
    [
        (interlude.start_ms, first),
        (first, second),
        (second, third),
    ]
}

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How visible a row centred at `centre_y` is inside `viewport` in full
/// screen, where the reference's mask (and our hand-rolled fade, since
/// egui's own would paint a band over the art) fades rows out over the
/// outer 96 points at each edge.
fn edge_fade_at(viewport: Rect, centre_y: f32) -> f32 {
    let edge =
        ((centre_y - viewport.top()).min(viewport.bottom() - centre_y) / 96.0).clamp(0.0, 1.0);
    smoothstep(edge)
}

/// Whether the playhead is in the interlude, so the row belongs in the sheet
/// at all. A pause the words have not reached yet takes no room.
fn interlude_shown(interlude: &Interlude, position: u32) -> bool {
    position >= interlude.start_ms && position < interlude.end_ms
}

/// The row's height at `position`: it opens over the first moments of the
/// pause and closes over its last half second, so the next line neither jumps
/// in nor jumps back up. Outside the pause it takes no space.
fn interlude_height(interlude: &Interlude, position: u32, full: f32) -> f32 {
    if !interlude_shown(interlude, position) {
        return 0.0;
    }
    let opening = (position.saturating_sub(interlude.start_ms) as f32 / 220.0).min(1.0);
    let closing =
        (interlude.end_ms.saturating_sub(position) as f32 / DOT_PRE_HIDDEN_MS as f32).min(1.0);
    full * smoothstep(opening) * smoothstep(closing)
}

/// The dot line starts at the words' left edge rather than straddling the
/// middle of the row, so it reads as the next line's opening pause.
fn dot_centres(rect: Rect, radius: f32, spacing: f32) -> [egui::Pos2; 3] {
    let y = rect.center().y;
    std::array::from_fn(|dot| pos2(rect.left() + radius + dot as f32 * spacing, y))
}

/// One interlude row: three dots that swell, lift and glow in turn. The row
/// keeps its height whether or not it is showing, so the sheet never jumps
/// when the dots arrive.
#[allow(clippy::too_many_arguments)]
fn draw_interlude(
    ui: &mut egui::Ui,
    text_color: Color32,
    left: f32,
    width: f32,
    size: f32,
    position: u32,
    ordinal: usize,
    interlude: &Interlude,
    glow_on: bool,
    motion: &mut Motion,
    spring_dt: f32,
) -> Rect {
    // The row exists only while the pause does, and its height opens and
    // closes with the dots rather than reserving a gap all song long.
    let height = interlude_height(interlude, position, size * LINE_LEADING);
    let (slot, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let rect = Rect::from_min_size(pos2(left, slot.top()), slot.size());
    // The group fades in as the dots start and out over their last half
    // second, which is the fade Spicy gives its dot line.
    let arriving = (position.saturating_sub(interlude.start_ms) as f32 / 160.0).min(1.0);
    let leaving =
        (interlude.end_ms.saturating_sub(position) as f32 / DOT_PRE_HIDDEN_MS as f32).min(1.0);
    let group = smoothstep(arriving) * smoothstep(leaving);
    let spans = dot_spans(interlude);
    // Spicy's dots are bullets in a 1.3em line: their centres sit about half
    // the lyric size apart, with a little air around each.
    let spacing = size * 0.52;
    let radius = size * 0.16;
    let centres = dot_centres(rect, radius, spacing);
    let painter = ui.painter().with_clip_rect(ui.clip_rect());
    for (dot, (at, end)) in spans.iter().enumerate() {
        let fraction = if position >= *end {
            1.0
        } else if position < *at {
            0.0
        } else {
            progress(position, *at, *end)
        };
        let springs = motion.dots.entry((ordinal as u32, dot as u32)).or_default();
        springs.scale.goal = spline(DOT_SCALE, fraction);
        springs.lift.goal = spline(DOT_LIFT, fraction) * size;
        springs.glow.goal = spline(DOT_GLOW, fraction);
        springs.opacity.goal = spline(DOT_OPACITY, fraction);
        if spring_dt <= 0.0 {
            springs.scale.settle();
            springs.lift.settle();
            springs.glow.settle();
            springs.opacity.settle();
        }
        let scale = springs
            .scale
            .step(spring_dt, DOT_SCALE_HZ, DOT_SCALE_DAMPING);
        let lift = springs.lift.step(spring_dt, DOT_LIFT_HZ, DOT_LIFT_DAMPING);
        let glow = springs.glow.step(spring_dt, DOT_GLOW_HZ, DOT_GLOW_DAMPING);
        let opacity = springs
            .opacity
            .step(spring_dt, DOT_OPACITY_HZ, DOT_OPACITY_DAMPING);
        let x = centres[dot].x;
        let y = centres[dot].y + lift;
        let alpha = (opacity.clamp(0.0, 1.0) * group * 255.0).round() as u8;
        if alpha == 0 {
            continue;
        }
        // The glow the reference shadows its dots with, blurred 4 to 10
        // points out and reaching 90% white at the centre at the peak of
        // its turn. It is one radial gradient, not copies of the dot
        // offset around it: a solid disc copied that way keeps its edge
        // in every copy, so the shadow showed as a ring of overlapping
        // petals instead of fading into the background.
        if glow > 0.02 && glow_on {
            let glow = glow.clamp(0.0, 1.0);
            let blur = 4.0 + 6.0 * glow;
            let peak = (glow * 0.9 * 255.0 * group).round() as u8;
            if peak > 0 {
                painter.add(egui::Shape::mesh(dot_glow_mesh(
                    pos2(x, y),
                    radius * scale,
                    blur,
                    text_color,
                    peak,
                )));
            }
        }
        painter.circle_filled(pos2(x, y), radius * scale, with_alpha(text_color, alpha));
    }
    rect
}

/// One interlude dot's glow: a disc of `dot_radius` around `centre`, its
/// colour fading from `peak` at the middle through a quarter of that at
/// the dot's own edge to nothing `blur` points past it. The dot itself is
/// painted over the middle, so only the fading annulus past its edge shows.
fn dot_glow_mesh(centre: Pos2, dot_radius: f32, blur: f32, color: Color32, peak: u8) -> egui::Mesh {
    const SEGMENTS: usize = 24;
    let mut mesh = egui::Mesh::default();
    // Centre, the dot's edge, then the outer edge where the glow ends.
    mesh.colored_vertex(centre, with_alpha(color, peak));
    for ring in [dot_radius, dot_radius + blur] {
        // The outer ring carries no colour at all: the triangles into it
        // fade the last of the glow out instead of ending on an edge.
        let alpha = if ring == dot_radius { peak / 4 } else { 0 };
        for step in 0..SEGMENTS {
            let angle = std::f32::consts::TAU * step as f32 / SEGMENTS as f32;
            mesh.colored_vertex(
                centre + vec2(angle.cos(), angle.sin()) * ring,
                with_alpha(color, alpha),
            );
        }
    }
    for step in 0..SEGMENTS {
        let next = (step + 1) % SEGMENTS;
        let inner = (1 + step) as u32;
        let inner_next = (1 + next) as u32;
        mesh.add_triangle(0, inner, inner_next);
        let outer = (1 + SEGMENTS + step) as u32;
        let outer_next = (1 + SEGMENTS + next) as u32;
        mesh.add_triangle(inner, outer, outer_next);
        mesh.add_triangle(inner, outer_next, inner_next);
    }
    mesh
}

/// A centred lyrics notice, as Spicy shows one in place of the words: a quiet
/// title, a line of explanation under it, and no icon or card around them.
/// Returns whether the optional button under it was clicked.
fn notice(
    ui: &mut egui::Ui,
    rect: Rect,
    fullscreen: bool,
    title: &str,
    body: &str,
    button: Option<&str>,
) -> bool {
    let palette = theme::Palette::dark();
    let title_size = if fullscreen { 22.0 } else { 15.0 };
    let body_size = if fullscreen { 14.0 } else { 12.0 };
    let mut area = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::Center)),
    );
    area.add_space((rect.height() * SUNG_LINE_AT - title_size * 1.4).max(24.0));
    theme::text(&mut area, title, theme::semibold(title_size), palette.text);
    area.add_space(6.0);
    theme::text(
        &mut area,
        body,
        theme::regular(body_size),
        palette.secondary,
    );
    let Some(label) = button else {
        return false;
    };
    area.add_space(14.0);
    theme::pill_button(&mut area, &palette, label, false).clicked()
}

/// How many lines the Now Playing preview shows, the sung one included.
const NOW_PLAYING_LINES: usize = 5;

/// One of the round controls in the Now Playing lyrics block's header.
fn preview_button(
    ui: &mut egui::Ui,
    palette: &theme::Palette,
    icon: Icon,
    tooltip: &str,
) -> egui::Response {
    let side = if ui.max_rect().width() >= 140.0 {
        38.0
    } else {
        30.0
    };
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), tooltip));
    let hovered = response.hovered() || response.has_focus();
    let centre = rect.center();
    let (fill, outline, color) = if palette.dark {
        // Spotify's card controls are quiet translucent white rings over the
        // artwork, not tinted by the cover's palette.
        (
            Color32::from_white_alpha(if hovered { 34 } else { 14 }),
            Color32::from_white_alpha(if hovered { 110 } else { 70 }),
            if hovered {
                Color32::WHITE
            } else {
                Color32::from_white_alpha(235)
            },
        )
    } else {
        (
            if hovered {
                palette.surface_hover
            } else {
                palette.surface
            },
            palette.outline,
            if hovered {
                palette.text
            } else {
                palette.secondary
            },
        )
    };
    let radius = (side - 1.0) * 0.5;
    ui.painter().circle_filled(centre, radius, fill);
    ui.painter()
        .circle_stroke(centre, radius, egui::Stroke::new(1.0, outline));
    theme::paint_icon(ui, icon, rect, 14.0, color);
    theme::focus_ring(ui, &response);
    response.on_hover_text(tooltip)
}

/// The small live lyrics block in the Now Playing column: the same Spicy
/// renderer the column and full view use, showing a few lines around the sung
/// one with word fills, letter swells and glow, and a way into the full view.
/// It takes no scroll and no more height than its lines.
pub fn now_playing(app: &mut App, ui: &mut egui::Ui, palette: &theme::Palette) {
    if !app.settings.spicy_now_playing {
        return;
    }
    let Some(now) = app.now_playing() else {
        return;
    };
    let uri = &now.uri;
    let position = now.position_ms;
    ui.horizontal(|ui| {
        let heading = gettext(app.locale, "Lyrics");
        theme::text(ui, heading.as_ref(), theme::bold(19.0), palette.text);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            // Three round controls, as Spotify's Lyrics block has: open the
            // lyrics page, full screen, and the standard lyrics column.
            if preview_button(
                ui,
                palette,
                Icon::ChevronUp,
                &gettext(app.locale, "Spicy Lyrics page"),
            )
            .clicked()
            {
                app.actions.push(Action::ToggleSpicyLyrics);
            }
            if preview_button(
                ui,
                palette,
                Icon::Expand,
                &gettext(app.locale, "Full screen lyrics"),
            )
            .clicked()
            {
                // The full view this expands into is Spicy's own, so the
                // page flag goes on first: fullscreen without it would open
                // the ordinary lyrics view instead.
                if !app.spicy_lyrics {
                    app.actions.push(Action::ToggleSpicyLyrics);
                }
                app.actions.push(Action::SetLyricsFullscreen(true));
            }
            if preview_button(ui, palette, Icon::Mic, &gettext(app.locale, "Lyrics")).clicked() {
                app.actions.push(Action::ToggleLyricsPanel);
            }
        });
    });
    ui.add_space(25.0);
    let lyrics = match &app.lyrics {
        Loadable::Loaded(Some(lyrics))
            if app.lyrics_uri.as_deref() == Some(uri.as_str()) && !lyrics.instrumental =>
        {
            lyrics
        }
        _ => {
            theme::subtle(ui, palette, &gettext(app.locale, "No lyrics"));
            return;
        }
    };
    let active = lyrics.active_line(position);
    let interludes = interludes(lyrics);
    let intro = interludes
        .iter()
        .enumerate()
        .find(|(_, iv)| iv.after.is_none() && interlude_shown(iv, position));
    if active.is_none() && intro.is_none() {
        theme::subtle(
            ui,
            palette,
            &gettext(app.locale, "No timed lyrics for this track."),
        );
        return;
    }
    // Keep the sung line inside a full window near the song's end instead of
    // leaving the block mostly empty there. Before the first line the
    // window is the song's opening, dots and all.
    let start = match active {
        Some(active) => active.min(lyrics.lines.len().saturating_sub(NOW_PLAYING_LINES)),
        None => 0,
    };
    let end = (start + NOW_PLAYING_LINES).min(lyrics.lines.len());
    let width = ui.available_width();
    let word_synced = lyrics.lines.iter().any(|line| !line.syllables.is_empty());
    // Spotify's Now Playing block sets its preview large, so the next lines
    // read like the lyrics card in its column.
    let size = (width * 0.10).clamp(22.0, 29.0);
    let gap = line_gap(width, lyrics.synced, word_synced).max(6.0);
    let motion_id = egui::Id::unique("spicy-now-playing-motion");
    let mut motion = ui
        .ctx()
        .data_mut(|data| data.remove_temp::<Motion>(motion_id))
        .unwrap_or_default();
    motion.begin(uri);
    if !app.settings.spicy_now_playing_motion {
        motion.dt = 0.0;
    }
    let left = ui.available_rect_before_wrap().left();
    // The column can sit on a light surface, where Spicy's white words would
    // vanish; use the surface's own text colour there.
    let text_color = if palette.dark {
        Color32::WHITE
    } else {
        palette.text
    };
    let spring_dt = spring_dt(ui.ctx(), motion.dt, app.settings.spicy_motion);
    // The sheet is borrowed, not cloned per frame: the actions the lines
    // push and the settings they read split off the app here.
    let actions = &mut app.actions;
    let glow_enabled = app.settings.spicy_glow;
    let locale = app.locale;
    if start == 0
        && let Some((ordinal, interlude)) = intro
    {
        draw_interlude(
            ui,
            text_color,
            left,
            width,
            size,
            position,
            ordinal,
            interlude,
            glow_enabled,
            &mut motion,
            spring_dt,
        );
        ui.add_space(gap);
    }
    let has_duet = lyrics.lines.iter().any(|line| line.opposite_aligned);
    for (index, line) in lyrics.lines.iter().enumerate().take(end).skip(start) {
        draw_line(
            actions,
            glow_enabled,
            spring_dt,
            ui,
            lyrics,
            index,
            line,
            position,
            now.duration_ms,
            left,
            width,
            size,
            text_color,
            active == Some(index),
            active,
            has_duet,
            &mut motion,
        );
        for (bg_index, bg) in line.background.iter().enumerate() {
            draw_background_line(
                actions,
                glow_enabled,
                ui,
                line,
                bg,
                index,
                bg_index,
                position,
                now.duration_ms,
                left,
                width,
                size,
                text_color,
                has_duet,
                &mut motion,
                spring_dt,
            );
        }
        ui.add_space(gap);
        if let Some((ordinal, interlude)) = interludes
            .iter()
            .enumerate()
            .find(|(_, iv)| iv.after == Some(index) && interlude_shown(iv, position))
        {
            draw_interlude(
                ui,
                text_color,
                left,
                width,
                size,
                position,
                ordinal,
                interlude,
                glow_enabled,
                &mut motion,
                spring_dt,
            );
            ui.add_space(gap);
        }
    }
    motion.dots.retain(|(ordinal, _), _| {
        interludes
            .get(*ordinal as usize)
            .is_some_and(|iv| interlude_shown(iv, position))
    });
    // Word springs belong to the sung line only; keeping a dead line's
    // unsettled springs around would ask for frames forever.
    motion
        .springs
        .retain(|(line, _, _), _| active == Some(*line as usize));
    if let Some(attribution) = lyrics.attribution.as_ref() {
        widgets::lyrics_attribution(actions, locale, ui, attribution, 11.0, palette);
    }
    let animating = motion.animating();
    ui.ctx()
        .data_mut(|data| data.insert_temp(motion_id, motion));
    // The block keeps its own frame clock, as the column does; without one it
    // only moved when something else happened to repaint.
    if animating {
        ui.ctx().request_repaint();
    } else if now.playing {
        ui.ctx()
            .request_repaint_after(Duration::from_millis(FRAME_MS));
    }
}

fn contents(app: &mut App, ui: &mut egui::Ui, rect: Rect, top_inset: f32, fullscreen: bool) {
    let palette = theme::Palette::dark();
    let area_rect = || if fullscreen { rect } else { inner(rect) };
    let Some(now) = app.now_playing() else {
        notice(
            ui,
            area_rect(),
            fullscreen,
            &gettext(app.locale, "Nothing playing"),
            &gettext(app.locale, "Play a song to see its lyrics."),
            None,
        );
        return;
    };
    let lyrics = match &app.lyrics {
        Loadable::NotLoaded | Loadable::Loading => {
            let mut area = ui.new_child(UiBuilder::new().max_rect(area_rect()));
            widgets::loading_row(&mut area, &palette, app.locale);
            return;
        }
        Loadable::Failed(error) => {
            let message = gettext(
                app.locale,
                // Translators: Keep {error} unchanged. It is the original failure detail.
                "Couldn't fetch the lyrics: {error}",
            )
            .replace("{error}", error);
            if notice(
                ui,
                area_rect(),
                fullscreen,
                &gettext(app.locale, "Couldn't get the lyrics"),
                &message,
                Some(&gettext(app.locale, "Try again")),
            ) {
                app.actions.push(Action::RetryLyrics);
            }
            return;
        }
        Loadable::Loaded(None) => {
            notice(
                ui,
                area_rect(),
                fullscreen,
                &gettext(app.locale, "No lyrics"),
                &gettext(app.locale, "No lyrics found for this track."),
                None,
            );
            return;
        }
        Loadable::Loaded(Some(lyrics)) if lyrics.instrumental => {
            notice(
                ui,
                area_rect(),
                fullscreen,
                &gettext(app.locale, "Instrumental"),
                &gettext(app.locale, "No timed lyrics for this track."),
                None,
            );
            return;
        }
        Loadable::Loaded(Some(lyrics)) => lyrics,
    };
    let motion_id = egui::Id::unique("spicy-lyrics-motion");
    let mut motion = ui
        .ctx()
        .data_mut(|data| data.remove_temp::<Motion>(motion_id))
        .unwrap_or_default();
    motion.begin(&now.uri);
    if app.lyrics_line_shown.is_none() && app.lyrics_following {
        motion.scrolled = None;
    }
    let interludes = interludes(lyrics);

    let active = lyrics.active_line(now.position_ms);
    // A Follow click resets the remembered line after drawing, as the side
    // panel does; other frames record the shown line first.
    if !app
        .actions
        .iter()
        .any(|action| matches!(action, Action::FollowLyrics))
    {
        app.actions.push(Action::LyricsLineShown(active));
    }
    let width = if fullscreen {
        rect.width()
    } else {
        (rect.width() * 0.86).clamp(200.0, 1180.0).min(rect.width())
    };
    let column = if fullscreen {
        rect
    } else {
        Rect::from_min_max(
            pos2(rect.center().x - width / 2.0, rect.top() + top_inset),
            pos2(rect.center().x + width / 2.0, rect.bottom() - 18.0),
        )
    };
    let mut ui = ui.new_child(UiBuilder::new().max_rect(column));
    let viewport = ui.available_rect_before_wrap();
    let size = lyric_size(width, fullscreen, lyrics.synced);
    let word_synced = lyrics.lines.iter().any(|line| !line.syllables.is_empty());
    let gap =
        line_gap(width, lyrics.synced, word_synced) + if lyrics.synced { size * 0.43 } else { 0.0 };
    let has_duet = lyrics.lines.iter().any(|line| line.opposite_aligned);
    let manual_scroll = ui.rect_contains_pointer(viewport)
        && ui.input(|input| {
            input.smooth_scroll_delta.y != 0.0
                || (input.pointer.primary_down() && input.pointer.delta().y != 0.0)
        });
    if manual_scroll {
        motion.last_scroll = Some(Instant::now());
    }
    let resume = !app.lyrics_following
        && !manual_scroll
        && now.playing
        && motion
            .last_scroll
            .is_some_and(|at| at.elapsed() >= Duration::from_secs(5));
    if resume {
        app.actions.push(Action::FollowLyrics);
        motion.last_scroll = None;
    }
    let following = (app.lyrics_following || resume) && !manual_scroll;
    let window_fullscreen = app.lyrics_fullscreen.is_some();
    let animation = crate::motion::scroll(
        ui.ctx(),
        if app.settings.spicy_motion.scale() == 0.0 {
            0.0
        } else {
            0.37
        },
    );
    let spring_dt = spring_dt(ui.ctx(), motion.dt, app.settings.spicy_motion);
    // The sheet is borrowed, not cloned per frame: the actions the lines
    // push and the settings they read split off the app here.
    let actions = &mut app.actions;
    let glow_enabled = app.settings.spicy_glow;
    let locale = app.locale;
    // egui's edge fade paints the panel's fill over the scroll edge. On the
    // full-screen art backdrop that becomes an opaque black band, so the
    // full-screen view opts out and keeps Spicy's clean edge.
    ui.spacing_mut().scroll.fade.strength = if fullscreen { 0.0 } else { 0.6 };
    // The floating thumb the theme styles (dormant until the area is
    // hovered or scrolled, then halfway white) rides over the lines' 5cqw
    // right padding, as the reference's auto-hiding thumb does.
    egui::ScrollArea::vertical()
        .scroll_bar_visibility(if window_fullscreen {
            egui::scroll_area::ScrollBarVisibility::AlwaysHidden
        } else {
            egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded
        })
        .id_salt(("spicy-lyrics-scroll", &now.uri, fullscreen))
        .auto_shrink([false, false])
        .show(&mut ui, |ui| {
            let top_rect =
                Rect::from_min_size(pos2(column.left(), ui.cursor().min.y), vec2(1.0, 1.0));
            // Room for the first line to sit where a sung line sits, and for
            // the last to rise to it.
            let padding = if lyrics.synced {
                (viewport.height() * SUNG_LINE_AT - SUNG_LINE_OFFSET - size).max(12.0)
            } else {
                12.0
            };
            ui.add_space(padding);
            // The row the view follows, with its scroll key: a line's index,
            // or -2 minus an interlude's ordinal while only music plays.
            let mut active_target: Option<(Rect, i32)> = None;
            // Only the pause the words are in takes a row; one later in the
            // song would otherwise sit in the sheet as a blank stretch.
            let interlude_at = |after: Option<usize>| {
                interludes.iter().enumerate().find(|(_, interlude)| {
                    interlude.after == after && interlude_shown(interlude, now.position_ms)
                })
            };
            for (index, line) in lyrics.lines.iter().enumerate() {
                // The intro counts as an interlude too: long before the first
                // word, Spicy shows the same three dots.
                if index == 0
                    && let Some((ordinal, interlude)) = interlude_at(None)
                {
                    let fade = if fullscreen {
                        edge_fade_at(viewport, ui.cursor().top() + size * 0.6)
                    } else {
                        1.0
                    };
                    let rect = ui
                        .scope(|ui| {
                            ui.multiply_opacity(fade);
                            draw_interlude(
                                ui,
                                Color32::WHITE,
                                column.left(),
                                width,
                                size,
                                now.position_ms,
                                ordinal,
                                interlude,
                                glow_enabled,
                                &mut motion,
                                spring_dt,
                            )
                        })
                        .inner;
                    active_target = Some((rect, -2 - ordinal as i32));
                }
                let is_active = active == Some(index);
                // Full screen has no scroll fade of its own (egui's would
                // paint a black band over the art), so lines fade out by
                // hand as they cross the top and bottom edges, as the
                // reference's mask fades them.
                let edge_fade = if fullscreen {
                    edge_fade_at(viewport, ui.cursor().top() + size * 0.6)
                } else {
                    1.0
                };
                let rect = ui
                    .scope(|ui| {
                        ui.multiply_opacity(edge_fade);
                        draw_line(
                            actions,
                            glow_enabled,
                            spring_dt,
                            ui,
                            lyrics,
                            index,
                            line,
                            now.position_ms,
                            now.duration_ms,
                            column.left(),
                            width,
                            size,
                            Color32::WHITE,
                            is_active,
                            active,
                            has_duet,
                            &mut motion,
                        )
                    })
                    .inner;
                if is_active {
                    active_target = Some((rect, index as i32));
                }
                // Background vocals sit tight under their lead, inside
                // the gap that follows it.
                for (bg_index, bg) in line.background.iter().enumerate() {
                    let fade = if fullscreen {
                        edge_fade_at(viewport, ui.cursor().top() + size * 0.45)
                    } else {
                        1.0
                    };
                    ui.scope(|ui| {
                        ui.multiply_opacity(fade);
                        draw_background_line(
                            actions,
                            glow_enabled,
                            ui,
                            line,
                            bg,
                            index,
                            bg_index,
                            now.position_ms,
                            now.duration_ms,
                            column.left(),
                            width,
                            size,
                            Color32::WHITE,
                            has_duet,
                            &mut motion,
                            spring_dt,
                        );
                    });
                }
                ui.add_space(gap);
                // An instrumental stretch is its own row, and the row the view
                // follows while only the music plays.
                if let Some((ordinal, interlude)) = interlude_at(Some(index)) {
                    let fade = if fullscreen {
                        edge_fade_at(viewport, ui.cursor().top() + size * 0.6)
                    } else {
                        1.0
                    };
                    let rect = ui
                        .scope(|ui| {
                            ui.multiply_opacity(fade);
                            draw_interlude(
                                ui,
                                Color32::WHITE,
                                column.left(),
                                width,
                                size,
                                now.position_ms,
                                ordinal,
                                interlude,
                                glow_enabled,
                                &mut motion,
                                spring_dt,
                            )
                        })
                        .inner;
                    active_target = Some((rect, -2 - ordinal as i32));
                }
            }
            // A pause that has passed, or not arrived, keeps no dot springs:
            // their last fade would otherwise keep asking for frames.
            motion.dots.retain(|(ordinal, _), _| {
                interludes
                    .get(*ordinal as usize)
                    .is_some_and(|interlude| interlude_shown(interlude, now.position_ms))
            });
            if let Some(attribution) = lyrics.attribution.as_ref() {
                widgets::lyrics_attribution(
                    actions,
                    locale,
                    ui,
                    attribution,
                    (size * 0.55).clamp(11.0, 15.0),
                    &palette,
                );
            }
            // Words without timing can only be followed by the clock.
            if following && !lyrics.synced && now.duration_ms > 0 {
                let fraction =
                    (f64::from(now.position_ms) / f64::from(now.duration_ms)).clamp(0.0, 1.0);
                let content = ui.min_rect();
                let y = content.top() + content.height() * fraction as f32;
                ui.scroll_to_rect_animation(
                    Rect::from_min_max(pos2(content.left(), y), pos2(content.right(), y + 1.0)),
                    Some(Align::Center),
                    animation,
                );
            }
            // Word springs of lines that are no longer sung are dropped:
            // nothing steps them again, and an unsettled one would keep
            // asking for frames long after its line passed.
            motion
                .springs
                .retain(|(line, _, _), _| active == Some(*line as usize));
            ui.add_space((viewport.height() * (1.0 - SUNG_LINE_AT) + SUNG_LINE_OFFSET).max(60.0));
            // Scroll only after the lines, credits and bottom spacer are all
            // allocated, so the target is never clamped to the content built
            // so far. That clamp is what kept the active line above centre.
            // Starting a new glide every frame would keep chasing the target.
            if following {
                let key = (
                    active_target.map_or(-1, |(_, marker)| marker),
                    viewport.width().round() as u32,
                    viewport.height().round() as u32,
                );
                if motion.scrolled != Some(key) {
                    motion.scrolled = Some(key);
                    match active_target {
                        Some((rect, _)) => show_sung_line(
                            ui,
                            rect,
                            Some(animation),
                            if window_fullscreen { 0.475 } else { 0.53 },
                        ),
                        None if lyrics.synced => {
                            ui.scroll_to_rect_animation(top_rect, Some(Align::Min), animation)
                        }
                        None => {}
                    }
                }
            } else {
                motion.scrolled = None;
            }
        });
    let animating = motion.animating();
    ui.ctx()
        .data_mut(|data| data.insert_temp(motion_id, motion));
    if !following && !manual_scroll {
        let mut button = ui.new_child(
            UiBuilder::new()
                .max_rect(Rect::from_center_size(
                    pos2(viewport.center().x, viewport.bottom() - 30.0),
                    vec2(150.0, 40.0),
                ))
                .layout(Layout::top_down(Align::Center)),
        );
        if theme::pill_button(
            &mut button,
            &palette,
            &crate::i18n::pgettext(locale, "lyrics", "Follow"),
            false,
        )
        .clicked()
        {
            app.actions.push(Action::FollowLyrics);
        }
    }
    if manual_scroll && app.lyrics_following {
        app.actions.push(Action::PauseLyricsFollow);
    }
    if animating {
        ui.ctx().request_repaint();
    } else if now.playing {
        ui.ctx()
            .request_repaint_after(Duration::from_millis(FRAME_MS));
    }
}

/// A glyph size rounded to a quarter pixel. The springs change the scale
/// every frame; laying text out at a slightly different size each time makes
/// the shaper rasterise a new glyph and the hinting snap between sizes, which
/// reads as a tremor. A quarter pixel is invisible and leaves one galley per
/// real step.
fn animated_font(size: f32) -> FontId {
    theme::bold((size * 4.0).round() / 4.0)
}

/// One word or split letter, with its karaoke fill and optional glow. Glow is
/// drawn behind every glyph in a separate pass, as the extension's text shadow
/// is, so it can never cover the words around it.
#[derive(Clone)]
struct SpicyGlyph {
    galley: Arc<egui::Galley>,
    halo: Option<Arc<egui::Galley>>,
    pos: Pos2,
    halo_pos: Pos2,
    halo_alpha: u8,
    halo_radius: f32,
    fill: f32,
    vertical: bool,
    /// The fill sweeps in from the right edge, as it does on a
    /// right-to-left line.
    from_right: bool,
    rest_alpha: u8,
    fill_alpha: u8,
}

#[allow(clippy::too_many_arguments)]
fn push_glyph(
    glyphs: &mut Vec<SpicyGlyph>,
    painter: &egui::Painter,
    text: &str,
    font: FontId,
    center: Pos2,
    halo_alpha: u8,
    halo_radius: f32,
    fill: f32,
    vertical: bool,
    from_right: bool,
    rest_alpha: u8,
    fill_alpha: u8,
) {
    let galley = painter.layout_no_wrap(text.to_owned(), font.clone(), Color32::PLACEHOLDER);
    let pos = pos2(
        center.x - galley.size().x / 2.0,
        center.y - galley.size().y / 2.0,
    );
    // The halo is the same shaping at the same size, so it reuses this
    // galley instead of laying the word out a second time.
    let (halo, halo_pos) = if halo_alpha > 0 {
        (Some(galley.clone()), pos)
    } else {
        (None, pos)
    };
    glyphs.push(SpicyGlyph {
        galley,
        halo,
        pos,
        halo_pos,
        halo_alpha,
        halo_radius,
        fill,
        vertical,
        from_right,
        rest_alpha,
        fill_alpha,
    });
}

/// Spicy draws white glyphs because its surfaces are dark. The Now Playing
/// column keeps the interface's light appearance, so the same renderer takes
/// its glyph colour from the surface it sits on.
fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

/// A word box's settled fill, its soft band width and its edge, sweeping
/// in from the left ordinarily and from the right on a right-to-left line
/// (the reference runs its gradient at −90° there).
fn horizontal_fill(rect: Rect, fill: f32, from_right: bool) -> (Rect, f32, f32) {
    if from_right {
        let edge = (rect.right() - rect.width() * fill).clamp(rect.left(), rect.right());
        (
            Rect::from_min_max(pos2(edge, rect.top()), rect.max),
            rect.width() * FILL_BAND,
            edge,
        )
    } else {
        let edge = (rect.left() + rect.width() * fill).clamp(rect.left(), rect.right());
        (
            Rect::from_min_max(rect.min, pos2(edge, rect.bottom())),
            rect.width() * FILL_BAND,
            edge,
        )
    }
}

fn paint_glyphs(
    painter: &egui::Painter,
    glyphs: &[SpicyGlyph],
    color: Color32,
    line_fill_y: f32,
    clip: Rect,
) {
    // Same-size copies on two rings out to the halo radius make the soft
    // shadow behind the glyph: the glow the sung word wears, and the
    // depth-of-field shadow a resting line gains with its distance from
    // the sung one. A larger second galley would read as a duplicate word,
    // not a shadow. Offscreen glyphs pay for no shadow at all.
    for glyph in glyphs
        .iter()
        .filter_map(|glyph| glyph.halo.as_ref().map(|halo| (glyph, halo)))
    {
        let bounds =
            Rect::from_min_size(glyph.0.halo_pos, glyph.1.size()).expand(glyph.0.halo_radius);
        if !bounds.intersects(clip) {
            continue;
        }
        for (ring, weight) in [(1.0, 0.45), (0.66, 0.7), (0.33, 1.35)] {
            let alpha = (f32::from(glyph.0.halo_alpha) * weight / 20.0).round() as u8;
            if alpha == 0 {
                continue;
            }
            let r = glyph.0.halo_radius * ring;
            for offset in [
                vec2(-r, 0.0),
                vec2(r, 0.0),
                vec2(0.0, -r),
                vec2(0.0, r),
                vec2(
                    -r * std::f32::consts::FRAC_1_SQRT_2,
                    -r * std::f32::consts::FRAC_1_SQRT_2,
                ),
                vec2(
                    r * std::f32::consts::FRAC_1_SQRT_2,
                    r * std::f32::consts::FRAC_1_SQRT_2,
                ),
                vec2(
                    -r * std::f32::consts::FRAC_1_SQRT_2,
                    r * std::f32::consts::FRAC_1_SQRT_2,
                ),
                vec2(
                    r * std::f32::consts::FRAC_1_SQRT_2,
                    -r * std::f32::consts::FRAC_1_SQRT_2,
                ),
            ] {
                painter.galley(
                    glyph.0.halo_pos + offset,
                    glyph.1.clone(),
                    with_alpha(color, alpha),
                );
            }
        }
    }
    for glyph in glyphs {
        painter.galley(
            glyph.pos,
            glyph.galley.clone(),
            with_alpha(color, glyph.rest_alpha),
        );
    }
    for glyph in glyphs {
        if glyph.fill <= 0.0 && (glyph.fill == 0.0 || glyph.fill <= -FILL_BAND || glyph.vertical) {
            continue;
        }
        let rect = Rect::from_min_size(glyph.pos, glyph.galley.size());
        // The gradient is a 20% soft band, not a hard wipe. Paint the settled
        // part solid, then fade the band out in slices over the resting glyph.
        let (solid, band, edge) = if glyph.vertical {
            let edge = line_fill_y.clamp(rect.top(), rect.bottom());
            (
                Rect::from_min_max(pos2(rect.left(), rect.top()), pos2(rect.right(), edge)),
                rect.height() * FILL_BAND,
                edge,
            )
        } else {
            let (solid, band, edge) = horizontal_fill(rect, glyph.fill.max(0.0), glyph.from_right);
            let lead = rect.width() * glyph.fill.min(0.0);
            (
                solid,
                band,
                if glyph.from_right {
                    edge - lead
                } else {
                    edge + lead
                },
            )
        };
        let solid = solid.intersect(rect).intersect(clip);
        if solid.width() > 0.0 && solid.height() > 0.0 {
            painter.with_clip_rect(solid).galley(
                glyph.pos,
                glyph.galley.clone(),
                with_alpha(color, glyph.fill_alpha),
            );
        }
        if band <= 0.0 || glyph.fill >= 0.999 && !glyph.vertical {
            continue;
        }
        const STEPS: u8 = 6;
        for step in 0..STEPS {
            let from = f32::from(step) / f32::from(STEPS);
            let to = f32::from(step + 1) / f32::from(STEPS);
            let piece = if glyph.vertical {
                Rect::from_min_max(
                    pos2(rect.left(), edge + band * from),
                    pos2(rect.right(), edge + band * to),
                )
            } else if glyph.from_right {
                Rect::from_min_max(
                    pos2(edge - band * to, rect.top()),
                    pos2(edge - band * from, rect.bottom()),
                )
            } else {
                Rect::from_min_max(
                    pos2(edge + band * from, rect.top()),
                    pos2(edge + band * to, rect.bottom()),
                )
            };
            let piece = piece.intersect(rect).intersect(clip);
            if piece.width() <= 0.0 || piece.height() <= 0.0 {
                continue;
            }
            // The band falls from the filled alpha to the resting alpha; the
            // overlay carries only the filled part because the rest glyph is
            // already underneath.
            let t = 1.0 - (from + to) * 0.5;
            let alpha = (f32::from(glyph.fill_alpha) * t).round() as u8;
            if alpha == 0 {
                continue;
            }
            painter.with_clip_rect(piece).galley(
                glyph.pos,
                glyph.galley.clone(),
                with_alpha(color, alpha),
            );
        }
    }
}

/// Font advances reused across a line and between lines with the same size.
/// Kept in the view's `Motion`, so the caches survive from frame to frame
/// instead of measuring every word again each repaint.
#[derive(Clone, Default)]
struct Measure {
    /// One cache per text size in use (lead size, background size at three
    /// quarters of it, the preview's own size), keyed by the size's bits. A
    /// single shared cache keyed by whichever size came last would clear
    /// itself on every alternation and re-measure every word each frame.
    /// At most a few sizes live at once; a window resize sweeps through
    /// many, so the set resets rather than growing without bound.
    sizes: HashMap<u32, SizeCache>,
}

#[derive(Clone, Default)]
struct SizeCache {
    advances: HashMap<char, f32>,
    words: HashMap<String, f32>,
}

/// A damped spring, solved in closed form so its motion does not depend on
/// how often the window happens to repaint.
#[derive(Clone, Copy)]
struct Spring {
    value: f32,
    velocity: f32,
    goal: f32,
}

impl Spring {
    fn new(value: f32) -> Self {
        Self {
            value,
            velocity: 0.0,
            goal: value,
        }
    }

    fn moving(&self) -> bool {
        self.velocity.abs() > 0.0005 || (self.value - self.goal).abs() > 0.0005
    }

    /// Land on the goal at once: still lyrics have no time to travel in.
    fn settle(&mut self) {
        self.value = self.goal;
        self.velocity = 0.0;
    }

    fn step(&mut self, dt: f32, hz: f32, damping: f32) -> f32 {
        if dt <= 0.0 {
            return self.value;
        }
        let omega = std::f32::consts::TAU * hz;
        let decay = (-damping * omega * dt).exp();
        let offset = self.value - self.goal;
        if damping >= 1.0 {
            let c = self.velocity + damping * omega * offset;
            self.value = self.goal + (offset + c * dt) * decay;
            self.velocity = (self.velocity - c * damping * omega * dt) * decay;
            return self.value;
        }
        // Underdamped springs oscillate, so the exact solution needs both a
        // sine and a cosine term. A linear envelope would only critically damp.
        let damped = omega * (1.0 - damping * damping).sqrt();
        let (sin, cos) = (damped * dt).sin_cos();
        let b = (self.velocity + damping * omega * offset) / damped;
        self.value = self.goal + decay * (offset * cos + b * sin);
        self.velocity = decay
            * ((-damping * omega * offset + b * damped) * cos
                + (-damping * omega * b - offset * damped) * sin);
        self.value
    }
}

impl Default for Spring {
    fn default() -> Self {
        Self::new(0.0)
    }
}

#[derive(Clone, Copy)]
struct Springs {
    scale: Spring,
    lift: Spring,
    glow: Spring,
}

impl Springs {
    /// A word's springs at rest: dimensionless lift, as the word path
    /// steps it and scales by the lyric size afterwards.
    fn word() -> Self {
        Self {
            scale: Spring::new(spline(WORD_SCALE, 0.0)),
            lift: Spring::new(spline(WORD_LIFT, 0.0)),
            glow: Spring::new(0.0),
        }
    }

    /// A split letter's springs at rest: lift in points, at the letter
    /// path's own twice-size scaling.
    fn letter(size: f32) -> Self {
        Self {
            scale: Spring::new(spline(LETTER_SCALE, 0.0)),
            lift: Spring::new(spline(LETTER_LIFT, 0.0) * size * 2.0),
            glow: Spring::new(0.0),
        }
    }
}

impl Default for Springs {
    fn default() -> Self {
        Self::word()
    }
}

/// A line's fade and scale, kept between frames so a line change eases
/// instead of flipping.
#[derive(Clone, Copy)]
struct LineSprings {
    alpha: Spring,
    scale: Spring,
}

impl LineSprings {
    fn at(alpha: f32, scale: f32) -> Self {
        Self {
            alpha: Spring::new(alpha),
            scale: Spring::new(scale),
        }
    }
}

/// One interlude dot's channels: Spicy's dots add opacity to the word set.
#[derive(Clone, Copy)]
struct DotSprings {
    scale: Spring,
    lift: Spring,
    glow: Spring,
    opacity: Spring,
}

impl DotSprings {
    fn idle() -> Self {
        Self {
            scale: Spring::new(spline(DOT_SCALE, 0.0)),
            lift: Spring::new(spline(DOT_LIFT, 0.0)),
            glow: Spring::new(0.0),
            opacity: Spring::new(spline(DOT_OPACITY, 0.0)),
        }
    }

    fn moving(&self) -> bool {
        self.scale.moving() || self.lift.moving() || self.glow.moving() || self.opacity.moving()
    }
}

impl Default for DotSprings {
    fn default() -> Self {
        Self::idle()
    }
}

/// Per-element spring state for the view. Keeping it in egui's temporary data
/// lets the side panel, full screen and Now playing preview share one clock.
#[derive(Clone, Default)]
struct Motion {
    uri: String,
    last_frame: Option<Instant>,
    dt: f32,
    springs: HashMap<(u32, u32, u32), Springs>,
    lines: HashMap<u32, LineSprings>,
    dots: HashMap<(u32, u32), DotSprings>,
    measure: Measure,
    /// Split letters' centres within their shaped syllable, by text size
    /// then text: plain numbers, so (unlike galleys) they stay valid across
    /// frames. `None` caches a shaping whose glyphs did not line up with
    /// the letters, which falls back to isolated advances.
    centres: HashMap<u32, CentresByText>,
    /// Scratch glyph buffer, taken and cleared per line instead of
    /// allocating a fresh vector for every line of every frame.
    glyphs: Vec<SpicyGlyph>,
    /// The scroll target last asserted, as (row, width, height): the sung
    /// row's index, negated past -1 for an interlude's ordinal. A line
    /// change scrolls once instead of chasing its target every frame.
    scrolled: Option<(i32, u32, u32)>,
    last_scroll: Option<Instant>,
}

/// Shaped letter centres by syllable text, at one text size.
type CentresByText = HashMap<String, Option<Arc<[f32]>>>;

impl Motion {
    fn begin(&mut self, uri: &str) {
        let now = Instant::now();
        if self.uri != uri {
            self.uri.clear();
            self.uri.push_str(uri);
            self.springs.clear();
            self.lines.clear();
            self.dots.clear();
            self.measure = Measure::default();
            self.centres.clear();
            self.glyphs.clear();
            self.scrolled = None;
            self.last_scroll = None;
            self.last_frame = Some(now);
            self.dt = 0.0;
            return;
        }
        self.dt = self
            .last_frame
            .map_or(0.0, |last| (now - last).as_secs_f32())
            .clamp(0.0, 0.05);
        self.last_frame = Some(now);
    }

    fn animating(&self) -> bool {
        self.springs
            .values()
            .any(|springs| springs.scale.moving() || springs.lift.moving() || springs.glow.moving())
            || self
                .lines
                .values()
                .any(|line| line.alpha.moving() || line.scale.moving())
            || self.dots.values().any(DotSprings::moving)
    }

    /// The shaped centres of `text` at `size`, from cache when they were
    /// computed before: shaping a syllable every frame to learn where its
    /// letters sit costs a layout per held word per frame, for numbers
    /// that never change.
    fn shaped_centres(
        &mut self,
        painter: &egui::Painter,
        text: &str,
        font: &FontId,
        size: f32,
    ) -> Option<Arc<[f32]>> {
        let key = size.to_bits();
        if let Some(cached) = self.centres.get(&key).and_then(|by_text| by_text.get(text)) {
            return cached.clone();
        }
        let galley = painter.layout_no_wrap(text.to_owned(), font.clone(), Color32::PLACEHOLDER);
        let computed = shaped_centres(&galley, text).map(|centres| Arc::from(centres.as_slice()));
        if !self.centres.contains_key(&key) && self.centres.len() >= 4 {
            self.centres.clear();
        }
        self.centres
            .entry(key)
            .or_default()
            .insert(text.to_owned(), computed.clone());
        computed
    }
}

impl Measure {
    fn cache(&mut self, size: f32) -> &mut SizeCache {
        let key = size.to_bits();
        if !self.sizes.contains_key(&key) && self.sizes.len() >= 4 {
            self.sizes.clear();
        }
        self.sizes.entry(key).or_default()
    }

    fn advance(&mut self, ui: &egui::Ui, font: &FontId, size: f32, ch: char) -> f32 {
        if let Some(width) = self
            .sizes
            .get(&size.to_bits())
            .and_then(|cache| cache.advances.get(&ch))
        {
            return *width;
        }
        let width = ui
            .painter()
            .layout_no_wrap(ch.to_string(), font.clone(), Color32::WHITE)
            .size()
            .x
            .max(if ch == ' ' { size * 0.25 } else { 0.0 });
        self.cache(size).advances.insert(ch, width);
        width
    }

    /// The shaped width of a word, so manual wrapping uses the same advances
    /// as the galley the passive path paints.
    fn word(&mut self, ui: &egui::Ui, font: &FontId, size: f32, text: &str) -> f32 {
        if let Some(width) = self
            .sizes
            .get(&size.to_bits())
            .and_then(|cache| cache.words.get(text))
        {
            return *width;
        }
        let width = ui
            .painter()
            .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
            .size()
            .x;
        self.cache(size).words.insert(text.to_owned(), width);
        width
    }
}

/// A background vocal sung under its lead line: three quarters of the
/// lyric size at weight 600, its gradient running only from 0.3 to 0.6
/// white, tight under the lead it echoes. Its words fill and glow on
/// their own spans; a click seeks to the lead's start, as a lead word
/// click does.
#[allow(clippy::too_many_arguments)]
fn draw_background_line(
    actions: &mut Vec<Action>,
    glow_enabled: bool,
    ui: &mut egui::Ui,
    lead: &crate::lyrics::Line,
    bg: &crate::lyrics::Line,
    index: usize,
    bg_index: usize,
    position: u32,
    duration: u32,
    left: f32,
    width: f32,
    size: f32,
    text_color: Color32,
    has_duet: bool,
    motion: &mut Motion,
    spring_dt: f32,
) -> Rect {
    let at = bg.at_ms.unwrap_or(0);
    let sung_past = position >= bg.end_ms.unwrap_or(at);
    let singing = position >= at && !sung_past;
    let rtl = crate::bidi::is_rtl(&bg.text);
    let units =
        crate::lyrics::line_units(bg, crate::lyrics::standalone_line_end(bg, duration), true);
    let units = if rtl {
        group_word_fragments(units)
    } else {
        units
    };
    if units.is_empty() {
        return Rect::from_min_size(pos2(left, ui.cursor().top()), vec2(width, 0.0));
    }
    let bg_size = size * 0.75;
    let layout_font = theme::semibold(bg_size);
    let text_width = if has_duet && !rtl {
        width * 0.85
    } else {
        width * 0.95
    };
    let duet = lead.opposite_aligned && !rtl;
    let mut x = 0.0;
    let mut row = 0u32;
    let mut layout: Vec<(usize, f32, f32, u32)> = Vec::with_capacity(units.len());
    for (unit_index, unit) in units.iter().enumerate() {
        let w = motion.measure.word(ui, &layout_font, bg_size, &unit.text);
        let gap = if unit.space_before && !layout.is_empty() {
            motion.measure.advance(ui, &layout_font, bg_size, '0') * 0.32
        } else {
            0.0
        };
        if x > 0.0 && x + gap + w > text_width {
            row += 1;
            x = 0.0;
            layout.push((unit_index, 0.0, w, row));
            x += w;
            continue;
        }
        layout.push((unit_index, x + gap, w, row));
        x += gap + w;
    }
    if rtl {
        for (_, slot_x, slot_w, _) in &mut layout {
            *slot_x = text_width - *slot_x - *slot_w;
        }
    }
    if duet {
        let mut rows = vec![0.0f32; row as usize + 1];
        for (_, slot_x, slot_w, r) in &layout {
            let end = &mut rows[*r as usize];
            *end = end.max(*slot_x + *slot_w);
        }
        for (_, slot_x, _, r) in &mut layout {
            *slot_x += duet_shift(width, rows[*r as usize]);
        }
    }
    let line_height = bg_size * LINE_LEADING;
    let (slot, _) = ui.allocate_exact_size(
        vec2(width, row as f32 * line_height + line_height),
        Sense::hover(),
    );
    let rect = Rect::from_min_size(pos2(left, slot.top()), slot.size());
    let response = ui.interact(
        rect,
        ui.scope_id().with(("spicy-bg-line", index, bg_index)),
        Sense::click(),
    );
    // The sub-line's own fade between its states, on the lead fade's terms.
    let key = 1_000_003u32
        .wrapping_add((index as u32).wrapping_mul(8))
        .wrapping_add(bg_index as u32);
    let alpha_goal = if singing {
        255.0
    } else if sung_past {
        f32::from(PAGE_SUNG_ALPHA)
    } else {
        f32::from(PAGE_UNSUNG_ALPHA)
    };
    let springs = motion
        .lines
        .entry(key)
        .or_insert_with(|| LineSprings::at(alpha_goal, 1.0));
    springs.alpha.goal = alpha_goal;
    if spring_dt <= 0.0 {
        springs.alpha.settle();
    }
    let fade = (springs
        .alpha
        .step(spring_dt, LINE_ALPHA_HZ, LINE_ALPHA_DAMPING)
        / 255.0)
        .clamp(0.0, 1.0);
    let rest_alpha = (0.3 * 255.0 * fade).round() as u8;
    let fill_alpha = overlay_alpha(0.3, 0.6, fade);
    let painter = ui.painter().with_clip_rect(ui.clip_rect());
    let mut glyphs = std::mem::take(&mut motion.glyphs);
    glyphs.clear();
    for (unit_index, slot_x, slot_w, unit_row) in &layout {
        let unit = &units[*unit_index];
        let p = progress(position, unit.at_ms, unit.end_ms);
        let scale = spline(WORD_SCALE, p);
        let lift = spline(WORD_LIFT, p) * bg_size;
        let glow = spline(GLOW, p).clamp(0.0, 1.0);
        let (halo_alpha, halo_radius) = if glow_enabled && glow > 0.02 {
            ((glow * 89.0).round() as u8, 4.0 + 2.0 * glow)
        } else {
            (0, 0.0)
        };
        let fill = if position < unit.at_ms {
            0.0
        } else if position >= unit.end_ms {
            1.0
        } else {
            fill_fraction(p, false)
        };
        let font = theme::semibold((bg_size * scale * 4.0).round() / 4.0);
        push_glyph(
            &mut glyphs,
            &painter,
            &unit.text,
            font,
            pos2(
                rect.left() + slot_x + slot_w / 2.0,
                rect.top() + 2.0 + *unit_row as f32 * line_height + bg_size * 0.5 + lift,
            ),
            halo_alpha,
            halo_radius,
            fill,
            false,
            rtl,
            rest_alpha,
            fill_alpha,
        );
    }
    paint_glyphs(&painter, &glyphs, text_color, rect.top(), ui.clip_rect());
    glyphs.clear();
    motion.glyphs = glyphs;
    if response.clicked()
        && let Some(at_ms) = lead.at_ms
    {
        actions.push(Action::Seek(seek_target(at_ms)));
        actions.push(Action::FollowLyrics);
    }
    rect
}

/// Draws one line and returns the rect its words occupy.
#[allow(clippy::too_many_arguments)]
fn draw_line(
    actions: &mut Vec<Action>,
    glow_enabled: bool,
    spring_dt: f32,
    ui: &mut egui::Ui,
    lyrics: &Lyrics,
    index: usize,
    line: &crate::lyrics::Line,
    position: u32,
    duration: u32,
    left: f32,
    width: f32,
    size: f32,
    text_color: Color32,
    is_active: bool,
    active: Option<usize>,
    has_duet: bool,
    motion: &mut Motion,
) -> Rect {
    let font = theme::bold(size);
    let text = if line.text.is_empty() && lyrics.synced {
        "\u{266a}"
    } else {
        line.text.as_str()
    };
    // A right-to-left line is laid out from its right edge and fills in
    // from there, as the reference's RTL lines do; it just never splits
    // a syllable into letters.
    let rtl = lyrics.synced && crate::bidi::is_rtl(text);
    if !lyrics.synced {
        return draw_plain_line(
            actions,
            ui,
            line,
            index,
            text,
            left,
            width,
            size,
            text_color,
            is_active,
            active,
            lyrics.synced,
        );
    }
    // Arabic-script words join their letters, so shaping syllable
    // fragments on their own would break the joins: on a right-to-left
    // line, fragments of one word are shaped together as that word.
    let units = lyrics.units(index, duration);
    let units = if rtl {
        group_word_fragments(units)
    } else {
        units
    };
    if units.is_empty() {
        return draw_plain_line(
            actions,
            ui,
            line,
            index,
            text,
            left,
            width,
            size,
            text_color,
            is_active,
            active,
            lyrics.synced,
        );
    }
    let max_width = width;
    // Every line keeps 5cqw of air on its right, as the reference pads its
    // lines: words wrap inside the rest, the click row keeps the full width.
    // On a sheet with duet lines the reference widens that air to 15cqw on
    // both voices, so the two columns read separately: lead lines wrap in
    // the left 85%, the opposite voice in the right 85% hugging the edge.
    let duet = line.opposite_aligned && lyrics.synced && !rtl;
    let text_width = if has_duet && !rtl {
        width * 0.85
    } else {
        width * 0.95
    };
    let line_length = lyrics
        .line_end(index, duration)
        .unwrap_or(line.at_ms.unwrap_or(0));
    // Only source-timed lyrics carry word or syllable times. Everything else
    // is one line sweep at the line's own pace.
    let precise = lyrics.synced && !line.syllables.is_empty();
    // A word-synced line stops being sung when its last syllable does, which
    // is what leaves room for an interlude. A line-synced line runs to the
    // next one, as it always has.
    let ended = position
        >= vocal_end(lyrics, index)
            .unwrap_or(line_length)
            .max(line.at_ms.unwrap_or(0));
    let singing = is_active && !ended;
    // A line-synced line's sweep completes when its own end does, not when
    // the next line starts: an instrumental gap after it is not sung
    // through, however long the gap runs.
    let fill_end = vocal_end(lyrics, index).unwrap_or(line_length);
    let line_progress = if lyrics.synced {
        progress(position, line.at_ms.unwrap_or(0), fill_end)
    } else {
        1.0
    };
    // Where each word landed, and on which row.
    // Lay every line out at full size. Active words grow from the extension's
    // 0.95 resting scale inside those slots, and inactive lines are painted
    // through the same slots at 0.95. Activation therefore cannot rewrap a
    // line, and word gaps stay full size instead of being eaten by the swell.
    let layout_size = size;
    let layout_font = theme::bold(layout_size);
    let mut x = 0.0;
    let mut row = 0;
    let mut unit_layout: Vec<(usize, f32, f32, u32)> = Vec::with_capacity(units.len());
    for (unit_index, unit) in units.iter().enumerate() {
        let width = motion
            .measure
            .word(ui, &layout_font, layout_size, &unit.text);
        let gap = if unit.space_before && !unit_layout.is_empty() {
            // The reference sets 0.32ch after every word: a third of the
            // width of a zero in this face, not a full space advance.
            motion.measure.advance(ui, &layout_font, layout_size, '0') * 0.32
        } else {
            0.0
        };
        if x > 0.0 && x + gap + width > text_width {
            row += 1;
            x = 0.0;
            unit_layout.push((unit_index, 0.0, width, row));
            x += width;
            continue;
        }
        unit_layout.push((unit_index, x + gap, width, row));
        x += gap + width;
    }
    if rtl {
        // Mirror the logical slots into visual ones hugging the right
        // edge of the text area (the 5cqw air goes on the left instead).
        for (_, slot_x, slot_w, _) in &mut unit_layout {
            *slot_x = text_width - *slot_x - *slot_w;
        }
    }
    if duet {
        // The opposite voice hugs the right edge of the whole column:
        // shift each row so its end lands there.
        let mut rows = vec![0.0f32; row as usize + 1];
        for (_, slot_x, slot_w, row) in &unit_layout {
            let end = &mut rows[*row as usize];
            *end = end.max(*slot_x + *slot_w);
        }
        for (_, slot_x, _, row) in &mut unit_layout {
            let row_end = rows[*row as usize];
            *slot_x += duet_shift(width, row_end);
        }
    }
    let line_height = size * LINE_LEADING;
    let (slot, _) = ui.allocate_exact_size(
        vec2(max_width, row as f32 * line_height + line_height),
        Sense::hover(),
    );
    let rect = Rect::from_min_size(pos2(left, slot.top()), slot.size());
    let response = ui.interact(
        rect,
        ui.scope_id().with(("spicy-line", index)),
        Sense::click(),
    );
    theme::focus_ring(ui, &response);
    let hovered = response.hovered();
    let painter = ui.painter().with_clip_rect(ui.clip_rect());
    if hovered && !is_active {
        // Spicy's hover is a glassy rounded backdrop, not a selection bar.
        // The active line already carries the eye; keep its fill clean.
        painter.rect_filled(
            rect.expand2(vec2(width * 0.0025, width * 0.0085)),
            16.0,
            with_alpha(text_color, 26),
        );
    }
    // The line's own opacity fades between its states instead of switching,
    // so a line change eases across the whole sheet rather than flipping in
    // one frame. Distance from the sung line adds no dimming of its own:
    // it is carried by the shadow halo below, as the reference carries it.
    let alpha_goal = if !lyrics.synced || hovered || singing {
        255.0
    } else if ended {
        f32::from(PAGE_SUNG_ALPHA)
    } else {
        f32::from(PAGE_UNSUNG_ALPHA)
    };
    // A line-synced line swells to Spicy's 1.05 while it is sung; word-synced
    // lines leave that to each word's own springs.
    let scale_goal = if lyrics.synced && !precise && singing {
        1.05
    } else {
        0.95
    };
    let line_springs = motion
        .lines
        .entry(index as u32)
        .or_insert_with(|| LineSprings::at(alpha_goal, scale_goal));
    line_springs.alpha.goal = alpha_goal;
    line_springs.scale.goal = scale_goal;
    if spring_dt <= 0.0 {
        line_springs.alpha.settle();
        line_springs.scale.settle();
    }
    let line_alpha = line_springs
        .alpha
        .step(spring_dt, LINE_ALPHA_HZ, LINE_ALPHA_DAMPING);
    let line_scale = line_springs
        .scale
        .step(spring_dt, LINE_SCALE_HZ, LINE_SCALE_DAMPING);
    let fade = (line_alpha / 255.0).clamp(0.0, 1.0);
    // Every line uses the same word slots. An inactive line is the same text
    // at its resting scale, with no fill or glow, so becoming active changes
    // colour and motion but never position.
    if !is_active {
        // A resting line is its words at the gradient end its state sits
        // at: sung-through words lit, coming words at rest. That is the
        // same alpha the active path starts from, so activation never
        // flashes brighter or dimmer on its first frame.
        let sung_past = active.is_some_and(|active| index < active);
        let paint_alpha = (line_alpha * gradient_factor(precise, sung_past)).round() as u8;
        let blur = if hovered {
            0.0
        } else {
            active.map_or(0.0, |active| blur_amount(index.abs_diff(active)))
        };
        let mut glyphs = std::mem::take(&mut motion.glyphs);
        glyphs.clear();
        for (unit_index, unit_x, unit_width, unit_row) in &unit_layout {
            let unit = &units[*unit_index];
            let unit_y = rect.top() + 2.0 + *unit_row as f32 * line_height + size * 0.5;
            // A line-synced resting line rides the same centre scaling as
            // the sung one, so activation moves no word sideways.
            let slot_center = unit_x + unit_width / 2.0;
            let painted_center = if precise {
                rect.left() + slot_center
            } else if rtl {
                let anchor = rect.left() + text_width;
                anchor - (text_width - slot_center) * line_scale
            } else {
                rect.left() + slot_center * line_scale
            };
            push_glyph(
                &mut glyphs,
                &painter,
                &unit.text,
                animated_font(size * inactive_word_scale(precise, sung_past, line_scale)),
                pos2(painted_center, unit_y),
                if blur > 0.02 {
                    (f32::from(paint_alpha) * 0.68) as u8
                } else {
                    0
                },
                blur,
                0.0,
                false,
                rtl,
                (f32::from(paint_alpha) * (-0.31 * blur).exp()).round() as u8,
                paint_alpha,
            );
        }
        paint_glyphs(&painter, &glyphs, text_color, rect.top(), ui.clip_rect());
        glyphs.clear();
        motion.glyphs = glyphs;
        if lyrics.synced
            && response.clicked()
            && let Some(at_ms) = line.at_ms
        {
            actions.push(Action::Seek(seek_target(at_ms)));
            actions.push(Action::FollowLyrics);
        }
        return rect;
    }
    let line_fill_y = rect.top() + 2.0 + rect.height() * line_progress;
    // The glow spring runs whether or not its halo is drawn, so turning
    // the glow off mid-line cannot leave it unsettled asking for frames.
    let line_glow = if precise {
        0.0
    } else {
        let springs = motion
            .springs
            .entry((index as u32, u32::MAX, u32::MAX))
            .or_default();
        springs.glow.goal = spline(LINE_GLOW, line_progress);
        if spring_dt <= 0.0 {
            springs.glow.settle();
        }
        let glow = springs
            .glow
            .step(spring_dt, LINE_GLOW_HZ, LINE_GLOW_DAMPING);
        if glow_enabled { glow } else { 0.0 }
    };
    let mut glyphs = std::mem::take(&mut motion.glyphs);
    glyphs.clear();
    let active_font = if precise {
        font.clone()
    } else {
        // A line-synced active line swells to Spicy's 1.05 on its spring.
        animated_font(size * line_scale)
    };
    let word_rest_alpha = (f32::from(WORD_REST_ALPHA) * fade).round() as u8;
    let word_fill_alpha = overlay_alpha(f32::from(WORD_REST_ALPHA) / 255.0, GRADIENT_SUNG, fade);
    let line_rest_alpha = (f32::from(LINE_REST_ALPHA) * fade).round() as u8;
    let line_fill_alpha = overlay_alpha(f32::from(LINE_REST_ALPHA) / 255.0, GRADIENT_SUNG, fade);
    for (unit_index, unit_x, unit_width, unit_row) in &unit_layout {
        let unit_x = rect.left() + *unit_x;
        let unit = &units[*unit_index];
        let unit_y = rect.top() + 2.0 + *unit_row as f32 * line_height + size * 0.5;
        let word_center = unit_x + unit_width / 2.0;
        if !precise {
            // A line-synced line fills from top to bottom as one slow wipe,
            // under one glow for the whole line: shadow alpha up to half
            // white, blur widening from 4 to 12 points as it peaks.
            let glow = line_glow.clamp(0.0, 1.0);
            let halo_alpha = (glow * 128.0).round() as u8;
            // The line's 1.05 swell scales the whole line from its left
            // edge, gaps included, as a CSS transform would: painting
            // each word bigger inside its unscaled slot would eat the
            // gaps between them instead.
            let painted_center = if rtl {
                let anchor = rect.left() + text_width;
                anchor - (anchor - word_center) * line_scale
            } else {
                rect.left() + (word_center - rect.left()) * line_scale
            };
            push_glyph(
                &mut glyphs,
                &painter,
                &unit.text,
                active_font.clone(),
                pos2(painted_center, unit_y),
                halo_alpha,
                4.0 + 8.0 * glow,
                line_progress,
                true,
                false,
                line_rest_alpha,
                line_fill_alpha,
            );
            continue;
        }
        let word_p = progress(position, unit.at_ms, unit.end_ms);
        if unit.letters && !rtl {
            // Spicy splits a syllable it holds for a second or more into
            // letters, and in its Spring renderer each letter simply
            // follows its own span: no neighbour wave (that belongs to its
            // other renderer), and the glow runs from the letter's start
            // to the syllable's end.
            // Letter spans and centres without building either per frame:
            // the spans are the even spread `Lyrics::letters` computes,
            // worked out per character as it comes, and the centres are
            // cached numbers from the shaped syllable, so kerning and
            // ligatures place letters where the unsplit word puts them;
            // isolated advances are the fallback when shaping merged or
            // split glyphs.
            let count = unit.text.chars().count();
            let span = unit.end_ms.saturating_sub(unit.at_ms);
            let sung = span
                .saturating_sub(crate::lyrics::LETTER_TRIM_MS)
                .max(span / 2);
            let each = sung / count.max(1) as u32;
            let centres = motion.shaped_centres(&painter, &unit.text, &font, size);
            let mut offset = 0.0;
            for (letter_index, character) in unit.text.chars().enumerate() {
                let (at, end) = if count < 2 {
                    (unit.at_ms, unit.end_ms)
                } else {
                    let start = unit.at_ms + each * letter_index as u32;
                    (start, start + each.max(1))
                };
                let advance = motion.measure.advance(ui, &font, size, character);
                let char_center = match centres.as_ref() {
                    Some(centres) => unit_x + centres[letter_index],
                    None => unit_x + offset + advance / 2.0,
                };
                offset += advance;
                if character.is_whitespace() {
                    continue;
                }
                let letter_p = progress(position, at, end);
                let springs = motion
                    .springs
                    .entry((index as u32, *unit_index as u32, letter_index as u32))
                    .or_insert_with(|| Springs::letter(size));
                springs.scale.goal = spline(LETTER_SCALE, letter_p);
                springs.lift.goal = spline(LETTER_LIFT, letter_p) * size * 2.0;
                springs.glow.goal = spline(GLOW, progress(position, at, unit.end_ms));
                if spring_dt <= 0.0 {
                    springs.scale.settle();
                    springs.lift.settle();
                    springs.glow.settle();
                }
                let (scale, lift, glow) = (
                    springs
                        .scale
                        .step(spring_dt, SCALE_HZ, LETTER_SCALE_DAMPING),
                    springs.lift.step(spring_dt, LIFT_HZ, LETTER_LIFT_DAMPING),
                    springs.glow.step(spring_dt, GLOW_HZ, GLOW_DAMPING),
                );
                let fill = if position < at {
                    0.0
                } else if position >= end {
                    1.0
                } else {
                    sweep_edge(letter_p, true)
                };
                // Each letter casts its own shadow, as the reference
                // shadows every letter element: up to 80% white at up to
                // 12 points of blur, the widest shadow it gives any word.
                // Neighbours' shadows composite over each other, which is
                // also what keeps the held syllable reading as one glow.
                let glow = glow.clamp(0.0, 1.0);
                let (halo_alpha, halo_radius) = if glow_enabled && glow > 0.02 {
                    ((glow * 204.0).round() as u8, 4.0 + 8.0 * glow)
                } else {
                    (0, 0.0)
                };
                let mut char_buf = [0u8; 4];
                let character_text = character.encode_utf8(&mut char_buf);
                push_glyph(
                    &mut glyphs,
                    &painter,
                    character_text,
                    animated_font(size * scale),
                    pos2(char_center, unit_y + lift),
                    halo_alpha,
                    halo_radius,
                    fill,
                    false,
                    false,
                    word_rest_alpha,
                    word_fill_alpha,
                );
            }
        } else {
            // The normal path: one shaped word, one spring, one fill edge.
            let springs = motion
                .springs
                .entry((index as u32, *unit_index as u32, u32::MAX))
                .or_default();
            springs.scale.goal = spline(WORD_SCALE, word_p);
            springs.lift.goal = spline(WORD_LIFT, word_p);
            springs.glow.goal = spline(GLOW, word_p);
            if spring_dt <= 0.0 {
                springs.scale.settle();
                springs.lift.settle();
                springs.glow.settle();
            }
            let scale = springs.scale.step(spring_dt, SCALE_HZ, WORD_SCALE_DAMPING);
            let lift = springs.lift.step(spring_dt, LIFT_HZ, WORD_LIFT_DAMPING) * size;
            let glow = springs.glow.step(spring_dt, GLOW_HZ, GLOW_DAMPING);
            let fill = if position < unit.at_ms {
                0.0
            } else if position >= unit.end_ms {
                1.0
            } else {
                sweep_edge(word_p, false)
            };
            // A sung word's shadow reaches at most 35% white at 6 points
            // of blur, and the glow setting turns it off entirely.
            let glow = glow.clamp(0.0, 1.0);
            let (halo_alpha, halo_radius) = if glow_enabled {
                ((glow * 89.0).round() as u8, 4.0 + 2.0 * glow)
            } else {
                (0, 0.0)
            };
            let word_font = if (scale - 1.0).abs() > 0.001 {
                animated_font(size * scale)
            } else {
                font.clone()
            };
            push_glyph(
                &mut glyphs,
                &painter,
                &unit.text,
                word_font,
                pos2(word_center, unit_y + lift),
                halo_alpha,
                halo_radius,
                fill,
                false,
                rtl,
                word_rest_alpha,
                word_fill_alpha,
            );
        }
    }
    paint_glyphs(&painter, &glyphs, text_color, line_fill_y, ui.clip_rect());
    glyphs.clear();
    motion.glyphs = glyphs;
    if lyrics.synced
        && response.clicked()
        && let Some(at_ms) = line.at_ms
    {
        actions.push(Action::Seek(seek_target(at_ms)));
        actions.push(Action::FollowLyrics);
    }
    Rect::from_min_size(rect.min, vec2(max_width, (row + 1) as f32 * line_height))
}

/// Consecutive units with no space before them are fragments of one word:
/// join them into a single shaped word spanning the fragments' whole
/// time, so joining scripts (Arabic above all) shape as words, not as
/// isolated fragments.
fn group_word_fragments(units: Vec<crate::lyrics::Word<'_>>) -> Vec<crate::lyrics::Word<'_>> {
    let mut grouped: Vec<crate::lyrics::Word<'_>> = Vec::with_capacity(units.len());
    for unit in units {
        match grouped.last_mut() {
            Some(last) if !unit.space_before => {
                // The one place unit text is owned: shaped as a word, the
                // fragments' letters must join.
                last.text.to_mut().push_str(&unit.text);
                last.end_ms = last.end_ms.max(unit.end_ms);
            }
            _ => grouped.push(unit),
        }
    }
    grouped
}

/// Each letter's centre within a shaped `galley` of `text`, in text order,
/// when shaping kept one glyph per letter. `None` when it did not (a
/// ligature merged glyphs, a cluster split), and the caller falls back to
/// isolated advances.
fn shaped_centres(galley: &egui::Galley, text: &str) -> Option<Vec<f32>> {
    if galley.rows.len() != 1 {
        return None;
    }
    let glyphs = &galley.rows[0].row.glyphs;
    if glyphs.len() != text.chars().count() {
        return None;
    }
    let origin = glyphs.first()?.pos.x;
    let mut centres = Vec::with_capacity(glyphs.len());
    for (glyph, character) in glyphs.iter().zip(text.chars()) {
        if glyph.chr != character {
            return None;
        }
        centres.push(glyph.pos.x - origin + glyph.advance_width / 2.0);
    }
    Some(centres)
}

/// The passive renderer for RTL lines, static lyrics, and anything the word
/// view cannot lay out.
#[allow(clippy::too_many_arguments)]
fn draw_plain_line(
    actions: &mut Vec<Action>,
    ui: &mut egui::Ui,
    line: &crate::lyrics::Line,
    index: usize,
    text: &str,
    left: f32,
    width: f32,
    size: f32,
    text_color: Color32,
    is_active: bool,
    active: Option<usize>,
    synced: bool,
) -> Rect {
    let font = if synced {
        theme::bold(size)
    } else {
        // Static lyrics are the one place Spicy drops to 500 weight.
        theme::medium(size)
    };
    let galley = crate::bidi::layout(
        ui.painter(),
        text,
        font,
        with_alpha(text_color, 255),
        width,
        usize::MAX,
        None,
    );
    let (slot, _) = ui.allocate_exact_size(vec2(width, galley.size().y + 6.0), Sense::hover());
    let rect = Rect::from_min_size(pos2(left, slot.top()), slot.size());
    let response = ui.interact(
        rect,
        ui.scope_id().with(("spicy-plain-line", index)),
        Sense::click(),
    );
    theme::focus_ring(ui, &response);
    let hovered = response.hovered();
    if synced && hovered && !is_active {
        ui.painter().rect_filled(
            rect.expand2(vec2(width * 0.0025, width * 0.0085)),
            16.0,
            with_alpha(text_color, 26),
        );
    }
    // The same resting alphas the word path paints: a sung-through line
    // lit, a coming line at its gradient's resting end, static words full.
    let sung_past = active.is_some_and(|active| index < active);
    let precise = synced && !line.syllables.is_empty();
    let alpha = if !synced || hovered || is_active {
        255
    } else if sung_past {
        (f32::from(PAGE_SUNG_ALPHA) * gradient_factor(precise, true)).round() as u8
    } else {
        (f32::from(PAGE_UNSUNG_ALPHA) * gradient_factor(precise, false)).round() as u8
    };
    let pos = pos2(rect.left(), rect.top() + 2.0);
    // Depth of field as a shadow halo behind the glyphs, sharp on top.
    let blur = if synced && !is_active && !hovered {
        active.map_or(0.0, |active| blur_amount(index.abs_diff(active)))
    } else {
        0.0
    };
    if blur > 0.02
        && Rect::from_min_size(pos, galley.size())
            .expand(blur)
            .intersects(ui.clip_rect())
    {
        let shadow = (u16::from(alpha) / 8).max(1) as u8;
        for offset in [
            vec2(-blur, 0.0),
            vec2(blur, 0.0),
            vec2(0.0, -blur),
            vec2(0.0, blur),
            vec2(
                -blur * std::f32::consts::FRAC_1_SQRT_2,
                -blur * std::f32::consts::FRAC_1_SQRT_2,
            ),
            vec2(
                blur * std::f32::consts::FRAC_1_SQRT_2,
                blur * std::f32::consts::FRAC_1_SQRT_2,
            ),
            vec2(
                -blur * std::f32::consts::FRAC_1_SQRT_2,
                blur * std::f32::consts::FRAC_1_SQRT_2,
            ),
            vec2(
                blur * std::f32::consts::FRAC_1_SQRT_2,
                -blur * std::f32::consts::FRAC_1_SQRT_2,
            ),
        ] {
            ui.painter()
                .galley(pos + offset, galley.clone(), with_alpha(text_color, shadow));
        }
    }
    ui.painter()
        .galley(pos, galley, with_alpha(text_color, alpha));
    if synced
        && response.clicked()
        && let Some(at_ms) = line.at_ms
    {
        actions.push(Action::Seek(seek_target(at_ms)));
        actions.push(Action::FollowLyrics);
    }
    rect
}

/// How far through a unit `position` is: 0 before it starts, 1 after it ends.
fn progress(position: u32, at: u32, end: u32) -> f32 {
    if end <= at {
        return if position >= at { 1.0 } else { 0.0 };
    }
    ((position.saturating_sub(at)) as f32 / (end - at) as f32).clamp(0.0, 1.0)
}

/// How far the karaoke edge has crossed a word. Held words use the sine curve
/// from Spicy's letter animation; ordinary words use their linear progress.
fn fill_fraction(progress: f32, letters: bool) -> f32 {
    sweep_edge(progress, letters).max(0.0)
}

/// Keep the feather visible as it enters a word, before the solid fill
/// arrives. Zero is reserved for inactive glyphs.
fn sweep_edge(progress: f32, letters: bool) -> f32 {
    let progress = progress.clamp(0.0, 1.0);
    let eased = if letters {
        (progress * std::f32::consts::FRAC_PI_2).sin()
    } else {
        progress
    };
    let edge = FILL_START + FILL_WIDTH * eased;
    if edge == 0.0 {
        f32::EPSILON
    } else {
        edge.min(1.0)
    }
}

/// A curve's value at `t` (see `Spline::at`): kept as a free function so
/// call sites read as before.
fn spline(curve: Spline, t: f32) -> f32 {
    curve.at(t)
}

/// Scrolls so the middle of `line` sits `at` of the way down the visible
/// lyrics.
fn sung_line_target(clip: Rect, line: Rect, at: f32) -> Rect {
    let above = (clip.height() * at - SUNG_LINE_OFFSET - line.height() / 2.0).max(0.0);
    Rect::from_min_max(pos2(line.left(), line.top() - above), line.max)
}

fn show_sung_line(
    ui: &egui::Ui,
    line: Rect,
    animation: Option<egui::style::ScrollAnimation>,
    at: f32,
) {
    let target = sung_line_target(ui.clip_rect(), line, at);
    match animation {
        Some(animation) => ui.scroll_to_rect_animation(target, Some(Align::Min), animation),
        None => ui.scroll_to_rect(target, Some(Align::Min)),
    }
}

/// One frame of spring time: the settings speed scales the clock, and a
/// reduced-motion desktop (Windows' animation effects off, `gsettings`
/// on Linux) stills the springs entirely, whatever the speed is set to.
/// The sung fill is a position, not an animation, so it still follows
/// the song.
fn spring_dt(ctx: &egui::Context, dt: f32, speed: crate::settings::SpicyMotion) -> f32 {
    if crate::motion::reduced(ctx) {
        0.0
    } else {
        dt * speed.scale()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduced_motion_stills_the_springs_at_any_speed() {
        use crate::settings::SpicyMotion;
        let ctx = egui::Context::default();
        crate::motion::apply(&ctx, true);
        assert_eq!(spring_dt(&ctx, 0.016, SpicyMotion::Fast), 0.0);
        crate::motion::apply(&ctx, false);
        assert_eq!(spring_dt(&ctx, 0.016, SpicyMotion::Normal), 0.016);
        assert_eq!(spring_dt(&ctx, 0.016, SpicyMotion::Off), 0.0);
    }

    #[test]
    fn animated_art_stays_inside_the_cover() {
        for size in [vec2(1536.0, 864.0), vec2(310.0, 640.0)] {
            let base = cover_uv(size, vec2(640.0, 640.0));
            assert_ne!(drifting_crop(base, 0.0), drifting_crop(base, 1.0));
            for t in -100..100 {
                let crop = drifting_crop(base, t as f32 * 0.1);
                assert!(Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)).contains_rect(crop));
                assert!((crop.aspect_ratio() - base.aspect_ratio()).abs() < 0.001);
            }
        }
    }

    #[test]
    fn the_letter_curve_swells_before_it_settles() {
        assert!((spline(LETTER_SCALE, 0.0) - 0.95).abs() < 0.001);
        assert!(spline(LETTER_SCALE, 0.7) > 1.17);
        assert!((spline(LETTER_SCALE, 1.0) - 1.0).abs() < 0.001);
        let idle = spline(LETTER_LIFT, 0.0);
        let peak = spline(LETTER_LIFT, 0.9);
        assert!(peak < idle, "the letter lifts: {peak} < {idle}");
        assert!((spline(LETTER_LIFT, 1.0)).abs() < 0.001);
        assert!(spline(GLOW, 0.2) > 0.9);
        assert!(spline(GLOW, 1.0).abs() < 0.001);
    }

    #[test]
    fn a_word_swells_less_than_a_split_letter() {
        let word = spline(WORD_SCALE, 0.7);
        let letter = spline(LETTER_SCALE, 0.7);
        assert!((word - 1.04).abs() < 0.001, "{word}");
        assert!(letter > word);
    }

    #[test]
    fn the_spline_is_natural_through_every_knot() {
        // Through the knots exactly, rounded between them: the midpoint of
        // the rise sits above the straight-line midpoint, where a
        // per-segment smoothstep's flattening at the peak would not.
        for curve in [
            LETTER_SCALE,
            WORD_SCALE,
            LETTER_LIFT,
            WORD_LIFT,
            GLOW,
            DOT_SCALE,
            LINE_GLOW,
        ] {
            for &(x, y) in curve.knots() {
                assert!(
                    (curve.at(x) - y).abs() < 0.001,
                    "knot ({x}, {y}) of {:?}",
                    curve.knots()
                );
            }
        }
        let mid = spline(LETTER_SCALE, 0.35);
        assert!(mid > 1.0625 && mid < 1.175, "mid-rise {mid}");
        // The natural spline leans into the peak: just before the knot it
        // has already climbed most of the way, and just after it has
        // settled gently off it, with no corner at the knot itself.
        assert!(spline(LETTER_SCALE, 0.65) > mid, "near the peak");
        assert!(spline(LETTER_SCALE, 0.75) < spline(LETTER_SCALE, 0.7));
        assert!(spline(LETTER_SCALE, 0.75) > 1.10, "settles off the peak");
    }

    #[test]
    fn animated_glyph_sizes_repeat_on_a_quarter_pixel_grid() {
        assert_eq!(animated_font(40.0).size, 40.0);
        assert_eq!(animated_font(40.1).size, 40.0);
        assert_eq!(animated_font(40.2).size, 40.25);
        // A pixel of continuous motion may only make a handful of sizes.
        let sizes: std::collections::HashSet<u32> = (0..100)
            .map(|step| (animated_font(40.0 + step as f32 * 0.01).size * 4.0).round() as u32)
            .collect();
        assert!(
            sizes.len() <= 5,
            "one pixel of motion made {} sizes",
            sizes.len()
        );
    }

    #[test]
    fn a_spring_overshoots_then_settles_on_its_target() {
        let mut spring = Spring::new(0.95);
        spring.goal = 1.15;
        let mut peak = 0.0f32;
        for _ in 0..240 {
            peak = peak.max(spring.step(1.0 / 60.0, SCALE_HZ, WORD_SCALE_DAMPING));
        }
        assert!(peak > 1.15, "the swell overshoots: {peak}");
        assert!((spring.value - 1.15).abs() < 0.002, "{}", spring.value);
    }

    #[test]
    fn a_letter_spring_settles_steadier_than_a_word_spring() {
        // The reference damps split letters harder than whole words, so
        // the same swell overshoots less on a letter.
        let overshoot = |damping: f32| {
            let mut spring = Spring::new(0.95);
            spring.goal = 1.175;
            (0..240)
                .map(|_| spring.step(1.0 / 60.0, SCALE_HZ, damping))
                .fold(0.0f32, f32::max)
        };
        assert!(overshoot(LETTER_SCALE_DAMPING) < overshoot(WORD_SCALE_DAMPING));
        assert_eq!(LETTER_LIFT_DAMPING, 0.75);
        assert_eq!(WORD_LIFT_DAMPING, 0.52);
    }

    #[test]
    fn progress_clamps_at_both_ends() {
        assert_eq!(progress(0, 1_000, 2_000), 0.0);
        assert_eq!(progress(1_500, 1_000, 2_000), 0.5);
        assert_eq!(progress(9_000, 1_000, 2_000), 1.0);
        assert_eq!(progress(1_000, 1_000, 1_000), 1.0);
    }

    #[test]
    fn the_karaoke_fill_crosses_a_word_from_left_to_right() {
        assert_eq!(fill_fraction(0.0, false), 0.0);
        assert!(sweep_edge(0.05, false) > -FILL_BAND && sweep_edge(0.05, false) < 0.0);
        assert!((fill_fraction(0.5, false) - 0.4).abs() < 0.001);
        assert_eq!(fill_fraction(1.0, false), 1.0);
        // Held words ease into their fill instead of running linearly.
        assert!(fill_fraction(0.5, true) > fill_fraction(0.5, false));
        assert_eq!(fill_fraction(1.0, true), 1.0);
    }

    #[test]
    fn the_lyrics_scale_matches_spicys_clamps() {
        assert!((lyric_size(287.0, false, true) - 29.6).abs() < 0.01);
        assert!((lyric_size(287.0, true, true) - 29.6).abs() < 0.01);
        assert!((lyric_size(720.0, true, true) - 50.4).abs() < 0.01);
        assert!((lyric_size(287.0, false, false) - 14.35).abs() < 0.01);
        assert!((lyric_size(1200.0, true, true) - 56.0).abs() < 0.01);
    }

    #[test]
    fn line_spacing_uses_the_container_width() {
        assert!((line_gap(500.0, true, false) - 10.0).abs() < 0.001);
        assert!((line_gap(500.0, true, true) - 5.0).abs() < 0.001);
        assert!((line_gap(500.0, false, false) - 5.0).abs() < 0.001);
    }

    #[test]
    fn the_shadow_grows_with_distance_then_stops() {
        assert_eq!(blur_amount(0), 0.0);
        assert!((blur_amount(1) - 1.25).abs() < 0.001);
        assert!((blur_amount(4) - 5.0).abs() < 0.001);
        assert!(blur_amount(20) > blur_amount(5));
        // Past five lines the shadow stops growing rather than eating the
        // line whole.
        assert!((blur_amount(20) - BLUR_CAP).abs() < 0.001);
        assert_eq!(blur_amount(20), blur_amount(30));
    }

    #[test]
    fn a_resting_line_paints_at_its_gradient_end() {
        assert_eq!(gradient_factor(true, false), 0.5);
        assert_eq!(gradient_factor(false, false), 0.35);
        assert_eq!(gradient_factor(true, true), 0.85);
        assert_eq!(gradient_factor(false, true), 0.85);
        // A coming line activates without a flash: its resting paint
        // (unsung opacity 0.51 at the word gradient's end) is exactly
        // where the active path's first frame starts (rest alpha at the
        // same fade).
        let rest_at_unsung = f32::from(WORD_REST_ALPHA) * f32::from(PAGE_UNSUNG_ALPHA) / 255.0;
        let resting = f32::from(PAGE_UNSUNG_ALPHA) * gradient_factor(true, false);
        assert!(
            (rest_at_unsung - resting).abs() < 1.0,
            "{rest_at_unsung} vs {resting}"
        );
        let line_rest = f32::from(LINE_REST_ALPHA) * f32::from(PAGE_UNSUNG_ALPHA) / 255.0;
        let line_resting = f32::from(PAGE_UNSUNG_ALPHA) * gradient_factor(false, false);
        assert!((line_rest - line_resting).abs() < 1.0);
    }

    #[test]
    fn the_fill_overlay_lands_on_the_lit_alpha_at_every_fade() {
        for fade in [0.51, 0.75, 1.0] {
            for rest in [
                f32::from(WORD_REST_ALPHA) / 255.0,
                f32::from(LINE_REST_ALPHA) / 255.0,
            ] {
                let over = f32::from(overlay_alpha(rest, GRADIENT_SUNG, fade)) / 255.0;
                let under = rest * fade;
                let composite = 1.0 - (1.0 - under) * (1.0 - over);
                assert!(
                    (composite - GRADIENT_SUNG * fade).abs() < 0.01,
                    "fade {fade} rest {rest}: {composite}"
                );
            }
        }
        assert_eq!(
            overlay_alpha(f32::from(WORD_REST_ALPHA) / 255.0, GRADIENT_SUNG, 1.0),
            178
        );
    }

    #[test]
    fn a_resting_word_keeps_the_scale_its_spring_settled_at() {
        assert!((inactive_word_scale(true, false, 0.95) - 0.95).abs() < 0.001);
        assert!((inactive_word_scale(true, true, 0.95) - 1.0).abs() < 0.001);
        assert_eq!(
            inactive_word_scale(false, true, 1.03),
            1.03,
            "line-synced rides its spring"
        );
    }

    #[test]
    fn a_right_to_left_fill_sweeps_in_from_the_right() {
        let rect = Rect::from_min_size(pos2(100.0, 40.0), vec2(200.0, 30.0));
        let (solid, band, edge) = horizontal_fill(rect, 0.25, false);
        assert_eq!(edge, 150.0);
        assert_eq!(
            solid,
            Rect::from_min_max(pos2(100.0, 40.0), pos2(150.0, 70.0))
        );
        assert!((band - 40.0).abs() < 0.001);
        let (solid, _, edge) = horizontal_fill(rect, 0.25, true);
        assert_eq!(edge, 250.0);
        assert_eq!(
            solid,
            Rect::from_min_max(pos2(250.0, 40.0), pos2(300.0, 70.0))
        );
        // Both directions settle on the whole box and start on none.
        assert_eq!(horizontal_fill(rect, 0.0, true).0.width(), 0.0);
        assert_eq!(horizontal_fill(rect, 1.0, true).0, rect);
        assert_eq!(horizontal_fill(rect, 1.0, false).0, rect);
    }

    #[test]
    fn fragments_of_one_word_are_shaped_together_on_rtl_lines() {
        fn word<'a>(
            at_ms: u32,
            end_ms: u32,
            text: &'a str,
            space_before: bool,
        ) -> crate::lyrics::Word<'a> {
            crate::lyrics::Word {
                at_ms,
                end_ms,
                text: text.into(),
                space_before,
                letters: false,
            }
        }
        let grouped = group_word_fragments(vec![
            word(0, 400, "أنا", false),
            word(400, 900, "لا", false),
            word(900, 1_400, "أريد", true),
        ]);
        assert_eq!(grouped.len(), 2);
        assert_eq!(grouped[0].text, "أنالا");
        assert_eq!((grouped[0].at_ms, grouped[0].end_ms), (0, 900));
        assert!(grouped[1].space_before);
    }

    #[test]
    fn a_duet_row_hugs_the_right_edge() {
        // A row ending at 70% of the column shifts right by the rest, so
        // its end lands on the edge; a full row does not move.
        assert_eq!(duet_shift(1000.0, 700.0), 300.0);
        assert_eq!(duet_shift(1000.0, 1000.0), 0.0);
        assert_eq!(duet_shift(1000.0, 1200.0), 0.0);
    }

    #[test]
    fn a_click_seeks_with_the_fade_compensated() {
        assert_eq!(seek_target(10_000), 9_700);
        assert_eq!(seek_target(300), 0);
        assert_eq!(seek_target(100), 0);
    }

    fn timed_syllables(spans: &[(u32, u32, &str)]) -> Vec<crate::lyrics::Syllable> {
        spans
            .iter()
            .map(|(at, end, text)| crate::lyrics::Syllable {
                at_ms: *at,
                end_ms: Some(*end),
                text: (*text).into(),
                continues: false,
            })
            .collect()
    }

    fn line(at_ms: u32, syllables: Vec<crate::lyrics::Syllable>) -> crate::lyrics::Line {
        crate::lyrics::Line {
            at_ms: Some(at_ms),
            end_ms: None,
            opposite_aligned: false,
            background: Vec::new(),
            text: syllables
                .iter()
                .map(|syllable| syllable.text.trim())
                .collect::<Vec<_>>()
                .join(" "),
            syllables,
        }
    }

    /// A pause of three seconds or more between the last syllable and the
    /// next line is the interlude Spicy draws; a shorter breath is not.
    #[test]
    fn a_long_pause_between_vocals_becomes_an_interlude() {
        let lyrics = Lyrics {
            lines: vec![
                line(1_000, timed_syllables(&[(1_000, 2_000, "gone")])),
                line(5_000, timed_syllables(&[(5_000, 6_000, "back")])),
            ],
            synced: true,
            ..Lyrics::default()
        };
        assert_eq!(
            interludes(&lyrics),
            vec![Interlude {
                after: Some(0),
                start_ms: 2_000,
                end_ms: 5_000,
            }]
        );

        let lyrics = Lyrics {
            lines: vec![
                line(1_000, timed_syllables(&[(1_000, 2_000, "gone")])),
                line(4_999, timed_syllables(&[(4_999, 5_500, "back")])),
            ],
            synced: true,
            ..Lyrics::default()
        };
        assert!(
            interludes(&lyrics).is_empty(),
            "a breath is not an interlude"
        );
    }

    /// A long intro gets the same dots, before the first line.
    #[test]
    fn a_long_intro_gets_the_dots_too() {
        let lyrics = Lyrics {
            lines: vec![line(8_000, timed_syllables(&[(8_000, 9_000, "first")]))],
            synced: true,
            ..Lyrics::default()
        };
        assert_eq!(
            interludes(&lyrics),
            vec![Interlude {
                after: None,
                start_ms: 0,
                end_ms: 8_000,
            }]
        );
    }

    /// Line-synced lyrics without line ends run to the next line, so they
    /// carry no instrumental gap to draw dots in.
    #[test]
    fn line_synced_lyrics_have_no_interludes() {
        let lyrics = Lyrics {
            lines: vec![line(1_000, Vec::new()), line(9_000, Vec::new())],
            synced: true,
            ..Lyrics::default()
        };
        assert!(interludes(&lyrics).is_empty());
    }

    /// But a line-synced line whose own end leaves a long gap before the
    /// next line gets its dots, with the line ending where its source
    /// ends it rather than crawling to the next line.
    #[test]
    fn a_line_synced_line_with_an_end_leaves_room_for_dots() {
        let ended = |at_ms, end_ms, text: &str| crate::lyrics::Line {
            at_ms: Some(at_ms),
            end_ms,
            text: text.into(),
            ..crate::lyrics::Line::default()
        };
        let lyrics = Lyrics {
            lines: vec![
                ended(1_000, Some(2_500), "gone"),
                ended(9_000, None, "back"),
            ],
            synced: true,
            ..Lyrics::default()
        };
        assert_eq!(vocal_end(&lyrics, 0), Some(2_500));
        assert_eq!(
            interludes(&lyrics),
            vec![Interlude {
                after: Some(0),
                start_ms: 2_500,
                end_ms: 9_000,
            }]
        );
    }

    /// The three dots take their turns one after another, and the group is
    /// done before the next vocal, so it can fade out on time.
    #[test]
    fn the_three_dots_take_their_turns_inside_the_interlude() {
        let interlude = Interlude {
            after: None,
            start_ms: 10_000,
            end_ms: 16_000,
        };
        let [first, second, third] = dot_spans(&interlude);
        assert_eq!(first.0, 10_000);
        assert_eq!(first.1, second.0, "one dot follows the last");
        assert_eq!(second.1, third.0);
        assert!(third.1 < 16_000, "the dots finish before the vocal");
        assert_eq!(third.1, 16_000 - DOT_PRE_HIDDEN_MS - 50);
    }

    /// The glow is one gradient that ends on nothing, the same all round:
    /// offset copies of the dot kept their edges, and read as petals.
    #[test]
    fn a_dot_glow_fades_to_nothing_at_its_outer_edge() {
        let mesh = dot_glow_mesh(pos2(20.0, 20.0), 6.0, 10.0, Color32::WHITE, 230);
        let centre = mesh.vertices[0];
        assert_eq!(centre.color.a(), 230);
        let inner: Vec<_> = mesh.vertices[1..=24].iter().collect();
        assert!(
            inner.iter().all(|vertex| vertex.color.a() == 57),
            "every point of the dot's edge carries the same glow: {inner:?}"
        );
        let outer: Vec<_> = mesh.vertices[25..].iter().collect();
        assert_eq!(outer.len(), 24);
        assert!(
            outer.iter().all(|vertex| vertex.color.a() == 0),
            "the glow ends transparent, with no edge to show"
        );
        assert!(
            outer
                .iter()
                .all(|vertex| (vertex.pos - pos2(20.0, 20.0)).length() > 15.9),
            "and past the dot plus its blur"
        );
    }

    /// A pause takes no room until the words reach it, and its row opens and
    /// closes with the dots instead of holding a blank stretch all song long.
    #[test]
    fn an_interlude_row_only_exists_while_the_pause_does() {
        let interlude = Interlude {
            after: Some(0),
            start_ms: 10_000,
            end_ms: 16_000,
        };
        assert_eq!(interlude_height(&interlude, 9_999, 40.0), 0.0);
        assert_eq!(
            interlude_height(&interlude, 10_000, 40.0),
            0.0,
            "the row opens from nothing"
        );
        assert!(interlude_height(&interlude, 10_400, 40.0) > 0.0);
        assert_eq!(interlude_height(&interlude, 13_000, 40.0), 40.0);
        assert!(
            interlude_height(&interlude, 15_750, 40.0) < 40.0,
            "the row closes before the next word"
        );
        assert_eq!(
            interlude_height(&interlude, 16_000, 40.0),
            0.0,
            "and is gone when the vocals return"
        );
        assert_eq!(interlude_height(&interlude, 20_000, 40.0), 0.0);
        assert!(!interlude_shown(&interlude, 20_000));
    }

    /// The dot line begins at the words' left edge instead of sitting in the
    /// middle of the row.
    #[test]
    fn the_dots_sit_at_the_start_of_the_row() {
        let rect = Rect::from_min_size(pos2(120.0, 40.0), vec2(600.0, 38.0));
        let centres = dot_centres(rect, 6.0, 19.0);
        assert_eq!(centres[0].x, 126.0, "the first dot's edge is the text edge");
        assert_eq!(centres[1].x - centres[0].x, 19.0);
        assert_eq!(centres[2].x - centres[1].x, 19.0);
        assert!(centres.iter().all(|centre| centre.y == rect.center().y));
        assert!(
            centres[2].x < rect.center().x,
            "the group no longer straddles the middle: {centres:?}"
        );
    }

    /// A line does not switch between its states in one frame: its opacity
    /// travels, which is what makes a line change read as a breath.
    #[test]
    fn a_line_fades_between_states_instead_of_switching() {
        let mut line = LineSprings::at(255.0, 0.95);
        line.alpha.goal = 127.0;
        let after_one_frame = line
            .alpha
            .step(1.0 / 60.0, LINE_ALPHA_HZ, LINE_ALPHA_DAMPING);
        assert!(
            after_one_frame < 255.0 && after_one_frame > 127.0,
            "the fade moves rather than jumps: {after_one_frame}"
        );
        for _ in 0..180 {
            line.alpha
                .step(1.0 / 60.0, LINE_ALPHA_HZ, LINE_ALPHA_DAMPING);
        }
        assert!(
            (line.alpha.value - 127.0).abs() < 0.5,
            "and it lands on the sung line: {}",
            line.alpha.value
        );
    }

    /// The dots arrive from Spicy's resting pose, not at full size in one go.
    #[test]
    fn a_dot_swells_into_its_turn() {
        let mut dot = DotSprings::idle();
        dot.opacity.goal = spline(DOT_OPACITY, 1.0);
        dot.scale.goal = spline(DOT_SCALE, 0.7);
        let first = dot
            .opacity
            .step(1.0 / 60.0, DOT_OPACITY_HZ, DOT_OPACITY_DAMPING);
        assert!(first > 0.35 && first < 1.0, "the dot eases in: {first}");
        for _ in 0..120 {
            dot.opacity
                .step(1.0 / 60.0, DOT_OPACITY_HZ, DOT_OPACITY_DAMPING);
            dot.scale.step(1.0 / 60.0, DOT_SCALE_HZ, DOT_SCALE_DAMPING);
        }
        assert!(dot.opacity.value > 0.99);
        assert!((dot.scale.value - spline(DOT_SCALE, 0.7)).abs() < 0.01);
    }

    #[test]
    fn the_sung_line_is_centred_in_the_view() {
        let clip = Rect::from_min_size(pos2(0.0, 100.0), vec2(720.0, 600.0));
        let line = Rect::from_min_size(pos2(24.0, 1_000.0), vec2(680.0, 40.0));
        let target = sung_line_target(clip, line, SUNG_LINE_AT);
        assert_eq!(SUNG_LINE_AT, 0.5);
        assert_eq!(SUNG_LINE_OFFSET, 60.0, "the reference's centre offset");
        assert_eq!(target.top(), 780.0);
        let line_centre_after_scroll =
            clip.top() + (line.top() - target.top()) + line.height() / 2.0;
        // Centre, less the 60-point push above it: the reference scrolls
        // 60 points further than centre, putting the sung line above it
        // (its virtualizer calls this the push above centre).
        assert_eq!(line_centre_after_scroll, 340.0);
    }
}
