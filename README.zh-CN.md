# Desktop Migu

[English](README.md) · [한국어](README.ko.md) · [日本語](README.ja.md) · **简体中文**

<img align="right" src="web/public/images/still.png" alt="坐着的 Fufu" width="160">

**Fufu** 是一只会抓住鼠标荡秋千，也会坐在窗口上的 3D 桌面宠物。
这是一个使用 Rust 和 wgpu 制作的初音未来非官方粉丝项目。

试着左右快速晃动鼠标两三次。Fufu 会跑来用双手抓住鼠标，请缓缓地带她荡秋千。要是晃得太猛让她闹别扭了，就轻轻摸摸她的头吧。

## 开始使用

下载 [Apple 芯片 Mac 版 ZIP](https://github.com/mercen-lee/desktop-migu/releases/latest/download/Desktop-Migu-macOS-arm64.zip) 或 [Windows x64 版 ZIP](https://github.com/mercen-lee/desktop-migu/releases/latest/download/Desktop-Migu-Windows-x64.zip)，解压后打开 `Desktop Migu.app` 或 `Desktop Migu.exe`。

在 Linux x64 上，从[最新发行版](https://github.com/mercen-lee/desktop-migu/releases/latest)下载并解压 `Desktop-Migu-Linux-x64.tar.gz`，然后在解压后的目录中运行 `./migu`。如果找不到该文件，可以[从源码构建](#从源码构建)。所需的库和各桌面环境的支持情况请参阅 [Fedora 安装说明](#在-fedora-上运行)。

首次运行会打开教程窗口。最后把 Fufu 抱起来，就能把她带到桌面上。

### 更新

点击菜单栏或托盘中的 Fufu 图标即可查看当前版本。应用启动时会检查 [GitHub Releases](https://github.com/mercen-lee/desktop-migu/releases/latest) 的最新正式版本，之后每 12 小时检查一次。连接失败后会在一小时后重试，也可以从菜单手动重新检查。

有新版本时，请点击 **更新到 vX.Y.Z 并重新启动**。只有在此时才会下载安装文件，应用会检查大小、SHA-256 和发布者签名，然后替换应用。设置会保留。验证失败时会中止安装，并继续运行现有应用。

如果应用未包含发布者公钥，或者发行版没有本机适用的文件或签名，菜单只会显示 **打开 vX.Y.Z 下载页面**。安装目录没有写入权限，或者系统不支持 OpenSSH 的 `ssh-keygen -Y verify` 时也是如此。在 Linux 上，更新功能使用 `curl`、`tar`、`sha256sum` 和 `ssh-keygen`。

## 和 Fufu 一起玩

| 想做什么 | 试试这样做 |
| --- | --- |
| 呼唤朋友 | 应用运行时，每再打开一次，就会多出现一只 Fufu。同一屏幕上挨着休息的 Fufu 偶尔会互相挥手。 |
| 一次送走一只 | 只有两只或更多 Fufu 时，托盘中才会出现 **送走一个**。点击后会从最后呼唤的 Fufu 开始回家。点击 **退出 Fufu** 会让所有 Fufu 回家。 |
| 荡秋千 | 晃动鼠标呼唤她，等她抓住后左右移动。点击即可让她松手。 |
| 移到其他显示器 | 抱起 Fufu 并拖到目标显示器。即使她抓着鼠标也可以跨越显示器。 |
| 坐到窗口上 | 当脚高于窗口上边缘时放下她。移动窗口时她也会跟着移动。 |
| 更改大小 | 点击菜单栏或托盘中的 Fufu 图标，在 **设置 → 大小** 中选择 50%、100%、150% 或 200%。 |
| 登录时自动启动 | 勾选 **设置 → 登录时自动启动**。取消勾选后，下次登录起不会自动启动。 |
| 哄她开心 | 在头顶上方短距离来回移动鼠标抚摸她。 |
| 关闭声音或退出 | 点击 Fufu 图标，在 **设置 → 音效** 中关闭声音，或选择 **退出 Fufu**。 |

在 macOS、Windows 和 X11 中，Fufu 会从主显示器开始。拔掉正在使用的显示器时，她会回到仍然可用的显示器。在 Wayland 中，她会在合成器指定的显示器上运行。

托盘图标只有一个，大小和音效设置由所有 Fufu 共享。完全退出应用后再次打开时，会从一只 Fufu 开始。选择的大小会在下次启动后保留。教程中会以默认大小显示，避免遮挡说明。在窗口模式下，可用 `S` 键依次切换四种大小。

自动启动仅适用于当前用户，默认关闭。在 Linux 中，它使用与安装选项 `--autostart` 相同的 XDG 自动启动项。无法从托盘中移除直接添加到合成器配置的启动命令。

在桌面模式中，应用会读取鼠标位置以及窗口的位置和堆叠顺序。它不会截取窗口内容，也不会保存窗口标题。行为判断和声音播放都在设备上完成。

## 从源码构建

安装 [Rust 和 Cargo](https://rustup.rs/)，然后在项目根目录中运行。模型和 154 段语音会被包含在可执行文件中。

```sh
cargo run --release --locked
```

若只想在窗口中玩，请在命令末尾添加 `-- --windowed`。若要再次查看教程，请添加 `-- --tutorial`。可使用 `cargo test --release --locked` 运行测试。

| 环境 | 运行要求 |
| --- | --- |
| macOS | 发布脚本会为当前 Mac 的架构构建。网站提供的是 Apple Silicon 构建。 |
| Windows | 桌面模式需要 DirectX 12。 |
| Linux | 需要 ALSA 以及 Wayland/X11 开发库。请参阅下面的 Fedora 安装说明。 |

### 在 Fedora 上运行

在 Fedora 上，先使用 [rustup](https://rustup.rs/) 安装 Rust 1.90 或更高版本，再安装以下软件包。

```sh
sudo dnf install gcc pkgconf-pkg-config alsa-lib-devel wayland-devel \
  libxkbcommon-devel libX11-devel
sudo dnf install mesa-vulkan-drivers vulkan-loader pipewire-alsa
```

接着在仓库根目录构建，并安装到当前用户账户。

```sh
cargo build --release --locked
tools/install-linux.sh --skip-build
```

从发布压缩包安装时，请先安装运行时库。

```sh
sudo dnf install libwayland-client libwayland-cursor libwayland-egl \
  libxkbcommon libX11 alsa-lib mesa-vulkan-drivers vulkan-loader pipewire-alsa
```

`tools/install-linux.sh` 会把可执行文件安装到 `~/.local/bin/migu`，并将 `.desktop` 文件和图标安装到 `~/.local/share`。使用 `--autostart` 可设置自动启动。如果单独运行 niri，可以在 `~/.config/niri/config.kdl` 中添加 `spawn-at-startup "migu"`，在 Hyprland 中可以在 `hyprland.conf` 添加 `exec-once = migu`。使用 `tools/package-linux.sh` 生成的压缩包时，可向 `./install.sh` 传入相同选项。

#### 在 Wayland 上晃动鼠标来呼唤 Fufu

在 niri 等不会提供全局鼠标位置的环境中，应用会根据鼠标或触控板的相对移动来识别晃动。Fufu 以外区域的鼠标位置是估算值，可能与实际位置有差异。点击和抚摸只会处理 Wayland 在 Fufu 上方传递的输入。

- 使用 `migu --check-input` 查看可用的指针设备。没有访问权限时，仍可在 Fufu 上方使用鼠标。
- `--input-access` 是可选项。它会以管理员权限安装 `/etc/udev/rules.d/70-migu-mouse.rules`。此规则适用于未归类为键盘的鼠标、指点杆和触控板。应用也会排除带有键盘按键的复合设备。
- 请注意 **权限范围**。systemd 的 `uaccess` 会把相关设备的读写权限授予当前活跃的用户帐户。Fufu 只会以只读方式打开设备，不过同一用户运行的其他程序也可以使用这项权限。
- 要移除规则，请先退出 Fufu，再以 `--remove-input-access` 运行安装程序。如果旧权限仍保留，请重新连接设备或重启系统，然后用 `migu --check-input` 确认。

Linux 桌面模式在不同合成器上的支持范围不同。

| 会话 | 桌面模式 |
| --- | --- |
| niri | 使用 wlr-layer-shell 覆盖层运行。通过 niri IPC 读取窗口的位置和开关状态。能够读取指针设备时，即使在空白桌面上也可以通过晃动鼠标呼唤 Fufu。 |
| Hyprland | 使用 wlr-layer-shell 覆盖层和 Hyprland IPC 读取窗口位置、全局鼠标位置和全屏状态。桌面模式完整可用。 |
| KDE Plasma 6 Wayland | 通过 KWin 脚本读取窗口位置和全局鼠标位置。脚本仅在 Fufu 运行期间启用。她会站在面板上方，桌面模式完整可用。 |
| X11 | 在带有合成器和 EWMH 窗口管理器的 X11 环境中可用。 |
| 其他 Wayland | 支持 wlr-layer-shell 时，会在面板预留区域之外的桌面上运行。若有指针设备读取权限，可以在空白桌面上通过晃动鼠标呼唤 Fufu，但无法读取窗口位置和全局鼠标位置，因此她只会在底部活动。没有 wlr-layer-shell 时会以窗口模式打开。 |

在 KDE Plasma Wayland 上首次启动时，应用会在后台预先渲染 Fufu 独自玩耍的动作。动画以每秒 20 帧播放。当你把光标移近她或把她提起时，应用会切换到实时 3D 渲染。使用缓存时，视线和口型可能与实时渲染略有不同。

所有 Fufu 共用 `$XDG_CACHE_HOME/net.mercen.migu/animation.shm`（默认在 `~/.cache` 下）。2 倍分辨率的缓存约占 300 MiB。应用更新后，或因放大角色、提高屏幕缩放比例而需要更高分辨率时，应用会自动重建缓存，最高支持 4 倍分辨率。运行 `./migu --full-physics` 可始终使用实时 3D 渲染。

在 X11 上使用 Mesa 24.0.2 之前的软件 Vulkan 驱动 lavapipe 时，透明窗口可能无法显示，应用会自动切换到 OpenGL。这种情况下 Fedora 还需要 `mesa-libEGL` 和 `mesa-dri-drivers`。

托盘图标显示在支持 StatusNotifierItem D-Bus 的面板或 Shell 中，例如 Noctalia 和 Waybar。即使没有托盘，程序也会继续运行。

### 网页演示

网站使用 Astro 和 WebAssembly 构建。安装 Node.js 24 和 Rust 后，在仓库根目录运行。

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.122 --locked
npm --prefix web ci
npm --prefix web run dev
```

在 [本地网站](http://localhost:4321/) 中查看。修改 [翻译文本](web/words.json) 后，变更会应用到四种语言的网站。使用 `tools/web.sh` 可将部署文件构建到 `dist/site/`。网站使用 Google Tag Manager。

## 发布与部署

- 推送 `v1.2.3` 格式的标签时，[发布工作流](.github/workflows/release.yml) 会使用标签中的版本构建 macOS arm64、Windows x64 和 Linux x64 应用，并上传到 GitHub Releases。直接在 GitHub 发布正式发行版时，工作流只会补充缺少的文件，保留已有文件。
- 网站会下载 GitHub 中标记为最新的发行版压缩文件。请让 [下载地址](web/src/site.js) 所用的文件名在每个版本中保持一致。
- [网站部署工作流](.github/workflows/web.yml) 会在 `main` 收到网站或演示相关变更，或发布完成后运行。只有最新正式发行版同时包含 macOS 和 Windows ZIP 以及 Linux tar.gz 时，才会把最新 `main` 部署到 Vercel。

首次连接时，请将 Vercel 项目的根目录设为仓库顶层，并关联 `migu.mercen.net`。在 GitHub 的 `Release` 环境中添加 `VERCEL_TOKEN`、`VERCEL_ORG_ID` 和 `VERCEL_PROJECT_ID` 密钥。为了防止重复部署，已在 [Vercel 设置](vercel.json)中关闭 Git 自动部署。

### 更新签名设置

1. 准备仅用于更新的 OpenSSH Ed25519 密钥对。将公钥的一行内容 `ssh-ed25519 …` 注册为 GitHub Actions 仓库变量 `MIGU_UPDATE_PUBLIC_KEY`。构建时会将此公钥包含在应用中。
2. 在 GitHub 的 `UpdateSigning` 环境中设置审批者和允许部署的标签，然后将签名私钥注册为该环境的 `MIGU_UPDATE_SIGNING_KEY` 密钥。因为用于非交互式签名，请使用不需要输入密码的专用密钥，且不要将私钥提交到仓库。
3. 构建完成后，在 GitHub Actions 中确认标签和提交。点击 [**Review deployments**](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/review-deployments)，选中 `UpdateSigning`，再点击 **Approve and deploy**。发布工作流会在独立于构建的签名任务中，为每个压缩文件创建包含版本和文件名的签名。例如 `v1.2.3` 的 macOS 签名使用 `desktop-migu/v1.2.3/Desktop-Migu-macOS-arm64.zip`。压缩文件和 `.sig` 文件会一起发布。

没有公钥的构建只支持手动下载。用户必须手动安装第一个包含受信任公钥的构建，之后该应用才能自动更新。更换密钥时，含有旧公钥的应用无法安装由新密钥签名的文件。

## 鸣谢与许可证

设计 **Yomene** · [X](https://x.com/vocaloid_x39) · [Instagram](https://www.instagram.com/yomene_39/)

建模 **BlueCu** · [X](https://x.com/B1ue_save)

Hatsune Miku © Crypton Future Media, INC. 2007 · [Piapro Character License](https://piapro.jp/license/pcl/summary)

[MIT 许可证](LICENSE)仅适用于源代码。请参阅[鸣谢与使用说明](CREDITS.md)。
