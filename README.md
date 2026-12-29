<div align="center">

<img src="crates/earrust-app/assets/logo/app-icon.svg" width="112" height="112" alt="EarRust">

# EarRust

**Windows için uygulama bazlı ses karıştırıcı**

<!-- languages:start · written by docs/images/languages/generate.py -->
<p align="center">
  <a href="#earrust"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/tr-active-dark.svg"><img src="docs/images/languages/tr-active-light.svg" alt="Türkçe" height="32"></picture></a>
  <a href="readme/README.en.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/en-inactive-dark.svg"><img src="docs/images/languages/en-inactive-light.svg" alt="English" height="32"></picture></a>
  <a href="readme/README.de.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/de-inactive-dark.svg"><img src="docs/images/languages/de-inactive-light.svg" alt="Deutsch" height="32"></picture></a>
  <a href="readme/README.es.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/es-inactive-dark.svg"><img src="docs/images/languages/es-inactive-light.svg" alt="Español" height="32"></picture></a>
  <a href="readme/README.fr.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/fr-inactive-dark.svg"><img src="docs/images/languages/fr-inactive-light.svg" alt="Français" height="32"></picture></a>
  <a href="readme/README.it.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/it-inactive-dark.svg"><img src="docs/images/languages/it-inactive-light.svg" alt="Italiano" height="32"></picture></a>
  <a href="readme/README.pl.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/pl-inactive-dark.svg"><img src="docs/images/languages/pl-inactive-light.svg" alt="Polski" height="32"></picture></a>
  <br>
  <a href="readme/README.pt-BR.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/pt-BR-inactive-dark.svg"><img src="docs/images/languages/pt-BR-inactive-light.svg" alt="Português (Brasil)" height="32"></picture></a>
  <a href="readme/README.ru.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/ru-inactive-dark.svg"><img src="docs/images/languages/ru-inactive-light.svg" alt="Русский" height="32"></picture></a>
  <a href="readme/README.uk.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/uk-inactive-dark.svg"><img src="docs/images/languages/uk-inactive-light.svg" alt="Українська" height="32"></picture></a>
  <a href="readme/README.ja.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/ja-inactive-dark.svg"><img src="docs/images/languages/ja-inactive-light.svg" alt="日本語" height="32"></picture></a>
  <a href="readme/README.ko.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/ko-inactive-dark.svg"><img src="docs/images/languages/ko-inactive-light.svg" alt="한국어" height="32"></picture></a>
  <a href="readme/README.zh-CN.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/zh-CN-inactive-dark.svg"><img src="docs/images/languages/zh-CN-inactive-light.svg" alt="简体中文" height="32"></picture></a>
  <a href="readme/README.zh-TW.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/zh-TW-inactive-dark.svg"><img src="docs/images/languages/zh-TW-inactive-light.svg" alt="繁體中文" height="32"></picture></a>
</p>
<!-- languages:end -->

