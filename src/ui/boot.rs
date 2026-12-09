//! The opening screen: SPOTIFAST assembled out of ASCII noise, then dissolved
//! into Home.
//!
//! Whatever is underneath (the sign-in card while a saved sign-in connects,
//! Soloist verifying, then the app itself) is painted from the first frame,
//! so the intro only has to get out of the way once Home has something to
//! show. It starts with the first loading state instead of after it, plays
//! once per run, and can be skipped with a click, Esc or Space once it has
//! had a moment to be seen. Reduced motion and demo screenshots skip it
//! entirely: the latter land their scripted clicks on the real page, not on
//! this overlay.

use egui::{Align2, Color32, FontFamily, FontId, Rect, vec2};

use crate::app::App;
use crate::i18n::gettext;
use crate::theme;

/// How long the wordmark gets to assemble and settle before Home may take
/// over, even when everything is already loaded.
const MIN_SHOW: f64 = 1.35;
/// The longest the intro holds the screen, however slow the network is. Home
/// has its own loading rows for whatever is still on its way after that.
const MAX_SHOW: f64 = 4.5;
/// How long the dissolve into Home takes.
const EXIT_SECS: f64 = 0.6;
/// A click this soon after the start is the one that signed in, not a skip.
const SKIP_AFTER: f64 = 0.45;
/// The ASCII ramp, sparse to dense, that noise and rain are drawn from.
const RAMP: &[u8] = b" .:-=+*#%@";

/// The wordmark as a 4 by 5 pixel font, one entry per letter of SPOTIFAST.
const LETTERS: [[&str; 5]; 9] = [
    [" ###", "#   ", " ## ", "   #", "### "], // S
    ["### ", "#  #", "### ", "#   ", "#   "], // P
    [" ## ", "#  #", "#  #", "#  #", " ## "], // O
    ["####", " ## ", " ## ", " ## ", " ## "], // T
    ["### ", " #  ", " #  ", " #  ", "### "], // I
    ["####", "#   ", "### ", "#   ", "#   "], // F
    [" ## ", "#  #", "####", "#  #", "#  #"], // A
    [" ###", "#   ", " ## ", "   #", "### "], // S
    ["####", " ## ", " ## ", " ## ", " ## "], // T
];
/// Wordmark cells across: nine letters of four, with a column between them.
const COLS: usize = 9 * 5 - 1;
const ROWS: usize = 5;

#[derive(Clone, Copy)]
struct Boot {
    started: f64,
    prev: f64,
    /// The most Home answers still outstanding seen so far, so the progress
    /// bar can measure what is left against what it started with.
    peak_awaiting: usize,
    /// The progress as shown, eased toward the real one.
    shown: f32,
    exit_at: Option<f64>,
    done: bool,
}

fn boot_id() -> egui::Id {
    egui::Id::unique("spotifast-boot-intro")
}

/// Whether the intro may hand over to Home: once Home has answered (or going
/// offline left nothing to wait for), and always by `MAX_SHOW`.
fn should_exit(elapsed: f64, ready: bool) -> bool {
    elapsed >= MAX_SHOW || (elapsed >= MIN_SHOW && ready)
}

/// The real progress toward a loaded Home, 0..1: connected, Home asked for,
/// then its answers landing.
fn progress_target(requested: bool, awaiting: usize, peak: usize) -> f32 {
    if !requested {
        return 0.15;
    }
    if awaiting == 0 {
        return 1.0;
    }
    let left = awaiting as f32 / (peak.max(1) as f32);
    (0.35 + 0.6 * (1.0 - left)).min(0.95)
}

/// A small deterministic scramble, so a cell's noise and texture are stable
/// from frame to frame without any stored table.
fn hash(x: u32, y: u32, salt: u32) -> u32 {
    let mut z =
        x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA6B) ^ salt.wrapping_mul(0xC2B2_AE35);
    z ^= z >> 13;
    z = z.wrapping_mul(0x27D4_EB2F);
    z ^= z >> 15;
    z
}

