<div align="center">

<img src="../crates/earrust-app/assets/logo/app-icon.svg" width="112" height="112" alt="EarRust">

# EarRust

**Mixer del volume delle singole app per Windows**

<!-- languages:start · written by docs/images/languages/generate.py -->
<p align="center">
  <a href="../README.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/tr-inactive-dark.svg"><img src="../docs/images/languages/tr-inactive-light.svg" alt="Türkçe" height="32"></picture></a>
  <a href="README.en.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/en-inactive-dark.svg"><img src="../docs/images/languages/en-inactive-light.svg" alt="English" height="32"></picture></a>
  <a href="README.de.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/de-inactive-dark.svg"><img src="../docs/images/languages/de-inactive-light.svg" alt="Deutsch" height="32"></picture></a>
  <a href="README.es.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/es-inactive-dark.svg"><img src="../docs/images/languages/es-inactive-light.svg" alt="Español" height="32"></picture></a>
  <a href="README.fr.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/fr-inactive-dark.svg"><img src="../docs/images/languages/fr-inactive-light.svg" alt="Français" height="32"></picture></a>
  <a href="#earrust"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/it-active-dark.svg"><img src="../docs/images/languages/it-active-light.svg" alt="Italiano" height="32"></picture></a>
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

[![Ultima versione](https://img.shields.io/github/v/release/JustGripex/EarRust?label=ultima%20versione&color=2f80ed)](https://github.com/JustGripex/EarRust/releases/latest)
[![CI](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml)
[![Piattaforma: Windows 11](https://img.shields.io/badge/piattaforma-Windows%2011-0078D4)](#-download)
[![Licenza: AGPL-3.0-or-later](https://img.shields.io/badge/licenza-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Funzionalità](#-funzionalità) · [Download](#-download) · [Impostazioni](#-impostazioni) · [Aggiornamenti](#-aggiornamenti) · [Prestazioni](#-prestazioni) · [Compilare dal codice sorgente](#-compilare-dal-codice-sorgente)

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../docs/images/flyout-en-dark.png">
    <img src="../docs/images/flyout-en-light.png" width="372" alt="Il pannello di EarRust. In alto il dispositivo di output al 64% con uno spettro in tempo reale; sotto, il microfono che Discord sta usando. L'elenco delle app mostra Suoni di sistema, Discord, Microsoft Edge, Spotify e Visual Studio Code con l'audio disattivato; in fondo Steam, inviato alle cuffie.">
  </picture>
</p>

Una reimplementazione ispirata a [EarTrumpet](https://github.com/File-New-Project/EarTrumpet), scritta
da zero in Rust. Un unico `earrust.exe` (circa 9 MB), con un piccolo programma di installazione o
come file portatile.

## ✨ Funzionalità

<table>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/devices-it-dark.svg"><img src="../docs/images/features/devices-it-light.svg" width="372" alt="Disegno della scheda di output di EarRust: si apre l&#x27;elenco dei dispositivi e Headphones diventa l&#x27;output predefinito."></picture><br><b>Scegli output e input con un clic</b><br>Un clic sul dispositivo in cima a una scheda apre l'elenco dei dispositivi; quello che scegli diventa il predefinito di Windows.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/routing-it-dark.svg"><img src="../docs/images/features/routing-it-light.svg" width="372" alt="Disegno dell&#x27;elenco delle app di EarRust: Discord viene inviato alle cuffie, mentre le altre app restano sugli altoparlanti."></picture><br><b>Invia un'app a un altro dispositivo</b><br>Il pulsante nella riga, o un clic destro, apre l'elenco dei dispositivi di output sotto la riga; un clic invia l'audio dell'app a quel dispositivo e "Usa l'output predefinito" lo riporta indietro.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/spectrum-it-dark.svg"><img src="../docs/images/features/spectrum-it-light.svg" width="372" alt="Disegno di EarRust con uno spettro in tempo reale accanto al volume e un indicatore di livello per ogni app in riproduzione."></picture><br><b>Spettro in tempo reale</b><br>La scheda di output mostra le frequenze del suono in riproduzione.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/theme-it-dark.svg"><img src="../docs/images/features/theme-it-light.svg" width="372" alt="Disegno di EarRust che passa dalla modalità chiara a quella scura, a un altro colore principale e al contrasto elevato."></picture><br><b>Segue il tema di Windows</b><br>Modalità chiara o scura, colore principale, temi a contrasto e dimensioni del testo vengono seguiti in tempo reale.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/settings-it-dark.svg"><img src="../docs/images/features/settings-it-light.svg" width="372" alt="Disegno della pagina delle impostazioni di EarRust: si apre l&#x27;elenco delle lingue e viene scelta una lingua."></picture><br><b>Impostazioni dentro il pannello</b><br>Le animazioni, l'avvio con Windows, la lingua e la verifica automatica degli aggiornamenti sono in un'unica pagina.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/update-it-dark.svg"><img src="../docs/images/features/update-it-light.svg" width="372" alt="Disegno della scheda di aggiornamento di EarRust: una nuova versione viene trovata, scaricata ed è pronta per il riavvio."></picture><br><b>Si aggiorna da solo</b><br>Scarica la nuova versione da GitHub Releases, la verifica e sostituisce sé stesso.</td>
</tr>
</table>

<table>
<tr>
<td width="50%" valign="top"><b>Resta nell'area di notifica</b><br>Un clic sull'icona apre il pannello; la rotellina del mouse sull'icona cambia il volume principale.</td>
<td width="50%" valign="top"><b>Volume per ogni app</b><br>Un dispositivo di scorrimento, un pulsante per disattivare l'audio e un indicatore di livello in tempo reale per ogni app.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>Chi sta registrando</b><br>La scheda di input mostra le app che stanno usando il microfono (solo a titolo informativo).</td>
<td width="50%" valign="top"><b>Animazioni</b><br>Attive per impostazione predefinita; si possono disattivare nelle impostazioni.</td>
</tr>
<tr>
<!-- languages: the list in crates/earrust-app/src/strings.rs -->
<td width="50%" valign="top"><b>14 lingue dell'interfaccia</b><br>English, Deutsch, Español, Français, Italiano, Polski, Português (Brasil), Türkçe, Русский, Українська, 日本語, 한국어, 简体中文 e 繁體中文. Per impostazione predefinita usa la lingua di Windows.</td>
<td width="50%" valign="top"><b>Un solo file</b><br>Il programma di installazione installa un unico <code>earrust.exe</code>; se preferisci non installare nulla, scarica quel file e avvialo.</td>
</tr>
</table>

<sub>Le immagini nella tabella sono disegni che uno script genera dai testi e dai colori dell'app stessa. Lo screenshot in alto è reale: l'interfaccia in inglese in modalità <code>--demo</code>, che mostra dispositivi e app fittizi.</sub>

## 📦 Download

Scarica `EarRustSetup.exe` dalla [pagina dell'ultima versione](https://github.com/JustGripex/EarRust/releases/latest)
e fai doppio clic sul file. Il programma di installazione installa EarRust solo per il tuo account
utente, in `%LOCALAPPDATA%\Programs\EarRust`, lo aggiunge al menu Start e, se vuoi, lo avvia con Windows.
Non servono diritti di amministratore. EarRust compare poi in Windows in **Impostazioni > App > App
installate** e si può disinstallare da lì. Scritto per Windows 11; non provato su Windows 10.

Né il programma di installazione né il file portatile descritto più sotto sono firmati, quindi Windows
SmartScreen potrebbe mostrare un avviso al primo avvio. Se hai scaricato il file dalla pagina indicata
sopra, fai clic su **Ulteriori informazioni** e poi su **Esegui comunque**.

Ogni versione è accompagnata dai file `EarRustSetup.exe.sha256` e `earrust.exe.sha256`. Per confrontare
l'hash del file scaricato con quello corrispondente:

```powershell
(Get-FileHash EarRustSetup.exe -Algorithm SHA256).Hash
```

### Senza installazione

Se preferisci non installare nulla, scarica dalla stessa pagina il file portatile `earrust.exe` e
avvialo. Mettilo in una cartella in cui possa restare, perché gli aggiornamenti lo sostituiscono sul
posto e "Avvia con Windows" ricorda quel percorso. Per rimuoverlo, disattiva "Avvia con Windows" se è
attivo, esci da EarRust ed elimina il file.

### Disinstallazione

In Windows apri **Impostazioni > App > App installate** e disinstalla EarRust da lì. Le tue impostazioni
vengono conservate, a meno che tu non attivi "Elimina anche le mie impostazioni". Un programma in
esecuzione non può eliminare sé stesso, quindi nella cartella dei file temporanei resta un solo file di
nome `EarRust-uninstall-<numero>.exe`, finché Windows non la ripulisce o l'installazione successiva non
lo rimuove.

## 🧪 Provarlo senza toccare i dispositivi reali

```powershell
.\earrust.exe --demo --show
```

| Opzione | Che cosa fa |
| --- | --- |
| `--demo` | Funziona con dispositivi e app fittizi |
| `--read-only` | Mostra i dispositivi reali, non cambia nulla |
| `--show` | Apre subito il pannello |
| `--settings` | Apre la pagina delle impostazioni |
| `--theme light\|dark`, `--accent #rrggbb`, `--high-contrast`, `--text-scale 2` | Fissano l'aspetto |
| `--reduce-motion` | Disattiva le animazioni |
| `--lang tr`, `--lang de`, `--lang zh-CN` … | Fissa la lingua |
| `--install` | Apre la finestra di installazione |
| `--uninstall` | Apre la finestra di disinstallazione |
| `--quiet` | Insieme a `--install` o `--uninstall`: esegue l'operazione senza finestra; le impostazioni vengono sempre conservate |

Le ultime tre opzioni appartengono al programma di installazione e modificano l'EarRust installato. Una
copia avviata con `--demo` o `--read-only` è separata dall'EarRust che usi normalmente; le due possono
restare in esecuzione contemporaneamente.

## 🔧 Impostazioni

Le impostazioni sono salvate come righe `key = value` in `%APPDATA%\EarRust\settings.ini`: `animations`,
`spectrum`, `volume_sound`, `boost`, `shortcut`, `language` e `check_updates`. Il file viene scritto solo quando si
cambia un'impostazione; le righe non riconosciute vengono lasciate come sono. "Avvia con Windows" e la
scorciatoia da tastiera globale sono nella pagina delle impostazioni. Per impostazione predefinita la
scorciatoia non è assegnata; apre e chiude il pannello sul monitor della finestra attiva, anche sopra i
giochi a schermo intero senza bordi.

`boost` resta disattivato finché non lo attivi ("Amplificazione del volume" nella pagina delle
impostazioni). Quando è attivo, i dispositivi di output e le app che li usano si possono alzare fino al
200%; i microfoni restano al 100%. Windows di suo non ha livelli oltre il 100%, perciò EarRust cattura
l'audio di un'app del genere, lo amplifica e lo riproduce da sé, con un limitatore che evita la
distorsione dei passaggi più forti. Quell'audio arriva un istante dopo e in stereo.

## 🔄 Aggiornamenti

EarRust controlla [le versioni pubblicate in questo repository](https://github.com/JustGripex/EarRust/releases).
Se ce n'è una più recente, la scarica, verifica l'hash SHA-256 e le informazioni sulla versione contenute
nel file stesso, poi la mette al proprio posto. Se la nuova versione non si avvia correttamente, torna il
file precedente. La verifica automatica si può disattivare nelle impostazioni.

I passaggi per pubblicare una versione, e le regole che non devono mai più cambiare, sono in
[docs/RELEASING.md](../docs/RELEASING.md).

## ⚡ Prestazioni

Misurate su un Ryzen 5 5600X (12 thread) con uno schermo a 143 Hz. La prima colonna del processore è la
percentuale di un singolo core; la seconda è la quota dell'intero processore, cioè quella mostrata da
Gestione attività.

| Stato | Un core | Intero processore (Gestione attività) | Memoria (working set) | Memoria propria (working set privato) |
| --- | --- | --- | --- | --- |
| Nell'area di notifica, pannello mai aperto | 0% | 0% | circa 20 MB | circa 3 MB |
| Nell'area di notifica, dopo aver aperto e chiuso il pannello | 0% | 0% | circa 32 MB | circa 5 MB |
| Pannello aperto, nessun suono | circa 0,7% | circa 0,06% | circa 80 MB | circa 30 MB |
| Pannello aperto, livelli in movimento (`--demo`) | circa 5,6% | circa 0,47% | circa 56 MB | circa 17 MB |

Quando i livelli cambiano, vengono ridisegnate solo le parti che cambiano, non l'intera finestra; finché
nulla si muove nel pannello aperto, non viene disegnato nulla.

Il working set è formato per la maggior parte da file di Windows e del driver grafico condivisi con
altri programmi; la memoria che appartiene solo a EarRust è nell'ultima colonna. La riga `--demo` è
stata misurata con dispositivi fittizi e in questa modalità EarRust genera da sé anche la musica; non
comprende il costo della lettura dei livelli di dispositivi reali. Mentre qualcosa si muove nel pannello
aperto, anche il gestore delle finestre di Windows (`dwm.exe`) lavora un po' di più, circa il 9% di un
core; quando il pannello si chiude, finisce anche questo.

## 🔨 Compilare dal codice sorgente

Per compilarlo e avviarlo:

```powershell
cargo run --release -p earrust-app
```

[Le opzioni viste sopra](#-provarlo-senza-toccare-i-dispositivi-reali) vanno dopo `--`:
`cargo run --release -p earrust-app -- --demo --show`.

Durante lo sviluppo:

```powershell
cargo build
cargo test
cargo clippy --workspace --all-targets -- -D warnings
```

GitHub Actions esegue gli stessi passaggi di clippy e di test a ogni push.

## 💻 Riga di comando

```powershell
cargo run -p earrust-cli -- list
cargo run -p earrust-cli -- app-volume discord 40
cargo run -p earrust-cli -- watch 30
```

Esegui lo strumento senza argomenti per vedere tutti i comandi.

## 🧩 Architettura

Tutti gli oggetti COM vivono su un unico thread di proprietà di `AudioEngine`. Il livello dell'interfaccia
comunica con il motore solo tramite dati semplici (`Snapshot`, `AudioEvent`), quindi la libreria
dell'interfaccia si può sostituire senza toccare il nucleo. Lo spettro viene calcolato su un thread a parte
dal flusso di loopback del dispositivo di output; un flusso del microfono non viene mai aperto.

## 📊 Stato

| Livello | Crate | Stato |
| --- | --- | --- |
| Motore audio (WASAPI) | `crates/earrust-core` | Funziona |
| Spettro (loopback + FFT) | `crates/earrust-spectrum` | Funziona |
| Amplificazione del volume (cattura, amplifica, riproduci di nuovo) | `crates/earrust-boost` | Scritto, non ancora provato con audio reale |
| Rilevamento del tema di Windows | `crates/earrust-theme` | Funziona |
| Icone e nomi delle app | `crates/earrust-icons` | Funziona |
| Aggiornamenti (GitHub Releases) | `crates/earrust-update` | Funziona, non ancora provato con un aggiornamento reale |
| App nell'area di notifica (GPUI) | `crates/earrust-app` | Funziona, in prova nell'uso reale |
| Strumento da riga di comando | `crates/earrust-cli` | Funziona |

## 🙏 Ringraziamenti

La struttura delle interfacce non documentate dei criteri audio di Windows e la curva logaritmica del volume
sono adattate dal progetto [EarTrumpet](https://github.com/File-New-Project/EarTrumpet), con licenza MIT.

## 📄 Licenza

Copyright (C) 2026 JustGripex

EarRust è software libero: puoi ridistribuirlo e/o modificarlo secondo i termini della GNU Affero General
Public License pubblicata dalla Free Software Foundation, versione 3 della Licenza oppure (a tua scelta)
qualsiasi versione successiva. Il programma è distribuito SENZA ALCUNA GARANZIA. Per i dettagli vedi
[LICENSE](../LICENSE).

<div align="center">
<br>
<sub>EarRust · Mixer del volume delle singole app per Windows · © 2026 JustGripex</sub>
</div>
