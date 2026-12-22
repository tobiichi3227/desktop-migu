# Desktop Migu

[English](README.md) · [한국어](README.ko.md) · **日本語** · [简体中文](README.zh-CN.md)

<img align="right" src="web/public/images/still.png" alt="座っているふわ" width="160">

カーソルにぶら下がってブランコを楽しみ、ウィンドウの上に腰掛ける 3D デスクトップペット、**ふわ**です。Rust と wgpu で制作した、初音ミクの非公式ファンプロジェクトです。

カーソルを左右に二、三度振ってみてください。ふわが走ってきて両手でカーソルをつかんだら、ゆっくりブランコをしてあげましょう。強く振りすぎて拗ねてしまったら、頭をそっとなでてあげてください。

## 実行する

[Apple シリコン搭載 Mac 用 ZIP](https://github.com/mercen-lee/desktop-migu/releases/latest/download/Desktop-Migu-macOS-arm64.zip) または [Windows x64 用 ZIP](https://github.com/mercen-lee/desktop-migu/releases/latest/download/Desktop-Migu-Windows-x64.zip) をダウンロードして展開し、`Desktop Migu.app` または `Desktop Migu.exe` を開いてください。

Linux x64 では [最新リリース](https://github.com/mercen-lee/desktop-migu/releases/latest)から `Desktop-Migu-Linux-x64.tar.gz` をダウンロードして展開し、フォルダー内で `./migu` を実行してください。ファイルがない場合は[ソースからビルド](#ソースからビルドする)できます。必要なライブラリーとデスクトップごとの対応状況は [Fedora のインストール手順](#fedora-で実行する)をご覧ください。

最初はチュートリアルウィンドウが開きます。最後にふわを持ち上げると、デスクトップへ連れていけます。

### 更新する

メニューバーまたはトレイのふわアイコンを押すと、現在のバージョンが表示されます。起動時とその後 12 時間ごとに、[GitHub Releases](https://github.com/mercen-lee/desktop-migu/releases/latest) で最新の正式版を確認します。接続に失敗したときは 1 時間後に再確認します。メニューから手動で再確認することもできます。

新しいバージョンがあれば **vX.Y.Z に更新して再起動** を選んでください。このときだけインストールファイルを取得し、サイズ、SHA-256、配布者の署名を検証してからアプリを置き換えます。設定は保持されます。検証に失敗した場合はインストールを中止し、既存のアプリをそのまま実行します。

アプリに配布者の公開鍵が含まれていない場合、またはリリースにこの端末向けのファイルや署名がない場合は、**vX.Y.Z のダウンロードページを開く** だけが表示されます。インストール先に書き込み権限がない場合や、システムが OpenSSH の `ssh-keygen -Y verify` に対応していない場合も同様です。Linux の更新には `curl`、`tar`、`sha256sum`、`ssh-keygen` を使用します。

## ふわと遊ぶ

| したいこと | 操作 |
| --- | --- |
| 友達を呼ぶ | アプリをもう一度実行するたびに、ふわが 1 人ずつ増えます。同じ画面で近くにいるふわたちは、ときどき手を振り合います。 |
| 1 人ずつ帰す | 2 人以上いるときだけ、トレイに **一人帰す** が表示されます。選ぶと最後に呼んだふわから帰ります。**ふわを終了** を選ぶと全員が帰ります。 |
| ブランコをする | カーソルを振って呼び、ぶら下がったら左右に動かしてください。クリックすると手を放します。 |
| 別のモニターへ移す | ふわを持ち上げ、目的の画面までドラッグしてください。カーソルにぶら下がっている間も画面をまたげます。 |
| ウィンドウの上に座らせる | 足がウィンドウ上端より高い位置で放してください。ウィンドウを動かすとふわも付いていきます。 |
| 大きさを変える | メニューバーまたはトレイのふわアイコンを押し、**設定 → 大きさ** で 50%、100%、150%、200% のいずれかを選んでください。 |
| ログイン時に自動起動する | **設定 → ログイン時に自動起動** をチェックしてください。チェックを外すと、次回のログインから自動起動しません。 |
| なだめる | 頭の上を短く往復して、なでてください。 |
| 音を消す・終了する | ふわアイコンを押し、**設定 → 効果音** をオフにするか、**ふわを終了** を選んでください。 |

macOS、Windows、X11 では主モニターで起動します。使用中のモニターを外すと、残っている画面に戻ります。Wayland ではコンポジターが指定する画面で動作します。

トレイアイコンは 1 つで、大きさと効果音の設定は全員で共有します。アプリを完全に終了して再度開くと 1 人から始まります。選んだ大きさは次回の起動後も維持されます。チュートリアルでは説明を隠さないよう、標準の大きさで表示されます。ウィンドウモードでは `S` キーで 4 段階の大きさを順に変更できます。

自動起動は現在のユーザーだけに適用され、初期設定ではオフです。Linux ではインストールオプション `--autostart` と同じ XDG 自動起動項目を使います。コンポジター設定に直接追加した起動コマンドは、トレイから解除できません。

デスクトップモードではカーソル位置と、ウィンドウの位置・重なり順を読み取ります。ウィンドウ内容をキャプチャーしたり、ウィンドウタイトルを保存したりすることはありません。動作の判断と音声の再生は端末内で行われます。

## ソースからビルドする

[Rust と Cargo](https://rustup.rs/)をインストールしてから、プロジェクトのルートで実行してください。モデルと 154 種類の音声が実行ファイルに含まれます。

```sh
cargo run --release --locked
```

ウィンドウ内だけで遊ばせるにはコマンドの末尾に `-- --windowed` を、チュートリアルを再表示するには `-- --tutorial` を付けてください。テストは `cargo test --release --locked` で実行します。

| 環境 | 実行条件 |
| --- | --- |
| macOS | 配布スクリプトは現在の Mac のアーキテクチャー向けにビルドします。Web サイトの配布版は Apple Silicon 向けです。 |
| Windows | デスクトップモードには DirectX 12 が必要です。 |
| Linux | ALSA と Wayland/X11 の開発ライブラリーが必要です。以下の Fedora インストール案内を確認してください。 |

### Fedora で実行する

Fedora では [rustup](https://rustup.rs/) で Rust 1.90 以降をインストールし、次のパッケージを追加してください。

```sh
sudo dnf install gcc pkgconf-pkg-config alsa-lib-devel wayland-devel \
  libxkbcommon-devel libX11-devel
sudo dnf install mesa-vulkan-drivers vulkan-loader pipewire-alsa
```

続いて、リポジトリーのルートでビルドし、現在のユーザーアカウントにインストールします。

```sh
cargo build --release --locked
tools/install-linux.sh --skip-build
```

リリースアーカイブからインストールする場合は、先に実行時ライブラリーを入れてください。

```sh
sudo dnf install libwayland-client libwayland-cursor libwayland-egl \
  libxkbcommon libX11 alsa-lib mesa-vulkan-drivers vulkan-loader pipewire-alsa
```

`tools/install-linux.sh` は実行ファイルを `~/.local/bin/migu` に、`.desktop` ファイルとアイコンを `~/.local/share` にインストールします。自動起動は `--autostart` で設定してください。niri を単体で実行する場合は `~/.config/niri/config.kdl` に `spawn-at-startup "migu"` を、Hyprland では `hyprland.conf` に `exec-once = migu` を追加しても構いません。`tools/package-linux.sh` が作るアーカイブでは、`./install.sh` に同じオプションを渡せます。

#### Wayland でカーソルを振って呼ぶ

niri のようにグローバルなカーソル位置を通知しない環境では、マウスまたはタッチパッドの相対移動から振り動作を認識します。ふわの外側にあるカーソル位置は推定値のため、実際の位置と差が出ることがあります。クリックとなでる操作は、Wayland がふわの上で渡した入力だけを扱います。

- `migu --check-input` で利用可能なポインティングデバイスを確認してください。アクセス権限がなくても、ふわの上でマウスを使えます。
- `--input-access` は任意です。管理者権限で `/etc/udev/rules.d/70-migu-mouse.rules` をインストールします。このルールはキーボードに分類されないマウス、ポインティングスティック、タッチパッドに適用されます。アプリもキーボードキーを持つ複合デバイスを除外します。
- **権限の範囲**に注意してください。systemd の `uaccess` は、アクティブなユーザーアカウントに該当デバイスの読み書き権限を与えます。ふわは読み取り専用で開きますが、同じユーザーで実行される別のプログラムもその権限を使用できます。
- ルールを削除するには、ふわを終了してからインストーラーに `--remove-input-access` を付けて実行してください。既存の権限が残っている場合は、デバイスを再接続するかシステムを再起動してから `migu --check-input` で確認してください。

Linux のデスクトップモードはコンポジターごとに対応範囲が異なります。

| セッション | デスクトップモード |
| --- | --- |
| niri | wlr-layer-shell オーバーレイとして動作します。ウィンドウ位置と開閉状態は niri IPC から読み取ります。ポインティングデバイスを読み取れれば、何もないデスクトップでもカーソルを振って呼べます。 |
| Hyprland | wlr-layer-shell オーバーレイと Hyprland IPC でウィンドウ位置、グローバルなカーソル位置、全画面状態を読み取ります。デスクトップモードの全機能が動作します。 |
| KDE Plasma 6 Wayland | KWin スクリプトでウィンドウ位置とグローバルなカーソル位置を読み取ります。スクリプトはふわが起動している間だけ動作します。パネルの上に立ち、デスクトップモードの全機能が動作します。 |
| X11 | コンポジターと EWMH ウィンドウマネージャーがある X11 で動作します。 |
| その他の Wayland | wlr-layer-shell に対応していれば、パネルが予約した空間を除くデスクトップで動作します。ポインティングデバイスへの読み取り権限があれば、何もないデスクトップでもカーソルを振って呼べます。ウィンドウ位置とグローバルなカーソル位置は読めないため、床だけで遊びます。wlr-layer-shell がない場合はウィンドウモードで開きます。 |

KDE Plasma Wayland では、初回起動時にひとり遊びの動作をバックグラウンドで描画して保存します。毎秒 20 コマで再生し、カーソルを近づけたり持ち上げたりするとリアルタイムの 3D 描画に切り替わります。キャッシュの再生中は視線や口の動きが少し異なる場合があります。

すべてのふわが `$XDG_CACHE_HOME/net.mercen.migu/animation.shm`（通常は `~/.cache` 配下）を共有します。2 倍の解像度で約 300 MiB を使用します。アプリの更新後や、ふわのサイズや画面の表示倍率を上げてより高い解像度が必要になったときに、最大 4 倍まで自動で作り直します。常にリアルタイムで描画するには `./migu --full-physics` を実行してください。

X11 で Mesa 24.0.2 未満のソフトウェア Vulkan ドライバー lavapipe を使うと、透明ウィンドウが表示されない問題があるため、自動的に OpenGL へ切り替えます。この場合 Fedora では `mesa-libEGL` と `mesa-dri-drivers` が必要です。

トレイアイコンは、StatusNotifierItem D-Bus に対応したパネルまたはシェル、たとえば Noctalia や Waybar に表示されます。トレイがなくてもプログラムは動作し続けます。

### Web デモ

ホームページは Astro と WebAssembly で作られています。Node.js 24 と Rust をインストールしてから、リポジトリーのルートで実行してください。

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.122 --locked
npm --prefix web ci
npm --prefix web run dev
```

[ローカルサイト](http://localhost:4321/)で確認してください。[翻訳文言](web/words.json)を変更すると、4 言語のページに反映されます。`tools/web.sh` は配布用ファイルを `dist/site/` に作成します。Web サイトでは Google タグマネージャーを使用します。

## リリースと配布

- `v1.2.3` 形式のタグをプッシュすると、[リリースワークフロー](.github/workflows/release.yml)がタグのバージョンで macOS arm64、Windows x64、Linux x64 のアプリをビルドし、GitHub Releases に公開します。GitHub 上で直接正式リリースを公開した場合は、既存のファイルはそのままに、不足しているファイルだけを追加します。
- ホームページは GitHub で最新に指定されたリリースのアーカイブをダウンロードします。[ダウンロード URL](web/src/site.js)で使うファイル名は、各バージョンで同じに保ってください。
- [Web 配布ワークフロー](.github/workflows/web.yml)は、`main` に Web サイトまたはデモ関連の変更が入ったとき、またはリリースが完了したときに動作します。最新の正式リリースに macOS と Windows の ZIP、Linux の tar.gz がすべてそろった場合だけ、最新の `main` を Vercel へ配布します。

最初に接続するときは、Vercel プロジェクトのルートディレクトリーをリポジトリー最上位に設定し、`migu.mercen.net` を接続してください。GitHub の `Release` 環境には `VERCEL_TOKEN`、`VERCEL_ORG_ID`、`VERCEL_PROJECT_ID` をシークレットとして登録します。二重配布を防ぐため、[Vercel 設定](vercel.json)で Git による自動配布を無効にしています。

### 更新署名を設定する

1. 更新専用の OpenSSH Ed25519 鍵ペアを用意します。公開鍵の 1 行、`ssh-ed25519 …` を GitHub Actions のリポジトリー変数 `MIGU_UPDATE_PUBLIC_KEY` に登録します。ビルド時にこの鍵がアプリへ組み込まれます。
2. GitHub の `UpdateSigning` 環境に承認者とリリース用のタグを設定し、その環境のシークレット `MIGU_UPDATE_SIGNING_KEY` に署名用の秘密鍵を登録します。非対話型署名に使うため、パスフレーズ入力が不要な専用鍵を使い、秘密鍵をリポジトリーへ入れないでください。
3. ビルドが完了したら GitHub Actions でタグとコミットを確認します。[**Review deployments**](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/review-deployments) を開き、`UpdateSigning` を選んで **Approve and deploy** を押します。リリースワークフローはビルドと分離した署名ジョブで、各アーカイブをバージョンとファイル名に結び付けて署名します。たとえば `v1.2.3` の macOS 署名には `desktop-migu/v1.2.3/Desktop-Migu-macOS-arm64.zip` を使います。アーカイブと `.sig` ファイルを一緒に公開します。

公開鍵がないビルドは手動ダウンロードだけに対応します。公開鍵を含む最初のバージョンは直接インストールしてください。以後は署名済みのビルドだけが自動更新を利用できます。鍵を交換すると、既存の公開鍵を含むアプリは新しい鍵で署名したファイルをインストールできません。

## クレジットとライセンス

デザイン **ヨメネ** · [X](https://x.com/vocaloid_x39) · [Instagram](https://www.instagram.com/yomene_39/)

モデリング **BlueCu** · [X](https://x.com/B1ue_save)

Hatsune Miku © Crypton Future Media, INC. 2007 · [ピアプロ・キャラクター・ライセンス](https://piapro.jp/license/pcl/summary)

[MIT ライセンス](LICENSE)はソースコードだけに適用されます。[クレジットと利用案内](CREDITS.md)も確認してください。
