<div align="center">

<img src="../crates/earrust-app/assets/logo/app-icon.svg" width="112" height="112" alt="EarRust">

# EarRust

**Мікшер гучності для Windows з окремим регулюванням для кожної програми**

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
  <a href="#earrust"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/uk-active-dark.svg"><img src="../docs/images/languages/uk-active-light.svg" alt="Українська" height="32"></picture></a>
  <a href="README.ja.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ja-inactive-dark.svg"><img src="../docs/images/languages/ja-inactive-light.svg" alt="日本語" height="32"></picture></a>
  <a href="README.ko.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ko-inactive-dark.svg"><img src="../docs/images/languages/ko-inactive-light.svg" alt="한국어" height="32"></picture></a>
  <a href="README.zh-CN.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-CN-inactive-dark.svg"><img src="../docs/images/languages/zh-CN-inactive-light.svg" alt="简体中文" height="32"></picture></a>
  <a href="README.zh-TW.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-TW-inactive-dark.svg"><img src="../docs/images/languages/zh-TW-inactive-light.svg" alt="繁體中文" height="32"></picture></a>
</p>
<!-- languages:end -->

[![Останній випуск](https://img.shields.io/github/v/release/JustGripex/EarRust?label=%D0%BE%D1%81%D1%82%D0%B0%D0%BD%D0%BD%D1%96%D0%B9%20%D0%B2%D0%B8%D0%BF%D1%83%D1%81%D0%BA&color=2f80ed)](https://github.com/JustGripex/EarRust/releases/latest)
[![CI](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml)
[![Платформа: Windows 11](https://img.shields.io/badge/%D0%BF%D0%BB%D0%B0%D1%82%D1%84%D0%BE%D1%80%D0%BC%D0%B0-Windows%2011-0078D4)](#-завантаження)
[![Ліцензія: AGPL-3.0-or-later](https://img.shields.io/badge/%D0%BB%D1%96%D1%86%D0%B5%D0%BD%D0%B7%D1%96%D1%8F-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Можливості](#-можливості) · [Завантаження](#-завантаження) · [Параметри](#-параметри) · [Оновлення](#-оновлення) · [Продуктивність](#-продуктивність) · [Збирання з вихідного коду](#-збирання-з-вихідного-коду)

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../docs/images/flyout-en-dark.png">
    <img src="../docs/images/flyout-en-light.png" width="372" alt="Панель EarRust. Угорі пристрій виводу з гучністю 64% і спектром у реальному часі, під ним мікрофон, який використовує Discord. У списку програм — «Системні звуки», Discord, Microsoft Edge, Spotify і Visual Studio Code з вимкненим звуком, а в самому низу — Steam, звук якого спрямовано в навушники.">
  </picture>
</p>

EarRust — повторна реалізація, натхненна [EarTrumpet](https://github.com/File-New-Project/EarTrumpet) і написана з нуля мовою Rust.
Це один файл `earrust.exe` (близько 9 МБ): з невеликим інсталятором або в портативному вигляді.

## ✨ Можливості

<table>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/devices-uk-dark.svg"><img src="../docs/images/features/devices-uk-light.svg" width="372" alt="Малюнок картки виводу EarRust: відкривається список пристроїв, і Headphones стає пристроєм виводу за замовчуванням."></picture><br><b>Вибір пристроїв виводу та вводу одним клацанням</b><br>Клацніть пристрій у верхній частині картки, щоб відкрити список пристроїв; вибраний пристрій стає у Windows пристроєм за замовчуванням.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/routing-uk-dark.svg"><img src="../docs/images/features/routing-uk-light.svg" width="372" alt="Малюнок списку програм EarRust: звук Discord спрямовується в навушники, а решта програм лишається на динаміках."></picture><br><b>Вивід програми на інший пристрій</b><br>Кнопка в рядку або клацання правою кнопкою миші відкриває під рядком список пристроїв виводу; одне клацання спрямовує звук програми на вибраний пристрій, а пункт «Пристрій за замовчуванням» повертає його назад.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/spectrum-uk-dark.svg"><img src="../docs/images/features/spectrum-uk-light.svg" width="372" alt="Малюнок EarRust зі спектром у реальному часі поруч із гучністю та індикатором рівня в кожної програми, яка відтворює звук."></picture><br><b>Спектр у реальному часі</b><br>Картка виводу показує частоти звуку, який зараз відтворюється.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/theme-uk-dark.svg"><img src="../docs/images/features/theme-uk-light.svg" width="372" alt="Малюнок EarRust, де змінюються світлий режим, темний режим, інший колір акценту й висока контрастність."></picture><br><b>Дотримується теми Windows</b><br>Світлий і темний режими, колір акценту, контрастні теми й розмір тексту відстежуються наживо.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/settings-uk-dark.svg"><img src="../docs/images/features/settings-uk-light.svg" width="372" alt="Малюнок сторінки параметрів EarRust: відкривається список мов, і в ньому вибирається мова."></picture><br><b>Параметри просто в панелі</b><br>Анімація, запуск разом із Windows, мова й автоматична перевірка оновлень зібрані на одній сторінці.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/update-uk-dark.svg"><img src="../docs/images/features/update-uk-light.svg" width="372" alt="Малюнок картки оновлення EarRust: нову версію знайдено, завантажено й підготовлено до перезапуску."></picture><br><b>Оновлюється самостійно</b><br>Завантажує нову версію з GitHub Releases, перевіряє її та замінює власний файл.</td>
</tr>
</table>

<table>
<tr>
<td width="50%" valign="top"><b>Очікує в області сповіщень</b><br>Клацання піктограми відкриває панель; коліщатко миші над піктограмою змінює загальну гучність.</td>
<td width="50%" valign="top"><b>Гучність кожної програми</b><br>Повзунок, кнопка вимкнення звуку та індикатор рівня в реальному часі для кожної програми.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>Хто веде запис</b><br>Картка вводу показує програми, які використовують мікрофон (лише для інформації).</td>
<td width="50%" valign="top"><b>Анімація</b><br>Увімкнена за замовчуванням; її можна вимкнути в параметрах.</td>
</tr>
<tr>
<!-- languages: the list in crates/earrust-app/src/strings.rs -->
<td width="50%" valign="top"><b>14 мов інтерфейсу</b><br>English, Deutsch, Español, Français, Italiano, Polski, Português (Brasil), Türkçe, Русский, Українська, 日本語, 한국어, 简体中文 і 繁體中文. За замовчуванням використовується мова Windows.</td>
<td width="50%" valign="top"><b>Один файл</b><br>Інсталятор встановлює один файл <code>earrust.exe</code>; якщо не хочете нічого встановлювати, завантажте цей файл і запустіть.</td>
</tr>
</table>

<sub>Зображення в таблиці — малюнки, які скрипт створює з текстів і кольорів самої програми. Знімок екрана вгорі справжній: це англійський інтерфейс у режимі <code>--demo</code>, який показує вигадані пристрої та програми.</sub>

## 📦 Завантаження

Завантажте `EarRustSetup.exe` зі [сторінки останнього випуску](https://github.com/JustGripex/EarRust/releases/latest)
і двічі клацніть його. Інсталятор встановлює EarRust лише для вашого облікового запису в папку
`%LOCALAPPDATA%\Programs\EarRust`, додає його до меню «Пуск» і, якщо хочете, запускає разом із Windows.
Права адміністратора не потрібні. Після цього EarRust з'являється у Windows у розділі **Параметри > Програми >
Інстальовані програми**, де його можна видалити. Програму написано для Windows 11; у Windows 10 її не
випробувано.

Ні інсталятор, ні описаний нижче портативний файл не підписано, тому під час першого запуску Windows
SmartScreen може показати попередження. Якщо ви завантажили файл із наведеної вище сторінки, натисніть
**Докладніше**, а потім **Усе одно запустити**.

До кожного випуску додаються файли `EarRustSetup.exe.sha256` і `earrust.exe.sha256`. Щоб порівняти хеш
завантаженого файлу з відповідним із них:

```powershell
(Get-FileHash EarRustSetup.exe -Algorithm SHA256).Hash
```

### Без встановлення

Якщо ви не хочете нічого встановлювати, завантажте з тієї самої сторінки портативний файл `earrust.exe` і
запустіть. Покладіть його в папку, де він зможе лишатися постійно, адже оновлення замінюють його на місці,
а параметр «Запускати разом із Windows» запам'ятовує цей шлях. Щоб видалити програму, вимкніть «Запускати
разом із Windows», якщо цей параметр увімкнено, закрийте EarRust і видаліть файл.

### Видалення

Відкрийте у Windows **Параметри > Програми > Інстальовані програми** і видаліть EarRust. Ваші параметри
зберігаються, якщо не ввімкнути «Видалити й мої параметри». Запущена програма не може видалити саму себе,
тому в папці тимчасових файлів лишається один файл з назвою `EarRust-uninstall-<число>.exe`, доки його не
прибере Windows або наступне встановлення.

## 🧪 Як спробувати, не зачіпаючи справжні пристрої

```powershell
.\earrust.exe --demo --show
```

| Параметр | Що робить |
| --- | --- |
| `--demo` | Запускає програму з вигаданими пристроями та програмами |
| `--read-only` | Показує справжні пристрої, нічого не змінює |
| `--show` | Одразу відкриває панель |
| `--settings` | Відкриває сторінку параметрів |
| `--theme light\|dark`, `--accent #rrggbb`, `--high-contrast`, `--text-scale 2` | Фіксують вигляд |
| `--reduce-motion` | Вимикає анімацію |
| `--lang tr`, `--lang de`, `--lang zh-CN` … | Фіксує мову |
| `--install` | Відкриває вікно встановлення |
| `--uninstall` | Відкриває вікно видалення |
| `--quiet` | Разом із `--install` або `--uninstall`: виконує це без вікна; параметри завжди зберігаються |

Останні три параметри належать до інсталятора і змінюють встановлений EarRust. Копія, запущена з `--demo`
або `--read-only`, не пов'язана з EarRust, який працює у звичайному режимі; обидві можуть працювати
одночасно.

## 🔧 Параметри

Параметри зберігаються рядками вигляду `key = value` у файлі `%APPDATA%\EarRust\settings.ini`: `animations`,
`spectrum`, `volume_sound`, `boost`, `shortcut`, `language` і `check_updates`. Файл записується лише тоді, коли
змінюється параметр; нерозпізнані рядки зберігаються без змін. Параметр «Запускати разом із Windows» і
глобальне сполучення клавіш розташовані на сторінці параметрів. За замовчуванням сполучення не задано; воно
відкриває та закриває панель на моніторі з активним вікном, зокрема поверх ігор у повноекранному режимі без
рамок.

Параметр `boost` за замовчуванням вимкнено; його вмикає пункт «Підсилення гучності» на сторінці
параметрів. Коли його ввімкнено, гучність пристроїв виводу та програм на них можна піднімати до 200%;
мікрофони залишаються на 100%. У самій Windows рівня понад 100% немає, тому EarRust захоплює звук такої
програми, підсилює його й відтворює сам, з лімітером, який не дає гучним фрагментам спотворюватися.
Такий звук надходить на мить пізніше.

## 🔄 Оновлення

EarRust перевіряє [випуски цього репозиторію](https://github.com/JustGripex/EarRust/releases). Якщо є
новіша версія, програма завантажує її, перевіряє хеш SHA-256 і відомості про версію в самому файлі, а
потім замінює нею власний файл. Якщо нова версія не запускається належним чином, повертається
попередній файл. Автоматичну перевірку можна вимкнути в параметрах.

Порядок публікації випуску та правила, які більше ніколи не мають змінюватися, описано в
[docs/RELEASING.md](../docs/RELEASING.md).

## ⚡ Продуктивність

Виміряно на Ryzen 5 5600X (12 потоків) з екраном 143 Hz. Перший стовпець про процесор — відсоток від
одного ядра, другий — частка від усього процесора, яку показує Диспетчер завдань.

| Стан | Одне ядро | Увесь процесор (Диспетчер завдань) | Пам'ять (робочий набір) | Власна пам'ять (приватний робочий набір) |
| --- | --- | --- | --- | --- |
| В області сповіщень, панель жодного разу не відкривали | 0% | 0% | близько 20 МБ | близько 3 МБ |
| В області сповіщень, після відкриття й закриття панелі | 0% | 0% | близько 32 МБ | близько 5 МБ |
| Панель відкрита, тиша | близько 0,7% | близько 0,06% | близько 80 МБ | близько 30 МБ |
| Панель відкрита, рівні змінюються (`--demo`) | близько 5,6% | близько 0,47% | близько 56 МБ | близько 17 МБ |

Коли рівні змінюються, перемальовуються лише змінені частини, а не все вікно; поки у відкритій панелі
нічого не рухається, нічого не малюється.

Робочий набір складається здебільшого з файлів Windows і драйвера відеокарти, спільних з іншими
програмами; пам'ять, що належить лише EarRust, наведено в останньому стовпці. Рядок із `--demo` виміряно
на вигаданих пристроях, і музику в цьому режимі теж створює сама програма; витрати на читання рівнів
справжніх пристроїв сюди не входять. Поки у відкритій панелі щось рухається, диспетчер вікон Windows
(`dwm.exe`) теж працює трохи більше, приблизно на 9% одного ядра; із закриттям панелі припиняється і це.

## 🔨 Збирання з вихідного коду

Щоб зібрати й запустити програму:

```powershell
cargo run --release -p earrust-app
```

[Наведені вище параметри](#-як-спробувати-не-зачіпаючи-справжні-пристрої) вказуються після `--`:
`cargo run --release -p earrust-app -- --demo --show`.

Під час розробки:

```powershell
cargo build
cargo test
cargo clippy --workspace --all-targets -- -D warnings
```

GitHub Actions виконує ті самі кроки clippy і тестів після кожного надсилання змін (push).

## 💻 Командний рядок

```powershell
cargo run -p earrust-cli -- list
cargo run -p earrust-cli -- app-volume discord 40
cargo run -p earrust-cli -- watch 30
```

Щоб побачити всі команди, запустіть утиліту без аргументів.

## 🧩 Архітектура

Усі об'єкти COM живуть в одному потоці, яким володіє `AudioEngine`. Шар інтерфейсу спілкується з
рушієм лише через прості дані (`Snapshot`, `AudioEvent`), тому бібліотеку інтерфейсу можна замінити,
не торкаючись ядра. Спектр обчислюється в окремому потоці з loopback-потоку пристрою виводу; потік
мікрофона ніколи не відкривається.

## 📊 Стан

| Шар | Крейт | Стан |
| --- | --- | --- |
| Звуковий рушій (WASAPI) | `crates/earrust-core` | Працює |
| Спектр (loopback + FFT) | `crates/earrust-spectrum` | Працює |
| Підсилення гучності (захоплення, підсилення, повторне відтворення) | `crates/earrust-boost` | Працює; на справжньому звуці перевірено лише на одному пристрої |
| Визначення теми Windows | `crates/earrust-theme` | Працює |
| Піктограми й назви програм | `crates/earrust-icons` | Працює |
| Оновлення (GitHub Releases) | `crates/earrust-update` | Працює, на справжньому оновленні ще не перевірено |
| Програма в області сповіщень (GPUI) | `crates/earrust-app` | Працює, перевіряється в реальному використанні |
| Утиліта командного рядка | `crates/earrust-cli` | Працює |

## 🙏 Подяки

Структуру недокументованих інтерфейсів звукової політики Windows і логарифмічну криву гучності
адаптовано з проєкту [EarTrumpet](https://github.com/File-New-Project/EarTrumpet) (ліцензія MIT).

## 📄 Ліцензія

Copyright (C) 2026 JustGripex

EarRust — вільна програма: ви можете поширювати та/або змінювати її на умовах Загальної публічної
ліцензії GNU Affero (GNU Affero General Public License), опублікованої Фондом вільного програмного
забезпечення, версії 3 або (на ваш вибір) будь-якої пізнішої версії. Програма поширюється БЕЗ ЖОДНИХ
ГАРАНТІЙ. Докладніше див. у файлі [LICENSE](../LICENSE).

<div align="center">
<br>
<sub>EarRust · Мікшер гучності для Windows з окремим регулюванням для кожної програми · © 2026 JustGripex</sub>
</div>
