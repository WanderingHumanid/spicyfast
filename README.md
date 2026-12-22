<p align="center">
  <img src="docs/assets/images/logo.svg" alt="SpicyFast icon" width="88" height="88">
</p>

<h1 align="center">SpicyFast</h1>

<p align="center"><strong>Spotifast, dressed in Spotify's own clothes.</strong><br>Lucid theming and Spicy Lyrics for the native Spotify client.</p>

<p align="center">
  <a href="https://github.com/WanderingHumanid/spicyfast"><strong>Source</strong></a> ·
  <a href="https://github.com/WanderingHumanid/spicyfast/issues">Issues</a> ·
  <a href="#screenshots">Screenshots</a> ·
  <a href="#build-from-source">Build from source</a>
</p>

<p align="center">
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/Built_with-Rust-1ed760" alt="Built with Rust"></a>
  <a href="#build-from-source"><img src="https://img.shields.io/badge/Linux_%C2%B7_macOS_%C2%B7_Windows-24292f" alt="Linux, macOS, and Windows"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-1ed760" alt="MIT license"></a>
</p>

This is a fork of [Spotifast](https://github.com/crmne/spotifast), the native Spotify client written in Rust with [egui](https://www.egui.rs) and [fastframe](https://fastframe.dev). It keeps upstream's playback, library and search, and reshapes the interface around Spotify's own layouts: the **Lucid** theme, **Spicy Lyrics**, and the **Now Playing** column.

It lives on the `personal_tastes` branch, synced with upstream `main` at 0.18.0. **Playback needs Spotify Premium.**

## Screenshots

<table>
  <tr>
    <td width="50%" align="center" valign="top">
      <a href="docs/assets/images/personal-tastes/home.png"><img src="docs/assets/images/personal-tastes/home.png" alt="Lucid Home with Spotify's filter chips, quick access, a featured release and the Now Playing column" width="100%"></a>
      <br><em>Lucid Home: Spotify's chips and shelves, quick access, and the Now Playing column.</em>
    </td>
    <td width="50%" align="center" valign="top">
      <a href="docs/assets/images/personal-tastes/now-playing.png"><img src="docs/assets/images/personal-tastes/now-playing.png" alt="The Now Playing column over a playlist page, with its live lyrics block" width="100%"></a>
      <br><em>The Now Playing column over a playlist, with its live lyrics block.</em>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center" valign="top">
      <a href="docs/assets/images/personal-tastes/spicy-lyrics.png"><img src="docs/assets/images/personal-tastes/spicy-lyrics.png" alt="Spicy Lyrics as a page, with the Now Playing column beside it" width="100%"></a>
      <br><em>Spicy Lyrics as a page, beside the Now Playing column.</em>
    </td>
    <td width="50%" align="center" valign="top">
      <a href="docs/assets/images/personal-tastes/spicy-fullscreen.png"><img src="docs/assets/images/personal-tastes/spicy-fullscreen.png" alt="Full-screen Spicy Lyrics with the cover and controls on the left and the words on the right" width="100%"></a>
      <br><em>Full screen: cover and controls on the left, words on the right.</em>
    </td>
  </tr>
</table>

## What this fork adds

- **Lucid**: a native port of Sachu's Spicetify theme, chosen in **Settings → Appearance → Theme**. Rounded glass panels float over the blurred cover of the page, every surface takes its colour, and its light and dark palettes follow the desktop. **Settings → Lucid** picks the background, the glass amount (Clear, Soft or Off) and whether cover colours reach the panels. It is the `lucid` feature, on by default.
- **Spicy Lyrics**: the sparkles button opens the page, **F** goes full screen and **Esc** returns. Words fill as they are sung, held syllables split into letters that swell, lift and glow on the extension's own springs, and instrumental breaks get three swelling dots. Line-timed songs get a line-wide sweep with no invented timings. **Settings → Spicy Lyrics** sets the speed, glow, backdrop and Now Playing block. It is the `spicy-lyrics` feature, on by default.
- **Word-level timings**: opt in under **Settings → Lyrics → Word-level timings** with a free [Spicy Lyrics developer key](https://developers.spicylyrics.org/). It sends only the track id and key, credits the provider at the end of the lyrics, and keeps the key in its own file, never in settings or the log.
- **Now Playing column**: the wave button opens the playing song, a live five-line lyrics block, the artist's details and the credits. A new song opens it on its own.
- **Spotify-shaped layouts**: Home's filter chips and featured release, the Search page with browse tiles and recent searches, a centred search pill under Lucid, and collection filters that fit their header.
- **The opening**: the wordmark assembles out of ASCII noise over a progress bar driven by the real Home load, then dissolves into Home. Click, **Esc** or **Space** skips it.

## Build from source

There are no published builds, so build from source:

```sh
git clone https://github.com/WanderingHumanid/spicyfast.git
cd spicyfast
git checkout personal_tastes
cargo run --release
```

The default features are `lucid`, `milkdrop`, `soloist-native-audio` and `spicy-lyrics`; use `--no-default-features` and add back only what you want.

On **Linux**, `./update.sh` builds and installs the binary, launcher and icon for your user. On **Windows**, `.\update.ps1` builds, installs under `%LOCALAPPDATA%\Programs\Spotifast` and creates the Start menu shortcut. It needs Rust, Git and the Visual Studio C++ build tools.

## Signing in

Register a Spotify app with the redirect URI `http://127.0.0.1:8989/login`, paste its Client ID, and approve library access and playback separately. Upstream's [getting started guide](https://spotifast.rocks/getting-started/) walks through it.

## Contributing

The fork's changes live on `personal_tastes`. Report bugs in them [here](https://github.com/WanderingHumanid/spicyfast/issues); upstream bugs go to [crmne/spotifast](https://github.com/crmne/spotifast/issues). To try the interface without an account:

```sh
cargo run --features demo -- --demo
```

## Thanks

Built on [Spotifast](https://github.com/crmne/spotifast) by crmne and contributors, with [librespot](https://github.com/librespot-org/librespot), [egui](https://www.egui.rs), [fastframe](https://fastframe.dev), the [Inter](https://rsms.me/inter/) typeface and [Lucide](https://lucide.dev) icons. Lucid is a native port of Sachu's Spicetify theme, and Spicy Lyrics follows the Spicy Lyrics extension's motion.

Not affiliated with Spotify. Spotify is a trademark of Spotify AB. Licensed under the [MIT License](LICENSE).
