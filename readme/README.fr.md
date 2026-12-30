<div align="center">

<img src="../crates/earrust-app/assets/logo/app-icon.svg" width="112" height="112" alt="EarRust">

# EarRust

**Mélangeur de volume par application pour Windows**

<!-- languages:start · written by docs/images/languages/generate.py -->
<p align="center">
  <a href="../README.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/tr-inactive-dark.svg"><img src="../docs/images/languages/tr-inactive-light.svg" alt="Türkçe" height="32"></picture></a>
  <a href="README.en.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/en-inactive-dark.svg"><img src="../docs/images/languages/en-inactive-light.svg" alt="English" height="32"></picture></a>
  <a href="README.de.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/de-inactive-dark.svg"><img src="../docs/images/languages/de-inactive-light.svg" alt="Deutsch" height="32"></picture></a>
  <a href="README.es.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/es-inactive-dark.svg"><img src="../docs/images/languages/es-inactive-light.svg" alt="Español" height="32"></picture></a>
  <a href="#earrust"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/fr-active-dark.svg"><img src="../docs/images/languages/fr-active-light.svg" alt="Français" height="32"></picture></a>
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

[![Dernière version](https://img.shields.io/github/v/release/JustGripex/EarRust?label=derni%C3%A8re%20version&color=2f80ed)](https://github.com/JustGripex/EarRust/releases/latest)
[![CI](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml)
[![Plateforme : Windows 11](https://img.shields.io/badge/plateforme-Windows%2011-0078D4)](#-téléchargement)
[![Licence : AGPL-3.0-or-later](https://img.shields.io/badge/licence-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Fonctionnalités](#-fonctionnalités) · [Téléchargement](#-téléchargement) · [Paramètres](#-paramètres) · [Mises à jour](#-mises-à-jour) · [Performances](#-performances) · [Compiler depuis les sources](#-compiler-depuis-les-sources)

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../docs/images/flyout-en-dark.png">
    <img src="../docs/images/flyout-en-light.png" width="372" alt="Le panneau d’EarRust. En haut, le périphérique de sortie à 64 % avec un spectre en temps réel ; en dessous, le microphone que Discord utilise. La liste des applications affiche Sons système, Discord, Microsoft Edge, Spotify et Visual Studio Code, dont le son est désactivé, et tout en bas Steam, dont le son est envoyé vers le casque.">
  </picture>
</p>

Une réimplémentation inspirée d’[EarTrumpet](https://github.com/File-New-Project/EarTrumpet), écrite
de zéro en Rust. Un seul `earrust.exe` (environ 9 Mo), avec un petit programme d’installation ou
sous forme de fichier portable.

## ✨ Fonctionnalités

<table>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/devices-fr-dark.svg"><img src="../docs/images/features/devices-fr-light.svg" width="372" alt="Dessin de la carte « Sortie » d’EarRust : la liste des périphériques s’ouvre et Headphones devient la sortie par défaut."></picture><br><b>Choisir la sortie et l’entrée en un clic</b><br>Un clic sur le périphérique en haut d’une carte ouvre la liste des périphériques ; celui que vous choisissez devient le périphérique par défaut de Windows.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/routing-fr-dark.svg"><img src="../docs/images/features/routing-fr-light.svg" width="372" alt="Dessin de la liste des applications d’EarRust : Discord est envoyé vers le casque, tandis que les autres applications restent sur les haut-parleurs."></picture><br><b>Envoyer une application vers un autre périphérique</b><br>Le bouton de la ligne, ou un clic droit, ouvre la liste des périphériques de sortie sous la ligne ; un clic envoie le son de l’application vers le périphérique voulu, et « Sortie par défaut » le ramène.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/spectrum-fr-dark.svg"><img src="../docs/images/features/spectrum-fr-light.svg" width="372" alt="Dessin d’EarRust avec un spectre en temps réel à côté du volume et un indicateur de niveau pour chaque application en cours de lecture."></picture><br><b>Spectre en temps réel</b><br>La carte « Sortie » affiche les fréquences du son en cours de lecture.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/theme-fr-dark.svg"><img src="../docs/images/features/theme-fr-light.svg" width="372" alt="Dessin d’EarRust passant du mode clair au mode sombre, à une autre couleur d’accentuation et au contraste élevé."></picture><br><b>Suit le thème de Windows</b><br>Le mode clair/sombre, la couleur d’accentuation, les thèmes de contraste et la taille du texte sont suivis en temps réel.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/settings-fr-dark.svg"><img src="../docs/images/features/settings-fr-light.svg" width="372" alt="Dessin de la page des paramètres d’EarRust : la liste des langues s’ouvre et une langue est choisie."></picture><br><b>Les paramètres dans le panneau</b><br>Les animations, le démarrage avec Windows, la langue et la recherche automatique de mises à jour sont réunis sur une seule page.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/update-fr-dark.svg"><img src="../docs/images/features/update-fr-light.svg" width="372" alt="Dessin de la carte de mise à jour d’EarRust : une nouvelle version est trouvée, téléchargée et prête pour le redémarrage."></picture><br><b>Se met à jour tout seul</b><br>Télécharge une nouvelle version depuis GitHub Releases, la vérifie et se remplace lui-même.</td>
</tr>
</table>

<table>
<tr>
<td width="50%" valign="top"><b>Reste dans la zone de notification</b><br>Un clic sur l’icône ouvre le panneau ; la molette de la souris au-dessus de l’icône modifie le volume général.</td>
<td width="50%" valign="top"><b>Volume par application</b><br>Un curseur, un bouton pour désactiver le son et un indicateur de niveau en temps réel pour chaque application.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>Qui enregistre</b><br>La carte « Entrée » affiche les applications qui utilisent le microphone (à titre d’information uniquement).</td>
<td width="50%" valign="top"><b>Animations</b><br>Activées par défaut ; elles peuvent être désactivées dans les paramètres.</td>
</tr>
<tr>
<!-- languages: the list in crates/earrust-app/src/strings.rs -->
<td width="50%" valign="top"><b>14 langues d’interface</b><br>English, Deutsch, Español, Français, Italiano, Polski, Português (Brasil), Türkçe, Русский, Українська, 日本語, 한국어, 简体中文 et 繁體中文. Utilise par défaut la langue de Windows.</td>
<td width="50%" valign="top"><b>Un seul fichier</b><br>Le programme d’installation installe un seul <code>earrust.exe</code> ; si vous préférez ne rien installer, téléchargez ce fichier et lancez-le.</td>
</tr>
</table>

<sub>Les images du tableau sont des dessins qu’un script génère à partir des textes et des couleurs de l’application elle-même. La capture d’écran tout en haut est réelle : l’interface en anglais, en mode <code>--demo</code>, qui affiche des périphériques et des applications fictifs.</sub>

## 📦 Téléchargement

Téléchargez `EarRustSetup.exe` depuis la [page de la dernière version](https://github.com/JustGripex/EarRust/releases/latest)
et double-cliquez dessus. Le programme d’installation installe EarRust uniquement pour votre compte
d’utilisateur, dans `%LOCALAPPDATA%\Programs\EarRust`, l’ajoute au menu Démarrer et, si vous le
souhaitez, le démarre avec Windows. Aucun droit d’administrateur n’est nécessaire. EarRust apparaît
ensuite dans Windows sous **Paramètres > Applications > Applications installées** et peut y être
désinstallé. Écrit pour Windows 11 ; pas essayé sous Windows 10.

Ni le programme d’installation ni le fichier portable décrit plus bas ne sont signés : Windows
SmartScreen peut donc afficher un avertissement au premier lancement. Si vous avez téléchargé le fichier
depuis la page ci-dessus, cliquez sur **Informations complémentaires**, puis sur **Exécuter quand même**.

Chaque version est accompagnée des fichiers `EarRustSetup.exe.sha256` et `earrust.exe.sha256`. Pour
obtenir l’empreinte de votre téléchargement et la comparer au fichier correspondant :

```powershell
(Get-FileHash EarRustSetup.exe -Algorithm SHA256).Hash
```

### Sans installation

Si vous préférez ne rien installer, téléchargez le fichier portable `earrust.exe` depuis la même page et
lancez-le. Placez-le dans un dossier où il pourra rester, car les mises à jour le remplacent sur place et
« Démarrer avec Windows » mémorise ce chemin. Pour le supprimer, désactivez « Démarrer avec Windows » si
l’option est activée, quittez EarRust et supprimez le fichier.

### Désinstallation

Dans Windows, ouvrez **Paramètres > Applications > Applications installées** et désinstallez EarRust. Vos
paramètres sont conservés, sauf si vous activez « Supprimer aussi mes paramètres ». Un programme en
cours d’exécution ne peut pas se supprimer lui-même : un seul fichier nommé
`EarRust-uninstall-<nombre>.exe` reste donc dans le dossier des fichiers temporaires jusqu’à ce que
Windows le nettoie ou que la prochaine installation le supprime.

## 🧪 Essayer sans toucher aux vrais périphériques

```powershell
.\earrust.exe --demo --show
```

| Option | Effet |
| --- | --- |
| `--demo` | Fonctionne avec des périphériques et des applications fictifs |
| `--read-only` | Affiche les vrais périphériques, ne modifie rien |
| `--show` | Ouvre immédiatement le panneau |
| `--settings` | Ouvre la page des paramètres |
| `--theme light\|dark`, `--accent #rrggbb`, `--high-contrast`, `--text-scale 2` | Fixent l’apparence |
| `--reduce-motion` | Désactive les animations |
| `--lang tr`, `--lang de`, `--lang zh-CN` … | Fixe la langue |
| `--install` | Ouvre la fenêtre d’installation |
| `--uninstall` | Ouvre la fenêtre de désinstallation |
| `--quiet` | Avec `--install` ou `--uninstall` : effectue l’opération sans fenêtre ; les paramètres sont toujours conservés |

Les trois dernières options appartiennent au programme d’installation et modifient l’EarRust installé. Une
instance lancée avec `--demo` ou `--read-only` est distincte de l’EarRust que vous utilisez
normalement ; les deux peuvent fonctionner côte à côte.

## 🔧 Paramètres

Les paramètres sont enregistrés sous forme de lignes `key = value` dans `%APPDATA%\EarRust\settings.ini` :
`animations`, `spectrum`, `volume_sound`, `boost`, `shortcut`, `language` et `check_updates`. Le fichier n’est écrit que
lorsqu’un paramètre est modifié ; les lignes non reconnues sont conservées telles quelles. « Démarrer avec
Windows » et le raccourci clavier global se trouvent sur la page des paramètres. Le raccourci n’est pas défini
par défaut ; il ouvre et ferme le panneau sur l’écran de la fenêtre active, y compris par-dessus les jeux en
plein écran sans bordure.

`boost` reste désactivé tant que vous ne l’activez pas (« Amplification du volume » sur la page des
paramètres). Lorsqu’il est activé, le volume des périphériques de sortie et de leurs applications peut
être monté jusqu’à 200 % ; les microphones restent à 100 %. Windows lui-même n’a aucun niveau au-delà de
100 %, si bien qu’EarRust capture le son d’une telle application, l’amplifie et le lit lui-même, avec un
limiteur qui évite la distorsion des passages forts. Ce son arrive un instant plus tard.

## 🔄 Mises à jour

EarRust consulte [les versions publiées dans ce dépôt](https://github.com/JustGripex/EarRust/releases). S’il
en existe une plus récente, il la télécharge, vérifie l’empreinte SHA-256 et les informations de version
contenues dans le fichier lui-même, puis la met à sa propre place. Si la nouvelle version ne démarre pas
correctement, l’ancien fichier revient. La recherche automatique peut être désactivée dans les paramètres.

Les étapes de publication d’une version, ainsi que les règles qui ne doivent plus jamais changer, se trouvent dans
[docs/RELEASING.md](../docs/RELEASING.md).

## ⚡ Performances

Mesures effectuées sur un Ryzen 5 5600X (12 threads) avec un écran à 143 Hz. Des deux colonnes
consacrées au processeur, la première donne le pourcentage d’un seul cœur ; la seconde, la part du
processeur entier, celle qu’affiche le Gestionnaire des tâches.

| État | Un cœur | Processeur entier (Gestionnaire des tâches) | Mémoire (plage de travail) | Mémoire propre (plage de travail privée) |
| --- | --- | --- | --- | --- |
| Dans la zone de notification, panneau jamais ouvert | 0 % | 0 % | environ 20 Mo | environ 3 Mo |
| Dans la zone de notification, après ouverture et fermeture du panneau | 0 % | 0 % | environ 32 Mo | environ 5 Mo |
| Panneau ouvert, aucun son | environ 0,7 % | environ 0,06 % | environ 80 Mo | environ 30 Mo |
| Panneau ouvert, niveaux en mouvement (`--demo`) | environ 5,6 % | environ 0,47 % | environ 56 Mo | environ 17 Mo |

Lorsque les niveaux changent, seules les parties modifiées sont redessinées, et non toute la fenêtre ; tant
que rien ne bouge dans le panneau ouvert, rien n’est dessiné.

La plage de travail se compose surtout de fichiers de Windows et du pilote graphique partagés avec
d’autres programmes ; la mémoire propre à EarRust figure dans la dernière colonne. La ligne `--demo` a
été mesurée avec des périphériques fictifs, et EarRust génère aussi la musique dans ce mode ; elle ne
comprend pas le coût de la lecture des niveaux de périphériques réels. Tant que quelque chose bouge
dans le panneau ouvert, le gestionnaire de fenêtres de Windows (`dwm.exe`) travaille lui aussi un peu
plus, environ 9 % d’un cœur ; cela cesse également à la fermeture du panneau.

## 🔨 Compiler depuis les sources

Pour compiler et lancer l’application :

```powershell
cargo run --release -p earrust-app
```

[Les options ci-dessus](#-essayer-sans-toucher-aux-vrais-périphériques) se placent après `--` :
`cargo run --release -p earrust-app -- --demo --show`.

Pendant le développement :

```powershell
cargo build
cargo test
cargo clippy --workspace --all-targets -- -D warnings
```

GitHub Actions exécute les mêmes étapes clippy et de test à chaque push.

## 💻 Ligne de commande

```powershell
cargo run -p earrust-cli -- list
cargo run -p earrust-cli -- app-volume discord 40
cargo run -p earrust-cli -- watch 30
```

Lancez l’outil sans argument pour voir toutes les commandes.

## 🧩 Architecture

Tous les objets COM vivent sur un seul thread, qui appartient à `AudioEngine`. La couche d’interface ne
communique avec le moteur que par de simples données (`Snapshot`, `AudioEvent`), ce qui permet de remplacer la
bibliothèque d’interface sans toucher au cœur. Le spectre est calculé sur son propre thread à partir du flux
loopback du périphérique de sortie ; aucun flux de microphone n’est jamais ouvert.

## 📊 État

| Couche | Crate | État |
| --- | --- | --- |
| Moteur audio (WASAPI) | `crates/earrust-core` | Fonctionne |
| Spectre (loopback + FFT) | `crates/earrust-spectrum` | Fonctionne |
| Amplification du volume (capturer, amplifier, rejouer) | `crates/earrust-boost` | Fonctionne ; essayé avec du vrai son sur un seul ordinateur |
| Détection du thème Windows | `crates/earrust-theme` | Fonctionne |
| Icônes et noms des applications | `crates/earrust-icons` | Fonctionne |
| Mises à jour (GitHub Releases) | `crates/earrust-update` | Fonctionne, pas encore testé avec une vraie mise à jour |
| Application de la zone de notification (GPUI) | `crates/earrust-app` | Fonctionne, en cours de test en usage réel |
| Outil en ligne de commande | `crates/earrust-cli` | Fonctionne |

## 🙏 Remerciements

La disposition des interfaces non documentées de stratégie audio de Windows et la courbe de volume logarithmique sont
adaptées du projet [EarTrumpet](https://github.com/File-New-Project/EarTrumpet), sous licence MIT.

## 📄 Licence

Copyright (C) 2026 JustGripex

EarRust est un logiciel libre : vous pouvez le redistribuer et/ou le modifier selon les termes de la GNU
Affero General Public License telle que publiée par la Free Software Foundation, soit la version 3 de la
licence, soit (à votre choix) toute version ultérieure. Le programme est distribué SANS AUCUNE GARANTIE. Voir
[LICENSE](../LICENSE) pour plus de détails.

<div align="center">
<br>
<sub>EarRust · Mélangeur de volume par application pour Windows · © 2026 JustGripex</sub>
</div>
