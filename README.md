<p align="center">
  <img src="docs/assets/images/logo.svg" alt="Spotifast logo" width="88" height="88">
</p>

<h1 align="center">Spotifast</h1>

<p align="center"><strong>Spotify, native and fast.</strong><br>A lightweight music app for Linux, macOS, and Windows.</p>

<p align="center">
  <a href="https://github.com/WanderingHumanid/spicyfast"><strong>Fork source</strong></a> ·
  <a href="https://spotifast.rocks/download/"><strong>Upstream download</strong></a> ·
  <a href="https://spotifast.rocks/getting-started/">Getting started</a> ·
  <a href="https://spotifast.rocks/using-spotifast/">User guide</a> ·
  <a href="CONTRIBUTING.md">Contribute</a>
</p>

<p align="center">
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/Built_with-Rust-1ed760" alt="Built with Rust"></a>
  <a href="https://spotifast.rocks/download/"><img src="https://img.shields.io/badge/Linux_%C2%B7_macOS_%C2%B7_Windows-24292f" alt="Linux, macOS, and Windows"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-1ed760" alt="MIT license"></a>
</p>

> **This is [Spicyfast](https://github.com/WanderingHumanid/spicyfast), WanderingHumanid's fork of [Spotifast](https://github.com/crmne/spotifast).**
> It keeps everything upstream does and adds Spotify-shaped layouts, the Lucid
> theme, Spicy Lyrics, the Now Playing column and more. See
> [what is different](#this-fork-spicyfast) or the [screenshots](#screenshots).

Spotifast is a Spotify client written in Rust with
[egui](https://www.egui.rs) and [fastframe](https://fastframe.dev), the
framework behind a family of native desktop apps. It plays music through
[Spotify Soloist](https://spotifast.rocks/soloist/) or the built-in
[librespot](https://github.com/librespot-org/librespot) player, and has no browser engine.

The interface includes complete
[translations for all supported languages](docs/_reference/translating.md#languages-and-coverage).

**Playback needs Spotify Premium.** Free accounts can browse and search, but
cannot play music through Spotifast.

## This fork: Spicyfast

[**Spicyfast**](https://github.com/WanderingHumanid/spicyfast) is
WanderingHumanid's fork of [Spotifast](https://github.com/crmne/spotifast),
kept on the `personal_tastes` branch and synced with upstream `main` at
0.18.0. [Upstream Spotifast](https://github.com/crmne/spotifast) is the
original project; this fork does everything it does, on the newer code, and
adds the changes below. At a glance, it dresses Spotifast in **Spotify's own
layouts**: the Lucid theme, Spicy Lyrics as a page and in full screen, and
Spotify's Home, Search, top bar, library rail, Now Playing column and player
bar.

| | [Upstream Spotifast](https://github.com/crmne/spotifast) | This fork: [Spicyfast](https://github.com/WanderingHumanid/spicyfast) |
|---|---|---|
| **Who maintains it** | crmne and contributors | WanderingHumanid, on the `personal_tastes` branch, synced with upstream `main` at 0.18.0 |
| **Look** | Light, Dark, Follow system and custom colours | The same, plus **Lucid**, a Spotify-shaped glass theme over the playing cover |
| **Home, Search and chrome** | Spotifast's own layout | Spotify's layout under Lucid: filter chips, a featured release, the centred search pill, the home button and the cover rail |
| **Lyrics** | The Lyrics panel | The same, plus **Spicy Lyrics** as a page and in full screen, animated word by word |
| **Right-hand column** | Queue, lyrics and friends | The same, plus Spotify's **Now Playing** column |
| **Opening** | Loading screens and the sign-in spinner | The **ASCII SPOTIFAST opening** over every loading wait |
| **Getting a build** | [spotifast.rocks](https://spotifast.rocks/download/), Homebrew, AUR, DEB, RPM, Flatpak and the Windows installer | **No published builds**: build from source with `./update.sh` on Linux, `.\update.ps1` on Windows, or `cargo run --release` |

### Screenshots

<table>
  <tr>
    <td width="50%">
      <img src="docs/assets/images/personal-tastes/home.png" alt="Lucid Home with filter chips, a featured release, quick access and the Now Playing column" width="440">
      <br><em>Lucid Home: Spotify's chips and shelves, quick access, and the Now Playing column.</em>
    </td>
    <td width="50%">
      <img src="docs/assets/images/personal-tastes/spicy-lyrics.png" alt="Spicy Lyrics as a page, with the Now Playing column beside it" width="440">
      <br><em>Spicy Lyrics as a page, with the Now Playing column beside it.</em>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/assets/images/personal-tastes/spicy-fullscreen.png" alt="Full-screen Spicy Lyrics with the cover on the left and the words on the right" width="440">
      <br><em>Full-screen Spicy Lyrics: the cover and its controls on the left, the words on the right.</em>
    </td>
    <td width="50%">
      <img src="docs/assets/images/personal-tastes/now-playing.png" alt="The Now Playing column over a playlist page" width="440">
      <br><em>The Now Playing column over a playlist, with its live lyrics block.</em>
    </td>
  </tr>
</table>

### What is different, in detail

The changes below are personal to this fork, listed so it is obvious what is
personal here and what is upstream. The
[guides on this branch](docs/_guide/using-spotifast.md) cover the Lucid,
Spicy Lyrics and Now playing details.

The installers linked below (spotifast.rocks, Homebrew, AUR and the other
packages) are upstream builds and do **not** include these changes. There are
no published builds of this variant: build it from source, with the commands
after the table.

| Personal change | What it does |
|---|---|
| **Lucid theme** | A native port of the Spicetify theme by Sachu, chosen in **Settings → Appearance → Theme** beside Light, Dark and Follow system. Lucid has its own light and dark tonal palettes that follow the desktop, floats rounded glass panels over the blurred cover of the page you are viewing (the playing song's cover on pages without art, with a page cover also glowing behind its header), and seeds its surfaces from that cover's colour. **Settings → Lucid** picks the background (the blurred cover, or a clean dark interface with no artwork), how much cover shows through the glass (Clear, Soft or Off), and whether cover colours reach the panels. During playback the blurred artwork pans gently. Home fits smaller cards alongside a featured release when available. The sign-in screen wears the same backdrop and glass card. Lucid is the `lucid` Cargo feature, on by default: a build without it opens a saved Lucid choice in the ordinary Light or Dark instead. |
| **Spicy Lyrics** | The sparkles button in the player bar opens Spicy Lyrics in the main pane. Press **F** for full screen and **Esc** to return. Hover over the cover for playback controls and use the first toolbar button to switch between square and wide artwork. Home closes the lyrics page. When the lyrics carry word or syllable timings, words fill as they are sung and held syllables split into letters that swell, lift and glow on springs following the extension's own curves and spring settings; instrumental breaks of three seconds or more get the extension's three swelling dots, and lines fade between states. Songs timed only by line get a line-wide sweep instead, with no invented timings, and clicking a line seeks. **Settings → Spicy Lyrics** sets the animation speed (or still), the letter glow, the full-screen cover backdrop and the Now Playing lyrics block. Spicy Lyrics is the `spicy-lyrics` Cargo feature, on by default: without it the ordinary Lyrics panel is unchanged. |
| **Word-level timings provider (opt-in)** | **Settings → Lyrics → Word-level timings** can use a free Spicy Lyrics developer key to fetch character timings for songs Spotify times only by line. Spotifast asks api.spicylyrics.org before its other lyrics sources, sends only the track id and your key, and uses an answer only when it carries word timings. The provider (and the uploader and maker of community syncs) is credited at the end of the lyrics, as the API requires, and answers cache separately, so turning it off falls straight back to the ordinary cache. The key lives in its own file in the app's state folder (`spicy-lyrics-key`; `~/.local/state/spotifast/` on Linux, inherited folder permissions on Windows), never in `settings.json` or the log; **Remove key** in Settings clears it. |
| **Now playing column** | The wave button in the player bar opens a right-hand column with the playing song and its cover, a compact live Spicy Lyrics block (five lines around the sung one, click to seek, expand to the full view), the artist's photo, followers, genres, popular songs and related artists, and the credits Spotifast knows. A new song opens it on its own, and it leaves a queue, lyrics or friends column you already have open alone. Spotify gives apps no biography or tour dates, so the column leaves those out rather than guessing. |
| **Search page in Spotify's layout** | A large Search heading and field over a **Browse all** grid of coloured genre and mood tiles, where choosing a tile searches for it, with recent searches above the grid and a cross to forget each one. The page's field and the top bar's search box share one query and search as you type, and **Enter** runs it at once. Results keep Spotify's shape: a top result beside the first songs, then Artists, Albums, Playlists and Podcasts shelves with filter chips. Under Lucid, the top bar's rounded search field sits centred in its bar, clear of the window and device controls. |
| **Home borders and collection filters** | Home cards carry a hairline outline, so covers read as their own element. A playlist or album header's filter field sits beside its action buttons when the window has room for it, and on its own row below when it does not, never wider than the page. |
| **ASCII opening** | At launch, and just after signing in, the SPOTIFAST wordmark assembles out of noise characters over faint falling characters, above a `[#####-----]` progress bar driven by the real Home load, then dissolves and fades into Home as it arrives. It is the only loading screen: it plays at launch, runs again whenever signing in starts (or Soloist verifies) after it finished, and holds for as long as that wait lasts instead of leaving the sign-in spinner bare. Once the page itself is underneath, a click, **Esc** or **Space** skips it, and a slow network ends it after a few seconds rather than trapping you behind it. Under reduced motion the settled wordmark stays still over a wait, and cuts straight to what follows. |
| **Fedora build fix** | `.cargo/config.toml` points CMake at `packaging/cmake/install-libdir.cmake`, pinning libprojectM's install directory to `lib` on RPM-based systems that install to `lib64`, so MilkDrop builds on Fedora from a checkout (including `./update.sh`). It goes away once projectm-sys finds the library's own install directory. |

To build this variant from source:

```sh
git clone https://github.com/WanderingHumanid/spicyfast.git
cd spicyfast
git checkout personal_tastes
cargo run --release
```

The default features are `lucid`, `milkdrop`, `soloist-native-audio` and
`spicy-lyrics`. Drop pieces with `--no-default-features`, adding back only
what you want, for example `--features soloist-native-audio,lucid,spicy-lyrics`
to keep the theme and the animated lyrics without MilkDrop. On Linux,
`./update.sh` builds this checkout and installs the binary, launcher and icon
for your user, then refreshes the desktop's launcher caches so the app
shows up in Activities/Kickoff search. On Windows, run `.\update.ps1`
from PowerShell instead: it builds, installs under
`%LOCALAPPDATA%\Programs\Spotifast` and (re)creates the Start menu
shortcut, which is what Windows Search indexes, so typing "Spotifast" in
Start finds it. The Windows build leaves MilkDrop out unless its tools
(CMake, a C++ compiler, libclang, vcpkg's static GLEW) are already
installed; pass `-WithMilkDrop` to require it, `-InstallMissing` to let
winget install the missing tools, and `-RegisterOnly` to rebuild just
the Start menu registration for an existing binary. Running `./update.sh`
from Git Bash on Windows forwards to `update.ps1`. The script needs Rust,
Git and the Visual Studio C++ build tools on that machine; if PowerShell
refuses to run scripts, invoke it as
`powershell -ExecutionPolicy Bypass -File .\update.ps1`.

What did not change:

- Playback is still upstream's: the built-in librespot player or Soloist,
  sign-in with your own Spotify Client ID, and Premium needed to play.
- No browser engine, telemetry or hosted backend has been added. The one new
  network destination is the opt-in word timings provider above, which stays
  off until you turn it on and save a key.
- Existing settings keep working. The fork's are additive fields with
  defaults (the theme choice gaining Lucid, `word_sync`, and the Lucid and
  Spicy Lyrics options), in the same files.
- Bugs in the changes above belong on [this fork](https://github.com/WanderingHumanid/spicyfast/issues);
  bugs in upstream Spotifast belong [upstream](https://github.com/crmne/spotifast/issues).

![Spotifast Home with the playlist library, recommendations, queue, and player visible](docs/screenshot.png)

*Upstream Spotifast, without this fork's changes.*

<details>
<summary><strong>Watch Spotifast in action</strong></summary>

https://github.com/user-attachments/assets/a5f669ce-b3b7-4f8e-9933-976a78876c7e

</details>

[Features](#your-music-on-your-desktop) · [Install](#install) · [First playback](#start-listening) · [Mini player](#the-winamp-mini-player) · [MilkDrop](#music-in-motion) · [Help](#guides-and-help)

Since 0.15, setup leads with Spotify's
[Soloist player](https://spotifast.rocks/soloist/), with guided key setup,
one-time pairing and automatic renewal of expiring builds. New listeners and
people updating see this choice once after sign-in on supported platforms.
**Use the built-in player** keeps librespot, with Spotifast's EQ, visualizers,
local files and full queue editing. The choice is remembered.
On Linux with PipeWire, Soloist also supports Spotifast’s EQ and visualizers
through a private audio route. [Native audio support](https://spotifast.rocks/soloist/#native-audio)
adds EQ and visualizers on macOS 14.2 or newer, and visualizers on Windows 11,
including MilkDrop. Windows Soloist playback does not support audible EQ.
The Mac route keeps Soloist at full volume after redirecting its output,
then applies Spotifast’s volume after the visualizers, including mute. Phone
volume changes adjust that output level; Spotify’s indicator returns to 100%.
Windows visuals keep their level as Soloist’s volume falls and stop only when it is muted.
When enabled, Soloist appears as **This computer**; settings show the controls
that apply to it. Turning it off restores the built-in player's preferences.
While Soloist starts and its account is verified, the Spotify loading screen shows
**Verifying Soloist…** and waits to accept playback commands. Setup takes three
steps, and ends with choosing the named device in Spotify, with the built-in
player available as a quiet alternative below the card. If Soloist stops later,
a banner over the app says so while Spotifast restarts it, and offers **Try
again** if that does not work. **Settings → Spotify Soloist → Spotify access**
connects the separate Spotify session for Made for you, listening activity and
Spotify lyrics without changing players.

## Your music, on your desktop

| Feature | What you can do |
|---|---|
| **Library and search** | Browse playlists, Liked Songs, albums, artists, and podcasts. Discover upcoming albums on artist pages and open their countdown to pre-save. Search the catalogue from Spotify's own search layout, with a browse grid and a page field, and edit playlists you own. Copy a song's link, title, or artists from its menu. |
| **Local files** | Play the local files your playlists list from a folder you choose in Settings, at any sample rate. Names show spaces and accents correctly, including in cached playlists. |
| **Lyrics** | Spotify lyrics when the playback session is signed in, with LRCLIB as fallback. Temporary LRCLIB overloads retry and try search; older cached lyrics remain available during outages. Spicy Lyrics opens as its own page beside the Now Playing column and animates character by character when the source carries word timings, with the extension's own swell, lift and glow, three dots through instrumental breaks, and an honest line sweep otherwise. The optional **Settings > Lyrics > Word-level timings** provider adds character timings to songs Spotify times only by line, using a free Spicy Lyrics developer key. |
| **Spotify Connect** | Play on this computer or control playback on your other devices, including Google Cast speakers and groups. Cast devices appear as they are discovered; frequently and recently chosen outputs rise to the top. Remote volume keeps your chosen level while Spotify updates. |
| **Queue** | Add songs to the queue, or choose **Play next** to put a song or selection first when playing on this computer. |
| **Themes** | Choose light, dark, system appearance, the Lucid theme, or custom colours, with one theme for light mode and one for dark mode that switch with the system. Lucid floats its rounded panels over a blurred playing cover. On Omarchy, follow your desktop theme, in the panel, selection and muted shades each theme defines ([details](https://spotifast.rocks/settings-and-files/#follow-an-omarchy-theme)). |
| **Now playing** | The wave button in the player bar opens a column with the playing song, a short live piece of Spicy Lyrics, the artist's popular songs and related artists, and the known credits. A new song opens it on its own. (This branch; see [above](#this-fork-spicyfast).) |
| **Opening** | Launching assembles an ASCII SPOTIFAST wordmark out of noise over falling characters, then dissolves into Home. It covers every loading wait, signing in and Soloist verifying included, plays again when a new one starts, and stays still under reduced motion. (This branch; see [above](#this-fork-spicyfast).) |
| **Desktop controls** | Use keyboard shortcuts and media keys. Keep music playing from the tray when supported by your desktop and settings, and start Spotifast with your computer, with its window or in the tray. |
| **Winamp mini player** | Use classic skins with an equalizer, playlist, and animated sound displays. |
| **MilkDrop** | Watch music-reactive visuals in a separate window or full screen. See platform availability below. |

## Install

These installers are upstream Spotifast builds. For this branch's Lucid theme,
Spicy Lyrics, Now playing column and ASCII opening, build from source as
[shown above](#this-fork-spicyfast).

| Platform | Installation |
|---|---|
| **macOS** | `brew install --cask crmne/tap/spotifast`, or [download the Mac app](https://spotifast.rocks/download/#macos). |
| **Arch Linux** | `yay -S spotifast-bin` |
| **Windows** | The installer or a portable ZIP, for x64 and ARM, from the [Download page](https://spotifast.rocks/download/#windows). |
| **Debian, Ubuntu** | The [DEB package](https://spotifast.rocks/download/#debian-and-ubuntu), then `sudo apt install ./spotifast_*.deb` |
| **Fedora** | The [RPM package](https://spotifast.rocks/download/#fedora), then `sudo dnf install ./spotifast-*.rpm` |
| **Other Linux** | Find Flatpak, AppImage, Nix, and other options on the [Download page](https://spotifast.rocks/download/#linux). |
| **From source** | Follow [Build from source](https://spotifast.rocks/getting-started/#build-from-source) for dependencies and commands. For this branch, clone the fork and check out `personal_tastes` instead (see [above](#this-fork-spicyfast)); on Linux `./update.sh` installs the build for your user. |

## Start listening

1. Register Spotifast with Spotify, as the sign-in screen shows: in the
   [Spotify developer dashboard](https://developer.spotify.com/dashboard),
   click **Create app**, Spotify's name for this registration, with the
   redirect URI `http://127.0.0.1:8989/login` and **Web API** ticked. It takes
   about two minutes and gives you a Client ID. Spotify requires Premium on the
   account that registers, so a Free account can't do this step itself.
   [Getting started](https://spotifast.rocks/getting-started/#make-a-spotify-app)
   has the steps.
2. Paste the Client ID into Spotifast and choose **Sign in with Spotify**.
   Approve access in your browser, then return to the app to see your library.
3. To listen on this computer, open the device menu in the bottom player bar
   and choose **Set up playback here**, also available in Settings.
4. Complete the separate playback approval in your browser. Your computer
   appears as a Spotify Connect device named **Spotifast**.

Library access and local playback have separate approvals. Spotifast remembers
both using your computer's protected storage. See
[Getting started](https://spotifast.rocks/getting-started/) for the full walkthrough
and [How it connects](https://spotifast.rocks/how-it-connects/) for the details.

## The Winamp mini player

A classic look for your music, with Winamp 2 `.wsz` and Windows Media Player `.wmz` skins, an equalizer,
a playlist, and animated sound displays. Switch with **Ctrl+M**
(**Cmd+Shift+M** on macOS), the shrink button, or Settings.
The spectrum analyser and oscilloscope also work in the collapsed title bar.

<p align="center">
  <img src="docs/assets/images/winamp.png" alt="Spotifast's Winamp mini player with the built-in skin, equalizer, and playlist" width="320">
</p>

[Explore the mini player](https://spotifast.rocks/winamp/), including skins,
window sizes, controls, and the return to the main player.

## Music in motion

MilkDrop reacts to music playing on this computer, with more than 10,000
presets downloaded on first use. Open it from the visualiser button,
Settings, or the mini player's **V** menu.

![MilkDrop visualiser displaying coloured concentric patterns in Spotifast](docs/assets/images/milkdrop-poster.jpg)

Included on **Linux**, **macOS**, and **Windows Intel/AMD** builds.
It is not included in the Windows on ARM download.
[Read the MilkDrop guide](https://spotifast.rocks/milkdrop/) for presets,
controls, and fullscreen mode.

## Guides and help

The complete guide lives at **[spotifast.rocks](https://spotifast.rocks/)**.

| You want to… | Read |
|---|---|
| Sign in, set up playback, or configure themes, fonts, and proxies | [Getting started](https://spotifast.rocks/getting-started/) |
| Learn shortcuts, command-line controls, and updates | [Everyday use](https://spotifast.rocks/using-spotifast/) |
| Check storage sizes, clear cached audio and find stored files | [Settings and files](https://spotifast.rocks/settings-and-files/) |
| Understand scrolling performance and reduce loading delays | [Make it even faster](https://spotifast.rocks/make-it-even-faster/) |
| Fix "Spotify refused the audio key" or "Spotify is being slow" | [When something goes wrong](https://spotifast.rocks/troubleshooting/) |
| Understand what is stored and sent | [Privacy](https://spotifast.rocks/privacy/) · [How it connects](https://spotifast.rocks/how-it-connects/) |
| Check Spotify and librespot limitations | [What Spotify allows](https://spotifast.rocks/what-spotify-allows/) |
| Is it safe for my account? | [Account safety](https://spotifast.rocks/what-is-spotifast/#account-safety) |
| Report a bug or propose a feature | Read [Contributing](CONTRIBUTING.md), then use the [issue forms](https://github.com/crmne/spotifast/issues/new/choose). |

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md) before opening an issue or pull
request. To look at the interface without a Spotify account, run:

```sh
cargo run --features demo -- --demo
```

Translations live in `assets/i18n/`; see
[Translating Spotifast](docs/_reference/translating.md). Release packaging
is described in [PACKAGING.md](PACKAGING.md).

## More native apps

**Want WhatsApp just as fast and native?** [ZapFast](https://zapfast.rocks)
is Spotifast's sibling. Both are built on
[fastframe](https://fastframe.dev).

## Spotify Connect updates

With local playback enabled, Spotify pushes changes from other devices over
Spotifast's existing Connect session. Playback changes trigger a refresh.
Volume-only changes appear directly for the active playback device without
an extra request; an unconfirmed volume change made in Spotifast takes
precedence. Push-triggered refreshes are at least a second apart and wait for
a pending playback read to finish. Changes received during that read are
folded into one follow-up.
Connect pushes are ignored when this computer is the active device both
before and after. A seek on another device triggers a refresh; the position
updates Spotify sends as a song plays on cause no requests. Regular polling
remains the fallback.

## Sonos playback

Sonos speakers use the Spotify Connect session for playback control. Enable
local playback first, then select the speaker in the device picker.

## Acknowledgements

Spotifast uses [librespot](https://github.com/librespot-org/librespot),
[egui](https://www.egui.rs), [fastframe](https://fastframe.dev), the [Inter](https://rsms.me/inter/)
typeface (OFL), and [Lucide](https://lucide.dev) icons (ISC). This branch's Lucid
theme is a native port of Sachu's Spicetify theme, and its Spicy Lyrics view
follows the Spicy Lyrics extension's motion.

Spotifast is an independent project and is not affiliated with Spotify.
Spotify is a trademark of Spotify AB.

Licensed under the [MIT License](LICENSE).

## Star history

<a href="https://www.star-history.com/?repos=crmne%2Fspotifast&amp;type=date">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/chart?repos=crmne/spotifast&amp;type=date&amp;theme=dark">
    <img alt="Spotifast GitHub stars over time" src="https://api.star-history.com/chart?repos=crmne/spotifast&amp;type=date">
  </picture>
</a>