[![Son sürüm](https://img.shields.io/github/v/release/JustGripex/EarRust?label=son%20s%C3%BCr%C3%BCm&color=2f80ed)](https://github.com/JustGripex/EarRust/releases/latest)
[![CI](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml)
[![Platform: Windows 11](https://img.shields.io/badge/platform-Windows%2011-0078D4)](#indirme)
[![Lisans: AGPL-3.0-or-later](https://img.shields.io/badge/lisans-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](LICENSE)

[Neler yapar](#-neler-yapar) · [İndirme](#indirme) · [Ayarlar](#-ayarlar) · [Güncelleme](#-güncelleme) · [Performans](#-performans) · [Kaynaktan derleme](#-kaynaktan-derleme)

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/flyout-tr-dark.png">
    <img src="docs/images/flyout-tr-light.png" width="372" alt="EarRust paneli. Üstte sesi %64 olan çıkış cihazı ve canlı spektrum, altında Discord'un kullandığı mikrofon. Uygulama listesinde Sistem Sesleri, Discord, Microsoft Edge, Spotify ve sessize alınmış Visual Studio Code; en altta kulaklığa yönlendirilmiş Steam.">
  </picture>
</p>

[EarTrumpet](https://github.com/File-New-Project/EarTrumpet)'ten esinlenen, Rust ile sıfırdan
yazılan bir yeniden uygulama. Tek bir `earrust.exe` (yaklaşık 9 MB); ister küçük bir
kurulumla, ister taşınabilir dosya olarak.

## ✨ Neler yapar

<table>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/features/devices-tr-dark.svg"><img src="docs/images/features/devices-tr-light.svg" width="372" alt="EarRust&#x27;ın çıkış kartının çizimi: cihaz listesi açılıyor ve Headphones varsayılan çıkış oluyor."></picture><br><b>Çıkış ve giriş tek tıkla seçilir</b><br>Kartın üstündeki cihaza tıklayınca cihaz listesi açılır, seçilen cihaz Windows'un varsayılanı olur.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/features/routing-tr-dark.svg"><img src="docs/images/features/routing-tr-light.svg" width="372" alt="EarRust&#x27;ın uygulama listesinin çizimi: Discord kulaklığa gönderiliyor, diğer uygulamalar hoparlörde kalıyor."></picture><br><b>Uygulamayı başka cihaza yönlendirme</b><br>Satırdaki düğme ya da sağ tık, çıkış cihazlarının listesini satırın altında açar; tek tıkla uygulamanın sesi o cihaza gider, "Varsayılanı izle" ile geri döner.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/features/spectrum-tr-dark.svg"><img src="docs/images/features/spectrum-tr-light.svg" width="372" alt="EarRust çizimi: ses düzeyinin yanında canlı spektrum ve çalan her uygulamada bir seviye göstergesi."></picture><br><b>Canlı spektrum</b><br>Çıkış kartı, o an çalan sesin frekans dağılımını gösterir.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/features/theme-tr-dark.svg"><img src="docs/images/features/theme-tr-light.svg" width="372" alt="EarRust çizimi: açık tema, koyu tema, başka bir vurgu rengi ve yüksek karşıtlık arasında geçiş."></picture><br><b>Windows temasına uyar</b><br>Açık/koyu mod, vurgu rengi, karşıtlık temaları ve metin boyutu canlı izlenir.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/features/settings-tr-dark.svg"><img src="docs/images/features/settings-tr-light.svg" width="372" alt="EarRust&#x27;ın ayarlar sayfasının çizimi: dil listesi açılıyor ve bir dil seçiliyor."></picture><br><b>Ayarlar panelin içinde</b><br>Animasyonlar, Windows ile başlatma, dil ve otomatik güncelleme denetimi tek sayfadadır.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/features/update-tr-dark.svg"><img src="docs/images/features/update-tr-light.svg" width="372" alt="EarRust&#x27;ın güncelleme kartının çizimi: yeni sürüm bulunuyor, indiriliyor ve yeniden başlatmaya hazır hâle geliyor."></picture><br><b>Kendini günceller</b><br>Yeni sürümü GitHub Releases'ten indirir, doğrular ve kendini değiştirir.</td>
</tr>
</table>

<table>
<tr>
<td width="50%" valign="top"><b>Tepside bekler</b><br>Simgeye tıklayınca panel açılır; simgenin üzerinde tekerlek ana sesi değiştirir.</td>
<td width="50%" valign="top"><b>Uygulama bazında ses</b><br>Her uygulama için kaydırıcı, sessize alma ve canlı seviye göstergesi.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>Kim kayıt yapıyor</b><br>Giriş kartı mikrofonu kullanan uygulamaları gösterir (yalnızca bilgi).</td>
<td width="50%" valign="top"><b>Animasyonlar</b><br>Varsayılan olarak açıktır, ayarlardan kapatılabilir.</td>
</tr>
<tr>
<!-- languages: the list in crates/earrust-app/src/strings.rs -->
<td width="50%" valign="top"><b>14 arayüz dili</b><br>English, Deutsch, Español, Français, Italiano, Polski, Português (Brasil), Türkçe, Русский, Українська, 日本語, 한국어, 简体中文 ve 繁體中文. Varsayılan olarak Windows'un dilini kullanır.</td>
<td width="50%" valign="top"><b>Tek dosya</b><br>Kurulum tek bir <code>earrust.exe</code> yerleştirir; kurmak istemezseniz o dosyayı indirip çalıştırmak yeterlidir.</td>
</tr>
</table>

<sub>Tablodaki görseller, bir betiğin uygulamanın kendi metinlerinden ve renklerinden ürettiği çizimlerdir. En üstteki ekran görüntüsü gerçektir; uydurma cihazlar ve uygulamalar gösteren <code>--demo</code> kipinde alındı.</sub>

<a id="indirme"></a>

## 📦 İndirme

[Son sürümün sayfasından](https://github.com/JustGripex/EarRust/releases/latest) `EarRustSetup.exe`
dosyasını indirip çift tıklayın. Kurulum, EarRust'ı yalnızca sizin kullanıcı hesabınız için
`%LOCALAPPDATA%\Programs\EarRust` klasörüne kurar, Başlat menüsüne ekler ve isterseniz Windows ile
başlatır. Yönetici hakları gerekmez. EarRust, Windows'ta **Ayarlar > Uygulamalar > Yüklü uygulamalar**
listesinde görünür ve oradan kaldırılabilir. Windows 11 için yazıldı; Windows 10'da denenmedi.

Kurulum dosyası da aşağıdaki taşınabilir dosya da imzalı değildir, bu yüzden ilk çalıştırmada Windows
SmartScreen uyarı gösterebilir. Dosyayı yukarıdaki sayfadan indirdiyseniz **Ek bilgi**'ye, ardından
**Yine de çalıştır**'a tıklayın.

Her sürümün yanında `EarRustSetup.exe.sha256` ve `earrust.exe.sha256` dosyaları bulunur. İndirdiğiniz
dosyanın özetini onunla karşılaştırmak için:

```powershell
(Get-FileHash EarRustSetup.exe -Algorithm SHA256).Hash
```

### Kurmadan kullanma

Bir şey kurmak istemiyorsanız aynı sayfadan taşınabilir `earrust.exe` dosyasını indirip çalıştırın.
Dosyayı kalıcı duracağı bir klasöre koyun, çünkü güncellemeler dosyayı olduğu yerde değiştirir ve
"Windows ile başlat" o yolu kaydeder. Kaldırmak için "Windows ile başlat" açıksa kapatın, EarRust'tan
çıkın ve dosyayı silin.

### Kaldırma

Windows'ta **Ayarlar > Uygulamalar > Yüklü uygulamalar** bölümünü açıp EarRust'ı kaldırın. "Ayarlarımı da
sil" seçeneğini açmadığınız sürece ayarlarınız korunur. Çalışan bir program kendini silemediği için
geçici dosyalar klasöründe `EarRust-uninstall-<sayı>.exe` adlı tek bir dosya kalır; onu Windows zamanla
ya da bir sonraki kurulum siler.

## 🧪 Gerçek cihazlara dokunmadan deneme

```powershell
.\earrust.exe --demo --show
```

| Seçenek | Ne yapar |
| --- | --- |
| `--demo` | Uydurma cihazlar ve uygulamalarla çalışır |
| `--read-only` | Gerçek cihazları gösterir, hiçbir şeyi değiştirmez |
| `--show` | Paneli hemen açar |
| `--settings` | Ayarlar sayfasını açar |
| `--theme light\|dark`, `--accent #rrggbb`, `--high-contrast`, `--text-scale 2` | Görünümü sabitler |
| `--reduce-motion` | Animasyonları kapatır |
| `--lang tr`, `--lang de`, `--lang zh-CN` … | Dili sabitler |
| `--install` | Kurulum penceresini açar |
| `--uninstall` | Kaldırma penceresini açar |
| `--quiet` | `--install` ya da `--uninstall` ile birlikte: işi pencere açmadan yapar; ayarlar her zaman korunur |

Son üç seçenek kuruluma aittir ve kurulu EarRust'ı değiştirir. `--demo` ya da `--read-only` ile
başlayan kopya, asıl çalışan EarRust'tan ayrı sayılır; ikisi yan yana çalışabilir.

## 🔧 Ayarlar

Ayarlar `%APPDATA%\EarRust\settings.ini` dosyasında `anahtar = değer` satırları olarak durur:
`animations`, `spectrum`, `volume_sound`, `boost`, `shortcut`, `language` ve `check_updates`. Dosya yalnızca
bir ayar değiştirildiğinde yazılır; tanınmayan satırlar olduğu gibi korunur. "Windows ile başlat" ve
genel klavye kısayolu ayarlar sayfasındadır. Kısayol varsayılan olarak atanmamıştır; paneli etkin
pencerenin bulunduğu monitörde açıp kapatır, çerçevesiz tam ekran oyunların üzerinde de çalışır.

`boost` varsayılan olarak kapalıdır; ayarlar sayfasındaki "Ses güçlendirme" ile açılır. Açıkken çıkış
cihazlarının ve bu cihazlardaki uygulamaların sesi %200'e kadar yükseltilebilir; mikrofonlar %100'de
kalır. Windows'un kendisinde %100'ün üzerinde bir düzey yoktur; bu yüzden EarRust böyle bir uygulamanın
sesini yakalar, güçlendirir ve kendisi çalar. Bir sınırlayıcı, yüksek sesli bölümlerin bozulmasını önler.
Bu ses bir an gecikmeli ve stereo olarak duyulur.

## 🔄 Güncelleme

EarRust [bu deponun sürümlerini](https://github.com/JustGripex/EarRust/releases) denetler. Daha yeni
bir sürüm varsa indirir, SHA-256 özetini ve dosyanın kendi sürüm bilgisini doğrular, sonra kendi
yerine koyar. Yeni sürüm düzgün başlamazsa eski dosya geri gelir. Otomatik denetim ayarlardan
kapatılabilir.

Sürüm yayımlama adımları ve bir daha değiştirilmemesi gereken kurallar
[docs/RELEASING.md](docs/RELEASING.md) dosyasındadır.

## ⚡ Performans

Ryzen 5 5600X (12 iş parçacığı), 143 Hz ekranda ölçüldü. İşlemci sütunlarından ilki tek bir çekirdeğin
yüzdesidir; ikincisi Görev Yöneticisi'nin gösterdiği, işlemcinin tamamına göre paydır.

| Durum | Tek çekirdek | İşlemcinin tamamı (Görev Yöneticisi) | Bellek (çalışma kümesi) | Kendine ait bellek (özel çalışma kümesi) |
| --- | --- | --- | --- | --- |
| Tepside, panel hiç açılmadı | %0 | %0 | yaklaşık 20 MB | yaklaşık 3 MB |
| Tepside, panel açılıp kapatıldıktan sonra | %0 | %0 | yaklaşık 32 MB | yaklaşık 5 MB |
| Panel açık, sessiz | yaklaşık %0,7 | yaklaşık %0,06 | yaklaşık 80 MB | yaklaşık 30 MB |
| Panel açık, seviyeler hareketli (`--demo`) | yaklaşık %5,6 | yaklaşık %0,47 | yaklaşık 56 MB | yaklaşık 17 MB |

Seviyeler değişirken pencerenin tamamı değil, yalnızca değişen parçalar yeniden çizilir; açık panelde
hiçbir şey hareket etmiyorsa hiçbir şey çizilmez.

Çalışma kümesinin çoğu Windows'un ve ekran kartı sürücüsünün başka programlarla paylaşılan dosyalarıdır;
uygulamanın yalnızca kendine ait belleği son sütundadır. `--demo` satırı uydurma cihazlarla ölçüldü ve
müziğini de kendi üretir; gerçek cihazların seviyesini okumanın maliyetini içermez. Açık panelde bir şey
hareket ederken Windows'un pencere yöneticisi (`dwm.exe`) de bir çekirdeğin yaklaşık %9'u kadar ek
çalışır; panel kapanınca bu da biter.

## 🔨 Kaynaktan derleme

Derleyip çalıştırmak için:

```powershell
cargo run --release -p earrust-app
```

[Yukarıdaki seçenekler](#-gerçek-cihazlara-dokunmadan-deneme) `--` işaretinden sonra yazılır:
`cargo run --release -p earrust-app -- --demo --show`.

Geliştirirken:

```powershell
cargo build
cargo test
cargo clippy --workspace --all-targets -- -D warnings
```

Her gönderimde GitHub Actions aynı clippy ve test adımlarını çalıştırır.

## 💻 Komut satırı

```powershell
cargo run -p earrust-cli -- list
cargo run -p earrust-cli -- app-volume discord 40
cargo run -p earrust-cli -- watch 30
```

Tüm komutlar için aracı argümansız çalıştırın.

## 🧩 Mimari

Tüm COM nesneleri `AudioEngine`'in sahip olduğu tek bir iş parçacığında yaşar. Arayüz katmanı
motorla yalnızca düz veri (`Snapshot`, `AudioEvent`) üzerinden konuşur; bu sayede arayüz
kütüphanesi çekirdeğe dokunmadan değiştirilebilir. Spektrum kendi iş parçacığında, çıkış cihazının
loopback akışından hesaplanır; mikrofon akışı hiç açılmaz.

## 📊 Durum

| Katman | Crate | Durum |
| --- | --- | --- |
| Ses motoru (WASAPI) | `crates/earrust-core` | Çalışıyor |
| Spektrum (loopback + FFT) | `crates/earrust-spectrum` | Çalışıyor |
| Ses güçlendirme (yakala, yükselt, yeniden çal) | `crates/earrust-boost` | Yazıldı, gerçek seste henüz sınanmadı |
| Windows tema algılama | `crates/earrust-theme` | Çalışıyor |
| Uygulama simgeleri ve adları | `crates/earrust-icons` | Çalışıyor |
| Güncelleme (GitHub Releases) | `crates/earrust-update` | Çalışıyor, gerçek bir güncellemeyle henüz sınanmadı |
| Tepsi uygulaması (GPUI) | `crates/earrust-app` | Çalışıyor, gerçek kullanımda sınanıyor |
| Komut satırı aracı | `crates/earrust-cli` | Çalışıyor |

## 🙏 Teşekkür

Belgelenmemiş Windows ses politikası arayüzlerinin düzeni ve logaritmik ses eğrisi, MIT lisanslı
[EarTrumpet](https://github.com/File-New-Project/EarTrumpet) projesinden uyarlanmıştır.

## 📄 Lisans

Copyright (C) 2026 JustGripex

EarRust özgür bir yazılımdır: Free Software Foundation tarafından yayımlanan GNU Affero Genel Kamu
Lisansı'nın 3. sürümü ya da (tercihinize bağlı olarak) daha sonraki bir sürümü koşulları altında
yeniden dağıtabilir ve değiştirebilirsiniz. Program HİÇBİR GARANTİ olmaksızın dağıtılmaktadır.
Ayrıntılar için [LICENSE](LICENSE) dosyasına bakın.

<div align="center">
<br>
<sub>EarRust · Windows için uygulama bazlı ses karıştırıcı · © 2026 JustGripex</sub>
</div>
