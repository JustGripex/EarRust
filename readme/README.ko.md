<div align="center">

<img src="../crates/earrust-app/assets/logo/app-icon.svg" width="112" height="112" alt="EarRust">

# EarRust

**Windows용 앱별 볼륨 믹서**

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
  <a href="README.uk.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/uk-inactive-dark.svg"><img src="../docs/images/languages/uk-inactive-light.svg" alt="Українська" height="32"></picture></a>
  <a href="README.ja.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ja-inactive-dark.svg"><img src="../docs/images/languages/ja-inactive-light.svg" alt="日本語" height="32"></picture></a>
  <a href="#earrust"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ko-active-dark.svg"><img src="../docs/images/languages/ko-active-light.svg" alt="한국어" height="32"></picture></a>
  <a href="README.zh-CN.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-CN-inactive-dark.svg"><img src="../docs/images/languages/zh-CN-inactive-light.svg" alt="简体中文" height="32"></picture></a>
  <a href="README.zh-TW.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-TW-inactive-dark.svg"><img src="../docs/images/languages/zh-TW-inactive-light.svg" alt="繁體中文" height="32"></picture></a>
</p>
<!-- languages:end -->

[![최신 릴리스](https://img.shields.io/github/v/release/JustGripex/EarRust?label=%EC%B5%9C%EC%8B%A0%20%EB%A6%B4%EB%A6%AC%EC%8A%A4&color=2f80ed)](https://github.com/JustGripex/EarRust/releases/latest)
[![CI](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/JustGripex/EarRust/actions/workflows/ci.yml)
[![플랫폼: Windows 11](https://img.shields.io/badge/%ED%94%8C%EB%9E%AB%ED%8F%BC-Windows%2011-0078D4)](#-다운로드)
[![라이선스: AGPL-3.0-or-later](https://img.shields.io/badge/%EB%9D%BC%EC%9D%B4%EC%84%A0%EC%8A%A4-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[기능](#-기능) · [다운로드](#-다운로드) · [설정](#-설정) · [업데이트](#-업데이트) · [성능](#-성능) · [소스에서 빌드하기](#-소스에서-빌드하기)

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../docs/images/flyout-en-dark.png">
    <img src="../docs/images/flyout-en-light.png" width="372" alt="EarRust 패널. 맨 위에는 볼륨이 64%인 출력 장치와 실시간 스펙트럼이 있고, 그 아래에는 Discord가 사용 중인 마이크가 있다. 앱 목록에는 시스템 소리, Discord, Microsoft Edge, Spotify, 음소거된 Visual Studio Code가 있고, 맨 아래에는 헤드폰으로 출력되는 Steam이 있다.">
  </picture>
</p>

[EarTrumpet](https://github.com/File-New-Project/EarTrumpet)에서 영감을 받아 Rust로 처음부터 새로 작성한
재구현 프로젝트입니다. 단일 파일 `earrust.exe`(약 9 MB)로 제공되며, 간단한 설치 프로그램으로 설치하거나
포터블 파일로 사용할 수 있습니다.

## ✨ 기능

<table>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/devices-ko-dark.svg"><img src="../docs/images/features/devices-ko-light.svg" width="372" alt="EarRust의 출력 카드를 그린 그림. 장치 목록이 열리고 Headphones가 기본 출력 장치가 된다."></picture><br><b>클릭 한 번으로 출력과 입력 선택</b><br>카드 위쪽의 장치를 클릭하면 장치 목록이 열리고, 선택한 장치가 Windows의 기본 장치가 됩니다.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/routing-ko-dark.svg"><img src="../docs/images/features/routing-ko-light.svg" width="372" alt="EarRust의 앱 목록을 그린 그림. Discord는 헤드폰으로 보내지고 다른 앱은 스피커에 그대로 남아 있다."></picture><br><b>앱 소리를 다른 장치로 보내기</b><br>앱 행의 버튼을 클릭하거나 행을 마우스 오른쪽 버튼으로 클릭하면 그 아래에 출력 장치 목록이 열립니다. 클릭 한 번으로 앱의 소리를 해당 장치로 보내고, "기본 출력 장치 사용"으로 되돌릴 수 있습니다.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/spectrum-ko-dark.svg"><img src="../docs/images/features/spectrum-ko-light.svg" width="372" alt="EarRust를 그린 그림. 볼륨 옆에 실시간 스펙트럼이 있고, 재생 중인 모든 앱에 레벨 미터가 있다."></picture><br><b>실시간 스펙트럼</b><br>출력 카드에 재생 중인 소리의 주파수 분포가 표시됩니다.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/theme-ko-dark.svg"><img src="../docs/images/features/theme-ko-light.svg" width="372" alt="EarRust를 그린 그림. 라이트, 다크, 다른 테마 컬러, 고대비로 바뀐다."></picture><br><b>Windows 테마에 맞춤</b><br>라이트/다크 모드, 테마 컬러, 대비 테마, 텍스트 크기의 변경 사항이 실시간으로 반영됩니다.</td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/settings-ko-dark.svg"><img src="../docs/images/features/settings-ko-light.svg" width="372" alt="EarRust의 설정 페이지를 그린 그림. 언어 목록이 열리고 언어가 선택된다."></picture><br><b>패널 안에서 바로 설정</b><br>"애니메이션", "로그인할 때 자동으로 시작", "언어", "자동으로 업데이트 확인"이 한 페이지에 모여 있습니다.</td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/features/update-ko-dark.svg"><img src="../docs/images/features/update-ko-light.svg" width="372" alt="EarRust의 업데이트 카드를 그린 그림. 새 버전이 발견되어 다운로드되고 다시 시작할 준비가 된다."></picture><br><b>자체 업데이트</b><br>GitHub Releases에서 새 버전을 다운로드하고 검증한 다음 스스로를 교체합니다.</td>
</tr>
</table>

<table>
<tr>
<td width="50%" valign="top"><b>알림 영역에서 대기</b><br>아이콘을 클릭하면 패널이 열리고, 아이콘 위에서 마우스 휠을 돌리면 마스터 볼륨이 바뀝니다.</td>
<td width="50%" valign="top"><b>앱별 볼륨</b><br>모든 앱에 슬라이더, 음소거 버튼, 실시간 레벨 미터가 있습니다.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>녹음 중인 앱 표시</b><br>입력 카드에 마이크를 사용 중인 앱이 표시됩니다(정보 표시 전용).</td>
<td width="50%" valign="top"><b>애니메이션</b><br>기본적으로 켜져 있으며 설정에서 끌 수 있습니다.</td>
</tr>
<tr>
<!-- languages: the list in crates/earrust-app/src/strings.rs -->
<td width="50%" valign="top"><b>14개 인터페이스 언어</b><br>English, Deutsch, Español, Français, Italiano, Polski, Português (Brasil), Türkçe, Русский, Українська, 日本語, 한국어, 简体中文, 繁體中文. 기본적으로 Windows의 언어를 사용합니다.</td>
<td width="50%" valign="top"><b>단일 파일</b><br>설치 프로그램은 <code>earrust.exe</code> 하나만 설치합니다. 설치하고 싶지 않다면 이 파일을 다운로드하여 실행하면 됩니다.</td>
</tr>
</table>

<sub>표의 그림은 앱 자체의 텍스트와 색상을 바탕으로 스크립트가 만든 것입니다. 맨 위의 스크린샷은 실제 화면으로, 가짜 장치와 앱을 보여 주는 <code>--demo</code> 모드의 영어 인터페이스입니다.</sub>

## 📦 다운로드

[최신 릴리스 페이지](https://github.com/JustGripex/EarRust/releases/latest)에서 `EarRustSetup.exe`를 다운로드하여
두 번 클릭하세요. 설치 프로그램은 EarRust를 현재 사용자 계정에만, `%LOCALAPPDATA%\Programs\EarRust` 폴더에
설치하고 시작 메뉴에 추가하며, 원하면 로그인할 때 자동으로 시작되게 합니다. 관리자 권한은 필요하지 않습니다.
설치한 뒤에는 Windows의 **설정 > 앱 > 설치된 앱**에 EarRust가 표시되며 그곳에서 제거할 수 있습니다.
Windows 11용으로 작성되었으며 Windows 10에서는 사용해 보지 않았습니다.

설치 프로그램과 아래의 포터블 파일 모두 서명이 없으므로 처음 실행할 때 Windows SmartScreen 경고가 표시될 수
있습니다. 위 페이지에서 다운로드한 파일이라면 **추가 정보**를 클릭한 다음 **실행**을 클릭하세요.

모든 릴리스에는 `EarRustSetup.exe.sha256` 파일과 `earrust.exe.sha256` 파일이 함께 제공됩니다. 다운로드한 파일의 해시를 해당 파일과 비교하려면 다음 명령을 사용하세요.

```powershell
(Get-FileHash EarRustSetup.exe -Algorithm SHA256).Hash
```

### 설치하지 않고 사용하기

설치하고 싶지 않다면 같은 페이지에서 포터블 파일 `earrust.exe`를 다운로드하여 실행하세요. 업데이트할 때 파일이
그 자리에서 교체되고 "로그인할 때 자동으로 시작"도 해당 경로를 기억하므로, 파일을 계속 둘 수 있는 폴더에
넣으세요. 삭제하려면 "로그인할 때 자동으로 시작"이 켜져 있는 경우 끄고, EarRust를 종료한 다음 파일을
삭제하세요.

### 제거

Windows에서 **설정 > 앱 > 설치된 앱**을 열고 EarRust를 제거하세요. "내 설정도 삭제"를 켜지 않으면 설정은
그대로 유지됩니다. 실행 중인 프로그램은 자기 자신을 삭제할 수 없으므로 임시 파일 폴더에
`EarRust-uninstall-<숫자>.exe` 파일 하나가 남으며, 이 파일은 Windows가 정리하거나 다음에 설치할 때 삭제됩니다.

## 🧪 실제 장치를 건드리지 않고 사용해 보기

```powershell
.\earrust.exe --demo --show
```

| 옵션 | 기능 |
| --- | --- |
| `--demo` | 가짜 장치와 앱으로 실행 |
| `--read-only` | 실제 장치를 표시하되 아무것도 변경하지 않음 |
| `--show` | 패널을 바로 열기 |
| `--settings` | 설정 페이지 열기 |
| `--theme light\|dark`, `--accent #rrggbb`, `--high-contrast`, `--text-scale 2` | 모양 고정 |
| `--reduce-motion` | 애니메이션 끄기 |
| `--lang tr`, `--lang de`, `--lang zh-CN` … | 언어 고정 |
| `--install` | 설치 창 열기 |
| `--uninstall` | 제거 창 열기 |
| `--quiet` | `--install` 또는 `--uninstall`과 함께 사용하면 창 없이 실행(설정은 항상 유지됨) |

마지막 세 옵션은 설치 프로그램용이며 설치된 EarRust를 변경합니다. `--demo`나 `--read-only`로
시작한 EarRust는 평소에 실행하는 EarRust와 별개로 취급되며, 둘을 나란히 실행할 수 있습니다.

## 🔧 설정

설정은 `%APPDATA%\EarRust\settings.ini`에 `key = value` 형식의 줄로 저장됩니다. 항목은 `animations`,
`spectrum`, `volume_sound`, `boost`, `shortcut`, `language`, `check_updates`입니다. 파일은 설정을 변경할 때만 기록되며,
인식할 수 없는 줄은 그대로 유지됩니다. "로그인할 때 자동으로 시작"과 전역 키보드 단축키는 설정
페이지에 있습니다. 단축키는 기본적으로 설정되어 있지 않습니다. 활성 창이 있는 모니터에서 패널을 열고 닫으며,
테두리 없는 전체 화면 게임 위에서도 작동합니다.

`boost`는 설정 페이지의 "볼륨 부스트"를 켜지 않는 한 꺼져 있습니다. 켜면 출력 장치와 그 장치의 앱 볼륨을
200%까지 올릴 수 있으며, 마이크는 100%에 머뭅니다. Windows 자체에는 100%를 넘는 볼륨이 없으므로 EarRust가
그런 앱의 소리를 캡처해 증폭한 뒤 직접 재생하며, 리미터가 큰 소리 구간이 찌그러지지 않게 합니다. 이 소리는
조금 늦게, 스테레오로 들립니다.

## 🔄 업데이트

EarRust는 [이 저장소의 릴리스](https://github.com/JustGripex/EarRust/releases)를 확인합니다.
새 버전이 있으면 다운로드하여 SHA-256 해시와 파일 자체의 버전 정보를 검증한 다음, 기존 파일이 있던
자리에 넣습니다. 새 버전이 제대로 시작되지 않으면 이전 파일로 돌아갑니다.
자동 확인은 설정에서 끌 수 있습니다.

릴리스를 게시하는 절차와 앞으로 절대 변경해서는 안 되는 규칙은
[docs/RELEASING.md](../docs/RELEASING.md)에 있습니다.

## ⚡ 성능

Ryzen 5 5600X(스레드 12개)와 143 Hz 디스플레이에서 측정했습니다. 프로세서 열 중 첫 번째는 코어 하나를
기준으로 한 백분율이고, 두 번째는 프로세서 전체를 기준으로 한 비율로 작업 관리자에 표시되는 값입니다.

| 상태 | 코어 하나 | 프로세서 전체(작업 관리자) | 메모리(작업 집합) | 자체 메모리(개인 작업 집합) |
| --- | --- | --- | --- | --- |
| 알림 영역에서 대기, 패널을 연 적 없음 | 0% | 0% | 약 20 MB | 약 3 MB |
| 알림 영역에서 대기, 패널을 열었다 닫은 후 | 0% | 0% | 약 32 MB | 약 5 MB |
| 패널 열림, 무음 | 약 0.7% | 약 0.06% | 약 80 MB | 약 30 MB |
| 패널 열림, 레벨 움직임(`--demo`) | 약 5.6% | 약 0.47% | 약 56 MB | 약 17 MB |

레벨이 바뀌면 창 전체가 아니라 바뀐 부분만 다시 그리며, 열린 패널에서 움직이는 것이 없는 동안에는
아무것도 그리지 않습니다.

작업 집합의 대부분은 다른 프로그램과 공유하는 Windows 및 그래픽 드라이버 파일이며, EarRust만 사용하는
메모리는 마지막 열에 있습니다. `--demo` 행은 가짜 장치로 측정했고 음악도 EarRust가 직접 만들어 내며,
실제 장치의 레벨을 읽는 데 드는 비용은 포함하지 않습니다. 열린 패널에서 무언가 움직이는 동안에는 Windows의 창
관리자(`dwm.exe`)도 코어 하나의 약 9%만큼 더 일하며, 패널을 닫으면 이것도 끝납니다.

## 🔨 소스에서 빌드하기

빌드하고 실행하려면:

```powershell
cargo run --release -p earrust-app
```

[위의 옵션](#-실제-장치를-건드리지-않고-사용해-보기)은 `--` 뒤에 지정합니다.
예: `cargo run --release -p earrust-app -- --demo --show`

개발할 때:

```powershell
cargo build
cargo test
cargo clippy --workspace --all-targets -- -D warnings
```

GitHub Actions는 푸시할 때마다 동일한 clippy 및 테스트 단계를 실행합니다.

## 💻 명령줄

```powershell
cargo run -p earrust-cli -- list
cargo run -p earrust-cli -- app-volume discord 40
cargo run -p earrust-cli -- watch 30
```

모든 명령을 보려면 인수 없이 도구를 실행하세요.

## 🧩 아키텍처

모든 COM 개체는 `AudioEngine`이 소유한 단일 스레드에 존재합니다. 인터페이스 계층은
단순한 데이터(`Snapshot`, `AudioEvent`)를 통해서만 엔진과 통신하므로, 코어를 건드리지 않고 UI 라이브러리를
교체할 수 있습니다. 스펙트럼은 별도의 전용 스레드에서 출력 장치의 루프백 스트림을 바탕으로 계산되며,
마이크 스트림은 절대 열지 않습니다.

## 📊 상태

| 계층 | 크레이트 | 상태 |
| --- | --- | --- |
| 오디오 엔진(WASAPI) | `crates/earrust-core` | 작동함 |
| 스펙트럼(루프백 + FFT) | `crates/earrust-spectrum` | 작동함 |
| 볼륨 부스트(캡처, 증폭, 다시 재생) | `crates/earrust-boost` | 작성됨, 실제 소리로는 아직 테스트하지 않음 |
| Windows 테마 감지 | `crates/earrust-theme` | 작동함 |
| 앱 아이콘 및 이름 | `crates/earrust-icons` | 작동함 |
| 업데이트(GitHub Releases) | `crates/earrust-update` | 작동함, 실제 업데이트로는 아직 테스트하지 않음 |
| 알림 영역 앱(GPUI) | `crates/earrust-app` | 작동함, 실제로 사용하며 테스트 중 |
| 명령줄 도구 | `crates/earrust-cli` | 작동함 |

## 🙏 감사의 말

문서화되지 않은 Windows 오디오 정책 인터페이스의 레이아웃과 로그 볼륨 곡선은
MIT 라이선스로 배포되는 [EarTrumpet](https://github.com/File-New-Project/EarTrumpet) 프로젝트의 것을 바탕으로 수정했습니다.

## 📄 라이선스

Copyright (C) 2026 JustGripex

EarRust는 자유 소프트웨어입니다. 자유 소프트웨어 재단(Free Software Foundation)이 발표한 GNU Affero General
Public License 버전 3 또는 (선택에 따라) 그 이후 버전의 조건에 따라 재배포하거나 수정할 수 있습니다.
이 프로그램은 어떠한 보증도 없이 배포됩니다. 자세한 내용은
[LICENSE](../LICENSE)를 참조하세요.

<div align="center">
<br>
<sub>EarRust · Windows용 앱별 볼륨 믹서 · © 2026 JustGripex</sub>
</div>
