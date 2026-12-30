<div align="center">

<img src="../crates/earrust-app/assets/logo/app-icon.svg" width="112" height="112" alt="EarRust">

# EarRust

**Lautstärkemixer für jede App unter Windows**

<!-- languages:start · written by docs/images/languages/generate.py -->
<p align="center">
  <a href="../README.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/tr-inactive-dark.svg"><img src="../docs/images/languages/tr-inactive-light.svg" alt="Türkçe" height="32"></picture></a>
  <a href="README.en.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/en-inactive-dark.svg"><img src="../docs/images/languages/en-inactive-light.svg" alt="English" height="32"></picture></a>
  <a href="#earrust"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/de-active-dark.svg"><img src="../docs/images/languages/de-active-light.svg" alt="Deutsch" height="32"></picture></a>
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

[![Neueste Version](https://img.shields.io/github/v/release/JustGripex/EarRust?label=neueste%20Version&color=2f80ed)](https://github.com/JustGripex/EarRust/releases/latest)
[![CI](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml)
[![Plattform: Windows 11](https://img.shields.io/badge/Plattform-Windows%2011-0078D4)](#-download)
[![Lizenz: AGPL-3.0-or-later](https://img.shields.io/badge/Lizenz-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Funktionen](#-funktionen) · [Download](#-download) · [Einstellungen](#-einstellungen) · [Updates](#-updates) · [Leistung](#-leistung) · [Aus dem Quellcode bauen](#-aus-dem-quellcode-bauen)

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../docs/images/flyout-en-dark.png">
    <img src="../docs/images/flyout-en-light.png" width="372" alt="Das Panel von EarRust. Oben das Ausgabegerät mit 64 % und einem Live-Spektrum, darunter das Mikrofon, das Discord gerade verwendet. Die App-Liste zeigt Systemsounds, Discord, Microsoft Edge, Spotify und das stummgeschaltete Visual Studio Code, ganz unten Steam, dessen Ton an den Kopfhörer geht.">
  </picture>
</p>

Eine von [EarTrumpet](https://github.com/File-New-Project/EarTrumpet) inspirierte Neuimplementierung,
von Grund auf in Rust geschrieben. Eine einzige `earrust.exe` (etwa 9 MB), mit kleinem Setup oder als
portable Datei.

## ✨ Funktionen

<table>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/devices-de-dark.svg"><img src="../docs/images/features/devices-de-light.svg" width="372" alt="Zeichnung der Ausgabekarte von EarRust: Die Geräteliste öffnet sich, und Headphones wird zur Standardausgabe."></picture><br><b>Ausgabe und Eingabe mit einem Klick wählen</b><br>Ein Klick auf das Gerät oben in einer Karte öffnet die Geräteliste; das gewählte Gerät wird zum Windows-Standardgerät.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/routing-de-dark.svg"><img src="../docs/images/features/routing-de-light.svg" width="372" alt="Zeichnung der App-Liste von EarRust: Discord wird an den Kopfhörer geschickt, die anderen Apps bleiben auf den Lautsprechern."></picture><br><b>Eine App auf ein anderes Gerät umleiten</b><br>Die Schaltfläche in der Zeile oder ein Rechtsklick öffnet die Liste der Ausgabegeräte unter der Zeile; ein Klick schickt den Ton der App an das gewünschte Gerät, und „Standardausgabe“ holt ihn zurück.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/spectrum-de-dark.svg"><img src="../docs/images/features/spectrum-de-light.svg" width="372" alt="Zeichnung von EarRust mit einem Live-Spektrum neben der Lautstärke und einer Pegelanzeige bei jeder App, die gerade Ton wiedergibt."></picture><br><b>Live-Spektrum</b><br>Die Ausgabekarte zeigt die Frequenzen des Tons, der gerade wiedergegeben wird.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/theme-de-dark.svg"><img src="../docs/images/features/theme-de-light.svg" width="372" alt="Zeichnung von EarRust im Wechsel zwischen hellem Modus, dunklem Modus, einer anderen Akzentfarbe und hohem Kontrast."></picture><br><b>Folgt dem Windows-Design</b><br>Heller/dunkler Modus, Akzentfarbe, Kontrastdesigns und Textgröße werden live übernommen.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/settings-de-dark.svg"><img src="../docs/images/features/settings-de-light.svg" width="372" alt="Zeichnung der Einstellungsseite von EarRust: Die Sprachliste öffnet sich, und eine Sprache wird ausgewählt."></picture><br><b>Einstellungen im Panel</b><br>Animationen, der Start mit Windows, die Sprache und die automatische Suche nach Updates befinden sich auf einer Seite.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/update-de-dark.svg"><img src="../docs/images/features/update-de-light.svg" width="372" alt="Zeichnung der Update-Karte von EarRust: Eine neue Version wird gefunden, heruntergeladen und ist bereit für den Neustart."></picture><br><b>Aktualisiert sich selbst</b><br>Lädt eine neue Version von GitHub Releases herunter, überprüft sie und ersetzt sich selbst.</td>
</tr>
</table>

<table>
<tr>
<td width="50%" valign="top"><b>Wartet im Infobereich</b><br>Ein Klick auf das Symbol öffnet das Panel; das Mausrad über dem Symbol ändert die Gesamtlautstärke.</td>
<td width="50%" valign="top"><b>Lautstärke pro App</b><br>Ein Schieberegler, eine Schaltfläche zum Stummschalten und eine Live-Pegelanzeige für jede App.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>Wer gerade aufnimmt</b><br>Die Eingabekarte zeigt die Apps, die das Mikrofon verwenden (nur zur Information).</td>
<td width="50%" valign="top"><b>Animationen</b><br>Standardmäßig eingeschaltet; sie lassen sich in den Einstellungen ausschalten.</td>
</tr>
<tr>
<!-- languages: the list in crates/earrust-app/src/strings.rs -->
<td width="50%" valign="top"><b>14 Oberflächensprachen</b><br>English, Deutsch, Español, Français, Italiano, Polski, Português (Brasil), Türkçe, Русский, Українська, 日本語, 한국어, 简体中文 und 繁體中文. Standardmäßig wird die Sprache von Windows verwendet.</td>
<td width="50%" valign="top"><b>Eine einzige Datei</b><br>Das Setup installiert eine einzige <code>earrust.exe</code>; wer nichts installieren möchte, lädt diese Datei herunter und führt sie aus.</td>
</tr>
</table>

<sub>Die Bilder in der Tabelle sind Zeichnungen, die ein Skript aus den Texten und Farben der App selbst erzeugt. Der Screenshot ganz oben ist echt: die englische Oberfläche im Modus <code>--demo</code>, der erfundene Geräte und Apps zeigt.</sub>

## 📦 Download

Laden Sie `EarRustSetup.exe` von der [Seite der neuesten Version](https://github.com/JustGripex/EarRust/releases/latest)
herunter und doppelklicken Sie darauf. Das Setup installiert EarRust nur für Ihr Benutzerkonto unter
`%LOCALAPPDATA%\Programs\EarRust`, trägt es im Startmenü ein und startet es auf Wunsch mit Windows.
Administratorrechte sind nicht nötig. EarRust erscheint danach in Windows unter **Einstellungen > Apps >
Installierte Apps** und lässt sich dort deinstallieren. Geschrieben für Windows 11; unter Windows 10
nicht ausprobiert.

Weder das Setup noch die portable Datei weiter unten ist signiert, daher kann Windows SmartScreen beim
ersten Start eine Warnung anzeigen. Wenn Sie die Datei von der oben genannten Seite heruntergeladen
haben, klicken Sie auf **Weitere Informationen** und dann auf **Trotzdem ausführen**.

Zu jeder Version gehören die Dateien `EarRustSetup.exe.sha256` und `earrust.exe.sha256`. So ermitteln Sie
den Hash Ihres Downloads, um ihn mit der zugehörigen Datei zu vergleichen:

```powershell
(Get-FileHash EarRustSetup.exe -Algorithm SHA256).Hash
```

### Ohne Installation

Wenn Sie nichts installieren möchten, laden Sie von derselben Seite die portable `earrust.exe` herunter
und führen Sie sie aus. Legen Sie die Datei in einen Ordner, in dem sie bleiben kann, denn Updates
ersetzen sie an Ort und Stelle, und „Mit Windows starten“ merkt sich diesen Pfad. Zum Entfernen schalten
Sie „Mit Windows starten“ aus, falls es eingeschaltet ist, beenden EarRust und löschen die Datei.

### Deinstallieren

Öffnen Sie in Windows **Einstellungen > Apps > Installierte Apps** und deinstallieren Sie EarRust dort.
Ihre Einstellungen bleiben erhalten, es sei denn, Sie schalten „Auch meine Einstellungen löschen“ ein.
Ein laufendes Programm kann sich nicht selbst löschen, deshalb bleibt im Ordner für temporäre Dateien
eine einzelne Datei namens `EarRust-uninstall-<Zahl>.exe` zurück, bis Windows sie aufräumt oder das
nächste Setup sie entfernt.

## 🧪 Ausprobieren, ohne echte Geräte anzutasten

```powershell
.\earrust.exe --demo --show
```

| Option | Wirkung |
| --- | --- |
| `--demo` | Läuft mit erfundenen Geräten und Apps |
| `--read-only` | Zeigt die echten Geräte, ändert nichts |
| `--show` | Öffnet das Panel sofort |
| `--settings` | Öffnet die Einstellungsseite |
| `--theme light\|dark`, `--accent #rrggbb`, `--high-contrast`, `--text-scale 2` | Legen das Erscheinungsbild fest |
| `--reduce-motion` | Schaltet Animationen aus |
| `--lang tr`, `--lang de`, `--lang zh-CN` … | Legt die Sprache fest |
| `--install` | Öffnet das Setup-Fenster |
| `--uninstall` | Öffnet das Fenster zum Deinstallieren |
| `--quiet` | Zusammen mit `--install` oder `--uninstall`: erledigt es ohne Fenster; die Einstellungen bleiben immer erhalten |

Die letzten drei Optionen gehören zum Setup und verändern das installierte EarRust. Eine mit `--demo`
oder `--read-only` gestartete Instanz ist von dem EarRust getrennt, das Sie normalerweise verwenden;
beide können nebeneinander laufen.

## 🔧 Einstellungen

Die Einstellungen stehen als Zeilen der Form `key = value` in `%APPDATA%\EarRust\settings.ini`: `animations`,
`spectrum`, `volume_sound`, `boost`, `shortcut`, `language` und `check_updates`. Die Datei wird nur geschrieben, wenn
eine Einstellung geändert wird; nicht erkannte Zeilen bleiben unverändert erhalten. „Mit Windows starten“ und
die globale Tastenkombination befinden sich auf der Einstellungsseite. Die Tastenkombination ist
standardmäßig nicht festgelegt; sie öffnet und schließt das Panel auf dem Bildschirm des aktiven Fensters,
auch über Spielen im randlosen Vollbildmodus.

`boost` ist aus, solange Sie es nicht einschalten („Lautstärke-Boost“ auf der Einstellungsseite). Ist es
an, lassen sich Ausgabegeräte und die Apps darauf bis auf 200 % aufdrehen; Mikrofone bleiben bei 100 %.
Windows selbst kennt keinen Pegel über 100 %, deshalb greift EarRust den Ton einer solchen App ab,
verstärkt ihn und gibt ihn selbst wieder, mit einem Limiter, der verhindert, dass laute Stellen
verzerren. Dieser Ton kommt einen Moment später an.

## 🔄 Updates

EarRust prüft [die Releases dieses Repositorys](https://github.com/JustGripex/EarRust/releases). Gibt es
eine neuere Version, lädt es sie herunter, überprüft den SHA-256-Hash und die Versionsangabe in der Datei
selbst und setzt sie dann an seine eigene Stelle. Startet die neue Version nicht richtig, kommt die alte
Datei zurück. Die automatische Suche lässt sich in den Einstellungen ausschalten.

Die Schritte zum Veröffentlichen einer Version und die Regeln, die sich nie wieder ändern dürfen, stehen in
[docs/RELEASING.md](../docs/RELEASING.md).

## ⚡ Leistung

Gemessen auf einem Ryzen 5 5600X (12 Threads) mit einem 143-Hz-Bildschirm. Die erste Prozessorspalte
gibt den Anteil an einem einzelnen Kern in Prozent an, die zweite den Anteil am gesamten Prozessor, wie
ihn der Task-Manager anzeigt.

| Zustand | Ein Kern | Gesamter Prozessor (Task-Manager) | Arbeitsspeicher (Arbeitssatz) | Eigener Speicher (privater Arbeitssatz) |
| --- | --- | --- | --- | --- |
| Im Infobereich, Panel noch nie geöffnet | 0 % | 0 % | etwa 20 MB | etwa 3 MB |
| Im Infobereich, nachdem das Panel geöffnet und geschlossen wurde | 0 % | 0 % | etwa 32 MB | etwa 5 MB |
| Panel offen, kein Ton | etwa 0,7 % | etwa 0,06 % | etwa 80 MB | etwa 30 MB |
| Panel offen, Pegel in Bewegung (`--demo`) | etwa 5,6 % | etwa 0,47 % | etwa 56 MB | etwa 17 MB |

Ändern sich die Pegel, werden nur die geänderten Teile neu gezeichnet, nicht das ganze Fenster; solange
sich im offenen Panel nichts bewegt, wird gar nichts gezeichnet.

Der Arbeitssatz besteht größtenteils aus Dateien von Windows und dem Grafiktreiber, die mit anderen
Programmen geteilt werden; den Speicher, der allein EarRust gehört, zeigt die letzte Spalte. Die Zeile
mit `--demo` wurde mit erfundenen Geräten gemessen, und auch die Musik erzeugt EarRust dabei selbst; der
Aufwand für das Auslesen der Pegel echter Geräte ist nicht enthalten. Solange sich im offenen Panel
etwas bewegt, arbeitet auch der Fenstermanager von Windows (`dwm.exe`) etwas mehr, etwa 9 % eines Kerns;
mit dem Schließen des Panels endet auch das.

## 🔨 Aus dem Quellcode bauen

Bauen und ausführen:

```powershell
cargo run --release -p earrust-app
```

[Die Optionen von oben](#-ausprobieren-ohne-echte-geräte-anzutasten) stehen hinter `--`:
`cargo run --release -p earrust-app -- --demo --show`.

Während der Entwicklung:

```powershell
cargo build
cargo test
cargo clippy --workspace --all-targets -- -D warnings
```

GitHub Actions führt bei jedem Push dieselben Clippy- und Testschritte aus.

## 💻 Befehlszeile

```powershell
cargo run -p earrust-cli -- list
cargo run -p earrust-cli -- app-volume discord 40
cargo run -p earrust-cli -- watch 30
```

Rufen Sie das Tool ohne Argumente auf, um alle Befehle zu sehen.

## 🧩 Architektur

Alle COM-Objekte leben in einem einzigen Thread, der `AudioEngine` gehört. Die Oberflächenschicht spricht
mit der Engine nur über einfache Daten (`Snapshot`, `AudioEvent`), sodass sich die UI-Bibliothek austauschen
lässt, ohne den Kern anzufassen. Das Spektrum wird in einem eigenen Thread aus dem Loopback-Stream des
Ausgabegeräts berechnet; ein Mikrofon-Stream wird nie geöffnet.

## 📊 Status

| Schicht | Crate | Status |
| --- | --- | --- |
| Audio-Engine (WASAPI) | `crates/earrust-core` | Funktioniert |
| Spektrum (Loopback + FFT) | `crates/earrust-spectrum` | Funktioniert |
| Lautstärke-Boost (abgreifen, verstärken, erneut wiedergeben) | `crates/earrust-boost` | Funktioniert; mit echtem Ton nur auf einem Rechner ausprobiert |
| Erkennung des Windows-Designs | `crates/earrust-theme` | Funktioniert |
| App-Symbole und -Namen | `crates/earrust-icons` | Funktioniert |
| Updates (GitHub Releases) | `crates/earrust-update` | Funktioniert, noch nicht mit einem echten Update getestet |
| Tray-App (GPUI) | `crates/earrust-app` | Funktioniert, wird derzeit im echten Einsatz getestet |
| Befehlszeilentool | `crates/earrust-cli` | Funktioniert |

## 🙏 Danksagung

Das Layout der undokumentierten Windows-Schnittstellen für Audiorichtlinien und die logarithmische Lautstärkekurve
sind aus dem MIT-lizenzierten Projekt [EarTrumpet](https://github.com/File-New-Project/EarTrumpet) adaptiert.

## 📄 Lizenz

Copyright (C) 2026 JustGripex

EarRust ist freie Software: Sie können es unter den Bedingungen der GNU Affero General Public License, wie
von der Free Software Foundation veröffentlicht, weitergeben und/oder verändern, entweder gemäß Version 3
der Lizenz oder (nach Ihrer Wahl) jeder späteren Version. Das Programm wird OHNE JEDE GEWÄHRLEISTUNG
verbreitet. Einzelheiten stehen in der Datei [LICENSE](../LICENSE).

<div align="center">
<br>
<sub>EarRust · Lautstärkemixer für jede App unter Windows · © 2026 JustGripex</sub>
</div>
