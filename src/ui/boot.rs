//! The opening screen: SPOTIFAST assembled out of ASCII noise, then dissolved
//! into Home.
//!
//! Whatever is underneath (the sign-in card while a saved sign-in connects,
//! Soloist verifying, then the app itself) is painted from the first frame,
//! so the intro only has to get out of the way once Home has something to
//! show. It starts with the first loading state instead of after it, and it
//! starts again whenever a loading state begins after it finished (signing
//! in by hand, verifying Soloist on a later sign-in): the spinner card
//! underneath is never shown bare. While that state lasts the intro holds
//! however long it takes, and once it ends the intro dissolves into whatever
//! follows, at the latest once Home has answered (or the cap passes with the
//! page itself underneath). It can be skipped, except while covering a
//! loading state, with a click, Esc or Space once it has had a moment to be
//! seen. Reduced motion shows the settled wordmark still, for exactly as
//! long, and cuts to what follows. Demo screenshots skip it entirely: they
//! land their scripted clicks on the real page, not on this overlay.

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
/// The settled frame reduced motion is shown while a loading state lasts:
/// every assembly finished, and frozen at this instant nothing moves.
const STILL_ELAPSED: f64 = 10.0;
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

/// Whether the intro may hand over to what is underneath: once Home has
/// answered (or going offline left nothing to wait for), and always by
/// `MAX_SHOW`, but never while covering a loading state: the cap exists so
/// Home's own loading rows can take over from the page, not so the spinner
/// card underneath can be left bare.
fn should_exit(elapsed: f64, ready: bool, loading: bool) -> bool {
    !loading && (elapsed >= MAX_SHOW || (elapsed >= MIN_SHOW && ready))
}

/// Whether what is underneath is showing the sign-in card's spinner, the
/// old loading screen this intro replaces: signing in (saved, by hand, or
/// waiting for the browser) before there is a signed-in app, or Soloist
/// verifying once there is one.
fn loading_view(app: &App) -> bool {
    if app.is_connected() && app.user.is_some() {
        app.soloist_view() == crate::app::SoloistView::Loading
    } else {
        matches!(
            app.auth,
            crate::backend::AuthStatus::Connecting
                | crate::backend::AuthStatus::Starting
                | crate::backend::AuthStatus::WaitingForBrowser { .. }
        ) || (app.is_connected() && app.user.is_none())
    }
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

/// Paints the intro over the window while it runs. Once it is done it is a
/// no-op, unless what is underneath has become a loading state again
/// (signing in by hand after launch, Soloist verifying on a later sign-in):
/// then the intro runs again, so that state is never shown bare.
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
    // Demo shots and scripted clicks land on the real page.
    if cfg!(feature = "demo") {
        boot.done = true;
        ctx.data_mut(|data| data.insert_temp(boot_id(), boot));
        return;
    }
    let loading = loading_view(app);
    if boot.done && loading {
        boot = Boot {
            started: now,
            prev: now,
            peak_awaiting: 0,
            shown: 0.0,
            exit_at: None,
            done: false,
        };
    }
    if boot.done {
        return;
    }
    if loading {
        // Still (or again) covering a loading state: hold, however long it
        // lasts, and undo a dissolve a flapping state had started.
        boot.exit_at = None;
    }
    // Reduced motion is shown the settled wordmark, still, for exactly as
    // long as the animated one would cover a loading state, and cuts to
    // what follows instead of dissolving.
    let reduced = crate::motion::reduced(&ctx);
    if reduced && !loading {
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
    // While covering a loading state nothing is skipped to: what is
    // underneath is the spinner, and it stays covered until it ends.
    if boot.exit_at.is_none() && elapsed > SKIP_AFTER {
        let pressed = ctx.input(|input| {
            input.pointer.primary_pressed()
                || input.key_pressed(egui::Key::Escape)
                || input.key_pressed(egui::Key::Space)
        });
        if (pressed && !loading) || should_exit(elapsed, ready, loading) {
            boot.exit_at = Some(now);
        }
    }

    let target = progress_target(app.home.requested, app.home.awaiting, boot.peak_awaiting);
    if reduced {
        // Still means still: the bar shows the real progress at once
        // instead of easing toward it.
        boot.shown = target;
    } else {
        boot.shown += (target - boot.shown) * (1.0 - (-dt as f32 * 5.0).exp()).min(1.0);
        if boot.exit_at.is_some() {
            boot.shown += (1.0 - boot.shown) * (1.0 - (-dt as f32 * 8.0).exp()).min(1.0);
        }
    }

    let exit_e = if reduced {
        0.0
    } else {
        boot.exit_at
            .map_or(0.0, |at| ((now - at) / EXIT_SECS).clamp(0.0, 1.0))
    };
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
    let soloist_loading = app.is_connected()
        && app.user.is_some()
        && app.soloist_view() == crate::app::SoloistView::Loading;
    // What is being waited for, in the terminal's own terms.
    let stage = if boot.exit_at.is_some() {
        gettext(locale, "Ready").into_owned()
    } else if soloist_loading {
        app.soloist_wait_message().into_owned()
    } else if requested && awaiting == 0 {
        gettext(locale, "Ready").into_owned()
    } else if waiting_browser {
        gettext(locale, "Waiting for Spotify in your browser…").into_owned()
    } else if !requested {
        gettext(locale, "Connecting to Spotify…").into_owned()
    } else {
        gettext(locale, "Loading…").into_owned()
    };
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
                    elapsed: if reduced { STILL_ELAPSED } else { elapsed },
                    shown: state.shown,
                    exit_e,
                    stage: &stage,
                },
            );
        });
    ctx.request_repaint();
}

