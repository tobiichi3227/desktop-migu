# Desktop Migu

[English](README.md) · **한국어** · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

<img align="right" src="web/public/images/still.png" alt="앉아 있는 밐빵이" width="160">

커서에 매달려 그네를 타고 창 위에 걸터앉는 3D 데스크톱 펫, **밐빵이**입니다.
Rust와 wgpu로 만든 하츠네 미쿠 비공식 팬 프로젝트입니다.

커서를 좌우로 두세 번 흔들어 보세요. 밐빵이가 달려와 두 손으로 커서를 잡으면 천천히 그네를 태워 주세요. 너무 세게 흔들어서 토라졌다면 머리를 살살 쓰다듬어 주세요.

## 실행하기

[Apple Silicon Mac용 ZIP](https://github.com/mercen-lee/desktop-migu/releases/latest/download/Desktop-Migu-macOS-arm64.zip) 또는 [Windows x64용 ZIP](https://github.com/mercen-lee/desktop-migu/releases/latest/download/Desktop-Migu-Windows-x64.zip)을 받아 압축을 풀고 `Desktop Migu.app` 또는 `Desktop Migu.exe`를 여세요.

Linux x64에서는 [최신 릴리스](https://github.com/mercen-lee/desktop-migu/releases/latest)에서 `Desktop-Migu-Linux-x64.tar.gz`를 받아 압축을 풀고 폴더 안에서 `./migu`를 실행하세요. 파일이 없다면 [소스에서 빌드](#소스에서-빌드하기)할 수 있습니다. 필요한 라이브러리와 데스크톱별 지원 범위는 [Fedora 설치 안내](#fedora에서-실행하기)를 참고하세요.

처음에는 튜토리얼 창이 열립니다. 마지막에 밐빵이를 들어 올리면 바탕화면으로 데려올 수 있어요.

### 업데이트하기

메뉴 막대나 트레이의 밐빵이 아이콘을 누르면 현재 버전이 보입니다. 실행할 때와 이후 12시간마다 [GitHub Releases](https://github.com/mercen-lee/desktop-migu/releases/latest)에서 최신 정식 버전을 확인합니다. 연결에 실패하면 한 시간 뒤에 다시 확인합니다. 메뉴에서 직접 다시 확인할 수도 있어요.

새 버전이 있으면 **업데이트하고 다시 시작**을 누르세요. 이때만 설치 파일을 받고, 크기와 SHA-256, 배포자 서명을 검사한 뒤 앱을 교체합니다. 설정은 유지됩니다. 검증에 실패하면 설치를 중단하고 기존 앱을 계속 실행합니다.

앱에 배포자 공개키가 없거나 릴리스에 해당 기기용 파일 또는 서명이 없으면 **다운로드 페이지 열기**만 표시됩니다. 설치 폴더에 쓰기 권한이 없거나 시스템에서 OpenSSH의 `ssh-keygen -Y verify`를 지원하지 않을 때도 마찬가지입니다. Linux에서는 업데이트에 `curl`, `tar`, `sha256sum`, `ssh-keygen`을 사용합니다.

## 밐빵이와 놀기

| 하고 싶은 일 | 이렇게 해 보세요 |
| --- | --- |
| 친구 부르기 | 앱을 다시 실행할 때마다 밐빵이가 한 마리씩 더 나타나요. 같은 화면에서 가까이 쉬는 밐빵이들은 가끔 서로 손을 흔들어요. |
| 한 마리씩 돌려보내기 | 두 마리 이상일 때만 트레이에 **한 마리 돌려보내기**가 나타나요. 누르면 마지막에 부른 밐빵이부터 돌아가요. **밐빵이 종료**를 누르면 모두 돌아갑니다. |
| 그네 태우기 | 커서를 흔들어 부른 뒤 매달리면 좌우로 움직이세요. 클릭하면 손을 놓습니다. |
| 다른 모니터로 옮기기 | 밐빵이를 들어서 원하는 화면으로 끌어가세요. 커서에 매달려 있을 때도 화면을 건널 수 있어요. |
| 창 위에 앉히기 | 발이 창 윗변보다 높을 때 놓으세요. 창을 옮기면 밐빵이도 따라갑니다. |
| 크기 바꾸기 | 메뉴 막대나 트레이에서 밐빵이 아이콘을 누르고 **설정 → 크기**에서 50%, 100%, 150%, 200% 중 하나를 고르세요. |
| 로그인할 때 자동 실행하기 | **설정 → 컴퓨터 시작 시 자동 실행**을 체크하세요. 체크를 해제하면 다음 로그인부터 자동 실행되지 않아요. |
| 달래기 | 머리 위를 짧게 오가며 쓰다듬어 주세요. |
| 소리 끄기 · 종료하기 | 밐빵이 아이콘을 누르고 **설정 → 효과음**을 끄거나 **밐빵이 종료**를 고르세요. |

macOS, Windows, X11에서는 주 모니터에서 시작합니다. 사용 중인 모니터를 분리하면 남아 있는 화면으로 돌아옵니다. Wayland에서는 컴포지터가 지정한 화면에서 동작합니다.

트레이 아이콘은 하나이고 크기와 효과음 설정은 모두 함께 사용합니다. 앱을 완전히 종료하고 다시 열면 한 마리로 시작합니다. 선택한 크기는 다음 실행에도 유지됩니다. 튜토리얼에서는 설명을 가리지 않도록 기본 크기로 표시합니다. 창 모드에서는 `S` 키로 네 가지 크기를 차례로 바꿀 수 있습니다.

자동 실행은 현재 사용자에게만 적용되며 기본값은 꺼짐입니다. Linux에서는 설치 옵션 `--autostart`와 같은 XDG 자동 시작 항목을 사용합니다. 컴포지터 설정에 직접 추가한 시작 명령은 트레이에서 해제할 수 없습니다.

데스크톱 모드에서는 커서 위치와 창의 위치·겹침 순서를 읽습니다. 창 내용을 캡처하거나 창 제목을 저장하지 않습니다. 동작 판단과 소리 재생은 기기에서 이루어집니다.

## 소스에서 빌드하기

[Rust와 Cargo](https://rustup.rs/)를 설치한 뒤 프로젝트 루트에서 실행하세요. 모델과 음성 154개가 실행 파일에 포함됩니다.

```sh
cargo run --release --locked
```

창 안에서만 놀려면 명령 끝에 `-- --windowed`를, 튜토리얼을 다시 보려면 `-- --tutorial`을 붙이세요. 테스트는 `cargo test --release --locked`로 실행합니다.

| 환경 | 실행 조건 |
| --- | --- |
| macOS | 배포 스크립트는 현재 Mac의 아키텍처로 빌드합니다. 웹사이트에서 제공하는 빌드는 Apple Silicon용입니다. |
| Windows | 데스크톱 모드에는 DirectX 12가 필요합니다. |
| Linux | ALSA와 Wayland/X11 개발 라이브러리가 필요합니다. 아래 Fedora 설치 안내를 참고하세요. |

### Fedora에서 실행하기

Fedora에서는 [rustup](https://rustup.rs/)으로 Rust 1.90 이상을 설치한 뒤 다음 패키지를 설치하세요.

```sh
sudo dnf install gcc pkgconf-pkg-config alsa-lib-devel wayland-devel \
  libxkbcommon-devel libX11-devel
sudo dnf install mesa-vulkan-drivers vulkan-loader pipewire-alsa
```

그다음 저장소 루트에서 빌드하고 현재 사용자 계정에 설치합니다.

```sh
cargo build --release --locked
tools/install-linux.sh --skip-build
```

릴리스 압축 파일로 설치할 때는 실행 라이브러리를 먼저 설치하세요.

```sh
sudo dnf install libwayland-client libwayland-cursor libwayland-egl \
  libxkbcommon libX11 alsa-lib mesa-vulkan-drivers vulkan-loader pipewire-alsa
```

`tools/install-linux.sh`는 실행 파일을 `~/.local/bin/migu`에, `.desktop` 파일과 아이콘을 `~/.local/share`에 설치합니다. 자동 실행은 `--autostart`로 설정하세요. niri를 단독으로 실행한다면 `~/.config/niri/config.kdl`에 `spawn-at-startup "migu"`를, Hyprland에서는 `hyprland.conf`에 `exec-once = migu`를 추가해도 됩니다. `tools/package-linux.sh`로 만든 압축 파일에서는 `./install.sh`에 같은 옵션을 사용할 수 있습니다.

#### Wayland에서 커서를 흔들어 부르기

niri처럼 전역 커서 위치를 알려 주지 않는 환경에서는 마우스나 터치패드의 상대 이동으로 흔들기를 인식합니다. 밐빵이 밖에서의 커서 위치는 추정값이므로 실제 위치와 차이가 날 수 있습니다. 클릭과 쓰다듬기는 Wayland가 밐빵이 위에서 전달한 입력으로만 처리합니다.

- `migu --check-input`으로 사용 가능한 포인터 장치를 확인하세요. 접근 권한 없이도 밐빵이 위에서 마우스를 사용할 수 있습니다.
- `--input-access`는 선택 사항입니다. 관리자 권한으로 `/etc/udev/rules.d/70-migu-mouse.rules`를 설치합니다. 이 규칙은 키보드로 분류되지 않은 마우스, 포인팅 스틱과 터치패드에 적용됩니다. 앱도 키보드 키가 있는 복합 장치를 제외합니다.
- **권한 범위**에 주의하세요. systemd의 `uaccess`는 활성 사용자 계정에 해당 장치의 읽기·쓰기 권한을 줍니다. 밐빵이는 읽기 전용으로 열지만 같은 사용자로 실행되는 다른 프로그램도 이 권한을 사용할 수 있습니다.
- 규칙을 제거하려면 밐빵이를 종료하고 설치 프로그램에 `--remove-input-access`를 붙여 실행하세요. 기존 권한이 남아 있다면 장치를 다시 연결하거나 시스템을 재시작한 뒤 `migu --check-input`으로 확인하세요.

Linux 데스크톱 모드는 컴포지터마다 지원 범위가 다릅니다.

| 세션 | 데스크톱 모드 |
| --- | --- |
| niri | wlr-layer-shell 오버레이로 동작합니다. 창 위치와 여닫힘은 niri IPC로 읽습니다. 포인터 장치를 읽을 수 있으면 빈 바탕화면에서도 커서를 흔들어 부를 수 있습니다. |
| Hyprland | wlr-layer-shell 오버레이와 Hyprland IPC로 창 위치, 전역 커서 위치, 전체 화면을 읽습니다. 데스크톱 모드 전체 기능이 동작합니다. |
| KDE Plasma 6 (Wayland) | 창 위치와 전역 커서를 KWin 스크립트로 읽습니다. 스크립트는 밐빵이가 켜져 있는 동안에만 동작합니다. 패널 위에 서며, 데스크톱 모드 전체 기능이 동작합니다. |
| X11 | 컴포지터와 EWMH 창 관리자가 있는 X11에서 동작합니다. |
| 기타 Wayland | wlr-layer-shell을 지원하면 패널이 예약한 공간을 제외한 바탕화면에서 동작합니다. 포인터 장치 읽기 권한이 있으면 빈 바탕화면에서도 커서 흔들기로 부를 수 있고, 창 위치와 전역 커서는 읽지 못해 바닥에서만 놉니다. wlr-layer-shell이 없으면 창 모드로 열립니다. |

KDE Plasma Wayland에서는 처음 실행할 때 화면 배율에 맞춰 2~4배 해상도로 동작을 미리 그려 둡니다. 준비하는 동안에도 바로 놀 수 있습니다. 이후 혼자 놀 때는 초당 20장씩 캐시에서 꺼내 보여 주고, 커서를 가까이 움직이거나 잡아 올리면 실시간 3D로 전환합니다. 캐시를 쓰는 동안에는 시선과 입 모양이 실시간 동작과 조금 다를 수 있습니다.

캐시 파일은 `$XDG_CACHE_HOME/net.mercen.migu/animation.shm`에 저장됩니다. 기본 위치는 `~/.cache/net.mercen.migu/animation.shm`이며 2배 해상도에서 약 300 MiB를 사용합니다. 여러 밐빵이가 하나의 캐시를 공유합니다. 실행 파일이 바뀌거나 더 높은 해상도가 필요하면 자동으로 다시 만듭니다. 캐시 없이 항상 실시간 3D로 실행하려면 `./migu --full-physics`를 사용하세요.

X11에서 Mesa 24.0.2 미만의 소프트웨어 Vulkan 드라이버(lavapipe)를 쓰면 투명 창이 보이지 않는 문제가 있어 자동으로 OpenGL로 전환합니다. 이 경우 Fedora에서는 `mesa-libEGL`과 `mesa-dri-drivers`가 필요합니다.

트레이 아이콘은 Noctalia, Waybar처럼 StatusNotifierItem(D-Bus)을 지원하는 패널이나 셸에 표시됩니다. 트레이가 없어도 프로그램은 계속 동작합니다.

### 웹 데모

홈페이지는 Astro와 WebAssembly로 만듭니다. Node.js 24와 Rust를 설치한 뒤 저장소 루트에서 실행하세요.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.122 --locked
npm --prefix web ci
npm --prefix web run dev
```

[로컬 사이트](http://localhost:4321/)에서 확인하세요. [번역 문구](web/words.json)를 바꾸면 네 언어의 페이지에 반영됩니다. `tools/web.sh`로 배포용 파일을 `dist/site/`에 만들 수 있습니다. 웹사이트는 Google 태그 관리자를 사용합니다.

## 릴리스와 배포

- `v1.2.3` 형식의 태그를 푸시하면 [릴리스 워크플로](.github/workflows/release.yml)가 태그의 버전으로 macOS arm64, Windows x64, Linux x64 앱을 빌드해 GitHub Releases에 올립니다. GitHub에서 직접 정식 릴리스를 게시한 경우에는 기존 파일을 유지하고 누락된 파일만 추가합니다.
- 홈페이지는 GitHub에서 최신으로 지정한 릴리스의 압축 파일을 내려받습니다. [다운로드 주소](web/src/site.js)에 쓰는 파일명은 각 버전에서 동일하게 유지하세요.
- [웹 배포 워크플로](.github/workflows/web.yml)는 `main`에 웹사이트나 데모 관련 변경이 올라오거나 릴리스가 완료되면 실행됩니다. 최신 정식 릴리스에 macOS와 Windows용 ZIP, Linux용 tar.gz가 모두 준비된 경우에만 최신 `main`을 Vercel에 배포합니다.

처음 연결할 때는 Vercel 프로젝트의 루트 디렉터리를 저장소 최상위로 설정하고 `migu.mercen.net`을 연결하세요. GitHub의 `Release` 환경에 `VERCEL_TOKEN`, `VERCEL_ORG_ID`, `VERCEL_PROJECT_ID`를 시크릿으로 등록합니다. 중복 배포를 막기 위해 [Vercel 설정](vercel.json)에서 Git 자동 배포를 껐습니다.

### 업데이트 서명 설정

1. 업데이트에만 사용할 OpenSSH Ed25519 키 쌍을 준비합니다. 공개키 한 줄(`ssh-ed25519 …`)을 GitHub Actions 저장소 변수 `MIGU_UPDATE_PUBLIC_KEY`에 등록합니다. 빌드할 때 이 키가 앱에 포함됩니다.
2. GitHub의 `UpdateSigning` 환경에 승인자와 배포 가능한 태그를 지정한 다음, 해당 환경의 시크릿 `MIGU_UPDATE_SIGNING_KEY`에 서명용 개인키를 등록합니다. 비대화형 서명에 쓰므로 암호 입력이 필요 없는 전용 키를 사용하고 개인키는 저장소에 넣지 마세요.
3. 빌드가 끝나면 GitHub Actions에서 태그와 커밋을 확인하세요. [**Review deployments**](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/review-deployments)를 누르고 `UpdateSigning`을 선택한 뒤 **Approve and deploy**를 누릅니다. 릴리스 워크플로는 빌드와 분리된 서명 작업에서 각 압축 파일을 버전과 파일명에 묶어 서명합니다. 예를 들어 `v1.2.3`의 macOS 서명에는 `desktop-migu/v1.2.3/Desktop-Migu-macOS-arm64.zip`을 사용합니다. 압축 파일과 `.sig` 파일을 함께 게시합니다.

공개키가 없는 빌드는 수동 다운로드만 지원합니다. 최초로 공개키를 포함한 버전은 직접 설치해야 합니다. 키를 교체하면 기존 공개키를 포함한 앱은 새 키로 서명한 파일을 설치할 수 없습니다.

## 크레딧과 라이선스

디자인 **요메네** · [X](https://x.com/vocaloid_x39) · [Instagram](https://www.instagram.com/yomene_39/)

모델링 **BlueCu** · [X](https://x.com/B1ue_save)

Hatsune Miku © Crypton Future Media, INC. 2007 · [피아프로 캐릭터 라이선스](https://piapro.jp/license/pcl/summary)

[MIT 라이선스](LICENSE)는 소스 코드에만 적용됩니다. [크레딧과 이용 안내](CREDITS.md)
