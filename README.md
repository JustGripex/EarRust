# EarRust

Windows için uygulama bazlı ses karıştırıcı. [EarTrumpet](https://github.com/File-New-Project/EarTrumpet)'ten
esinlenen, Rust ile sıfırdan yazılan bir yeniden uygulama. Tek bir taşınabilir `earrust.exe`
(yaklaşık 8 MB), kurulum gerektirmez.

## Neler yapar

- **Tepside bekler.** Simgeye tıklayınca panel açılır; simgenin üzerinde tekerlek ana sesi değiştirir.
- **Çıkış ve giriş tek tıkla seçilir.** Kartın üstündeki cihaza tıklayınca cihaz listesi açılır,
  seçilen cihaz Windows'un varsayılanı olur.
- **Uygulama bazında ses.** Her uygulama için kaydırıcı, sessize alma ve canlı seviye göstergesi.
- **Uygulamayı başka cihaza yönlendirme.** Satırdaki düğme ya da sağ tık, çıkış cihazlarının
  listesini satırın altında açar; tek tıkla uygulamanın sesi o cihaza gider, "Varsayılanı izle"
  ile geri döner.
- **Canlı spektrum.** Çıkış kartı, o an çalan sesin frekans dağılımını gösterir.
- **Kim kayıt yapıyor.** Giriş kartı mikrofonu kullanan uygulamaları gösterir (yalnızca bilgi).
- **Windows temasına uyar.** Açık/koyu mod, vurgu rengi, karşıtlık temaları ve metin boyutu canlı izlenir.
- **Animasyonlar** varsayılan olarak açıktır, ayarlardan kapatılabilir.
- **Kendini günceller.** Yeni sürümü GitHub Releases'ten indirir, doğrular ve kendini değiştirir.
- **Türkçe ve İngilizce.** Varsayılan olarak Windows'un dilini kullanır.

## İndirme

[Son sürümün sayfasından](https://github.com/JustGripex/EarRust/releases/latest) `earrust.exe`
dosyasını indirip çalıştırın. Kurulum yoktur; dosyayı kalıcı duracağı bir klasöre koyun, çünkü
güncellemeler dosyayı olduğu yerde değiştirir ve "Windows ile başlat" o yolu kaydeder. Windows 11
için yazıldı; Windows 10'da denenmedi. Dosya imzalı değildir, bu yüzden ilk çalıştırmada Windows
SmartScreen uyarı gösterebilir.

Her sürümün yanında `earrust.exe.sha256` dosyası bulunur:

```powershell
(Get-FileHash earrust.exe -Algorithm SHA256).Hash
```

## Durum

| Katman | Crate | Durum |
| --- | --- | --- |
| Ses motoru (WASAPI) | `crates/earrust-core` | Çalışıyor |
| Spektrum (loopback + FFT) | `crates/earrust-spectrum` | Çalışıyor |
| Windows tema algılama | `crates/earrust-theme` | Çalışıyor |
| Uygulama simgeleri ve adları | `crates/earrust-icons` | Çalışıyor |
| Güncelleme (GitHub Releases) | `crates/earrust-update` | Çalışıyor, gerçek bir güncellemeyle henüz sınanmadı |
| Tepsi uygulaması (GPUI) | `crates/earrust-app` | Çalışıyor, gerçek kullanımda sınanıyor |
| Komut satırı aracı | `crates/earrust-cli` | Çalışıyor |

## Kaynaktan çalıştırma

```powershell
cargo run --release -p earrust-app
```

Gerçek cihazlara dokunmadan denemek için:

| Seçenek | Ne yapar |
| --- | --- |
| `--demo` | Uydurma cihazlar ve uygulamalarla çalışır |
| `--read-only` | Gerçek cihazları gösterir, hiçbir şeyi değiştirmez |
| `--show` | Paneli hemen açar |
| `--settings` | Ayarlar sayfasını açar |
| `--theme light\|dark`, `--accent #rrggbb`, `--high-contrast`, `--text-scale 2` | Görünümü sabitler |
| `--reduce-motion` | Animasyonları kapatır |
| `--lang tr\|en` | Dili sabitler |

Bu seçeneklerle başlayan kopya, asıl çalışan EarRust'tan ayrı sayılır; ikisi yan yana çalışabilir.

## Ayarlar

Ayarlar `%APPDATA%\EarRust\settings.ini` dosyasında `anahtar = değer` satırları olarak durur:
`animations`, `language` ve `check_updates`. Dosya yalnızca bir ayar değiştirildiğinde yazılır;
tanınmayan satırlar olduğu gibi korunur. "Windows ile başlat" seçeneği ayarlar sayfasındadır.

## Güncelleme

EarRust [bu deponun sürümlerini](https://github.com/JustGripex/EarRust/releases) denetler. Daha yeni
bir sürüm varsa indirir, SHA-256 özetini ve dosyanın kendi sürüm bilgisini doğrular, sonra kendi
yerine koyar. Yeni sürüm düzgün başlamazsa eski dosya geri gelir. Otomatik denetim ayarlardan
kapatılabilir.

Sürüm yayımlama adımları ve bir daha değiştirilmemesi gereken kurallar
[docs/RELEASING.md](docs/RELEASING.md) dosyasındadır.

## Performans

Ryzen 5 5600X, 143 Hz ekranda ölçüldü; bir çekirdeğin yüzdesi:

| Durum | İşlemci | Bellek |
| --- | --- | --- |
| Tepside, panel kapalı | %0 | 17–20 MB |
| Panel açık, sessiz | yaklaşık %1,3 | yaklaşık 79 MB |
| Panel açık, spektrum hareketli (`--demo`) | yaklaşık %5,8 | yaklaşık 56 MB |

Seviyeler değişirken pencerenin tamamı değil, yalnızca değişen parçalar yeniden çizilir; yapacak iş
olmayan ekran kareleri atlanır.

## Derleme

```powershell
cargo build
cargo test
cargo clippy --workspace --all-targets -- -D warnings
```

Her gönderimde GitHub Actions aynı clippy ve test adımlarını çalıştırır.

## Komut satırı

```powershell
cargo run -p earrust-cli -- list
cargo run -p earrust-cli -- app-volume discord 40
cargo run -p earrust-cli -- watch 30
```

Tüm komutlar için aracı argümansız çalıştırın.

## Mimari

Tüm COM nesneleri `AudioEngine`'in sahip olduğu tek bir iş parçacığında yaşar. Arayüz katmanı
motorla yalnızca düz veri (`Snapshot`, `AudioEvent`) üzerinden konuşur; bu sayede arayüz
kütüphanesi çekirdeğe dokunmadan değiştirilebilir. Spektrum kendi iş parçacığında, çıkış cihazının
loopback akışından hesaplanır; mikrofon akışı hiç açılmaz.

## Teşekkür

Belgelenmemiş Windows ses politikası arayüzlerinin düzeni ve logaritmik ses eğrisi, MIT lisanslı
EarTrumpet projesinden uyarlanmıştır.

## Lisans

Copyright (C) 2026 JustGripex

EarRust özgür bir yazılımdır: Free Software Foundation tarafından yayımlanan GNU Affero Genel Kamu
Lisansı'nın 3. sürümü ya da (tercihinize bağlı olarak) daha sonraki bir sürümü koşulları altında
yeniden dağıtabilir ve değiştirebilirsiniz. Program HİÇBİR GARANTİ olmaksızın dağıtılmaktadır.
Ayrıntılar için [LICENSE](LICENSE) dosyasına bakın.