/// One frame of the intro as the painter needs it.
#[derive(Clone, Copy)]
struct IntroView<'a> {
    palette: &'a theme::Palette,
    elapsed: f64,
    shown: f32,
    exit_e: f64,
    stage: &'a str,
}

fn paint(painter: &egui::Painter, screen: Rect, view: &IntroView<'_>) {
    let IntroView {
        palette,
        elapsed,
        shown,
        exit_e,
        stage,
    } = *view;
    let overall = (1.0 - ease_in_out(exit_e)) as f32;
    // The window's own colour, fading out over whatever is underneath.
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

    // What is being waited for, in the terminal's own terms (decided in
    // `overlay`, where the app is), over a bar made of the same characters.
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
            !should_exit(MIN_SHOW - 0.01, true, false),
            "seen briefly even when ready"
        );
        assert!(should_exit(MIN_SHOW, true, false));
        assert!(
            !should_exit(MIN_SHOW + 1.0, false, false),
            "still waiting on Home"
        );
        assert!(
            should_exit(MAX_SHOW, false, false),
            "a slow network does not trap it over the page itself"
        );
        assert!(
            !should_exit(MAX_SHOW + 60.0, true, true),
            "but a loading state underneath is never uncovered, however long it lasts"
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
        // Signed in, with no loading state underneath, and Home asked for
        // and already answered: the intro exits at MIN_SHOW.
        app.auth = crate::backend::AuthStatus::Connected {
            username: "someone".to_string(),
        };
        app.user = Some(crate::api::models::User::default());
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
        assert_eq!(
            shapes_at(4.0),
            0,
            "and stays done while nothing loads again"
        );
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

    #[cfg(not(feature = "demo"))]
    fn boot_test_app(name: &str) -> App {
        use crate::{app::AppOptions, backend::Waker, paths::AppDirs, settings::Settings};

        let root = std::env::temp_dir().join(name);
        App::new(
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
        )
    }

    /// Signing in by hand long after launch, once the opening has finished
    /// and settled into the card, runs the opening again for that wait: the
    /// card's spinner is never shown bare, however long the browser takes.
    #[cfg(not(feature = "demo"))]
    #[test]
    fn the_intro_runs_again_for_a_sign_in_started_after_it_finished() {
        use crate::backend::AuthStatus;

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut app = boot_test_app(&format!("spotifast-boot-again-{}", std::process::id()));
        app.auth = AuthStatus::SignedOut;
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
        // The launch episode settles signed out and dissolves into the card.
        assert!(shapes_at(0.0, &mut app) > 0, "paints from the first frame");
        assert!(shapes_at(1.4, &mut app) > 0, "dissolving into the card");
        assert_eq!(shapes_at(2.2, &mut app), 0, "finished");
        assert!(!active(&ctx));

        // Sign-in by hand, minutes later: waiting for the browser is a long
        // loading state, and it is covered for all of it.
        app.auth = AuthStatus::WaitingForBrowser {
            url: "http://127.0.0.1:8989/login".to_string(),
        };
        assert!(
            shapes_at(120.0, &mut app) > 0,
            "runs again instead of the card's spinner"
        );
        assert!(active(&ctx), "and reports itself running");
        assert!(
            shapes_at(600.0, &mut app) > 0,
            "ten minutes in the browser, still covered"
        );

        // Settling back to signed out dissolves into the card.
        app.auth = AuthStatus::SignedOut;
        assert!(shapes_at(601.0, &mut app) > 0, "dissolving, not vanished");
        assert_eq!(shapes_at(602.0, &mut app), 0, "gone once settled");
        assert!(!active(&ctx));
    }

    /// Soloist verifying is a loading state too: an answered Home does not
    /// end the opening over it, and neither does the cap.
    #[cfg(not(feature = "demo"))]
    #[test]
    fn the_intro_holds_over_soloist_verifying_until_it_is_ready() {
        use crate::backend::AuthStatus;

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut app = boot_test_app(&format!("spotifast-boot-soloist-{}", std::process::id()));
        app.settings.soloist_enabled = true;
        app.soloist_onboarding = crate::settings::SoloistOnboarding::Complete;
        app.soloist_status = crate::soloist::Status::Ready {
            name: "Soloist".to_string(),
            version: "1".to_string(),
            expires: 0,
        };
        app.auth = AuthStatus::Connected {
            username: "someone".to_string(),
        };
        app.user = Some(crate::api::models::User::default());
        // Home has answered, which alone would end the opening at MIN_SHOW.
        app.home.requested = true;
        assert_eq!(
            app.soloist_view(),
            crate::app::SoloistView::Loading,
            "verifying, with no device yet"
        );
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
        assert!(shapes_at(0.0, &mut app) > 0, "paints over verifying");
        assert!(
            shapes_at(2.0, &mut app) > 0,
            "Home is answered, but Soloist is not: still up"
        );
        assert!(
            shapes_at(10.0, &mut app) > 0,
            "past the cap, still verifying, still up"
        );
        assert!(active(&ctx));

        // Verified: the device is paired, and the opening dissolves into
        // the app behind it.
        app.soloist_device_id = Some("device".to_string());
        assert!(shapes_at(10.5, &mut app) > 0, "dissolving, not vanished");
        assert_eq!(shapes_at(11.5, &mut app), 0, "gone once verified");
        assert!(!active(&ctx));
    }

    /// Reduced motion shows the settled wordmark still, for exactly the
    /// loading states the animated opening covers, and cuts to what follows
    /// when they end: the spinner is not its fallback either.
    #[cfg(not(feature = "demo"))]
    #[test]
    fn reduced_motion_shows_the_still_wordmark_then_cuts() {
        use crate::backend::AuthStatus;

        let ctx = egui::Context::default();
        theme::install(&ctx);
        crate::motion::apply(&ctx, true);
        let mut app = boot_test_app(&format!("spotifast-boot-reduced-{}", std::process::id()));
        app.auth = AuthStatus::SignedOut;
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
        // Settled signed out at launch: shown where things end, at once.
        assert_eq!(shapes_at(0.0, &mut app), 0, "no opening over the card");
        assert!(!active(&ctx));

        // Waiting for the browser: the still wordmark covers the spinner.
        app.auth = AuthStatus::WaitingForBrowser {
            url: "http://127.0.0.1:8989/login".to_string(),
        };
        assert!(
            shapes_at(0.8, &mut app) > 0,
            "the settled wordmark, still, over the wait"
        );
        let at_five = shapes_at(5.0, &mut app);
        assert!(at_five > 0);
        assert_eq!(
            shapes_at(60.0, &mut app),
            at_five,
            "frozen: the same still frame paints again, however long"
        );
        assert!(active(&ctx));

        // Settled again: cut at once, no dissolve.
        app.auth = AuthStatus::SignedOut;
        assert_eq!(shapes_at(61.0, &mut app), 0, "cut straight to the card");
        assert!(!active(&ctx));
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