/// When a wordmark cell begins to assemble: a diagonal sweep across the
/// word, with a little per-cell jitter so it decodes rather than wipes.
fn assemble_delay(col: usize, row: usize) -> f64 {
    (col as f64) * 0.016
        + (row as f64) * 0.07
        + (hash(col as u32, row as u32, 1) % 1000) as f64 / 1000.0 * 0.12
}

/// When a cell dissolves on the way out: from the middle of the word outward,
/// the reverse of its assembly.
fn dissolve_delay(col: usize) -> f64 {
    let center = (COLS - 1) as f64 / 2.0;
    ((col as f64 - center).abs() / center.max(1.0)) * 0.45
}

/// A noise character for a cell still assembling at `tick`teenth-second.
fn noise_char(col: usize, row: usize, tick: u32) -> char {
    // Skip the ramp's leading space: an emerging cell flickers, it does not blink out.
    RAMP[1 + (hash(col as u32, row as u32, tick) as usize % (RAMP.len() - 1))] as char
}

/// The settled texture of a cell: mostly solid `#`, some denser or lighter
/// marks mixed in, as ASCII art shades its fills.
fn final_char(col: usize, row: usize) -> char {
    match hash(col as u32, row as u32, 7919) % 12 {
        0 => '%',
        1 => '*',
        2 => '+',
        _ => '#',
    }
}

fn is_filled(col: usize, row: usize) -> bool {
    let letter = col / 5;
    let within = col % 5;
    if within == 4 || letter >= LETTERS.len() {
        return false;
    }
    LETTERS[letter][row].as_bytes().get(within) == Some(&b'#')
}

fn ease_out_cubic(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(3)
}

fn ease_in_out(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    if x < 0.5 {
        4.0 * x * x * x
    } else {
        1.0 - (-2.0 * x + 2.0).powi(3) / 2.0
    }
}

fn with_alpha(color: Color32, scale: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (color.a() as f32 * scale.clamp(0.0, 1.0)) as u8,
    )
}

/// Whether the intro has started and not yet finished, so a view that
/// stopped being a loading state keeps calling [`overlay`] until the
/// dissolve it owes the next screen is done.
pub fn active(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp::<Boot>(boot_id()))
        .is_some_and(|boot| !boot.done)
}

