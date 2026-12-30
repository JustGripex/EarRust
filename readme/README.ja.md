<div align="center">

<img src="../crates/earrust-app/assets/logo/app-icon.svg" width="112" height="112" alt="EarRust">

# EarRust

**Windows 向けのアプリごとの音量ミキサー**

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
  <a href="#earrust"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ja-active-dark.svg"><img src="../docs/images/languages/ja-active-light.svg" alt="日本語" height="32"></picture></a>
  <a href="README.ko.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ko-inactive-dark.svg"><img src="../docs/images/languages/ko-inactive-light.svg" alt="한국어" height="32"></picture></a>
  <a href="README.zh-CN.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-CN-inactive-dark.svg"><img src="../docs/images/languages/zh-CN-inactive-light.svg" alt="简体中文" height="32"></picture></a>
  <a href="README.zh-TW.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-TW-inactive-dark.svg"><img src="../docs/images/languages/zh-TW-inactive-light.svg" alt="繁體中文" height="32"></picture></a>
</p>
<!-- languages:end -->

[![最新リリース](https://img.shields.io/github/v/release/JustGripex/EarRust?label=%E6%9C%80%E6%96%B0%E3%83%AA%E3%83%AA%E3%83%BC%E3%82%B9&color=2f80ed)](https://github.com/JustGripex/EarRust/releases/latest)
[![CI](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml)
[![プラットフォーム: Windows 11](https://img.shields.io/badge/%E3%83%97%E3%83%A9%E3%83%83%E3%83%88%E3%83%95%E3%82%A9%E3%83%BC%E3%83%A0-Windows%2011-0078D4)](#-ダウンロード)
[![ライセンス: AGPL-3.0-or-later](https://img.shields.io/badge/%E3%83%A9%E3%82%A4%E3%82%BB%E3%83%B3%E3%82%B9-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[機能](#-機能) · [ダウンロード](#-ダウンロード) · [設定](#-設定) · [更新](#-更新) · [パフォーマンス](#-パフォーマンス) · [ソースからのビルド](#-ソースからのビルド)

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../docs/images/flyout-en-dark.png">
    <img src="../docs/images/flyout-en-light.png" width="372" alt="EarRust のパネル。一番上に音量 64% の出力デバイスとリアルタイムのスペクトラム、その下に Discord が使用中のマイク。アプリの一覧にはシステム音、Discord、Microsoft Edge、Spotify、ミュート中の Visual Studio Code が並び、一番下には出力先をヘッドホンにした Steam がある。">
  </picture>
</p>

[EarTrumpet](https://github.com/File-New-Project/EarTrumpet) に着想を得た再実装で、Rust でゼロから書かれています。
単一の `earrust.exe`（約 9 MB）で、小さなセットアップでインストールすることも、ポータブルなファイルとして使うこともできます。

## ✨ 機能

<table>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/devices-ja-dark.svg"><img src="../docs/images/features/devices-ja-light.svg" width="372" alt="EarRust の出力カードを描いた図。デバイスの一覧が開き、「Headphones」が既定の出力になる。"></picture><br><b>出力と入力をワンクリックで選択</b><br>カード上部のデバイスをクリックするとデバイスの一覧が開き、選んだデバイスが Windows の既定になります。</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/routing-ja-dark.svg"><img src="../docs/images/features/routing-ja-light.svg" width="372" alt="EarRust のアプリの一覧を描いた図。Discord の出力先がヘッドホンに変わり、ほかのアプリはスピーカーのまま。"></picture><br><b>アプリの音を別のデバイスへ</b><br>アプリの行にあるボタンをクリックするか、行を右クリックすると、その下に出力デバイスの一覧が開きます。ワンクリックでアプリの音がそのデバイスに切り替わり、「既定の出力先を使用」で元に戻ります。</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/spectrum-ja-dark.svg"><img src="../docs/images/features/spectrum-ja-light.svg" width="372" alt="EarRust を描いた図。音量の横にリアルタイムのスペクトラムがあり、再生中のすべてのアプリにレベルメーターが付いている。"></picture><br><b>リアルタイムのスペクトラム</b><br>再生中の音の周波数成分を出力カードに表示します。</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/theme-ja-dark.svg"><img src="../docs/images/features/theme-ja-light.svg" width="372" alt="EarRust を描いた図。ライト、ダーク、別のアクセント カラー、ハイコントラストに切り替わる。"></picture><br><b>Windows のテーマに追従</b><br>ライト/ダーク モード、アクセント カラー、コントラスト テーマ、テキストのサイズの変更をリアルタイムに反映します。</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/settings-ja-dark.svg"><img src="../docs/images/features/settings-ja-light.svg" width="372" alt="EarRust の設定ページを描いた図。言語の一覧が開き、言語が選択される。"></picture><br><b>パネル内で設定</b><br>「アニメーション」「サインイン時に自動的に起動」「言語」「更新を自動的に確認」が 1 つのページにまとまっています。</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/update-ja-dark.svg"><img src="../docs/images/features/update-ja-light.svg" width="372" alt="EarRust の更新カードを描いた図。新しいバージョンが見つかり、ダウンロードされ、再起動の準備ができる。"></picture><br><b>自己更新</b><br>新しいバージョンを GitHub Releases からダウンロードし、検証したうえで自分自身を置き換えます。</td>
</tr>
</table>

<table>
<tr>
<td width="50%" valign="top"><b>通知領域で待機</b><br>アイコンをクリックするとパネルが開き、アイコンの上でマウスホイールを回すとマスター音量が変わります。</td>
<td width="50%" valign="top"><b>アプリごとの音量</b><br>すべてのアプリに、スライダー、ミュートボタン、リアルタイムのレベルメーターがあります。</td>
</tr>
<tr>
<td width="50%" valign="top"><b>録音中のアプリを表示</b><br>マイクを使用しているアプリを入力カードに表示します（情報の表示のみ）。</td>
<td width="50%" valign="top"><b>アニメーション</b><br>既定でオンになっており、設定でオフにできます。</td>
</tr>
<tr>
<!-- languages: the list in crates/earrust-app/src/strings.rs -->
<td width="50%" valign="top"><b>14 の表示言語</b><br>English、Deutsch、Español、Français、Italiano、Polski、Português (Brasil)、Türkçe、Русский、Українська、日本語、한국어、简体中文、繁體中文。既定では Windows の言語を使用します。</td>
<td width="50%" valign="top"><b>単一のファイル</b><br>セットアップがインストールするのは <code>earrust.exe</code> 1 つだけです。インストールしたくない場合は、このファイルをダウンロードして実行するだけです。</td>
</tr>
</table>

<sub>表の画像は、アプリ自体のテキストと色からスクリプトで生成した図です。一番上のスクリーンショットは実際のもので、架空のデバイスとアプリを表示する <code>--demo</code> モードの英語の画面です。</sub>

## 📦 ダウンロード

[最新リリースのページ](https://github.com/JustGripex/EarRust/releases/latest)から `EarRustSetup.exe` をダウンロードしてダブルクリックしてください。
セットアップは、EarRust を自分のユーザー アカウントだけに、`%LOCALAPPDATA%\Programs\EarRust` へインストールします。
スタート メニューに追加され、希望すればサインイン時に自動的に起動します。管理者権限は不要です。
インストール後は Windows の **設定 > アプリ > インストールされているアプリ** に表示され、そこからアンインストールできます。
Windows 11 向けに作られており、Windows 10 では試していません。

セットアップも、下で説明するポータブルなファイルも署名されていないため、初回の実行時に Windows SmartScreen の警告が表示されることがあります。
上記のページからダウンロードしたファイルであれば、**詳細情報** をクリックしてから **実行** をクリックしてください。

各リリースには `EarRustSetup.exe.sha256` と `earrust.exe.sha256` というファイルが付属しています。ダウンロードしたファイルのハッシュを対応するファイルと照合するには、次のコマンドを使います。

```powershell
(Get-FileHash EarRustSetup.exe -Algorithm SHA256).Hash
```

### インストールせずに使う

インストールしたくない場合は、同じページからポータブルな `earrust.exe` をダウンロードして実行してください。
ファイルは、ずっと置いておけるフォルダーに入れてください。
更新時にはファイルがその場所で置き換えられ、「サインイン時に自動的に起動」もそのパスを記憶するためです。
削除するには、「サインイン時に自動的に起動」がオンの場合はオフにし、EarRust を終了してからファイルを削除します。

### アンインストール

Windows の **設定 > アプリ > インストールされているアプリ** を開き、そこで EarRust をアンインストールします。
「設定も削除する」をオンにしない限り、設定は残ります。
実行中のプログラムは自分自身を削除できないため、一時ファイルのフォルダーに `EarRust-uninstall-<数字>.exe` というファイルが 1 つだけ残りますが、
Windows のクリーンアップか次回のセットアップで削除されます。

## 🧪 実際のデバイスに触れずに試す

```powershell
.\earrust.exe --demo --show
```

| オプション | 動作 |
| --- | --- |
| `--demo` | 架空のデバイスとアプリで動作する |
| `--read-only` | 実際のデバイスを表示するが、何も変更しない |
| `--show` | すぐにパネルを開く |
| `--settings` | 設定ページを開く |
| `--theme light\|dark`, `--accent #rrggbb`, `--high-contrast`, `--text-scale 2` | 外観を固定する |
| `--reduce-motion` | アニメーションをオフにする |
| `--lang tr`, `--lang de`, `--lang zh-CN` … | 言語を固定する |
| `--install` | セットアップ ウィンドウを開く |
| `--uninstall` | アンインストール ウィンドウを開く |
| `--quiet` | `--install` または `--uninstall` と併用すると、ウィンドウを表示せずに実行する（設定は常に残る） |

最後の 3 つはセットアップ用のオプションで、インストールされている EarRust を変更します。
`--demo` または `--read-only` を付けて起動した EarRust は、普段実行している EarRust とは別のものとして扱われます。
2 つを並べて実行できます。

## 🔧 設定

設定は `%APPDATA%\EarRust\settings.ini` に `key = value` 形式の行として保存されます。項目は `animations`、
`spectrum`、`volume_sound`、`boost`、`shortcut`、`language`、`check_updates` です。ファイルに書き込むのは設定が変更されたときだけで、
認識できない行はそのまま残ります。「サインイン時に自動的に起動」と「キーボード ショートカット」は設定ページにあります。
ショートカットは既定では未設定です。システム全体で有効で、アクティブなウィンドウがあるモニターでパネルを開閉します。
ボーダーレス フルスクリーンのゲームの上でも使えます。

`boost` は、設定ページの「音量ブースト」をオンにしない限りオフです。オンにすると、
出力デバイスとそのデバイス上のアプリの音量を 200% まで上げられます。マイクは 100% のままです。
Windows 自体には 100% を超える音量がないため、EarRust はそのようなアプリの音を取り込み、増幅して自ら再生します。
リミッターが、音の大きな部分がひずむのを防ぎます。この音はわずかに遅れて届きます。

## 🔄 更新

EarRust は[このリポジトリのリリース](https://github.com/JustGripex/EarRust/releases)を確認します。
新しいバージョンがあればダウンロードし、SHA-256 ハッシュとファイル自体のバージョン情報を検証してから、
自分自身と置き換えます。新しいバージョンが正常に起動しない場合は、
元のファイルに戻ります。自動確認は設定でオフにできます。

リリースの公開手順と、今後決して変更してはならないルールは、
[docs/RELEASING.md](../docs/RELEASING.md) にあります。

## ⚡ パフォーマンス

Ryzen 5 5600X（12 スレッド）と 143 Hz のディスプレイで測定しました。
プロセッサの列は、1 つ目が 1 コアに対する割合、2 つ目がプロセッサ全体に対する割合です。
タスク マネージャーに表示されるのは 2 つ目の値です。

| 状態 | 1 コア | プロセッサ全体（タスク マネージャー） | メモリ（ワーキング セット） | 固有のメモリ（プライベート ワーキング セット） |
| --- | --- | --- | --- | --- |
| 通知領域で待機、パネルを一度も開いていない状態 | 0% | 0% | 約 20 MB | 約 3 MB |
| 通知領域で待機、パネルを開いて閉じた後 | 0% | 0% | 約 32 MB | 約 5 MB |
| パネルを開いた状態、無音 | 約 0.7% | 約 0.06% | 約 80 MB | 約 30 MB |
| パネルを開いた状態、レベル動作中（`--demo`） | 約 5.6% | 約 0.47% | 約 56 MB | 約 17 MB |

レベルが変化したときは、ウィンドウ全体ではなく、変化した部分だけを再描画します。
開いたパネルで何も動いていない間は、何も描画しません。

ワーキング セットの大部分は、ほかのプログラムと共有される Windows とグラフィックス ドライバーのファイルです。
EarRust だけが使うメモリは最後の列に示しています。
`--demo` の行は架空のデバイスで測定したもので、音楽も EarRust 自身が生成しています。
実際のデバイスのレベルを読み取る負荷は含まれていません。
開いたパネルで何かが動いている間は、Windows のウィンドウ マネージャー（`dwm.exe`）の負荷も 1 コアの約 9% 分増えますが、
パネルを閉じるとこれもなくなります。

## 🔨 ソースからのビルド

ビルドして実行するには：

```powershell
cargo run --release -p earrust-app
```

[上記のオプション](#-実際のデバイスに触れずに試す)は `--` の後に指定します。
例：`cargo run --release -p earrust-app -- --demo --show`

開発時：

```powershell
cargo build
cargo test
cargo clippy --workspace --all-targets -- -D warnings
```

GitHub Actions は、プッシュのたびに同じ clippy とテストのステップを実行します。

## 💻 コマンドライン

```powershell
cargo run -p earrust-cli -- list
cargo run -p earrust-cli -- app-volume discord 40
cargo run -p earrust-cli -- watch 30
```

すべてのコマンドを確認するには、引数なしで実行してください。

## 🧩 アーキテクチャ

すべての COM オブジェクトは、`AudioEngine` が所有する 1 つのスレッド上に存在します。
インターフェイス層は単純なデータ（`Snapshot`、`AudioEvent`）だけを介してエンジンとやり取りするため、
コアに手を加えずに UI ライブラリを置き換えられます。スペクトラムは専用のスレッドで、
出力デバイスのループバックストリームから計算されます。マイクのストリームを開くことは一切ありません。

## 📊 開発状況

| レイヤー | クレート | 状況 |
| --- | --- | --- |
| オーディオエンジン（WASAPI） | `crates/earrust-core` | 動作 |
| スペクトラム（ループバック + FFT） | `crates/earrust-spectrum` | 動作 |
| 音量ブースト（取り込み、増幅、再度再生） | `crates/earrust-boost` | 動作。実際の音での確認は 1 台のコンピューターのみ |
| Windows のテーマの検出 | `crates/earrust-theme` | 動作 |
| アプリのアイコンと名前 | `crates/earrust-icons` | 動作 |
| 更新（GitHub Releases） | `crates/earrust-update` | 動作、実際の更新では未テスト |
| 通知領域アプリ（GPUI） | `crates/earrust-app` | 動作、実際に使用しながらテスト中 |
| コマンドラインツール | `crates/earrust-cli` | 動作 |

## 🙏 謝辞

ドキュメント化されていない Windows オーディオポリシーインターフェイスのレイアウトと、対数の音量カーブは、
MIT ライセンスの [EarTrumpet](https://github.com/File-New-Project/EarTrumpet) プロジェクトのものを基にしています。

## 📄 ライセンス

Copyright (C) 2026 JustGripex

EarRust は自由ソフトウェアです。フリーソフトウェア財団が発行する GNU Affero General Public License のバージョン 3、
または（任意で）それ以降のいずれかのバージョンの条件に従って、再頒布および改変することができます。
このプログラムは、いかなる保証もなく頒布されます。
詳細は [LICENSE](../LICENSE) を参照してください。

<div align="center">
<br>
<sub>EarRust · Windows 向けのアプリごとの音量ミキサー · © 2026 JustGripex</sub>
</div>
