<div align="center">

<img src="../crates/earrust-app/assets/logo/app-icon.svg" width="112" height="112" alt="EarRust">

# EarRust

**Per-app volume mixer for Windows**

<!-- languages:start · written by docs/images/languages/generate.py -->
<p align="center">
  <a href="../README.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/tr-inactive-dark.svg"><img src="../docs/images/languages/tr-inactive-light.svg" alt="Türkçe" height="32"></picture></a>
  <a href="#earrust"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/en-active-dark.svg"><img src="../docs/images/languages/en-active-light.svg" alt="English" height="32"></picture></a>
  <a href="README.de.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/de-inactive-dark.svg"><img src="../docs/images/languages/de-inactive-light.svg" alt="Deutsch" height="32"></picture></a>
  <a href="README.es.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/es-inactive-dark.svg"><img src="../docs/images/languages/es-inactive-light.svg" alt="Español" height="32"></picture></a>
  <a href="README.fr.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/fr-inactive-dark.svg"><img src="../docs/images/languages/fr-inactive-light.svg" alt="Français" height="32"></picture></a>
  <a href="README.it.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/it-inactive-dark.svg"><img src="../docs/images/languages/it-inactive-light.svg" alt="Italiano" height="32"></picture></a>
  <a href="README.pl.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/pl-inactive-dark.svg"><img src="../docs/images/languages/pl-inactive-light.svg" alt="Polski" height="32"></picture></a>
  <br>
  <a href="README.pt-BR.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/pt-BR-inactive-dark.svg"><img src="../docs/images/languages/pt-BR-inactive-light.svg" alt="Português (Brasil)" height="32"></picture></a>
  <a href="README.ru.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ru-inactive-dark.svg"><img src="../docs/images/languages/ru-inactive-light.svg" alt="Русский" height="32"></picture></a>
  <a href="README.uk.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/uk-inactive-dark.svg"><img src="../docs/images/languages/uk-inactive-light.svg" alt="Українська" height="32"></picture></a>
  <a href="README.ja.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ja-inactive-dark.svg"><img src="../docs/images/languages/ja-inactive-light.svg" alt="日本語" height="32"></picture></a>
  <a href="README.ko.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ko-inactive-dark.svg"><img src="../docs/images/languages/ko-inactive-light.svg" alt="한국어" height="32"></picture></a>
  <a href="README.zh-CN.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-CN-inactive-dark.svg"><img src="../docs/images/languages/zh-CN-inactive-light.svg" alt="简体中文" height="32"></picture></a>
  <a href="README.zh-TW.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-TW-inactive-dark.svg"><img src="../docs/images/languages/zh-TW-inactive-light.svg" alt="繁體中文" height="32"></picture></a>
</p>
<!-- languages:end -->

