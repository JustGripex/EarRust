<div align="center">

<img src="../crates/earrust-app/assets/logo/app-icon.svg" width="112" height="112" alt="EarRust">

# EarRust

**Mixer de volume por aplicativo para Windows**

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
  <a href="#earrust"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/pt-BR-active-dark.svg"><img src="../docs/images/languages/pt-BR-active-light.svg" alt="Português (Brasil)" height="32"></picture></a>
  <a href="README.ru.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ru-inactive-dark.svg"><img src="../docs/images/languages/ru-inactive-light.svg" alt="Русский" height="32"></picture></a>
  <a href="README.uk.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/uk-inactive-dark.svg"><img src="../docs/images/languages/uk-inactive-light.svg" alt="Українська" height="32"></picture></a>
  <a href="README.ja.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ja-inactive-dark.svg"><img src="../docs/images/languages/ja-inactive-light.svg" alt="日本語" height="32"></picture></a>
  <a href="README.ko.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ko-inactive-dark.svg"><img src="../docs/images/languages/ko-inactive-light.svg" alt="한국어" height="32"></picture></a>
  <a href="README.zh-CN.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-CN-inactive-dark.svg"><img src="../docs/images/languages/zh-CN-inactive-light.svg" alt="简体中文" height="32"></picture></a>
  <a href="README.zh-TW.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-TW-inactive-dark.svg"><img src="../docs/images/languages/zh-TW-inactive-light.svg" alt="繁體中文" height="32"></picture></a>
</p>
<!-- languages:end -->