/// Paints the intro over the window while it runs; a no-op once it is done.
pub fn overlay(app: &mut App, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let now = ctx.input(|input| input.time);
    let mut boot = ctx
        .data(|data| data.get_temp::<Boot>(boot_id()))
        .unwrap_or(Boot {
            started: now,
            prev: now,
            peak_awaiting: 0,
            shown: 0.0,
            exit_at: None,
            done: false,
        });
    if boot.done {
        return;
    }
    // Demo shots and scripted clicks land on the real page; reduced motion
    // is shown where things end, at once.
    if cfg!(feature = "demo") || crate::motion::reduced(&ctx) {
        boot.done = true;
        ctx.data_mut(|data| data.insert_temp(boot_id(), boot));
        return;
    }

    let elapsed = now - boot.started;
    let dt = (now - boot.prev).clamp(0.0, 0.1);
    boot.prev = now;
    boot.peak_awaiting = boot.peak_awaiting.max(app.home.awaiting);
    // Settled signed out (no saved sign-in, or it was refused): nothing is
    // coming, so the sign-in card may take over at MIN_SHOW instead of
    // waiting out the cap behind the intro.
    let settled_out = !app.is_connected()
        && !matches!(
            app.auth,
            crate::backend::AuthStatus::Connecting
                | crate::backend::AuthStatus::Starting
                | crate::backend::AuthStatus::WaitingForBrowser { .. }
        );
    let ready =
        (app.home.requested && app.home.awaiting == 0) || !app.network_reachable || settled_out;
    let screen = ui.max_rect();

    // A press anywhere, Esc or Space ends the wait, once the sign-in click
    // has passed. The press is not claimed: it also lands on the page
    // underneath, so a click aimed at Home both dismisses the intro and
    // presses what it pointed at, instead of vanishing into the overlay.
    if boot.exit_at.is_none() && elapsed > SKIP_AFTER {
        let pressed = ctx.input(|input| {
            input.pointer.primary_pressed()
                || input.key_pressed(egui::Key::Escape)
                || input.key_pressed(egui::Key::Space)
        });
        if pressed || should_exit(elapsed, ready) {
            boot.exit_at = Some(now);
        }
    }

    let target = progress_target(app.home.requested, app.home.awaiting, boot.peak_awaiting);
    boot.shown += (target - boot.shown) * (1.0 - (-dt as f32 * 5.0).exp()).min(1.0);
    if boot.exit_at.is_some() {
        boot.shown += (1.0 - boot.shown) * (1.0 - (-dt as f32 * 8.0).exp()).min(1.0);
    }

    let exit_e = boot
        .exit_at
        .map_or(0.0, |at| ((now - at) / EXIT_SECS).clamp(0.0, 1.0));
    if exit_e >= 1.0 {
        boot.done = true;
        ctx.data_mut(|data| data.insert_temp(boot_id(), boot));
        return;
    }
    ctx.data_mut(|data| data.insert_temp(boot_id(), boot));

    let palette = app.palette;
    let locale = app.locale;
    let requested = app.home.requested;
    let awaiting = app.home.awaiting;
    let waiting_browser = matches!(
        app.auth,
        crate::backend::AuthStatus::WaitingForBrowser { .. }
    );
    let state = boot;
    egui::Area::new(boot_id().with("surface"))
        .order(egui::Order::Foreground)
        .interactable(false)
        .fixed_pos(screen.min)
        .show(&ctx, |ui| {
            paint(
                ui.painter(),
                screen,
                &IntroView {
                    palette: &palette,
                    locale,
                    elapsed,
                    shown: state.shown,
                    exit_e,
                    requested,
                    awaiting,
                    waiting_browser,
                },
            );
        });
    ctx.request_repaint();
}

/// One frame of the intro as the painter needs it.
#[derive(Clone, Copy)]
struct IntroView<'a> {
    palette: &'a theme::Palette,
    locale: crate::i18n::Locale,
    elapsed: f64,
    shown: f32,
    exit_e: f64,
    requested: bool,
    awaiting: usize,
    waiting_browser: bool,
}