[![Latest release](https://img.shields.io/github/v/release/JustGripex/EarRust?label=latest%20release&color=2f80ed)](https://github.com/JustGripex/EarRust/releases/latest)
[![CI](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml)
[![Platform: Windows 11](https://img.shields.io/badge/platform-Windows%2011-0078D4)](#-download)
[![License: AGPL-3.0-or-later](https://img.shields.io/badge/license-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Features](#-features) · [Download](#-download) · [Settings](#-settings) · [Updates](#-updates) · [Performance](#-performance) · [Building from source](#-building-from-source)

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../docs/images/flyout-en-dark.png">
    <img src="../docs/images/flyout-en-light.png" width="372" alt="The EarRust panel. At the top the output device at 64% with a live spectrum, below it the microphone that Discord is using. The list of apps shows System Sounds, Discord, Microsoft Edge, Spotify and a muted Visual Studio Code, and at the bottom Steam, which is sent to the headphones.">
  </picture>
</p>

A reimplementation inspired by [EarTrumpet](https://github.com/File-New-Project/EarTrumpet), written
from scratch in Rust. A single `earrust.exe` (about 9 MB), with a small setup or as a portable file.

## ✨ Features

<table>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/devices-en-dark.svg"><img src="../docs/images/features/devices-en-light.svg" width="372" alt="Drawing of EarRust&#x27;s output card: the list of devices opens and Headphones becomes the default output."></picture><br><b>Pick output and input with one click</b><br>A click on the device at the top of a card opens the list of devices; the one you pick becomes the Windows default.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/routing-en-dark.svg"><img src="../docs/images/features/routing-en-light.svg" width="372" alt="Drawing of EarRust&#x27;s list of apps: Discord is sent to the headphones while the other apps stay on the speakers."></picture><br><b>Send an app to another device</b><br>The button in the row, or a right click, opens the list of output devices below the row; one click sends the app's sound to that device, and "Follow the default" brings it back.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/spectrum-en-dark.svg"><img src="../docs/images/features/spectrum-en-light.svg" width="372" alt="Drawing of EarRust with a live spectrum next to the volume and a level meter on every app that is playing."></picture><br><b>Live spectrum</b><br>The output card shows the frequencies of the sound that is playing.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/theme-en-dark.svg"><img src="../docs/images/features/theme-en-light.svg" width="372" alt="Drawing of EarRust changing between light, dark, another accent color and high contrast."></picture><br><b>Follows the Windows theme</b><br>Light/dark mode, accent color, contrast themes and text size are followed live.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/settings-en-dark.svg"><img src="../docs/images/features/settings-en-light.svg" width="372" alt="Drawing of EarRust&#x27;s settings page: the list of languages opens and a language is chosen."></picture><br><b>Settings inside the panel</b><br>Animations, starting with Windows, the language and automatic update checks are on one page.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/update-en-dark.svg"><img src="../docs/images/features/update-en-light.svg" width="372" alt="Drawing of EarRust&#x27;s update card: a new version is found, downloaded and ready for a restart."></picture><br><b>Updates itself</b><br>Downloads a new version from GitHub Releases, verifies it and replaces itself.</td>
</tr>
</table>

<table>
<tr>
<td width="50%" valign="top"><b>Waits in the tray</b><br>A click on the icon opens the panel; the mouse wheel over the icon changes the master volume.</td>
<td width="50%" valign="top"><b>Volume per app</b><br>A slider, a mute button and a live level meter for every app.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>Who is recording</b><br>The input card shows the apps that are using the microphone (for information only).</td>
<td width="50%" valign="top"><b>Animations</b><br>On by default; they can be turned off in the settings.</td>
</tr>
<tr>
<!-- languages: the list in crates/earrust-app/src/strings.rs -->
<td width="50%" valign="top"><b>14 interface languages</b><br>English, Deutsch, Español, Français, Italiano, Polski, Português (Brasil), Türkçe, Русский, Українська, 日本語, 한국어, 简体中文 and 繁體中文. Uses the language of Windows by default.</td>
<td width="50%" valign="top"><b>A single file</b><br>The setup installs a single <code>earrust.exe</code>; if you would rather not install anything, download that file and run it.</td>
</tr>
</table>

<sub>The pictures in the table are drawings that a script makes from the app's own texts and colors. The screenshot at the top is real, taken in <code>--demo</code> mode, which shows made-up devices and apps.</sub>

## 📦 Download

Download `EarRustSetup.exe` from the [page of the latest release](https://github.com/JustGripex/EarRust/releases/latest)
and double-click it. The setup installs EarRust for your user account only, in
`%LOCALAPPDATA%\Programs\EarRust`, adds it to the Start menu and, if you like, starts it with Windows.
It needs no administrator rights. EarRust then appears in Windows under **Settings > Apps > Installed
apps** and can be uninstalled there. Written for Windows 11; not tried on Windows 10.

Neither the setup nor the portable file below is signed, so Windows SmartScreen may show a warning the
first time you run it. If you downloaded the file from the page above, click **More info** and then
**Run anyway**.

Every release comes with the files `EarRustSetup.exe.sha256` and `earrust.exe.sha256`. To compare the
hash of your download with the one that belongs to it:

```powershell
(Get-FileHash EarRustSetup.exe -Algorithm SHA256).Hash
```

### Without installing

If you would rather not install anything, download the portable `earrust.exe` from the same page and run
it. Put the file in a folder where it can stay, because updates replace it in place and "Start with
Windows" remembers that path. To remove it, turn off "Start with Windows" if it is on, quit EarRust and
delete the file.

### Uninstalling

Open **Settings > Apps > Installed apps** in Windows and uninstall EarRust there. Your settings are kept
unless you turn on "Also delete my settings". A running program cannot delete itself, so a single file
named `EarRust-uninstall-<number>.exe` stays in the folder for temporary files until Windows cleans it up
or the next setup removes it.

## 🧪 Trying it without touching real devices

```powershell
.\earrust.exe --demo --show
```

| Option | What it does |
| --- | --- |
| `--demo` | Runs with made-up devices and apps |
| `--read-only` | Shows the real devices, changes nothing |
| `--show` | Opens the panel at once |
| `--settings` | Opens the settings page |
| `--theme light\|dark`, `--accent #rrggbb`, `--high-contrast`, `--text-scale 2` | Fix the appearance |
| `--reduce-motion` | Turns animations off |
| `--lang tr`, `--lang de`, `--lang zh-CN` … | Fixes the language |
| `--install` | Opens the setup window |
| `--uninstall` | Opens the uninstall window |
| `--quiet` | Together with `--install` or `--uninstall`: does it without a window; the settings are always kept |

The last three options belong to the setup and change the installed EarRust. A copy started with
`--demo` or `--read-only` is separate from the EarRust you normally run; the two can run side by side.

## 🔧 Settings

The settings are stored as `key = value` lines in `%APPDATA%\EarRust\settings.ini`: `animations`, `spectrum`,
`volume_sound`, `boost`, `shortcut`, `language` and `check_updates`. The file is written only when a setting is
changed; lines that are not recognized are kept as they are. "Start with Windows" and the global keyboard
shortcut are on the settings page. The shortcut is not set by default; it opens and closes the flyout on the
monitor of the active window, also over borderless fullscreen games.

`boost` is off unless you turn it on ("Volume boost" on the settings page). With it on, output devices
and the apps on them can be turned up to 200%; microphones stay at 100%. Windows itself has no level
above 100%, so EarRust captures the sound of such an app, amplifies it and plays it itself, with a
limiter that keeps loud passages from distorting. That sound arrives a moment later and in stereo.

## 🔄 Updates

EarRust checks [the releases of this repository](https://github.com/JustGripex/EarRust/releases). If
there is a newer version, it downloads it, verifies the SHA-256 hash and the version information in the
file itself, and then puts it in its own place. If the new version does not start properly, the old
file comes back. The automatic check can be turned off in the settings.

The steps for publishing a release, and the rules that must never change again, are in
[docs/RELEASING.md](../docs/RELEASING.md).

## ⚡ Performance

Measured on a Ryzen 5 5600X (12 threads) with a 143 Hz display. The first processor column is the
percentage of a single core; the second is the share of the whole processor, which is what Task Manager
shows.

| State | One core | Whole processor (Task Manager) | Memory (working set) | Own memory (private working set) |
| --- | --- | --- | --- | --- |
| In the tray, panel never opened | 0% | 0% | about 20 MB | about 3 MB |
| In the tray, after the panel was opened and closed | 0% | 0% | about 32 MB | about 5 MB |
| Panel open, silent | about 0.7% | about 0.06% | about 80 MB | about 30 MB |
| Panel open, levels moving (`--demo`) | about 5.6% | about 0.47% | about 56 MB | about 17 MB |

When levels change, only the parts that change are redrawn, not the whole window; while nothing moves in
the open panel, nothing is drawn at all.

Most of the working set is Windows and graphics driver files that are shared with other programs; the
memory that belongs to EarRust alone is in the last column. The `--demo` row was measured with made-up
devices, and EarRust generates the music itself in that mode; it does not include the cost of reading
the levels of real devices. While something moves in the open panel, the Windows window manager
(`dwm.exe`) also does extra work, about 9% of one core; that ends too when the panel closes.

## 🔨 Building from source

To build and run it:

```powershell
cargo run --release -p earrust-app
```

[The options above](#-trying-it-without-touching-real-devices) go after `--`:
`cargo run --release -p earrust-app -- --demo --show`.

While developing:

```powershell
cargo build
cargo test
cargo clippy --workspace --all-targets -- -D warnings
```

GitHub Actions runs the same clippy and test steps on every push.

## 💻 Command line

```powershell
cargo run -p earrust-cli -- list
cargo run -p earrust-cli -- app-volume discord 40
cargo run -p earrust-cli -- watch 30
```

Run the tool without arguments to see all commands.

## 🧩 Architecture

All COM objects live on a single thread owned by `AudioEngine`. The interface layer talks to the
engine only through plain data (`Snapshot`, `AudioEvent`), so the UI library can be replaced without
touching the core. The spectrum is computed on a thread of its own from the loopback stream of the
output device; a microphone stream is never opened.

## 📊 Status

| Layer | Crate | Status |
| --- | --- | --- |
| Audio engine (WASAPI) | `crates/earrust-core` | Works |
| Spectrum (loopback + FFT) | `crates/earrust-spectrum` | Works |
| Volume boost (capture, amplify, play again) | `crates/earrust-boost` | Written, not yet tested with real sound |
| Windows theme detection | `crates/earrust-theme` | Works |
| App icons and names | `crates/earrust-icons` | Works |
| Updates (GitHub Releases) | `crates/earrust-update` | Works, not yet tested with a real update |
| Tray app (GPUI) | `crates/earrust-app` | Works, being tested in real use |
| Command line tool | `crates/earrust-cli` | Works |

## 🙏 Thanks

The layout of the undocumented Windows audio policy interfaces and the logarithmic volume curve are
adapted from the MIT-licensed [EarTrumpet](https://github.com/File-New-Project/EarTrumpet) project.

## 📄 License

Copyright (C) 2026 JustGripex

EarRust is free software: you can redistribute it and/or modify it under the terms of the GNU Affero
General Public License as published by the Free Software Foundation, either version 3 of the License,
or (at your option) any later version. The program is distributed WITHOUT ANY WARRANTY. See
[LICENSE](../LICENSE) for details.

<div align="center">
<br>
<sub>EarRust · Per-app volume mixer for Windows · © 2026 JustGripex</sub>
</div>
