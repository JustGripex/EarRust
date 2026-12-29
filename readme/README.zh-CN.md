<div align="center">

<img src="../crates/earrust-app/assets/logo/app-icon.svg" width="112" height="112" alt="EarRust">

# EarRust

**适用于 Windows 的音量合成器，可单独调节每个应用**

<!-- languages:start · written by docs/images/languages/generate.py -->
<p align="center">
  <a href="../README.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/tr-inactive-dark.svg"><img src="../docs/images/languages/tr-inactive-light.svg" alt="Türkçe" height="32"></picture></a>
  <a href="README.en.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/en-inactive-dark.svg"><img src="../docs/images/languages/en-inactive-light.svg" alt="English" height="32"></picture></a>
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
  <a href="#earrust"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-CN-active-dark.svg"><img src="../docs/images/languages/zh-CN-active-light.svg" alt="简体中文" height="32"></picture></a>
  <a href="README.zh-TW.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-TW-inactive-dark.svg"><img src="../docs/images/languages/zh-TW-inactive-light.svg" alt="繁體中文" height="32"></picture></a>
</p>
<!-- languages:end -->

[![最新版本](https://img.shields.io/github/v/release/JustGripex/EarRust?label=%E6%9C%80%E6%96%B0%E7%89%88%E6%9C%AC&color=2f80ed)](https://github.com/JustGripex/EarRust/releases/latest)
[![CI](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml)
[![平台：Windows 11](https://img.shields.io/badge/%E5%B9%B3%E5%8F%B0-Windows%2011-0078D4)](#-下载)
[![许可证：AGPL-3.0-or-later](https://img.shields.io/badge/%E8%AE%B8%E5%8F%AF%E8%AF%81-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[功能](#-功能) · [下载](#-下载) · [设置](#-设置) · [更新](#-更新) · [性能](#-性能) · [从源代码构建](#-从源代码构建)

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../docs/images/flyout-en-dark.png">
    <img src="../docs/images/flyout-en-light.png" width="372" alt="EarRust 面板。顶部是音量为 64% 的输出设备和实时频谱，下方是 Discord 正在使用的麦克风。应用列表中有系统声音、Discord、Microsoft Edge、Spotify 和已静音的 Visual Studio Code，最下面是输出到耳机的 Steam。">
  </picture>
</p>

本项目受 [EarTrumpet](https://github.com/File-New-Project/EarTrumpet) 启发，是用 Rust
从零编写的重新实现。只有一个 `earrust.exe`（约 9 MB），可以用小巧的安装程序安装，也可以作为便携文件直接使用。

## ✨ 功能

<table>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/devices-zh-CN-dark.svg"><img src="../docs/images/features/devices-zh-CN-light.svg" width="372" alt="EarRust 输出卡片的示意图：设备列表展开，Headphones 成为默认输出设备。"></picture><br><b>一键选择输出和输入</b><br>点击卡片顶部的设备会打开设备列表；选中的设备将成为 Windows 的默认设备。</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/routing-zh-CN-dark.svg"><img src="../docs/images/features/routing-zh-CN-light.svg" width="372" alt="EarRust 应用列表的示意图：Discord 被输出到耳机，其他应用仍使用扬声器。"></picture><br><b>将应用输出到其他设备</b><br>点击行内的按钮或右键单击，会在该行下方打开输出设备列表；点击一下即可将应用的声音送到所选设备，选择“跟随默认设备”即可恢复。</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/spectrum-zh-CN-dark.svg"><img src="../docs/images/features/spectrum-zh-CN-light.svg" width="372" alt="EarRust 的示意图：音量旁显示实时频谱，每个正在播放的应用都有电平表。"></picture><br><b>实时频谱</b><br>输出卡片会显示当前播放声音的频率分布。</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/theme-zh-CN-dark.svg"><img src="../docs/images/features/theme-zh-CN-light.svg" width="372" alt="EarRust 的示意图：在浅色、深色、另一种主题色和高对比度之间切换。"></picture><br><b>跟随 Windows 主题</b><br>实时跟随浅色/深色模式、主题色、对比度主题和文本大小。</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/settings-zh-CN-dark.svg"><img src="../docs/images/features/settings-zh-CN-light.svg" width="372" alt="EarRust 设置页面的示意图：语言列表展开，并选中一种语言。"></picture><br><b>设置就在面板中</b><br>动画效果、随 Windows 启动、语言和自动检查更新都在同一个页面上。</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/update-zh-CN-dark.svg"><img src="../docs/images/features/update-zh-CN-light.svg" width="372" alt="EarRust 更新卡片的示意图：发现新版本，下载完成，等待重启。"></picture><br><b>自行更新</b><br>从 GitHub Releases 下载新版本，验证后替换自身。</td>
</tr>
</table>

<table>
<tr>
<td width="50%" valign="top"><b>驻留在通知区域</b><br>点击图标可打开面板；在图标上滚动鼠标滚轮可调节主音量。</td>
<td width="50%" valign="top"><b>按应用调节音量</b><br>每个应用都有音量滑块、静音按钮和实时电平表。</td>
</tr>
<tr>
<td width="50%" valign="top"><b>谁在录音</b><br>输入卡片会显示正在使用麦克风的应用（仅供参考）。</td>
<td width="50%" valign="top"><b>动画效果</b><br>默认开启，可在设置中关闭。</td>
</tr>
<tr>
<!-- languages: the list in crates/earrust-app/src/strings.rs -->
<td width="50%" valign="top"><b>14 种界面语言</b><br>English、Deutsch、Español、Français、Italiano、Polski、Português (Brasil)、Türkçe、Русский、Українська、日本語、한국어、简体中文和繁體中文。默认使用 Windows 的语言。</td>
<td width="50%" valign="top"><b>单个文件</b><br>安装程序只安装一个 <code>earrust.exe</code>；如果不想安装，下载该文件后运行即可。</td>
</tr>
</table>

<sub>表格中的图片是由脚本根据应用自身的文字和颜色生成的示意图。顶部的截图是真实的：英文界面，在 <code>--demo</code> 模式下截取，该模式显示虚构的设备和应用。</sub>

## 📦 下载

请从[最新版本的页面](https://github.com/JustGripex/EarRust/releases/latest)下载 `EarRustSetup.exe`
并双击运行。安装程序只为您的用户帐户安装 EarRust，位置是 `%LOCALAPPDATA%\Programs\EarRust`；它会将 EarRust 添加到“开始”菜单，并可根据您的选择随 Windows 启动。
不需要管理员权限。安装后，EarRust 会出现在 Windows 的**设置 > 应用 > 安装的应用**中，可以在那里卸载。EarRust 面向 Windows 11 编写，未在 Windows 10 上试用过。

安装程序和下文的便携文件都没有数字签名，因此首次运行时 Windows SmartScreen 可能会显示警告。如果文件是从上述页面下载的，请点击**更多信息**，然后点击**仍要运行**。

每个版本都附带 `EarRustSetup.exe.sha256` 和 `earrust.exe.sha256` 文件。要将所下载文件的哈希值与对应的文件进行比对，请运行：

```powershell
(Get-FileHash EarRustSetup.exe -Algorithm SHA256).Hash
```

### 不安装直接使用

如果不想安装，请从同一页面下载便携的 `earrust.exe` 并运行。请将文件放在可以长期存放的文件夹中，因为更新时会在原位置替换该文件，“随 Windows 启动”也会记住这个路径。要移除它，请先关闭“随 Windows 启动”（如果已开启），退出 EarRust，然后删除该文件。

### 卸载

在 Windows 中打开**设置 > 应用 > 安装的应用**，然后卸载 EarRust。除非您打开“同时删除我的设置”，否则设置会保留。正在运行的程序无法删除自身，因此临时文件夹中会留下一个名为 `EarRust-uninstall-<数字>.exe` 的文件，之后由 Windows 清理，或在下次安装时删除。

## 🧪 在不影响真实设备的情况下试用

```powershell
.\earrust.exe --demo --show
```

| 选项 | 作用 |
| --- | --- |
| `--demo` | 使用虚构的设备和应用运行 |
| `--read-only` | 显示真实设备，但不做任何更改 |
| `--show` | 立即打开面板 |
| `--settings` | 打开设置页面 |
| `--theme light\|dark`, `--accent #rrggbb`, `--high-contrast`, `--text-scale 2` | 固定外观 |
| `--reduce-motion` | 关闭动画效果 |
| `--lang tr`, `--lang de`, `--lang zh-CN` … | 固定语言 |
| `--install` | 打开安装窗口 |
| `--uninstall` | 打开卸载窗口 |
| `--quiet` | 与 `--install` 或 `--uninstall` 一起使用：不显示窗口直接执行；设置始终保留 |

最后三个选项属于安装程序，会更改已安装的 EarRust。使用 `--demo` 或 `--read-only` 启动的 EarRust
与平时运行的那一份相互独立，两者可以同时运行。

## 🔧 设置

设置以 `key = value` 行的形式保存在 `%APPDATA%\EarRust\settings.ini` 中，包括 `animations`、
`spectrum`、`volume_sound`、`boost`、`shortcut`、`language` 和 `check_updates`
七项。只有在更改设置时才会写入该文件；无法识别的行会原样保留。“随 Windows
启动”和全局键盘快捷键位于设置页面。快捷键默认未设置；它在活动窗口所在的显示器上打开或关闭面板，在无边框全屏游戏上方也能使用。

`boost` 默认关闭，在设置页面打开“音量增强”后才会启用。启用后，输出设备及其上的应用最高可调到
200%；麦克风仍保持在 100%。Windows 本身没有高于 100% 的音量，因此 EarRust
会捕获这类应用的声音，将其放大后自行播放，并用限制器防止响亮的段落失真。这样的声音会稍晚一点传出，并且是立体声。

## 🔄 更新

EarRust 会检查[本仓库的发布版本](https://github.com/JustGripex/EarRust/releases)。如果有较新的版本，就会下载并验证其 SHA-256
哈希值和文件自身的版本信息，然后将新文件放到 EarRust
自身所在的位置。如果新版本未能正常启动，旧文件会恢复回来。可以在 EarRust
的设置中关闭自动检查。

发布版本的步骤，以及今后绝不能再更改的规则，请参阅
[docs/RELEASING.md](../docs/RELEASING.md)。

## ⚡ 性能

在配备 Ryzen 5 5600X（12 线程）和 143 Hz
显示器的电脑上测得。两个处理器列中，第一列是占单个核心的百分比，第二列是占整个处理器的比例，也就是任务管理器显示的数值。

| 状态 | 单个核心 | 整个处理器（任务管理器） | 内存（工作集） | 自身内存（专用工作集） |
| --- | --- | --- | --- | --- |
| 在通知区域，从未打开过面板 | 0% | 0% | 约 20 MB | 约 3 MB |
| 在通知区域，打开并关闭面板之后 | 0% | 0% | 约 32 MB | 约 5 MB |
| 面板打开，无声音 | 约 0.7% | 约 0.06% | 约 80 MB | 约 30 MB |
| 面板打开，电平跳动（`--demo`） | 约 5.6% | 约 0.47% | 约 56 MB | 约 17 MB |

电平变化时，EarRust
只重绘发生变化的部分，而不是整个窗口；打开的面板中没有内容在动时，不会进行任何绘制。

工作集的大部分是与其他程序共享的 Windows 和显卡驱动文件；仅属于 EarRust 自身的内存见最后一列。`--demo`
一行使用虚构的设备测得，音乐也由 EarRust 自己生成；其中不包含读取真实设备电平的开销。打开的面板中有内容在动时，Windows
的窗口管理器（`dwm.exe`）也会额外占用单个核心的约 9%；面板关闭后，这部分占用也随之消失。

## 🔨 从源代码构建

构建并运行：

```powershell
cargo run --release -p earrust-app
```

[上述选项](#-在不影响真实设备的情况下试用)要写在 `--`
之后，例如 `cargo run --release -p earrust-app -- --demo --show`。

开发时：

```powershell
cargo build
cargo test
cargo clippy --workspace --all-targets -- -D warnings
```

每次推送时，GitHub Actions 都会运行相同的 clippy 和测试步骤。

## 💻 命令行

```powershell
cargo run -p earrust-cli -- list
cargo run -p earrust-cli -- app-volume discord 40
cargo run -p earrust-cli -- watch 30
```

不带参数运行该工具，即可查看所有命令。

## 🧩 架构

所有 COM 对象都位于同一个线程上，该线程归 `AudioEngine`
所有。界面层只通过纯数据（`Snapshot`、`AudioEvent`）与引擎通信，因此更换 UI
库时无需改动核心。频谱在独立的线程上计算，数据来自输出设备的 loopback
流；麦克风流从不会被打开。

## 📊 状态

| 层 | Crate | 状态 |
| --- | --- | --- |
| 音频引擎 (WASAPI) | `crates/earrust-core` | 可用 |
| 频谱 (loopback + FFT) | `crates/earrust-spectrum` | 可用 |
| 音量增强 (捕获、放大、重新播放) | `crates/earrust-boost` | 已写好，尚未经过真实声音的测试 |
| Windows 主题检测 | `crates/earrust-theme` | 可用 |
| 应用图标和名称 | `crates/earrust-icons` | 可用 |
| 更新 (GitHub Releases) | `crates/earrust-update` | 可用，尚未经过真实更新的测试 |
| 通知区域应用 (GPUI) | `crates/earrust-app` | 可用，正在实际使用中测试 |
| 命令行工具 | `crates/earrust-cli` | 可用 |

## 🙏 致谢

未文档化的 Windows 音频策略接口的布局，以及对数音量曲线，均改编自采用 MIT
许可证的 [EarTrumpet](https://github.com/File-New-Project/EarTrumpet) 项目。

## 📄 许可证

Copyright (C) 2026 JustGripex

EarRust 是自由软件：你可以根据自由软件基金会（Free Software Foundation）发布的 GNU Affero
通用公共许可证（第 3 版，或由你选择的任何更高版本）的条款，重新分发和/或修改它。分发 EarRust
时不提供任何担保。详情请参阅
[LICENSE](../LICENSE)。

<div align="center">
<br>
<sub>EarRust · 适用于 Windows 的音量合成器，可单独调节每个应用 · © 2026 JustGripex</sub>
</div>