[![Última versão](https://img.shields.io/github/v/release/JustGripex/EarRust?label=%C3%BAltima%20vers%C3%A3o&color=2f80ed)](https://github.com/JustGripex/EarRust/releases/latest)
[![CI](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml)
[![Plataforma: Windows 11](https://img.shields.io/badge/plataforma-Windows%2011-0078D4)](#-download)
[![Licença: AGPL-3.0-or-later](https://img.shields.io/badge/licen%C3%A7a-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Recursos](#-recursos) · [Download](#-download) · [Configurações](#-configurações) · [Atualizações](#-atualizações) · [Desempenho](#-desempenho) · [Compilar a partir do código-fonte](#-compilar-a-partir-do-código-fonte)

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../docs/images/flyout-en-dark.png">
    <img src="../docs/images/flyout-en-light.png" width="372" alt="O painel do EarRust. No topo, o dispositivo de saída em 64% com um espectro em tempo real; abaixo, o microfone que o Discord está usando. A lista de aplicativos mostra Sons do sistema, Discord, Microsoft Edge, Spotify e o Visual Studio Code sem som; no final, o Steam, direcionado para os fones de ouvido.">
  </picture>
</p>

Uma reimplementação inspirada no [EarTrumpet](https://github.com/File-New-Project/EarTrumpet), escrita
do zero em Rust. Um único `earrust.exe` (cerca de 9 MB), com um pequeno instalador ou como arquivo
portátil.

## ✨ Recursos

<table>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/devices-pt-BR-dark.svg"><img src="../docs/images/features/devices-pt-BR-light.svg" width="372" alt="Desenho do cartão de saída do EarRust: a lista de dispositivos se abre e Headphones passa a ser a saída padrão."></picture><br><b>Escolha a saída e a entrada com um clique</b><br>Um clique no dispositivo no topo de um cartão abre a lista de dispositivos; o que você escolher passa a ser o padrão do Windows.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/routing-pt-BR-dark.svg"><img src="../docs/images/features/routing-pt-BR-light.svg" width="372" alt="Desenho da lista de aplicativos do EarRust: o Discord é enviado para os fones de ouvido enquanto os outros aplicativos continuam nos alto-falantes."></picture><br><b>Envie um aplicativo para outro dispositivo</b><br>O botão na linha, ou um clique com o botão direito, abre a lista de dispositivos de saída abaixo da linha; um clique envia o som do aplicativo para aquele dispositivo, e “Usar a saída padrão” o traz de volta.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/spectrum-pt-BR-dark.svg"><img src="../docs/images/features/spectrum-pt-BR-light.svg" width="372" alt="Desenho do EarRust com um espectro em tempo real ao lado do volume e um medidor de nível em cada aplicativo que está reproduzindo som."></picture><br><b>Espectro em tempo real</b><br>O cartão de saída mostra as frequências do som que está tocando.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/theme-pt-BR-dark.svg"><img src="../docs/images/features/theme-pt-BR-light.svg" width="372" alt="Desenho do EarRust alternando entre o modo claro, o modo escuro, outra cor de destaque e o alto contraste."></picture><br><b>Acompanha o tema do Windows</b><br>O modo claro ou escuro, a cor de destaque, os temas de contraste e o tamanho do texto são acompanhados em tempo real.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/settings-pt-BR-dark.svg"><img src="../docs/images/features/settings-pt-BR-light.svg" width="372" alt="Desenho da página de configurações do EarRust: a lista de idiomas se abre e um idioma é escolhido."></picture><br><b>Configurações dentro do painel</b><br>As animações, a inicialização com o Windows, o idioma e a verificação automática de atualizações ficam em uma única página.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/update-pt-BR-dark.svg"><img src="../docs/images/features/update-pt-BR-light.svg" width="372" alt="Desenho do cartão de atualização do EarRust: uma nova versão é encontrada, baixada e fica pronta para reiniciar."></picture><br><b>Atualiza a si mesmo</b><br>Baixa a nova versão do GitHub Releases, verifica-a e substitui a si mesmo.</td>
</tr>
</table>

<table>
<tr>
<td width="50%" valign="top"><b>Aguarda na área de notificação</b><br>Um clique no ícone abre o painel; a roda do mouse sobre o ícone altera o volume principal.</td>
<td width="50%" valign="top"><b>Volume por aplicativo</b><br>Um controle deslizante, um botão de mudo e um medidor de nível em tempo real para cada aplicativo.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>Quem está gravando</b><br>O cartão de entrada mostra os aplicativos que estão usando o microfone (apenas para informação).</td>
<td width="50%" valign="top"><b>Animações</b><br>Ativadas por padrão; podem ser desativadas nas configurações.</td>
</tr>
<tr>
<!-- languages: the list in crates/earrust-app/src/strings.rs -->
<td width="50%" valign="top"><b>14 idiomas de interface</b><br>English, Deutsch, Español, Français, Italiano, Polski, Português (Brasil), Türkçe, Русский, Українська, 日本語, 한국어, 简体中文 e 繁體中文. Usa o idioma do Windows por padrão.</td>
<td width="50%" valign="top"><b>Um único arquivo</b><br>O instalador instala um único <code>earrust.exe</code>; se preferir não instalar nada, baixe esse arquivo e execute-o.</td>
</tr>
</table>

<sub>As imagens da tabela são desenhos que um script gera a partir dos textos e das cores do próprio aplicativo. A captura de tela no topo é real: a interface em inglês no modo <code>--demo</code>, que mostra dispositivos e aplicativos fictícios.</sub>

## 📦 Download

Baixe o `EarRustSetup.exe` na [página da última versão](https://github.com/JustGripex/EarRust/releases/latest)
e clique duas vezes nele. O instalador instala o EarRust somente para a sua conta de usuário, em
`%LOCALAPPDATA%\Programs\EarRust`, adiciona-o ao menu Iniciar e, se você quiser, o inicia com o Windows.
Não são necessários direitos de administrador. Depois disso, o EarRust aparece no Windows em
**Configurações > Aplicativos > Aplicativos instalados** e pode ser desinstalado ali. Escrito para o
Windows 11; não foi testado no Windows 10.

Nem o instalador nem o arquivo portátil descrito abaixo são assinados, por isso o Windows SmartScreen
pode exibir um aviso na primeira vez que você os executar. Se você baixou o arquivo da página acima,
clique em **Mais informações** e depois em **Executar assim mesmo**.

Cada versão vem com os arquivos `EarRustSetup.exe.sha256` e `earrust.exe.sha256`. Para comparar o hash do
seu download com o arquivo correspondente:

```powershell
(Get-FileHash EarRustSetup.exe -Algorithm SHA256).Hash
```

### Sem instalar

Se preferir não instalar nada, baixe o `earrust.exe` portátil na mesma página e execute-o. Coloque o
arquivo em uma pasta onde ele possa ficar, porque as atualizações o substituem no mesmo lugar e “Iniciar
com o Windows” guarda esse caminho. Para removê-lo, desative “Iniciar com o Windows” se estiver ativado,
saia do EarRust e exclua o arquivo.

### Desinstalar

No Windows, abra **Configurações > Aplicativos > Aplicativos instalados** e desinstale o EarRust ali. Suas
configurações são mantidas, a menos que você ative “Excluir também minhas configurações”. Um programa em
execução não pode excluir a si mesmo, por isso um único arquivo chamado `EarRust-uninstall-<número>.exe`
fica na pasta de arquivos temporários até que o Windows a limpe ou a próxima instalação o remova.

## 🧪 Testar sem mexer nos dispositivos reais

```powershell
.\earrust.exe --demo --show
```

| Opção | O que faz |
| --- | --- |
| `--demo` | Funciona com dispositivos e aplicativos fictícios |
| `--read-only` | Mostra os dispositivos reais, não altera nada |
| `--show` | Abre o painel imediatamente |
| `--settings` | Abre a página de configurações |
| `--theme light\|dark`, `--accent #rrggbb`, `--high-contrast`, `--text-scale 2` | Fixam a aparência |
| `--reduce-motion` | Desativa as animações |
| `--lang tr`, `--lang de`, `--lang zh-CN` … | Fixa o idioma |
| `--install` | Abre a janela de instalação |
| `--uninstall` | Abre a janela de desinstalação |
| `--quiet` | Junto com `--install` ou `--uninstall`: faz isso sem abrir uma janela; as configurações são sempre mantidas |

As três últimas opções pertencem ao instalador e alteram o EarRust instalado. Uma cópia iniciada com
`--demo` ou `--read-only` é independente do EarRust que você usa normalmente; as duas podem ser
executadas lado a lado.

## 🔧 Configurações

As configurações são salvas como linhas `key = value` em `%APPDATA%\EarRust\settings.ini`: `animations`,
`spectrum`, `volume_sound`, `boost`, `shortcut`, `language` e `check_updates`. O arquivo só é gravado quando uma
configuração é alterada; as linhas não reconhecidas são mantidas como estão. “Iniciar com o Windows” e o
atalho de teclado global ficam na página de configurações. O atalho não vem definido por padrão; ele abre e
fecha o painel no monitor da janela ativa, inclusive sobre jogos em tela cheia sem bordas.

`boost` fica desativado até que você o ative (“Amplificação de volume” na página de configurações). Com
ele ativado, os dispositivos de saída e os aplicativos que tocam neles podem ser aumentados até 200%; os
microfones continuam em 100%. O próprio Windows não tem nível acima de 100%, então o EarRust captura o
som de um aplicativo assim, o amplifica e o reproduz por conta própria, com um limitador que evita que
os trechos altos distorçam. Esse som chega um instante depois e em estéreo.

## 🔄 Atualizações

O EarRust verifica [as versões deste repositório](https://github.com/JustGripex/EarRust/releases). Se
houver uma mais recente, ele a baixa, confere o hash SHA-256 e as informações de versão do próprio
arquivo e então a coloca em seu próprio lugar. Se a nova versão não iniciar corretamente, o arquivo
antigo volta. A verificação automática pode ser desativada nas configurações.

Os passos para publicar uma versão, e as regras que nunca mais devem mudar, estão em
[docs/RELEASING.md](../docs/RELEASING.md).

## ⚡ Desempenho

Medido em um Ryzen 5 5600X (12 threads) com um monitor de 143 Hz. A primeira coluna do processador é a
porcentagem de um único núcleo; a segunda é a parcela do processador inteiro, que é o que o Gerenciador
de Tarefas mostra.

| Estado | Um núcleo | Processador inteiro (Gerenciador de Tarefas) | Memória (conjunto de trabalho) | Memória própria (conjunto de trabalho particular) |
| --- | --- | --- | --- | --- |
| Na área de notificação, painel nunca aberto | 0% | 0% | cerca de 20 MB | cerca de 3 MB |
| Na área de notificação, depois de abrir e fechar o painel | 0% | 0% | cerca de 32 MB | cerca de 5 MB |
| Painel aberto, sem som | cerca de 0,7% | cerca de 0,06% | cerca de 80 MB | cerca de 30 MB |
| Painel aberto, níveis em movimento (`--demo`) | cerca de 5,6% | cerca de 0,47% | cerca de 56 MB | cerca de 17 MB |

Quando os níveis mudam, só as partes que mudam são redesenhadas, não a janela inteira; enquanto nada se
move no painel aberto, nada é desenhado.

A maior parte do conjunto de trabalho são arquivos do Windows e do driver de vídeo compartilhados com
outros programas; a memória que é só do EarRust está na última coluna. A linha `--demo` foi medida com
dispositivos fictícios e, nesse modo, o EarRust também gera a própria música; ela não inclui o custo de
ler os níveis de dispositivos reais. Enquanto algo se move no painel aberto, o gerenciador de janelas
do Windows (`dwm.exe`) também trabalha um pouco mais, cerca de 9% de um núcleo; quando o painel é
fechado, isso também termina.

## 🔨 Compilar a partir do código-fonte

Para compilar e executar:

```powershell
cargo run --release -p earrust-app
```

[As opções acima](#-testar-sem-mexer-nos-dispositivos-reais) vão depois de `--`:
`cargo run --release -p earrust-app -- --demo --show`.

Durante o desenvolvimento:

```powershell
cargo build
cargo test
cargo clippy --workspace --all-targets -- -D warnings
```

O GitHub Actions executa as mesmas etapas de clippy e de testes a cada push.

## 💻 Linha de comando

```powershell
cargo run -p earrust-cli -- list
cargo run -p earrust-cli -- app-volume discord 40
cargo run -p earrust-cli -- watch 30
```

Execute a ferramenta sem argumentos para ver todos os comandos.

## 🧩 Arquitetura

Todos os objetos COM vivem em uma única thread que pertence ao `AudioEngine`. A camada de interface
conversa com o motor apenas por meio de dados simples (`Snapshot`, `AudioEvent`), de modo que a biblioteca
de interface pode ser substituída sem mexer no núcleo. O espectro é calculado em uma thread própria a partir
do fluxo de loopback do dispositivo de saída; um fluxo de microfone nunca é aberto.

## 📊 Status

| Camada | Crate | Status |
| --- | --- | --- |
| Motor de áudio (WASAPI) | `crates/earrust-core` | Funciona |
| Espectro (loopback + FFT) | `crates/earrust-spectrum` | Funciona |
| Amplificação de volume (capturar, amplificar, reproduzir de novo) | `crates/earrust-boost` | Escrito, ainda não testado com som real |
| Detecção do tema do Windows | `crates/earrust-theme` | Funciona |
| Ícones e nomes dos aplicativos | `crates/earrust-icons` | Funciona |
| Atualizações (GitHub Releases) | `crates/earrust-update` | Funciona, ainda não testado com uma atualização real |
| Aplicativo da área de notificação (GPUI) | `crates/earrust-app` | Funciona, em teste no uso real |
| Ferramenta de linha de comando | `crates/earrust-cli` | Funciona |

## 🙏 Agradecimentos

O layout das interfaces não documentadas de política de áudio do Windows e a curva logarítmica de volume
foram adaptados do projeto [EarTrumpet](https://github.com/File-New-Project/EarTrumpet), licenciado sob a MIT.

## 📄 Licença

Copyright (C) 2026 JustGripex

O EarRust é um software livre: você pode redistribuí-lo e/ou modificá-lo sob os termos da Licença Pública
Geral GNU Affero, conforme publicada pela Free Software Foundation, na versão 3 da Licença ou (a seu
critério) em qualquer versão posterior. O programa é distribuído SEM NENHUMA GARANTIA. Consulte
[LICENSE](../LICENSE) para mais detalhes.

<div align="center">
<br>
<sub>EarRust · Mixer de volume por aplicativo para Windows · © 2026 JustGripex</sub>
</div>
