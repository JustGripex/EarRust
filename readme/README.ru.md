<div align="center">

<img src="../crates/earrust-app/assets/logo/app-icon.svg" width="112" height="112" alt="EarRust">

# EarRust

**Микшер громкости для Windows с отдельной настройкой каждого приложения**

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
  <a href="#earrust"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ru-active-dark.svg"><img src="../docs/images/languages/ru-active-light.svg" alt="Русский" height="32"></picture></a>
  <a href="README.uk.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/uk-inactive-dark.svg"><img src="../docs/images/languages/uk-inactive-light.svg" alt="Українська" height="32"></picture></a>
  <a href="README.ja.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ja-inactive-dark.svg"><img src="../docs/images/languages/ja-inactive-light.svg" alt="日本語" height="32"></picture></a>
  <a href="README.ko.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ko-inactive-dark.svg"><img src="../docs/images/languages/ko-inactive-light.svg" alt="한국어" height="32"></picture></a>
  <a href="README.zh-CN.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-CN-inactive-dark.svg"><img src="../docs/images/languages/zh-CN-inactive-light.svg" alt="简体中文" height="32"></picture></a>
  <a href="README.zh-TW.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-TW-inactive-dark.svg"><img src="../docs/images/languages/zh-TW-inactive-light.svg" alt="繁體中文" height="32"></picture></a>
</p>
<!-- languages:end -->

