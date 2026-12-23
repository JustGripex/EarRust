# EarRust

Windows için uygulama bazlı ses karıştırıcı. [EarTrumpet](https://github.com/File-New-Project/EarTrumpet)'ten
esinlenen, Rust ile sıfırdan yazılan bir yeniden uygulama.

## Durum

| Katman | Crate | Durum |
| --- | --- | --- |
| Ses motoru (WASAPI) | `crates/earrust-core` | Çalışıyor |
| Windows tema algılama | `crates/earrust-theme` | Çalışıyor |
| Uygulama simgeleri ve adları | `crates/earrust-icons` | Çalışıyor |
| Tepsi uygulaması (GPUI) | `crates/earrust-app` | Çalışıyor, gerçek kullanımda sınanıyor |
| Komut satırı aracı | `crates/earrust-cli` | Çalışıyor |

Motorun yapabildikleri: çalma cihazlarını ve üzerlerindeki uygulamaları listeleme, cihaz ve
uygulama bazında ses düzeyi / sessize alma, tepe (peak) ölçümü, varsayılan cihazı değiştirme,
bir uygulamayı belirli bir cihaza yönlendirme ve tüm bu değişiklikler için olay bildirimi.

Uygulama tepside bekler; simgeye tıklayınca açılan panel Windows'un açık/koyu modunu, vurgu
rengini ve karşıtlık temalarını canlı izler. Animasyonlar varsayılan olarak açıktır ve ayarlar
sayfasından kapatılabilir.

## Çalıştırma

```powershell
cargo run --release -p earrust-app
```

## Derleme

```powershell
cargo build
cargo test
```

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
kütüphanesi çekirdeğe dokunmadan değiştirilebilir.

## Teşekkür

Belgelenmemiş Windows ses politikası arayüzlerinin düzeni ve logaritmik ses eğrisi, MIT lisanslı
EarTrumpet projesinden uyarlanmıştır.

## Lisans

Copyright (C) 2026 JustGripex

EarRust özgür bir yazılımdır: Free Software Foundation tarafından yayımlanan GNU Affero Genel Kamu
Lisansı'nın 3. sürümü ya da (tercihinize bağlı olarak) daha sonraki bir sürümü koşulları altında
yeniden dağıtabilir ve değiştirebilirsiniz. Program HİÇBİR GARANTİ olmaksızın dağıtılmaktadır.
Ayrıntılar için [LICENSE](LICENSE) dosyasına bakın.