fn paint(painter: &egui::Painter, screen: Rect, view: &IntroView<'_>) {
    let IntroView {
        palette,
        locale,
        elapsed,
        shown,
        exit_e,
        requested,
        awaiting,
        waiting_browser,
    } = *view;
    let overall = (1.0 - ease_in_out(exit_e)) as f32;
    // The window's own colour, fading out over the Home already underneath.
    painter.rect_filled(screen, 0.0, with_alpha(palette.window, overall));

    let mono = |size: f32| FontId::new(size, FontFamily::Monospace);
    let advance = |size: f32| -> f32 {
        painter
            .layout_no_wrap("MMMMMMMMMM".to_string(), mono(size), Color32::WHITE)
            .size()
            .x
            / 10.0
    };

    paint_rain(painter, screen, palette, elapsed, overall, advance(11.0));

    // The wordmark, sized to the window: most of its width, within limits.
    let wide = advance(16.0) / 16.0;
    let font_size = ((screen.width() * 0.72 / COLS as f32) / wide).clamp(9.0, 30.0);
    let font = mono(font_size);
    let cell_w = advance(font_size);
    let cell_h = font_size * 1.18;
    let logo_w = cell_w * COLS as f32;
    let origin = egui::pos2(
        screen.center().x - logo_w / 2.0,
        screen.center().y - (cell_h * ROWS as f32) / 2.0 - 16.0,
    );
    let base = super::blend(palette.text, palette.accent, 0.45);
    let tick = (elapsed * 14.0) as u32;
    for row in 0..ROWS {
        for col in 0..COLS {
            if !is_filled(col, row) {
                continue;
            }
            let local = ease_out_cubic((elapsed - assemble_delay(col, row)) / 0.35);
            if local <= 0.0 && exit_e == 0.0 {
                continue;
            }
            let ex = ((exit_e - dissolve_delay(col) / EXIT_SECS).clamp(0.0, 1.0)).powi(2);
            if ex >= 1.0 {
                continue;
            }
            // A slow brightness wave crosses the settled word.
            let wave = 0.85 + 0.15 * (col as f64 * 0.55 - elapsed * 2.6 + row as f64 * 0.8).sin();
            let alpha = (overall as f64 * local * wave * (1.0 - ex)) as f32;
            if alpha <= 0.01 {
                continue;
            }
            let ch = if local < 0.8 && exit_e == 0.0 {
                noise_char(col, row, tick)
            } else {
                final_char(col, row)
            };
            let at = origin
                + vec2(
                    col as f32 * cell_w
                        + (col as f64 - (COLS - 1) as f64 / 2.0) as f32 * ex as f32 * 0.9,
                    row as f32 * cell_h + ex as f32 * 46.0,
                );
            painter.text(
                at,
                Align2::LEFT_TOP,
                ch.to_string(),
                font.clone(),
                with_alpha(base, alpha),
            );
        }
    }

    // What is being waited for, in the terminal's own terms, over a bar made
    // of the same characters.
    let stage = if exit_e > 0.0 || (requested && awaiting == 0) {
        gettext(locale, "Ready").into_owned()
    } else if waiting_browser {
        gettext(locale, "Waiting for Spotify in your browser…").into_owned()
    } else if !requested {
        gettext(locale, "Connecting to Spotify…").into_owned()
    } else {
        gettext(locale, "Loading…").into_owned()
    };
    let cursor = if (elapsed * 2.0) % 1.0 < 0.6 {
        "_"
    } else {
        " "
    };
    let line = format!("> {stage} {cursor}");
    let small = mono(12.5);
    let galley = painter.layout_no_wrap(line.clone(), small.clone(), palette.secondary);
    let status_at = egui::pos2(
        screen.center().x - galley.size().x / 2.0,
        origin.y + cell_h * ROWS as f32 + 18.0,
    );
    painter.galley(
        status_at,
        galley.clone(),
        with_alpha(palette.secondary, overall),
    );

    let cells = 40usize;
    let filled = ((shown.clamp(0.0, 1.0)) * cells as f32).round() as usize;
    let bar = format!(
        "[{}{}]",
        "#".repeat(filled.min(cells)),
        "-".repeat(cells - filled.min(cells))
    );
    let bar_galley = painter.layout_no_wrap(bar, small, palette.accent);
    painter.galley(
        egui::pos2(
            screen.center().x - bar_galley.size().x / 2.0,
            status_at.y + galley.size().y + 10.0,
        ),
        bar_galley,
        with_alpha(palette.accent, overall),
    );
}

