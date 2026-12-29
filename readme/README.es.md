<div align="center">

<img src="../crates/earrust-app/assets/logo/app-icon.svg" width="112" height="112" alt="EarRust">

# EarRust

**Mezclador de volumen por aplicación para Windows**

<!-- languages:start · written by docs/images/languages/generate.py -->
<p align="center">
  <a href="../README.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/tr-inactive-dark.svg"><img src="../docs/images/languages/tr-inactive-light.svg" alt="Türkçe" height="32"></picture></a>
  <a href="README.en.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/en-inactive-dark.svg"><img src="../docs/images/languages/en-inactive-light.svg" alt="English" height="32"></picture></a>
  <a href="README.de.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/de-inactive-dark.svg"><img src="../docs/images/languages/de-inactive-light.svg" alt="Deutsch" height="32"></picture></a>
  <a href="#earrust"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/es-active-dark.svg"><img src="../docs/images/languages/es-active-light.svg" alt="Español" height="32"></picture></a>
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

[![Última versión](https://img.shields.io/github/v/release/JustGripex/EarRust?label=%C3%BAltima%20versi%C3%B3n&color=2f80ed)](https://github.com/JustGripex/EarRust/releases/latest)
[![CI](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml)
[![Plataforma: Windows 11](https://img.shields.io/badge/plataforma-Windows%2011-0078D4)](#-descarga)
[![Licencia: AGPL-3.0-or-later](https://img.shields.io/badge/licencia-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Funciones](#-funciones) · [Descarga](#-descarga) · [Configuración](#-configuración) · [Actualizaciones](#-actualizaciones) · [Rendimiento](#-rendimiento) · [Compilar desde el código fuente](#-compilar-desde-el-código-fuente)

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../docs/images/flyout-en-dark.png">
    <img src="../docs/images/flyout-en-light.png" width="372" alt="El panel de EarRust. Arriba, el dispositivo de salida al 64 % con un espectro en tiempo real; debajo, el micrófono que está usando Discord. La lista de aplicaciones muestra Sonidos del sistema, Discord, Microsoft Edge, Spotify y Visual Studio Code silenciado; al final, Steam, dirigido a los auriculares.">
  </picture>
</p>

Una reimplementación inspirada en [EarTrumpet](https://github.com/File-New-Project/EarTrumpet), escrita
desde cero en Rust. Un único `earrust.exe` (unos 9 MB), con un pequeño instalador o como archivo
portátil.

## ✨ Funciones

<table>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/devices-es-dark.svg"><img src="../docs/images/features/devices-es-light.svg" width="372" alt="Dibujo de la tarjeta de salida de EarRust: se abre la lista de dispositivos y Headphones pasa a ser la salida predeterminada."></picture><br><b>Elige la salida y la entrada con un clic</b><br>Al hacer clic en el dispositivo de la parte superior de una tarjeta se abre la lista de dispositivos; el que elijas pasa a ser el predeterminado de Windows.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/routing-es-dark.svg"><img src="../docs/images/features/routing-es-light.svg" width="372" alt="Dibujo de la lista de aplicaciones de EarRust: Discord se envía a los auriculares mientras las demás aplicaciones siguen en los altavoces."></picture><br><b>Envía una aplicación a otro dispositivo</b><br>El botón de la fila, o un clic derecho, abre la lista de dispositivos de salida debajo de la fila; un clic envía el sonido de la aplicación a ese dispositivo y «Usar la salida predeterminada» lo trae de vuelta.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/spectrum-es-dark.svg"><img src="../docs/images/features/spectrum-es-light.svg" width="372" alt="Dibujo de EarRust con un espectro en tiempo real junto al volumen y un medidor de nivel en cada aplicación que está reproduciendo sonido."></picture><br><b>Espectro en tiempo real</b><br>La tarjeta de salida muestra las frecuencias del sonido que se está reproduciendo.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/theme-es-dark.svg"><img src="../docs/images/features/theme-es-light.svg" width="372" alt="Dibujo de EarRust que cambia entre el modo claro, el modo oscuro, otro color de énfasis y el alto contraste."></picture><br><b>Sigue el tema de Windows</b><br>El modo claro u oscuro, el color de énfasis, los temas de contraste y el tamaño del texto se siguen en tiempo real.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/settings-es-dark.svg"><img src="../docs/images/features/settings-es-light.svg" width="372" alt="Dibujo de la página de configuración de EarRust: se abre la lista de idiomas y se elige un idioma."></picture><br><b>La configuración, dentro del panel</b><br>Las animaciones, el inicio con Windows, el idioma y la búsqueda automática de actualizaciones están en una sola página.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/update-es-dark.svg"><img src="../docs/images/features/update-es-light.svg" width="372" alt="Dibujo de la tarjeta de actualización de EarRust: se encuentra una nueva versión, se descarga y queda lista para reiniciar."></picture><br><b>Se actualiza solo</b><br>Descarga la nueva versión desde GitHub Releases, la verifica y se reemplaza a sí mismo.</td>
</tr>
</table>

<table>
<tr>
<td width="50%" valign="top"><b>Espera en el área de notificación</b><br>Un clic en el icono abre el panel; al girar la rueda del ratón sobre el icono cambia el volumen principal.</td>
<td width="50%" valign="top"><b>Volumen por aplicación</b><br>Un control deslizante, un botón para silenciar y un medidor de nivel en tiempo real para cada aplicación.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>Quién está grabando</b><br>La tarjeta de entrada muestra las aplicaciones que están usando el micrófono (solo a título informativo).</td>
<td width="50%" valign="top"><b>Animaciones</b><br>Activadas de forma predeterminada; se pueden desactivar en la configuración.</td>
</tr>
<tr>
<!-- languages: the list in crates/earrust-app/src/strings.rs -->
<td width="50%" valign="top"><b>14 idiomas de interfaz</b><br>English, Deutsch, Español, Français, Italiano, Polski, Português (Brasil), Türkçe, Русский, Українська, 日本語, 한국어, 简体中文 y 繁體中文. De forma predeterminada usa el idioma de Windows.</td>
<td width="50%" valign="top"><b>Un solo archivo</b><br>El instalador instala un único <code>earrust.exe</code>; si prefieres no instalar nada, descarga ese archivo y ejecútalo.</td>
</tr>
</table>

<sub>Las imágenes de la tabla son dibujos que un script genera a partir de los textos y colores de la propia aplicación. La captura de arriba es real: la interfaz en inglés en el modo <code>--demo</code>, que muestra dispositivos y aplicaciones ficticios.</sub>

## 📦 Descarga

Descarga `EarRustSetup.exe` desde la [página de la última versión](https://github.com/JustGripex/EarRust/releases/latest)
y haz doble clic en él. El instalador instala EarRust solo para tu cuenta de usuario, en
`%LOCALAPPDATA%\Programs\EarRust`, lo añade al menú Inicio y, si quieres, lo inicia con Windows. No
necesita permisos de administrador. EarRust aparece entonces en Windows, en **Configuración >
Aplicaciones > Aplicaciones instaladas**, y se puede desinstalar desde ahí. Escrito para Windows 11; no
se ha probado en Windows 10.

Ni el instalador ni el archivo portátil de más abajo están firmados, así que Windows SmartScreen puede
mostrar una advertencia la primera vez que los ejecutes. Si descargaste el archivo desde la página
indicada arriba, haz clic en **Más información** y luego en **Ejecutar de todas formas**.

Cada versión incluye los archivos `EarRustSetup.exe.sha256` y `earrust.exe.sha256`. Para comparar el hash
de tu descarga con el archivo que le corresponde:

```powershell
(Get-FileHash EarRustSetup.exe -Algorithm SHA256).Hash
```

### Sin instalar

Si prefieres no instalar nada, descarga el `earrust.exe` portátil desde la misma página y ejecútalo.
Guarda el archivo en una carpeta donde pueda quedarse, porque las actualizaciones lo reemplazan en el
mismo lugar e «Iniciar con Windows» recuerda esa ruta. Para quitarlo, desactiva «Iniciar con Windows» si
está activado, cierra EarRust y elimina el archivo.

### Desinstalar

Abre **Configuración > Aplicaciones > Aplicaciones instaladas** en Windows y desinstala EarRust desde
ahí. Tu configuración se conserva, a menos que actives «Eliminar también mi configuración». Un
programa en ejecución no puede eliminarse a sí mismo, así que en la carpeta de archivos temporales queda
un único archivo llamado `EarRust-uninstall-<número>.exe` hasta que Windows la limpie o lo quite el
próximo instalador.

## 🧪 Probarlo sin tocar los dispositivos reales

```powershell
.\earrust.exe --demo --show
```

| Opción | Qué hace |
| --- | --- |
| `--demo` | Funciona con dispositivos y aplicaciones ficticios |
| `--read-only` | Muestra los dispositivos reales, no cambia nada |
| `--show` | Abre el panel de inmediato |
| `--settings` | Abre la página de configuración |
| `--theme light\|dark`, `--accent #rrggbb`, `--high-contrast`, `--text-scale 2` | Fijan la apariencia |
| `--reduce-motion` | Desactiva las animaciones |
| `--lang tr`, `--lang de`, `--lang zh-CN` … | Fija el idioma |
| `--install` | Abre la ventana de instalación |
| `--uninstall` | Abre la ventana de desinstalación |
| `--quiet` | Junto con `--install` o `--uninstall`: lo hace sin mostrar una ventana; la configuración siempre se conserva |

Las tres últimas opciones pertenecen al instalador y modifican el EarRust instalado. Una copia iniciada
con `--demo` o `--read-only` es independiente del EarRust que usas normalmente; las dos pueden
ejecutarse a la vez.

## 🔧 Configuración

La configuración se guarda como líneas `key = value` en `%APPDATA%\EarRust\settings.ini`: `animations`,
`spectrum`, `volume_sound`, `boost`, `shortcut`, `language` y `check_updates`. El archivo solo se escribe cuando se
cambia una opción; las líneas que no se reconocen se conservan tal cual. «Iniciar con Windows» y el atajo de
teclado global están en la página de configuración. El atajo no está asignado de forma predeterminada; abre
y cierra el panel en el monitor de la ventana activa, también sobre juegos a pantalla completa sin bordes.

`boost` está desactivado mientras no lo actives («Amplificar el volumen» en la página de configuración).
Con él activado, los dispositivos de salida y las aplicaciones que suenan en ellos pueden subirse hasta
el 200 %; los micrófonos se quedan en el 100 %. Windows no tiene ningún nivel por encima del 100 %, por
lo que EarRust captura el sonido de una aplicación así, lo amplifica y lo reproduce él mismo, con un
limitador que evita que los pasajes fuertes se distorsionen. Ese sonido llega un instante más tarde y en
estéreo.

## 🔄 Actualizaciones

EarRust consulta [las versiones de este repositorio](https://github.com/JustGripex/EarRust/releases). Si
hay una más reciente, la descarga, verifica el hash SHA-256 y la información de versión del propio
archivo, y luego la coloca en su propio lugar. Si la nueva versión no se inicia correctamente, vuelve el
archivo anterior. La búsqueda automática se puede desactivar en la configuración.

Los pasos para publicar una versión, y las reglas que no deben volver a cambiar nunca, están en
[docs/RELEASING.md](../docs/RELEASING.md).

## ⚡ Rendimiento

Medido en un Ryzen 5 5600X (12 hilos) con una pantalla de 143 Hz. La primera columna del procesador es
el porcentaje de un solo núcleo; la segunda es la parte del procesador completo, que es lo que muestra
el Administrador de tareas.

| Estado | Un núcleo | Procesador completo (Administrador de tareas) | Memoria (espacio de trabajo) | Memoria propia (espacio de trabajo privado) |
| --- | --- | --- | --- | --- |
| En el área de notificación, panel nunca abierto | 0 % | 0 % | alrededor de 20 MB | alrededor de 3 MB |
| En el área de notificación, tras abrir y cerrar el panel | 0 % | 0 % | alrededor de 32 MB | alrededor de 5 MB |
| Panel abierto, sin sonido | alrededor del 0,7 % | alrededor del 0,06 % | alrededor de 80 MB | alrededor de 30 MB |
| Panel abierto, niveles en movimiento (`--demo`) | alrededor del 5,6 % | alrededor del 0,47 % | alrededor de 56 MB | alrededor de 17 MB |

Cuando cambian los niveles, solo se vuelven a dibujar las partes que cambian, no toda la ventana; mientras
nada se mueve en el panel abierto, no se dibuja nada.

La mayor parte del espacio de trabajo son archivos de Windows y del controlador gráfico compartidos con
otros programas; la memoria que es solo de EarRust está en la última columna. La fila de `--demo` se
midió con dispositivos ficticios y, en ese modo, EarRust también genera la música; no incluye el coste
de leer los niveles de dispositivos reales. Mientras algo se mueve en el panel abierto, el administrador
de ventanas de Windows (`dwm.exe`) también trabaja algo más, alrededor del 9 % de un núcleo; al cerrar
el panel, eso también termina.

## 🔨 Compilar desde el código fuente

Para compilarlo y ejecutarlo:

```powershell
cargo run --release -p earrust-app
```

[Las opciones anteriores](#-probarlo-sin-tocar-los-dispositivos-reales) van después de `--`:
`cargo run --release -p earrust-app -- --demo --show`.

Durante el desarrollo:

```powershell
cargo build
cargo test
cargo clippy --workspace --all-targets -- -D warnings
```

GitHub Actions ejecuta los mismos pasos de clippy y de pruebas en cada push.

## 💻 Línea de comandos

```powershell
cargo run -p earrust-cli -- list
cargo run -p earrust-cli -- app-volume discord 40
cargo run -p earrust-cli -- watch 30
```

Ejecuta la herramienta sin argumentos para ver todos los comandos.

## 🧩 Arquitectura

Todos los objetos COM viven en un único hilo que pertenece a `AudioEngine`. La capa de interfaz se
comunica con el motor solo mediante datos simples (`Snapshot`, `AudioEvent`), de modo que la biblioteca de
interfaz se puede sustituir sin tocar el núcleo. El espectro se calcula en su propio hilo a partir del
flujo de loopback del dispositivo de salida; nunca se abre un flujo de micrófono.

## 📊 Estado

| Capa | Crate | Estado |
| --- | --- | --- |
| Motor de audio (WASAPI) | `crates/earrust-core` | Funciona |
| Espectro (loopback + FFT) | `crates/earrust-spectrum` | Funciona |
| Amplificar el volumen (capturar, amplificar, volver a reproducir) | `crates/earrust-boost` | Escrito, aún no se ha probado con sonido real |
| Detección del tema de Windows | `crates/earrust-theme` | Funciona |
| Iconos y nombres de las aplicaciones | `crates/earrust-icons` | Funciona |
| Actualizaciones (GitHub Releases) | `crates/earrust-update` | Funciona, aún no se ha probado con una actualización real |
| Aplicación del área de notificación (GPUI) | `crates/earrust-app` | Funciona, se está probando en uso real |
| Herramienta de línea de comandos | `crates/earrust-cli` | Funciona |

## 🙏 Agradecimientos

La estructura de las interfaces no documentadas de directivas de audio de Windows y la curva logarítmica de
volumen están adaptadas del proyecto [EarTrumpet](https://github.com/File-New-Project/EarTrumpet), con licencia MIT.

## 📄 Licencia

Copyright (C) 2026 JustGripex

EarRust es software libre: puedes redistribuirlo y/o modificarlo según los términos de la Licencia Pública
General Affero de GNU publicada por la Free Software Foundation, ya sea la versión 3 de la Licencia o (a tu
elección) cualquier versión posterior. El programa se distribuye SIN NINGUNA GARANTÍA. Consulta
[LICENSE](../LICENSE) para más detalles.

<div align="center">
<br>
<sub>EarRust · Mezclador de volumen por aplicación para Windows · © 2026 JustGripex</sub>
</div>
