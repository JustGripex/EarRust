<div align="center">

<img src="../crates/earrust-app/assets/logo/app-icon.svg" width="112" height="112" alt="EarRust">

# EarRust

**適用於 Windows 的混音程式，可個別調整每個應用程式的音量**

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
  <a href="README.zh-CN.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-CN-inactive-dark.svg"><img src="../docs/images/languages/zh-CN-inactive-light.svg" alt="简体中文" height="32"></picture></a>
  <a href="#earrust"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-TW-active-dark.svg"><img src="../docs/images/languages/zh-TW-active-light.svg" alt="繁體中文" height="32"></picture></a>
</p>
<!-- languages:end -->

[![最新版本](https://img.shields.io/github/v/release/JustGripex/EarRust?label=%E6%9C%80%E6%96%B0%E7%89%88%E6%9C%AC&color=2f80ed)](https://github.com/JustGripex/EarRust/releases/latest)
[![CI](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml)
[![平台：Windows 11](https://img.shields.io/badge/%E5%B9%B3%E5%8F%B0-Windows%2011-0078D4)](#-下載)
[![授權：AGPL-3.0-or-later](https://img.shields.io/badge/%E6%8E%88%E6%AC%8A-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[功能特色](#-功能特色) · [下載](#-下載) · [設定](#-設定) · [更新](#-更新) · [效能](#-效能) · [從原始碼建置](#-從原始碼建置)

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../docs/images/flyout-en-dark.png">
    <img src="../docs/images/flyout-en-light.png" width="372" alt="EarRust 面板。最上方是音量 64% 的輸出裝置與即時頻譜，下方是 Discord 正在使用的麥克風。應用程式清單列出系統音效、Discord、Microsoft Edge、Spotify，以及已靜音的 Visual Studio Code，最底下則是輸出到耳機的 Steam。">
  </picture>
</p>

本專案的靈感來自 [EarTrumpet](https://github.com/File-New-Project/EarTrumpet)，是以 Rust
從頭撰寫的重新實作。只有一個 `earrust.exe`（約 9 MB），可以用小巧的安裝程式安裝，也可以當作可攜式檔案直接使用。

## ✨ 功能特色

<table>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/devices-zh-TW-dark.svg"><img src="../docs/images/features/devices-zh-TW-light.svg" width="372" alt="EarRust 輸出卡片的示意圖：裝置清單展開，Headphones 成為預設輸出裝置。"></picture><br><b>按一下就能選擇輸出與輸入</b><br>按一下卡片上方的裝置，就會開啟裝置清單；選取的裝置會成為 Windows 的預設裝置。</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/routing-zh-TW-dark.svg"><img src="../docs/images/features/routing-zh-TW-light.svg" width="372" alt="EarRust 應用程式清單的示意圖：Discord 改為輸出到耳機，其他應用程式仍使用喇叭。"></picture><br><b>將應用程式輸出到其他裝置</b><br>按列中的按鈕或按一下滑鼠右鍵，就會在該列下方開啟輸出裝置清單；按一下即可將應用程式的聲音送到該裝置，選擇「跟隨預設裝置」則會恢復原狀。</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/spectrum-zh-TW-dark.svg"><img src="../docs/images/features/spectrum-zh-TW-light.svg" width="372" alt="EarRust 的示意圖：音量旁顯示即時頻譜，每個正在播放的應用程式都有音量指示器。"></picture><br><b>即時頻譜</b><br>輸出卡片會顯示目前播放聲音的頻率分布。</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/theme-zh-TW-dark.svg"><img src="../docs/images/features/theme-zh-TW-light.svg" width="372" alt="EarRust 的示意圖：在淺色、深色、另一種輔色與高對比之間切換。"></picture><br><b>跟隨 Windows 佈景主題</b><br>即時跟隨淺色/深色模式、輔色、對比佈景主題與文字大小。</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/settings-zh-TW-dark.svg"><img src="../docs/images/features/settings-zh-TW-light.svg" width="372" alt="EarRust 設定頁面的示意圖：語言清單展開，並選取其中一種語言。"></picture><br><b>設定就在面板裡</b><br>動畫效果、登入 Windows 時啟動、語言與自動檢查更新都集中在同一頁。</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/update-zh-TW-dark.svg"><img src="../docs/images/features/update-zh-TW-light.svg" width="372" alt="EarRust 更新卡片的示意圖：找到新版本，下載完成，等待重新啟動。"></picture><br><b>自行更新</b><br>從 GitHub Releases 下載新版本，驗證後取代自身。</td>
</tr>
</table>

<table>
<tr>
<td width="50%" valign="top"><b>常駐於通知區域</b><br>按一下圖示即可開啟面板；在圖示上捲動滑鼠滾輪可調整主音量。</td>
<td width="50%" valign="top"><b>個別應用程式音量</b><br>每個應用程式都有音量滑桿、靜音按鈕與即時音量指示器。</td>
</tr>
<tr>
<td width="50%" valign="top"><b>誰在錄音</b><br>輸入卡片會顯示正在使用麥克風的應用程式（僅供參考）。</td>
<td width="50%" valign="top"><b>動畫效果</b><br>預設為開啟，可在設定中關閉。</td>
</tr>
<tr>
<!-- languages: the list in crates/earrust-app/src/strings.rs -->
<td width="50%" valign="top"><b>14 種介面語言</b><br>English、Deutsch、Español、Français、Italiano、Polski、Português (Brasil)、Türkçe、Русский、Українська、日本語、한국어、简体中文與繁體中文。預設使用 Windows 的語言。</td>
<td width="50%" valign="top"><b>單一檔案</b><br>安裝程式只會安裝一個 <code>earrust.exe</code>；如果不想安裝，下載這個檔案後直接執行即可。</td>
</tr>
</table>

<sub>表格中的圖片是由指令碼依據應用程式本身的文字與顏色產生的示意圖。最上方的螢幕擷取畫面則是真實的：英文介面，在 <code>--demo</code> 模式下拍攝，此模式會顯示虛構的裝置與應用程式。</sub>

## 📦 下載

請從[最新版本的頁面](https://github.com/JustGripex/EarRust/releases/latest)下載 `EarRustSetup.exe`
並按兩下執行。安裝程式只會為您的使用者帳戶安裝 EarRust，位置是 `%LOCALAPPDATA%\Programs\EarRust`；它會將 EarRust 加入 [開始] 功能表，並可依您的選擇在登入 Windows 時啟動。
不需要系統管理員權限。安裝後，EarRust 會出現在 Windows 的**設定 > 應用程式 > 已安裝的應用程式**中，可以在那裡解除安裝。EarRust 是針對 Windows 11 撰寫，並未在 Windows 10 上試用過。

安裝程式與下文的可攜式檔案都沒有數位簽章，因此第一次執行時 Windows SmartScreen 可能會顯示警告。如果檔案是從上述頁面下載的，請按一下**其他資訊**，再按一下**仍要執行**。

每個版本都附有 `EarRustSetup.exe.sha256` 與 `earrust.exe.sha256` 檔案。若要將下載檔案的雜湊值與對應的檔案比對，請執行：

```powershell
(Get-FileHash EarRustSetup.exe -Algorithm SHA256).Hash
```

### 不安裝直接使用

如果不想安裝，請從同一個頁面下載可攜式的 `earrust.exe` 並執行。請將檔案放在可以長期存放的資料夾，因為更新時會在原位置取代該檔案，「登入 Windows 時啟動」也會記住這個路徑。若要移除，請先關閉「登入 Windows 時啟動」（如果已開啟），結束 EarRust，然後刪除該檔案。

### 解除安裝

在 Windows 中開啟**設定 > 應用程式 > 已安裝的應用程式**，然後解除安裝 EarRust。除非您開啟「同時刪除我的設定」，否則設定會保留。執行中的程式無法刪除自己，因此暫存資料夾中會留下一個名為 `EarRust-uninstall-<數字>.exe` 的檔案，之後由 Windows 清理，或在下次安裝時刪除。

## 🧪 在不影響實際裝置的情況下試用

```powershell
.\earrust.exe --demo --show
```

| 選項 | 作用 |
| --- | --- |
| `--demo` | 使用虛構的裝置與應用程式執行 |
| `--read-only` | 顯示實際裝置，但不做任何變更 |
| `--show` | 立即開啟面板 |
| `--settings` | 開啟設定頁面 |
| `--theme light\|dark`, `--accent #rrggbb`, `--high-contrast`, `--text-scale 2` | 固定外觀 |
| `--reduce-motion` | 關閉動畫效果 |
| `--lang tr`, `--lang de`, `--lang zh-CN` … | 固定語言 |
| `--install` | 開啟安裝視窗 |
| `--uninstall` | 開啟解除安裝視窗 |
| `--quiet` | 與 `--install` 或 `--uninstall` 一起使用：不顯示視窗直接執行；設定一律保留 |

最後三個選項屬於安裝程式，會變更已安裝的 EarRust。以 `--demo` 或 `--read-only` 啟動的 EarRust
與平常執行的那一份各自獨立，兩者可以同時執行。

## 🔧 設定

設定以 `key = value` 的格式逐行儲存在 `%APPDATA%\EarRust\settings.ini` 中，包括 `animations`、
`spectrum`、`volume_sound`、`boost`、`shortcut`、`language` 與 `check_updates`
七項。只有在變更設定時才會寫入這個檔案；無法辨識的行會原封不動地保留。「登入 Windows
時啟動」與全域鍵盤快速鍵位於設定頁面。快速鍵預設為未設定；它在使用中的視窗所在的顯示器上開啟或關閉面板，在無邊框全螢幕遊戲上方也能使用。

`boost` 預設為關閉，在設定頁面開啟「音量增強」後才會啟用。啟用後，輸出裝置及其上的應用程式最高可調到
200%；麥克風則維持在 100%。Windows 本身沒有高於 100% 的音量，因此 EarRust
會擷取這類應用程式的聲音，將其放大後自行播放，並以限制器避免大聲的段落失真。這樣的聲音會稍晚一點傳出，而且是立體聲。

## 🔄 更新

EarRust 會檢查[這個儲存庫的發行版本](https://github.com/JustGripex/EarRust/releases)。如果有較新的版本，就會下載並驗證其 SHA-256
雜湊值與檔案本身的版本資訊，再將新檔案放到 EarRust
自身所在的位置。如果新版本未能正常啟動，舊檔案會還原回來。自動檢查可以在 EarRust
的設定中關閉。

發行新版本的步驟，以及今後絕不能再變更的規則，請參閱
[docs/RELEASING.md](../docs/RELEASING.md)。

## ⚡ 效能

在配備 Ryzen 5 5600X（12 執行緒）與 143 Hz
螢幕的電腦上測得。兩個處理器欄位中，第一欄是占用單一核心的百分比，第二欄是占用整個處理器的比例，也就是工作管理員顯示的數值。

| 狀態 | 單一核心 | 整個處理器（工作管理員） | 記憶體（工作集） | 自身記憶體（私人工作集） |
| --- | --- | --- | --- | --- |
| 在通知區域，從未開啟過面板 | 0% | 0% | 約 20 MB | 約 3 MB |
| 在通知區域，開啟並關閉面板之後 | 0% | 0% | 約 32 MB | 約 5 MB |
| 面板開啟，沒有聲音 | 約 0.7% | 約 0.06% | 約 80 MB | 約 30 MB |
| 面板開啟，音量指示器跳動（`--demo`） | 約 5.6% | 約 0.47% | 約 56 MB | 約 17 MB |

音量指示器變動時，EarRust
只會重繪有變化的部分，而不是整個視窗；開啟的面板中沒有內容在動時，不會進行任何繪製。

工作集大部分是與其他程式共用的 Windows 與顯示卡驅動程式檔案；僅屬於 EarRust
本身的記憶體請見最後一欄。`--demo` 這一列是以虛構的裝置測得，音樂也由 EarRust
自行產生；其中不包含讀取真實裝置音量的負擔。開啟的面板中有內容在動時，Windows
的視窗管理員（`dwm.exe`）也會額外占用單一核心約 9%；面板關閉後，這部分也隨之結束。

## 🔨 從原始碼建置

建置並執行：

```powershell
cargo run --release -p earrust-app
```

[上述選項](#-在不影響實際裝置的情況下試用)要寫在 `--`
之後，例如 `cargo run --release -p earrust-app -- --demo --show`。

開發時：

```powershell
cargo build
cargo test
cargo clippy --workspace --all-targets -- -D warnings
```

每次推送時，GitHub Actions 都會執行相同的 clippy 與測試步驟。

## 💻 命令列

```powershell
cargo run -p earrust-cli -- list
cargo run -p earrust-cli -- app-volume discord 40
cargo run -p earrust-cli -- watch 30
```

不加引數執行這個工具，即可查看所有命令。

## 🧩 架構

所有 COM 物件都存在於同一個執行緒上，該執行緒由 `AudioEngine`
擁有。介面層只透過單純的資料（`Snapshot`、`AudioEvent`）與引擎溝通，因此更換 UI
函式庫時不必更動核心。頻譜在專屬的執行緒上計算，資料來自輸出裝置的 loopback
串流；麥克風串流則從不開啟。

## 📊 狀態

| 層級 | Crate | 狀態 |
| --- | --- | --- |
| 音訊引擎 (WASAPI) | `crates/earrust-core` | 可運作 |
| 頻譜 (loopback + FFT) | `crates/earrust-spectrum` | 可運作 |
| 音量增強 (擷取、放大、重新播放) | `crates/earrust-boost` | 已寫好，尚未以真正的聲音測試過 |
| Windows 佈景主題偵測 | `crates/earrust-theme` | 可運作 |
| 應用程式圖示與名稱 | `crates/earrust-icons` | 可運作 |
| 更新 (GitHub Releases) | `crates/earrust-update` | 可運作，尚未以真正的更新測試過 |
| 通知區域應用程式 (GPUI) | `crates/earrust-app` | 可運作，正在實際使用中測試 |
| 命令列工具 | `crates/earrust-cli` | 可運作 |

## 🙏 致謝

未列入官方文件的 Windows 音訊原則介面配置，以及對數音量曲線，皆改編自採用 MIT
授權的 [EarTrumpet](https://github.com/File-New-Project/EarTrumpet) 專案。

## 📄 授權條款

Copyright (C) 2026 JustGripex

EarRust 是自由軟體：你可以依據自由軟體基金會（Free Software Foundation）發布的 GNU Affero
通用公共授權條款（第 3 版，或由你選擇的任何後續版本），重新散布及/或修改本程式。散布 EarRust
時不提供任何擔保。詳情請參閱
[LICENSE](../LICENSE)。

<div align="center">
<br>
<sub>EarRust · 適用於 Windows 的混音程式，可個別調整每個應用程式的音量 · © 2026 JustGripex</sub>
</div>