/// Faint characters drifting down the backdrop, denser near the top of the
/// screen: the noise the wordmark decoded from, still settling.
fn paint_rain(
    painter: &egui::Painter,
    screen: Rect,
    palette: &theme::Palette,
    elapsed: f64,
    overall: f32,
    cell_w: f32,
) {
    if overall <= 0.0 || cell_w <= 0.0 {
        return;
    }
    let font = FontId::new(11.0, FontFamily::Monospace);
    let cell_h = 13.0;
    let cols = (screen.width() / cell_w).ceil() as u32;
    let rows = (screen.height() / cell_h).ceil() as f64;
    let tick = (elapsed * 3.0) as u32;
    for col in 0..cols {
        if !hash(col, 7919, 1).is_multiple_of(3) {
            continue;
        }
        let speed = 1.2 + (hash(col, 3, 2) % 1000) as f64 / 1000.0 * 2.4;
        let offset = (hash(col, 5, 3) % 1000) as f64 / 1000.0 * (rows + 8.0);
        let head = (elapsed * speed + offset) % (rows + 8.0);
        for k in 0..4u32 {
            let y = head - k as f64;
            if !(0.0..rows).contains(&y) {
                continue;
            }
            let ch =
                RAMP[1 + (hash(col, y as u32, tick + k * 31) as usize % (RAMP.len() - 1))] as char;
            let shade = (1.0 - k as f32 / 4.0) * (1.0 - (y / rows.max(1.0)) as f32 * 0.5);
            let at = screen.min + vec2(col as f32 * cell_w, y as f32 * cell_h);
            // A character half off the edge would only be cropped there;
            // leave it unpainted so nothing on screen is cut off.
            if at.x + cell_w > screen.max.x || at.y + cell_h > screen.max.y {
                continue;
            }
            painter.text(
                at,
                Align2::LEFT_TOP,
                ch.to_string(),
                font.clone(),
                with_alpha(palette.accent, overall * shade * 0.16),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wordmark_is_spotifast_at_the_expected_size() {
        assert_eq!(COLS, 44);
        // Every letter contributes, and the gaps between them stay empty.
        for letter in 0..9 {
            assert!(
                (0..ROWS).any(|row| is_filled(letter * 5, row)),
                "letter {letter} has a top cell"
            );
            assert!(
                (0..ROWS).all(|row| !is_filled(letter * 5 + 4, row)),
                "the column after letter {letter} is a gap"
            );
        }
        let filled = (0..COLS)
            .filter(|&c| (0..ROWS).any(|r| is_filled(c, r)))
            .count();
        // 44 columns less the eight gaps and the I's empty fourth column.
        assert_eq!(filled, 35);
    }

    #[test]
    fn the_intro_waits_for_home_but_never_past_the_cap() {
        assert!(
            !should_exit(MIN_SHOW - 0.01, true),
            "seen briefly even when ready"
        );
        assert!(should_exit(MIN_SHOW, true));
        assert!(!should_exit(MIN_SHOW + 1.0, false), "still waiting on Home");
        assert!(
            should_exit(MAX_SHOW, false),
            "a slow network does not trap it"
        );
    }

    #[test]
    fn progress_follows_the_answers_still_outstanding() {
        assert!(progress_target(false, 0, 0) < progress_target(true, 3, 3));
        assert!(progress_target(true, 3, 3) < progress_target(true, 1, 3));
        assert_eq!(progress_target(true, 0, 3), 1.0);
        assert!(progress_target(true, 9, 3) <= 0.95_f32);
    }

    #[test]
    fn noise_and_texture_stay_in_the_ascii_ramp() {
        for col in 0..COLS as u32 {
            for row in 0..ROWS as u32 {
                assert!(RAMP.contains(&(noise_char(col as usize, row as usize, 7) as u8)));
                assert!(matches!(
                    final_char(col as usize, row as usize),
                    '#' | '%' | '*' | '+'
                ));
            }
        }
        assert_eq!(
            noise_char(3, 2, 9),
            noise_char(3, 2, 9),
            "stable within a tick"
        );
    }

    #[test]
    fn assembly_sweeps_left_to_right_and_dissolve_leaves_the_middle_last() {
        assert!(assemble_delay(0, 0) < assemble_delay(43, 0));
        assert!(assemble_delay(20, 0) < assemble_delay(20, 4));
        assert!(dissolve_delay(21) < dissolve_delay(0));
        assert!(dissolve_delay(22) < dissolve_delay(43));
    }

    /// The overlay paints while it runs and stops for good once Home has
    /// taken over. Demo builds skip it by design, so this runs without them.
    #[cfg(not(feature = "demo"))]
    #[test]
    fn the_intro_paints_then_finishes() {
        use crate::{app::AppOptions, backend::Waker, paths::AppDirs, settings::Settings};

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let root =
            std::env::temp_dir().join(format!("spotifast-boot-intro-{}", std::process::id()));
        let mut app = App::new(
            &Waker::default(),
            AppDirs {
                config: root.join("config"),
                state: root.join("state"),
                cache: root.join("cache"),
            },
            Settings::default(),
            AppOptions {
                media_controls: false,
                restore_sign_in: false,
                tray: false,
                autostart: false,
            },
        );
        // Home asked for and already answered: the intro exits at MIN_SHOW.
        app.home.requested = true;
        let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(900.0, 600.0));
        let mut shapes_at = |t: f64| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(t),
                    ..Default::default()
                },
                |ui| overlay(&mut app, ui),
            );
            let count = output.shapes.len();
            output.textures_delta.clear();
            count
        };
        assert!(
            shapes_at(0.0) > 0,
            "the backdrop paints from the first frame"
        );
        assert!(shapes_at(0.8) > 0, "the wordmark is assembling");
        assert!(
            shapes_at(1.6) > 0,
            "ready, but the dissolve is still running"
        );
        // Past exit (started exiting at MIN_SHOW, EXIT_SECS to dissolve) the
        // overlay is done and paints nothing.
        assert_eq!(shapes_at(3.0), 0);
        assert_eq!(shapes_at(4.0), 0, "and stays done for the rest of the run");
    }

    /// The intro already covers the connecting screen, and when the sign-in
    /// settles back to signed out it dissolves into the card at MIN_SHOW
    /// rather than holding the screen to the cap.
    #[cfg(not(feature = "demo"))]
    #[test]
    fn the_intro_covers_connecting_then_yields_to_sign_in() {
        use crate::{
            app::AppOptions,
            backend::{AuthStatus, Waker},
            paths::AppDirs,
            settings::Settings,
        };

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let root =
            std::env::temp_dir().join(format!("spotifast-boot-connecting-{}", std::process::id()));
        let mut app = App::new(
            &Waker::default(),
            AppDirs {
                config: root.join("config"),
                state: root.join("state"),
                cache: root.join("cache"),
            },
            Settings::default(),
            AppOptions {
                media_controls: false,
                restore_sign_in: false,
                tray: false,
                autostart: false,
            },
        );
        // A fresh app is Starting: connecting, with Home not yet asked for.
        assert!(matches!(app.auth, AuthStatus::Starting));
        let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(900.0, 600.0));
        let shapes_at = |t: f64, app: &mut App| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(t),
                    ..Default::default()
                },
                |ui| overlay(app, ui),
            );
            let count = output.shapes.len();
            output.textures_delta.clear();
            count
        };
        assert!(shapes_at(0.0, &mut app) > 0, "paints over connecting");
        assert!(active(&ctx), "and reports itself running");
        assert!(shapes_at(0.8, &mut app) > 0, "still connecting, still up");

        // The sign-in settles signed out: the card takes over at MIN_SHOW.
        app.auth = AuthStatus::SignedOut;
        assert!(shapes_at(1.5, &mut app) > 0, "dissolving, not vanished");
        assert_eq!(shapes_at(2.5, &mut app), 0, "gone well before the cap");
        assert!(!active(&ctx), "and no longer running");
    }

    #[test]
    fn easing_stays_within_its_corners() {
        for x in [0.0, 0.25, 0.5, 0.75, 1.0] {
            assert!((0.0..=1.0).contains(&ease_out_cubic(x)));
            assert!((0.0..=1.0).contains(&ease_in_out(x)));
        }
        assert_eq!(ease_out_cubic(0.0), 0.0);
        assert_eq!(ease_out_cubic(1.0), 1.0);
        assert_eq!(ease_in_out(0.0), 0.0);
        assert_eq!(ease_in_out(1.0), 1.0);
    }
}
