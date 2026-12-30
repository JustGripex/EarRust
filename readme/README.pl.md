<div align="center">

<img src="../crates/earrust-app/assets/logo/app-icon.svg" width="112" height="112" alt="EarRust">

# EarRust

**Mikser głośności poszczególnych aplikacji dla systemu Windows**

<!-- languages:start · written by docs/images/languages/generate.py -->
<p align="center">
  <a href="../README.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/tr-inactive-dark.svg"><img src="../docs/images/languages/tr-inactive-light.svg" alt="Türkçe" height="32"></picture></a>
  <a href="README.en.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/en-inactive-dark.svg"><img src="../docs/images/languages/en-inactive-light.svg" alt="English" height="32"></picture></a>
  <a href="README.de.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/de-inactive-dark.svg"><img src="../docs/images/languages/de-inactive-light.svg" alt="Deutsch" height="32"></picture></a>
  <a href="README.es.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/es-inactive-dark.svg"><img src="../docs/images/languages/es-inactive-light.svg" alt="Español" height="32"></picture></a>
  <a href="README.fr.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/fr-inactive-dark.svg"><img src="../docs/images/languages/fr-inactive-light.svg" alt="Français" height="32"></picture></a>
  <a href="README.it.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/it-inactive-dark.svg"><img src="../docs/images/languages/it-inactive-light.svg" alt="Italiano" height="32"></picture></a>
  <a href="#earrust"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/pl-active-dark.svg"><img src="../docs/images/languages/pl-active-light.svg" alt="Polski" height="32"></picture></a>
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