[![Последний выпуск](https://img.shields.io/github/v/release/JustGripex/EarRust?label=%D0%BF%D0%BE%D1%81%D0%BB%D0%B5%D0%B4%D0%BD%D0%B8%D0%B9%20%D0%B2%D1%8B%D0%BF%D1%83%D1%81%D0%BA&color=2f80ed)](https://github.com/JustGripex/EarRust/releases/latest)
[![CI](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml)
[![Платформа: Windows 11](https://img.shields.io/badge/%D0%BF%D0%BB%D0%B0%D1%82%D1%84%D0%BE%D1%80%D0%BC%D0%B0-Windows%2011-0078D4)](#-скачать)
[![Лицензия: AGPL-3.0-or-later](https://img.shields.io/badge/%D0%BB%D0%B8%D1%86%D0%B5%D0%BD%D0%B7%D0%B8%D1%8F-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Возможности](#-возможности) · [Скачать](#-скачать) · [Параметры](#-параметры) · [Обновления](#-обновления) · [Производительность](#-производительность) · [Сборка из исходного кода](#-сборка-из-исходного-кода)

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../docs/images/flyout-en-dark.png">
    <img src="../docs/images/flyout-en-light.png" width="372" alt="Панель EarRust. Вверху устройство вывода с громкостью 64 % и спектром в реальном времени, под ним микрофон, который использует Discord. В списке приложений — «Системные звуки», Discord, Microsoft Edge, Spotify и Visual Studio Code с отключенным звуком, а в самом низу — Steam, звук которого направлен в наушники.">
  </picture>
</p>

EarRust — повторная реализация, вдохновленная [EarTrumpet](https://github.com/File-New-Project/EarTrumpet) и написанная с нуля на Rust.
Это один файл `earrust.exe` (около 9 МБ): с небольшим установщиком или в переносимом виде.

## ✨ Возможности

<table>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/devices-ru-dark.svg"><img src="../docs/images/features/devices-ru-light.svg" width="372" alt="Рисунок карточки вывода EarRust: открывается список устройств, и Headphones становится устройством вывода по умолчанию."></picture><br><b>Выбор устройств вывода и ввода одним щелчком</b><br>Щелчок по устройству в верхней части карточки открывает список устройств; выбранное устройство становится в Windows устройством по умолчанию.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/routing-ru-dark.svg"><img src="../docs/images/features/routing-ru-light.svg" width="372" alt="Рисунок списка приложений EarRust: звук Discord направляется в наушники, а остальные приложения остаются на динамиках."></picture><br><b>Вывод приложения на другое устройство</b><br>Кнопка в строке или щелчок правой кнопкой мыши открывает под строкой список устройств вывода; один щелчок направляет звук приложения на выбранное устройство, а пункт «Устройство по умолчанию» возвращает его обратно.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/spectrum-ru-dark.svg"><img src="../docs/images/features/spectrum-ru-light.svg" width="372" alt="Рисунок EarRust со спектром в реальном времени рядом с громкостью и индикатором уровня у каждого приложения, которое воспроизводит звук."></picture><br><b>Спектр в реальном времени</b><br>Карточка вывода показывает частоты звука, который воспроизводится в данный момент.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/theme-ru-dark.svg"><img src="../docs/images/features/theme-ru-light.svg" width="372" alt="Рисунок EarRust, где сменяются светлый режим, темный режим, другой цвет элементов и высокая контрастность."></picture><br><b>Следует теме Windows</b><br>Светлый и темный режимы, цвет элементов, контрастные темы и размер текста отслеживаются на лету.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/settings-ru-dark.svg"><img src="../docs/images/features/settings-ru-light.svg" width="372" alt="Рисунок страницы параметров EarRust: открывается список языков, и в нем выбирается язык."></picture><br><b>Параметры прямо в панели</b><br>Анимация, запуск вместе с Windows, язык и автоматическая проверка обновлений собраны на одной странице.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/update-ru-dark.svg"><img src="../docs/images/features/update-ru-light.svg" width="372" alt="Рисунок карточки обновления EarRust: новая версия найдена, скачана и готова к перезапуску."></picture><br><b>Обновляет себя сама</b><br>Скачивает новую версию из GitHub Releases, проверяет ее и заменяет собственный файл.</td>
</tr>
</table>

<table>
<tr>
<td width="50%" valign="top"><b>Ожидает в области уведомлений</b><br>Щелчок по значку открывает панель; колесико мыши над значком меняет общую громкость.</td>
<td width="50%" valign="top"><b>Громкость каждого приложения</b><br>Ползунок, кнопка отключения звука и индикатор уровня в реальном времени для каждого приложения.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>Кто ведет запись</b><br>Карточка ввода показывает приложения, которые используют микрофон (только для сведения).</td>
<td width="50%" valign="top"><b>Анимация</b><br>Включена по умолчанию; ее можно отключить в параметрах.</td>
</tr>
<tr>
<!-- languages: the list in crates/earrust-app/src/strings.rs -->
<td width="50%" valign="top"><b>14 языков интерфейса</b><br>English, Deutsch, Español, Français, Italiano, Polski, Português (Brasil), Türkçe, Русский, Українська, 日本語, 한국어, 简体中文 и 繁體中文. По умолчанию используется язык Windows.</td>
<td width="50%" valign="top"><b>Один файл</b><br>Установщик устанавливает один файл <code>earrust.exe</code>; если устанавливать ничего не хочется, скачайте этот файл и запустите.</td>
</tr>
</table>

<sub>Изображения в таблице — рисунки, которые скрипт создает из текстов и цветов самого приложения. Снимок экрана вверху настоящий: это английский интерфейс в режиме <code>--demo</code>, в котором показываются вымышленные устройства и приложения.</sub>

## 📦 Скачать

Скачайте `EarRustSetup.exe` со [страницы последнего выпуска](https://github.com/JustGripex/EarRust/releases/latest)
и дважды щелкните его. Установщик устанавливает EarRust только для вашей учетной записи в папку
`%LOCALAPPDATA%\Programs\EarRust`, добавляет его в меню «Пуск» и, если хотите, запускает вместе с Windows.
Права администратора не нужны. После этого EarRust появляется в Windows в разделе **Параметры > Приложения >
Установленные приложения**, где его можно удалить. Программа написана для Windows 11; в Windows 10 не
проверялась.

Ни установщик, ни описанный ниже переносимый файл не подписаны, поэтому при первом запуске Windows
SmartScreen может показать предупреждение. Если вы скачали файл с указанной выше страницы, нажмите
**Подробнее**, а затем **Выполнить в любом случае**.

К каждому выпуску прилагаются файлы `EarRustSetup.exe.sha256` и `earrust.exe.sha256`. Чтобы сравнить хеш
скачанного файла с соответствующим из них:

```powershell
(Get-FileHash EarRustSetup.exe -Algorithm SHA256).Hash
```

### Без установки

Если вы не хотите ничего устанавливать, скачайте с той же страницы переносимый файл `earrust.exe` и
запустите. Поместите его в папку, где он сможет оставаться постоянно: обновления заменяют его на месте, а
параметр «Запускать вместе с Windows» запоминает этот путь. Чтобы удалить программу, отключите «Запускать
вместе с Windows», если этот параметр включен, закройте EarRust и удалите файл.

### Удаление

Откройте в Windows **Параметры > Приложения > Установленные приложения** и удалите EarRust. Ваши параметры
сохраняются, если не включить «Удалить и мои параметры». Работающая программа не может удалить саму себя,
поэтому в папке временных файлов остается один файл с именем `EarRust-uninstall-<число>.exe`, пока его не
уберет Windows или следующая установка.

## 🧪 Как попробовать, не затрагивая реальные устройства

```powershell
.\earrust.exe --demo --show
```

| Ключ | Что делает |
| --- | --- |
| `--demo` | Запускает программу с вымышленными устройствами и приложениями |
| `--read-only` | Показывает реальные устройства, ничего не меняет |
| `--show` | Сразу открывает панель |
| `--settings` | Открывает страницу параметров |
| `--theme light\|dark`, `--accent #rrggbb`, `--high-contrast`, `--text-scale 2` | Фиксируют внешний вид |
| `--reduce-motion` | Отключает анимацию |
| `--lang tr`, `--lang de`, `--lang zh-CN` … | Фиксирует язык |
| `--install` | Открывает окно установки |
| `--uninstall` | Открывает окно удаления |
| `--quiet` | Вместе с `--install` или `--uninstall`: выполняет это без окна; параметры всегда сохраняются |

Последние три ключа относятся к установщику и изменяют установленный EarRust. Копия, запущенная с
`--demo` или `--read-only`, не связана с EarRust, работающим в обычном режиме; обе могут работать
одновременно.

## 🔧 Параметры

Параметры хранятся строками вида `key = value` в файле `%APPDATA%\EarRust\settings.ini`: `animations`,
`spectrum`, `volume_sound`, `boost`, `shortcut`, `language` и `check_updates`. Файл записывается только при изменении
параметра; нераспознанные строки сохраняются без изменений. Параметр «Запускать вместе с Windows» и глобальное
сочетание клавиш находятся на странице параметров. По умолчанию сочетание не задано; оно открывает и закрывает
панель на мониторе с активным окном, в том числе поверх игр в полноэкранном режиме без рамки.

Параметр `boost` по умолчанию выключен; он включается пунктом «Усиление громкости» на странице
параметров. Когда он включен, громкость устройств вывода и приложений на них можно поднимать до 200 %;
микрофоны остаются на 100 %. В самой Windows уровня выше 100 % нет, поэтому EarRust захватывает звук
такого приложения, усиливает его и воспроизводит сам, с лимитером, который не дает громким фрагментам
искажаться. Такой звук приходит мгновением позже.

## 🔄 Обновления

EarRust проверяет [выпуски этого репозитория](https://github.com/JustGripex/EarRust/releases). Если
есть более новая версия, программа скачивает ее, проверяет хеш SHA-256 и сведения о версии в самом
файле, а затем заменяет ею собственный файл. Если новая версия не запускается должным образом, возвращается
прежний файл. Автоматическую проверку можно отключить в параметрах.

Порядок публикации выпуска и правила, которые больше никогда не должны меняться, описаны в
[docs/RELEASING.md](../docs/RELEASING.md).

## ⚡ Производительность

Измерено на Ryzen 5 5600X (12 потоков) с экраном 143 Hz. Первый столбец о процессоре — процент от одного
ядра, второй — доля от всего процессора, которую показывает Диспетчер задач.

| Состояние | Одно ядро | Весь процессор (Диспетчер задач) | Память (рабочий набор) | Собственная память (частный рабочий набор) |
| --- | --- | --- | --- | --- |
| В области уведомлений, панель ни разу не открывали | 0 % | 0 % | около 20 МБ | около 3 МБ |
| В области уведомлений, после открытия и закрытия панели | 0 % | 0 % | около 32 МБ | около 5 МБ |
| Панель открыта, тишина | около 0,7 % | около 0,06 % | около 80 МБ | около 30 МБ |
| Панель открыта, уровни меняются (`--demo`) | около 5,6 % | около 0,47 % | около 56 МБ | около 17 МБ |

При изменении уровней перерисовываются только изменившиеся части, а не все окно; пока в открытой панели
ничего не движется, ничего не рисуется.

Рабочий набор состоит в основном из файлов Windows и драйвера видеокарты, общих с другими программами;
память, которая принадлежит только EarRust, указана в последнем столбце. Строка с `--demo` измерена на
вымышленных устройствах, и музыку в этом режиме тоже создает сама программа; затраты на чтение уровней
настоящих устройств сюда не входят. Пока в открытой панели что-то движется, диспетчер окон Windows
(`dwm.exe`) тоже работает немного больше, примерно на 9 % одного ядра; с закрытием панели прекращается
и это.

## 🔨 Сборка из исходного кода

Чтобы собрать и запустить программу:

```powershell
cargo run --release -p earrust-app
```

[Перечисленные выше ключи](#-как-попробовать-не-затрагивая-реальные-устройства) указываются после `--`:
`cargo run --release -p earrust-app -- --demo --show`.

При разработке:

```powershell
cargo build
cargo test
cargo clippy --workspace --all-targets -- -D warnings
```

GitHub Actions выполняет те же шаги clippy и тестов при каждой отправке изменений (push).

## 💻 Командная строка

```powershell
cargo run -p earrust-cli -- list
cargo run -p earrust-cli -- app-volume discord 40
cargo run -p earrust-cli -- watch 30
```

Чтобы увидеть все команды, запустите утилиту без аргументов.

## 🧩 Архитектура

Все объекты COM живут в одном потоке, которым владеет `AudioEngine`. Слой интерфейса общается с
движком только через простые данные (`Snapshot`, `AudioEvent`), поэтому библиотеку интерфейса можно
заменить, не трогая ядро. Спектр вычисляется в отдельном потоке по loopback-потоку устройства вывода;
поток микрофона никогда не открывается.

## 📊 Состояние

| Слой | Крейт | Состояние |
| --- | --- | --- |
| Звуковой движок (WASAPI) | `crates/earrust-core` | Работает |
| Спектр (loopback + FFT) | `crates/earrust-spectrum` | Работает |
| Усиление громкости (захват, усиление, повторное воспроизведение) | `crates/earrust-boost` | Работает; на настоящем звуке проверено только на одном компьютере |
| Определение темы Windows | `crates/earrust-theme` | Работает |
| Значки и названия приложений | `crates/earrust-icons` | Работает |
| Обновления (GitHub Releases) | `crates/earrust-update` | Работает, на настоящем обновлении еще не проверено |
| Приложение в области уведомлений (GPUI) | `crates/earrust-app` | Работает, проверяется в реальном использовании |
| Утилита командной строки | `crates/earrust-cli` | Работает |

## 🙏 Благодарности

Структура недокументированных интерфейсов звуковой политики Windows и логарифмическая кривая громкости
заимствованы с изменениями из проекта [EarTrumpet](https://github.com/File-New-Project/EarTrumpet) (лицензия MIT).

## 📄 Лицензия

Copyright (C) 2026 JustGripex

EarRust — свободная программа: вы можете распространять и/или изменять ее на условиях Стандартной
общественной лицензии GNU Affero (GNU Affero General Public License), опубликованной Фондом свободного
программного обеспечения, версии 3 или (по вашему выбору) любой более поздней версии. Программа
распространяется БЕЗ КАКИХ-ЛИБО ГАРАНТИЙ. Подробности см. в файле [LICENSE](../LICENSE).

<div align="center">
<br>
<sub>EarRust · Микшер громкости для Windows с отдельной настройкой каждого приложения · © 2026 JustGripex</sub>
</div>