[![Najnowsze wydanie](https://img.shields.io/github/v/release/JustGripex/EarRust?label=najnowsze%20wydanie&color=2f80ed)](https://github.com/JustGripex/EarRust/releases/latest)
[![CI](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml)
[![Platforma: Windows 11](https://img.shields.io/badge/platforma-Windows%2011-0078D4)](#-pobieranie)
[![Licencja: AGPL-3.0-or-later](https://img.shields.io/badge/licencja-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Funkcje](#-funkcje) · [Pobieranie](#-pobieranie) · [Ustawienia](#-ustawienia) · [Aktualizacje](#-aktualizacje) · [Wydajność](#-wydajność) · [Budowanie ze źródeł](#-budowanie-ze-źródeł)

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../docs/images/flyout-en-dark.png">
    <img src="../docs/images/flyout-en-light.png" width="372" alt="Panel programu EarRust. U góry urządzenie wyjściowe z głośnością 64% i widmem na żywo, pod nim mikrofon, z którego korzysta Discord. Na liście aplikacji widać Dźwięki systemowe, Discord, Microsoft Edge, Spotify i wyciszony Visual Studio Code, a na samym dole Steam, którego dźwięk jest skierowany do słuchawek.">
  </picture>
</p>

EarRust to napisana od zera w języku Rust reimplementacja inspirowana programem [EarTrumpet](https://github.com/File-New-Project/EarTrumpet).
Jeden plik `earrust.exe` (około 9 MB): z małym instalatorem albo w wersji przenośnej.

## ✨ Funkcje

<table>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/devices-pl-dark.svg"><img src="../docs/images/features/devices-pl-light.svg" width="372" alt="Rysunek karty wyjścia programu EarRust: otwiera się lista urządzeń, a Headphones staje się domyślnym urządzeniem wyjściowym."></picture><br><b>Wybór wyjścia i wejścia jednym kliknięciem</b><br>Kliknięcie urządzenia u góry karty otwiera listę urządzeń; wybrane urządzenie staje się domyślnym w systemie Windows.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/routing-pl-dark.svg"><img src="../docs/images/features/routing-pl-light.svg" width="372" alt="Rysunek listy aplikacji w programie EarRust: dźwięk aplikacji Discord zostaje skierowany do słuchawek, a pozostałe aplikacje zostają na głośnikach."></picture><br><b>Kierowanie aplikacji na inne urządzenie</b><br>Przycisk w wierszu albo kliknięcie prawym przyciskiem myszy otwiera pod wierszem listę urządzeń wyjściowych; jedno kliknięcie kieruje dźwięk aplikacji na wybrane urządzenie, a pozycja „Urządzenie domyślne” kieruje go z powrotem na wyjście domyślne.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/spectrum-pl-dark.svg"><img src="../docs/images/features/spectrum-pl-light.svg" width="372" alt="Rysunek programu EarRust z widmem na żywo obok głośności i wskaźnikiem poziomu przy każdej aplikacji, która odtwarza dźwięk."></picture><br><b>Widmo na żywo</b><br>Karta wyjścia pokazuje częstotliwości odtwarzanego właśnie dźwięku.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/theme-pl-dark.svg"><img src="../docs/images/features/theme-pl-light.svg" width="372" alt="Rysunek programu EarRust, który przechodzi między trybem jasnym, trybem ciemnym, innym kolorem wiodącym i dużym kontrastem."></picture><br><b>Dopasowanie do motywu Windows</b><br>Tryb jasny i ciemny, kolor wiodący, motywy kontrastu i rozmiar tekstu są uwzględniane na bieżąco.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/settings-pl-dark.svg"><img src="../docs/images/features/settings-pl-light.svg" width="372" alt="Rysunek strony ustawień programu EarRust: otwiera się lista języków i zostaje wybrany język."></picture><br><b>Ustawienia w samym panelu</b><br>Animacje, uruchamianie z systemem Windows, język i automatyczne sprawdzanie aktualizacji znajdują się na jednej stronie.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/update-pl-dark.svg"><img src="../docs/images/features/update-pl-light.svg" width="372" alt="Rysunek karty aktualizacji programu EarRust: nowa wersja zostaje znaleziona i pobrana, po czym jest gotowa do ponownego uruchomienia."></picture><br><b>Aktualizuje się samodzielnie</b><br>Pobiera nową wersję z GitHub Releases, weryfikuje ją i zastępuje nią własny plik.</td>
</tr>
</table>

<table>
<tr>
<td width="50%" valign="top"><b>Czeka w obszarze powiadomień</b><br>Kliknięcie ikony otwiera panel; kółko myszy nad ikoną zmienia głośność główną.</td>
<td width="50%" valign="top"><b>Głośność każdej aplikacji</b><br>Suwak, przycisk wyciszenia i wskaźnik poziomu na żywo dla każdej aplikacji.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>Kto nagrywa</b><br>Karta wejścia pokazuje aplikacje, które korzystają z mikrofonu (tylko do wglądu).</td>
<td width="50%" valign="top"><b>Animacje</b><br>Domyślnie włączone; można je wyłączyć w ustawieniach.</td>
</tr>
<tr>
<!-- languages: the list in crates/earrust-app/src/strings.rs -->
<td width="50%" valign="top"><b>14 języków interfejsu</b><br>English, Deutsch, Español, Français, Italiano, Polski, Português (Brasil), Türkçe, Русский, Українська, 日本語, 한국어, 简体中文 i 繁體中文. Domyślnie używany jest język systemu Windows.</td>
<td width="50%" valign="top"><b>Jeden plik</b><br>Instalator instaluje jeden plik <code>earrust.exe</code>; jeśli nie chcesz niczego instalować, wystarczy pobrać ten plik i uruchomić.</td>
</tr>
</table>

<sub>Obrazy w tabeli to rysunki, które skrypt tworzy z tekstów i kolorów samej aplikacji. Zrzut ekranu u góry jest prawdziwy: to angielski interfejs w trybie <code>--demo</code>, który pokazuje fikcyjne urządzenia i aplikacje.</sub>

## 📦 Pobieranie

Pobierz `EarRustSetup.exe` ze [strony najnowszego wydania](https://github.com/JustGripex/EarRust/releases/latest)
i kliknij plik dwukrotnie. Instalator instaluje EarRust tylko dla Twojego konta użytkownika, w folderze
`%LOCALAPPDATA%\Programs\EarRust`, dodaje go do menu Start i, jeśli chcesz, uruchamia go z systemem
Windows. Uprawnienia administratora nie są potrzebne. EarRust pojawia się potem w systemie Windows w
**Ustawienia > Aplikacje > Zainstalowane aplikacje** i tam można go odinstalować. Program napisano dla
systemu Windows 11; w systemie Windows 10 nie był wypróbowany.

Ani instalator, ani opisany niżej plik przenośny nie jest podpisany, więc przy pierwszym uruchomieniu
Windows SmartScreen może wyświetlić ostrzeżenie. Jeśli plik pochodzi z podanej wyżej strony, kliknij
**Więcej informacji**, a potem **Uruchom mimo to**.

Do każdego wydania dołączone są pliki `EarRustSetup.exe.sha256` i `earrust.exe.sha256`. Aby porównać skrót
pobranego pliku z odpowiednim z nich:

```powershell
(Get-FileHash EarRustSetup.exe -Algorithm SHA256).Hash
```

### Bez instalacji

Jeśli nie chcesz niczego instalować, pobierz z tej samej strony przenośny plik `earrust.exe` i uruchom.
Umieść go w folderze, w którym może zostać na stałe, bo aktualizacje podmieniają go na miejscu, a
ustawienie „Uruchamiaj z systemem Windows” zapamiętuje tę ścieżkę. Aby go usunąć, wyłącz „Uruchamiaj z
systemem Windows”, jeśli jest włączone, zamknij EarRust i usuń plik.

### Odinstalowywanie

W systemie Windows otwórz **Ustawienia > Aplikacje > Zainstalowane aplikacje** i tam odinstaluj EarRust.
Twoje ustawienia zostają, chyba że włączysz „Usuń też moje ustawienia”. Działający program nie może
usunąć sam siebie, dlatego w folderze plików tymczasowych pozostaje jeden plik o nazwie
`EarRust-uninstall-<liczba>.exe`, dopóki nie posprząta go system Windows albo nie usunie następna
instalacja.

## 🧪 Wypróbowanie bez ruszania prawdziwych urządzeń

```powershell
.\earrust.exe --demo --show
```

| Opcja | Działanie |
| --- | --- |
| `--demo` | Uruchamia program z fikcyjnymi urządzeniami i aplikacjami |
| `--read-only` | Pokazuje prawdziwe urządzenia, niczego nie zmienia |
| `--show` | Od razu otwiera panel |
| `--settings` | Otwiera stronę ustawień |
| `--theme light\|dark`, `--accent #rrggbb`, `--high-contrast`, `--text-scale 2` | Ustalają wygląd na stałe |
| `--reduce-motion` | Wyłącza animacje |
| `--lang tr`, `--lang de`, `--lang zh-CN` … | Ustala język na stałe |
| `--install` | Otwiera okno instalacji |
| `--uninstall` | Otwiera okno odinstalowywania |
| `--quiet` | Razem z `--install` lub `--uninstall`: wykonuje to bez okna; ustawienia zawsze zostają |

Trzy ostatnie opcje należą do instalatora i zmieniają zainstalowany program EarRust. Kopia uruchomiona z
opcją `--demo` lub `--read-only` jest niezależna od programu EarRust używanego na co dzień; obie mogą
działać obok siebie.

## 🔧 Ustawienia

Ustawienia są zapisywane jako wiersze `key = value` w pliku `%APPDATA%\EarRust\settings.ini`: `animations`,
`spectrum`, `volume_sound`, `boost`, `shortcut`, `language` i `check_updates`. Plik jest zapisywany tylko po zmianie
ustawienia; nierozpoznane wiersze pozostają bez zmian. Opcja „Uruchamiaj z systemem Windows” i globalny skrót
klawiszowy znajdują się na stronie ustawień. Skrót domyślnie nie jest ustawiony; otwiera i zamyka panel na
monitorze z aktywnym oknem, także nad grami w trybie pełnoekranowym bez ramek.

Ustawienie `boost` jest domyślnie wyłączone; włącza się je opcją „Wzmocnienie głośności” na stronie
ustawień. Po włączeniu głośność urządzeń wyjściowych i odtwarzających na nich aplikacji można zwiększyć
do 200%; mikrofony pozostają przy 100%. Sam system Windows nie ma poziomu powyżej 100%, dlatego EarRust
przechwytuje dźwięk takiej aplikacji, wzmacnia go i odtwarza samodzielnie, z limiterem, który chroni
głośne fragmenty przed zniekształceniem. Taki dźwięk dociera chwilę później.

## 🔄 Aktualizacje

EarRust sprawdza [wydania w tym repozytorium](https://github.com/JustGripex/EarRust/releases). Jeśli
jest nowsza wersja, program pobiera ją, weryfikuje skrót SHA-256 i informacje o wersji zapisane w samym
pliku, a następnie umieszcza ją na swoim miejscu. Jeśli nowa wersja nie uruchomi się prawidłowo, wraca
stary plik. Automatyczne sprawdzanie można wyłączyć w ustawieniach.

Kroki publikowania wydania oraz zasady, które nie mogą się już nigdy zmienić, opisuje plik
[docs/RELEASING.md](../docs/RELEASING.md).

## ⚡ Wydajność

Zmierzono na procesorze Ryzen 5 5600X (12 wątków) z ekranem 143 Hz. Pierwsza kolumna dotycząca procesora
to procent jednego rdzenia, a druga to udział w całym procesorze, czyli wartość, którą pokazuje Menedżer
zadań.

| Stan | Jeden rdzeń | Cały procesor (Menedżer zadań) | Pamięć (zestaw roboczy) | Pamięć własna (prywatny zestaw roboczy) |
| --- | --- | --- | --- | --- |
| W obszarze powiadomień, panel ani razu nieotwarty | 0% | 0% | około 20 MB | około 3 MB |
| W obszarze powiadomień, po otwarciu i zamknięciu panelu | 0% | 0% | około 32 MB | około 5 MB |
| Panel otwarty, cisza | około 0,7% | około 0,06% | około 80 MB | około 30 MB |
| Panel otwarty, poziomy w ruchu (`--demo`) | około 5,6% | około 0,47% | około 56 MB | około 17 MB |

Gdy poziomy się zmieniają, odrysowywane są tylko zmienione fragmenty, a nie całe okno; gdy w otwartym
panelu nic się nie porusza, nic nie jest rysowane.

Zestaw roboczy to w większości pliki systemu Windows i sterownika karty graficznej współdzielone z
innymi programami; pamięć należącą wyłącznie do EarRust pokazuje ostatnia kolumna. Wiersz `--demo`
zmierzono z fikcyjnymi urządzeniami, a muzykę w tym trybie generuje sam program; wynik nie obejmuje
kosztu odczytu poziomów prawdziwych urządzeń. Gdy w otwartym panelu coś się porusza, menedżer okien
systemu Windows (`dwm.exe`) też pracuje nieco więcej, o około 9% jednego rdzenia; po zamknięciu
panelu to również ustaje.

## 🔨 Budowanie ze źródeł

Aby zbudować i uruchomić program:

```powershell
cargo run --release -p earrust-app
```

[Opisane wyżej opcje](#-wypróbowanie-bez-ruszania-prawdziwych-urządzeń) podaje się po `--`:
`cargo run --release -p earrust-app -- --demo --show`.

Podczas pracy nad kodem:

```powershell
cargo build
cargo test
cargo clippy --workspace --all-targets -- -D warnings
```

GitHub Actions wykonuje te same kroki clippy i testów przy każdym wypchnięciu zmian (push).

## 💻 Wiersz polecenia

```powershell
cargo run -p earrust-cli -- list
cargo run -p earrust-cli -- app-volume discord 40
cargo run -p earrust-cli -- watch 30
```

Aby zobaczyć wszystkie polecenia, uruchom narzędzie bez argumentów.

## 🧩 Architektura

Wszystkie obiekty COM żyją w jednym wątku, którego właścicielem jest `AudioEngine`. Warstwa interfejsu
komunikuje się z silnikiem wyłącznie za pomocą zwykłych danych (`Snapshot`, `AudioEvent`), więc bibliotekę
interfejsu można wymienić bez ruszania rdzenia. Widmo jest obliczane w osobnym wątku ze strumienia loopback
urządzenia wyjściowego; strumień mikrofonu nigdy nie jest otwierany.

## 📊 Stan projektu

| Warstwa | Crate | Stan |
| --- | --- | --- |
| Silnik dźwięku (WASAPI) | `crates/earrust-core` | Działa |
| Widmo (loopback + FFT) | `crates/earrust-spectrum` | Działa |
| Wzmocnienie głośności (przechwycenie, wzmocnienie, ponowne odtworzenie) | `crates/earrust-boost` | Działa; sprawdzone na prawdziwym dźwięku tylko na jednym komputerze |
| Wykrywanie motywu Windows | `crates/earrust-theme` | Działa |
| Ikony i nazwy aplikacji | `crates/earrust-icons` | Działa |
| Aktualizacje (GitHub Releases) | `crates/earrust-update` | Działa, jeszcze nie sprawdzono na prawdziwej aktualizacji |
| Aplikacja w obszarze powiadomień (GPUI) | `crates/earrust-app` | Działa, testowana w codziennym użyciu |
| Narzędzie wiersza polecenia | `crates/earrust-cli` | Działa |

## 🙏 Podziękowania

Układ nieudokumentowanych interfejsów zasad dźwięku systemu Windows i logarytmiczna krzywa głośności
pochodzą, po adaptacji, z projektu [EarTrumpet](https://github.com/File-New-Project/EarTrumpet) na licencji MIT.

## 📄 Licencja

Copyright (C) 2026 JustGripex

EarRust jest wolnym oprogramowaniem: możesz go rozpowszechniać i/lub modyfikować na warunkach licencji GNU
Affero General Public License opublikowanej przez Free Software Foundation, w wersji 3 lub (według
własnego wyboru) dowolnej późniejszej. Program jest rozpowszechniany BEZ JAKIEJKOLWIEK GWARANCJI.
Szczegóły zawiera plik [LICENSE](../LICENSE).

<div align="center">
<br>
<sub>EarRust · Mikser głośności poszczególnych aplikacji dla systemu Windows · © 2026 JustGripex</sub>
</div>
