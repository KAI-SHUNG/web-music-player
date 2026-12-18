# 06 · `music-player-win` 设计（Windows 桌面端）

`music-player-win` 是一个基于 **Tauri 2 + Rust 原生音频引擎 + Leptos UI** 的 Windows 桌面音乐客户端：支持常规主播放器窗口、可最小化到系统托盘后台续播、原生 **Windows SMTC**（响应蓝牙耳机/线控/键盘多媒体键并在系统媒体卡片展示专辑封面与进度）、全局快捷键、以及透明穿透置顶的**桌面悬浮歌词窗**与**迷你悬浮控制条**。

它与网页端完全独立，只通过 `/api/v1` 协议与服务端通信；共享的只有 `music-player-shared` 中的协议、核心逻辑、客户端 SDK 与 UI 组件。

## 1. 进程内架构

严格继承 `DoToDo-win` 的安全与解耦模型——**Rust 核心掌控所有有副作用的能力，WebView2 只负责 UI 呈现与意图派发**：

```mermaid
flowchart LR
  subgraph Core["Rust 原生核心（src-tauri）"]
    API["core::api<br/>music-client(native) + Bearer"]
    CRED["core::credential<br/>Windows 凭据管理器 keyring"]
    CACHE["core::cache<br/>SQLite 曲库快照 + 音频/封面磁盘 LRU"]
    SSE["core::sse<br/>曲库变更与会话吊销长连接"]
    COORD["service::playback<br/>消费 music-core 队列与 LRC 引擎"]
    AUD["audio::AudioEngine<br/>Symphonia 解码 + CPAL 播放 + Range 预读"]
    SMTC["media::WindowsSmtc<br/>SMTC 卡片封面/进度 + 耳机/媒体键"]
    HK["desktop::hotkeys<br/>全局快捷键"]
    OVL["desktop::lyrics_overlay<br/>穿透状态机 + 多屏几何"]
    TRAY["desktop::tray<br/>托盘图标与菜单"]
  end
  subgraph UI["WebView2 前端（ui，Leptos + music-ui）"]
    V1["main：完整播放器主窗"]
    V2["lyrics：透明穿透桌面歌词条"]
    V3["mini：透明迷你悬浮控制条（可选）"]
    V4["settings：首次登录 / 设置 / 快捷键"]
  end
  SERVER[("music-player-server")]

  UI -- "Tauri invoke 命令" --> Core
  Core -- "Tauri emit 事件 + music-cover:// 协议" --> UI
  API <--> SERVER
  SSE <--> SERVER
  COORD --> AUD
  COORD --> SMTC
  COORD --> CACHE
  SMTC --> COORD
  HK --> COORD
  TRAY --> COORD
  OVL --> V2
```

**关键架构红线**：
- **WebView 零令牌、零外网**：`tauri.conf.json` 的 CSP 将 `connect-src` 锁死为 `ipc: http://ipc.localhost`；前端**永远不接触** Bearer 令牌，也不直连 `music-player-server`。
- **封面本地受控协议**：专辑封面由 Rust 核心缓存到本地磁盘后通过自定义 Tauri URI 协议 `music-cover://localhost/<track_id>?size=512` 安全提供给 WebView 显示。
- **独立于 WebView 的原生音频**：使用 Rust 原生音频解码输出（`symphonia` + `cpal`），即使关闭主窗口隐藏到托盘（甚至销毁主 WebView 释放内存），音乐依然丝滑播放且不受 WebView2 后台节能策略干扰，同时彻底规避 WebView2 Chromium 与应用自建 SMTC 冲突的问题。

## 2. 窗口清单

| 标签 | 用途 | 关键属性 |
| --- | --- | --- |
| `main` | 桌面主播放器 | 标准标题栏（或自定义简洁顶栏）、默认 `920×680`（最小 `420×560`）；点击关闭按钮默认最小化到托盘（可配置退出） |
| `lyrics` | 桌面悬浮歌词窗 | `transparent: true`、`decorations: false`、`alwaysOnTop: true`、`skipTaskbar: true`、`shadow: false`；默认 `760×96` 居中于主屏底部工作区上方；支持**锁定（鼠标穿透 `WS_EX_TRANSPARENT`）**与**解锁（悬停显示半透明控制条与拖动区）** |
| `mini` | 迷你悬浮控制条（v1.x） | `transparent: true`、`decorations: false`、`alwaysOnTop: true`、`skipTaskbar: true`；`340×72`，展示封面缩略图、当前歌名/歌词与上/播/下按钮 |
| `settings` | 登录 / 设置 / 快捷键 / 设备管理 | 普通窗口 `640×560`，按需创建、关闭即销毁 |

## 3. 原生音频引擎与本地缓存（`audio/`）

### 3.1 `AudioEngine` Trait 抽象

```rust
// music-player-win/src-tauri/src/audio/traits.rs
#[async_trait]
pub trait AudioEngine: Send + Sync {
    async fn load(&self, source: AudioSource, start_position_secs: f64, autoplay: bool) -> Result<(), AudioError>;
    async fn play(&self) -> Result<(), AudioError>;
    async fn pause(&self) -> Result<(), AudioError>;
    async fn stop(&self) -> Result<(), AudioError>;
    async fn seek(&self, position_secs: f64) -> Result<(), AudioError>;
    async fn set_volume(&self, volume: f32) -> Result<(), AudioError>; // 0.0..=1.0
    async fn set_muted(&self, muted: bool) -> Result<(), AudioError>;
    fn subscribe_events(&self) -> broadcast::Receiver<AudioEvent>;
}
```

### 3.2 流式缓冲与本地 LRU 缓存

- **分段预读器（`RangeSource`）**：对大文件（如 40MB FLAC）不等待整首下载完毕即可开播；后台按 256KB 分块经 `Authorization: Bearer` 并发/顺序预取，写入 `%LOCALAPPDATA%\MusicPlayer\cache\audio\<track_id>.<ext>`。
- **LRU 磁盘缓存**：默认上限 `512MB`（可在设置调整 `128MB–4GB`），已完整缓存的曲目再次播放与拖动进度 0ms 响应，短时断网也能续播最近听过的歌。
- **格式支持**：`symphonia` 开启 `mp3`、`flac`、`aac`、`isomp4`、`ogg`、`vorbis`、`wav` 特性，全纯 Rust 解码，不依赖系统安装额外解码包。
- **高频进度广播**：音频输出线程以 100ms 节拍上报精确采样时钟位置给 `PlaybackCoordinator`；`PlaybackCoordinator` 仅在歌词活跃行变化时推送 `lyrics://active-line` 给 `lyrics` 窗口与 `main` 窗口，避免高频 IPC 刷屏。

## 4. Windows SMTC、耳机控制与全局快捷键

### 4.1 Windows SMTC（`media/smtc.rs`）

通过 `SystemMediaBridge` trait 封装 `souvlaki`（或 `windows::Media::SystemMediaTransportControls`）：
- **响应按键**：蓝牙耳机（AirPods / Sony / Bose 等 AVRCP 按键）、有线耳麦线控、键盘多媒体键（Play/Pause/Next/Prev/Stop）以及 Windows 任务栏/锁屏媒体浮窗拖动进度条，全部直接路由至 Rust 侧 `PlaybackCoordinator`，即使窗口隐藏或全屏游戏时依然毫秒响应。
- **展示元数据**：
  - 歌名（`title`）、歌手（`artist`）、专辑（`album`）、时长与实时位置（`duration` + `position`）；
  - **专辑封面**：将核心缓存到本地的 `512×512` JPEG/PNG 文件路径写入 SMTC `Thumbnail`，系统音量/媒体卡片即刻展示高清封面（无需依赖外网 URL）。

### 4.2 全局快捷键（`tauri-plugin-global-shortcut`）

| 默认快捷键 | 动作 |
| --- | --- |
| `Ctrl+Alt+P` | 播放 / 暂停 |
| `Ctrl+Alt+Right` | 下一首 |
| `Ctrl+Alt+Left` | 上一首 |
| `Ctrl+Alt+L` | 显示 / 隐藏桌面悬浮歌词 |
| `Ctrl+Alt+Shift+L` | 锁定 / 解锁桌面歌词鼠标穿透 |
| `Ctrl+Alt+M` | 显示 / 隐藏主窗口（或迷你浮窗） |

设置页支持快捷键录制与占用冲突检测；每项均可单独禁用。

## 5. 桌面悬浮歌词窗（`desktop/lyrics_overlay.rs`）

由于 Windows 原生 SMTC 浮窗不提供歌词栏，`music-player-win` 提供克制美观的透明桌面悬浮歌词窗，设计借鉴 `DoToDo-win` 的纯逻辑状态机与几何模块：
- **状态机（`overlay_sm.rs`，纯 Rust 可单测）**：`Hidden` / `Unlocked`（可拖动位置、可点击上/播/下与锁定按钮）/ `Locked`（`set_ignore_cursor_events(true)` 鼠标完全穿透，不遮挡办公或游戏操作）。
- **视觉**：默认单行/双行（当前句 + 翻译或下一句），高对比度描边/柔影，适配浅色与暗色桌面壁纸，支持自定义字号、颜色与透明度。
- **多屏与 DPI**：`geometry.rs` 全部以物理像素计算，跟随工作区边界并监听显示器拔插自动防跑出屏外。

## 6. 系统托盘、自启与单实例

| 能力 | 实现 |
| --- | --- |
| 托盘图标 | 左键单击显示/隐藏主窗口；悬停提示 `MusicPlayer · 晴天 - 周杰伦`（暂停时标注已暂停） |
| 托盘右键菜单 | 当前歌名（灰显不可点） / 播放或暂停 / 下一首 / 上一首 / ✓ 桌面歌词 / ✓ 锁定歌词穿透 / 打开主窗口 / 设置… / 退出 |
| 单实例 | `tauri-plugin-single-instance`：重复启动唤醒已有主窗口 |
| 开机自启 | `tauri-plugin-autostart`（默认关闭，用户可在设置开启） |

## 7. IPC 命令与事件契约

### 命令（WebView → Rust 核心）

| 命令 | 参数 | 返回 |
| --- | --- | --- |
| `auth_status` | — | `{ logged_in, server_url, device_name }` |
| `auth_login` | `{ server_url, password, device_name }` | `SessionInfo` |
| `auth_logout` | — | — |
| `library_list` | — | `{ library_id, library_rev, tracks }` |
| `library_refresh` | — | `RefreshSummary` |
| `player_state` | — | `PlayerSnapshot`（当前曲、播放态、位置、时长、模式、队列、音量、歌词） |
| `player_play_track` | `{ track_id }` | — |
| `player_toggle_play` / `player_next` / `player_previous` | — | — |
| `player_seek` | `{ position_secs }` | — |
| `player_set_mode` | `{ mode }` | — |
| `player_toggle_up_next` | `{ track_id }` | — |
| `player_set_volume` / `player_set_muted` | `{ volume }` / `{ muted }` | — |
| `lyrics_overlay_set` | `{ visible, locked }` | — |
| `local_settings_get` / `local_settings_set` | `WinLocalSettings` | — |
| `sessions_list` / `session_revoke` | — / `{ session_id }` | `Vec<SessionInfo>` / — |

### 事件（Rust 核心 → WebView）

- `player://state`（曲目/播放态/队列/模式/音量变更）
- `player://progress`（节流 250ms 推送位置与时长，供进度条平滑更新）
- `lyrics://loaded`（歌词文档加载完成）
- `lyrics://active-line`（活跃行索引变化，驱动主窗滚动与桌面歌词窗刷新）
- `library://updated`（曲库刷新完成）
- `auth://expired`（401 或 SSE `session_revoked` 触发回到登录页）

## 8. 本地设置（`%APPDATA%\MusicPlayer\settings.toml`）

```toml
server_url = "https://api.music.example.com"
device_name = "DESKTOP-PC"
theme = "system"                    # system | light | dark
close_to_tray = true
autostart = false

[audio]
volume = 0.85
muted = false
cache_max_mb = 512

[lyrics_overlay]
visible = true
locked = false
show_translation = true
font_size = 24
opacity = 0.92
monitor = "primary"
position = [580, 920]

[hotkeys]
play_pause = "Ctrl+Alt+P"
next = "Ctrl+Alt+Right"
previous = "Ctrl+Alt+Left"
toggle_lyrics = "Ctrl+Alt+L"
toggle_lyrics_lock = "Ctrl+Alt+Shift+L"
toggle_window = "Ctrl+Alt+M"
```

## 9. 完整文件树

```text
music-player-win/
├── Cargo.toml                         # 独立工作区：members = ["src-tauri", "ui"]
├── Cargo.lock
├── README.md
├── Makefile.toml
│
├── src-tauri/                         # —— Rust 原生核心 ——
│   ├── Cargo.toml                     # 依赖 music-protocol / music-core / music-client(native)
│   ├── build.rs
│   ├── tauri.conf.json                # identifier: com.musicplayer.win、窗口定义、严格 CSP、NSIS/MSI
│   ├── capabilities/
│   │   ├── main.json
│   │   ├── lyrics.json
│   │   └── settings.json
│   ├── icons/
│   └── src/
│       ├── main.rs                    # #![windows_subsystem = "windows"]
│       ├── lib.rs                     # Tauri Builder、插件、自定义 music-cover:// 协议、命令注册
│       ├── state.rs                   # AppState（仅持有 Service 与控制器句柄）
│       ├── settings.rs                # settings.toml 读写与迁移
│       ├── windows.rs                 # 创建 main / lyrics / mini / settings 窗口
│       ├── commands/                  # 薄 IPC 适配器（严禁写播放队列/网络/音频细节）
│       │   ├── mod.rs
│       │   ├── auth.rs
│       │   ├── library.rs
│       │   ├── player.rs
│       │   └── settings.rs
│       ├── service/                   # 应用编排层
│       │   ├── mod.rs
│       │   ├── auth_service.rs
│       │   ├── library_service.rs
│       │   └── playback_coordinator.rs # 聚合 music-core Queue/Lyrics + AudioEngine + SMTC + IPC 事件
│       ├── core/                      # 网络/凭据/持久化基础设施
│       │   ├── mod.rs
│       │   ├── api.rs                 # 封装 music-client(native)
│       │   ├── credential.rs          # Windows 凭据管理器 keyring
│       │   ├── cache.rs               # SQLite 快照 + 音频/封面磁盘 LRU 缓存
│       │   └── sse.rs                 # reqwest-eventsource + 退避重连 + 睡眠唤醒重连
│       ├── audio/                     # 原生音频引擎
│       │   ├── mod.rs
│       │   ├── traits.rs              # trait AudioEngine
│       │   ├── range_source.rs        # HTTP Range 分段预读 + 本地磁盘缓存流
│       │   └── symphonia_engine.rs    # Symphonia 解码 + CPAL 输出实现
│       ├── media/                     # 系统媒体集成
│       │   ├── mod.rs
│       │   ├── traits.rs              # trait SystemMediaBridge
│       │   └── smtc.rs                # Windows SMTC（souvlaki / windows crate）
│       └── desktop/                   # 桌面壳能力
│           ├── mod.rs
│           ├── tray.rs
│           ├── hotkeys.rs
│           ├── overlay_sm.rs          # 桌面歌词窗状态机（纯 Rust 可单测）
│           ├── geometry.rs            # 多屏/DPI 物理像素几何（纯 Rust 可单测）
│           └── win32.rs               # 鼠标穿透与显示器信息封装
│
├── ui/                                # —— WebView2 前端（wasm32，复用 music-ui）——
│   ├── Cargo.toml                     # 依赖 music-protocol / music-core / music-ui（严禁依赖 music-client！）
│   ├── Trunk.toml
│   ├── index.html
│   ├── styles/
│   │   ├── main.css
│   │   ├── lyrics_overlay.css
│   │   └── settings.css
│   └── src/
│       ├── main.rs
│       ├── app.rs                     # 按窗口 label 分发 Main / LyricsOverlay / Mini / Settings
│       ├── bridge.rs                  # Tauri invoke / listen 绑定
│       ├── backend.rs                 # TauriGateway：实现 music_ui::PlayerGateway
│       ├── store.rs                   # 订阅核心 emit 事件的只读投影信号
│       └── views/
│           ├── main_player.rs         # 复用 music-ui 播放器、搜索与列表组件（≤ 220 行）
│           ├── lyrics_overlay.rs      # 透明悬浮歌词展示与解锁态工具条
│           ├── login.rs               # 复用 music-ui::<LoginCard/>（含服务器地址槽）
│           └── settings.rs            # 常规 / 音频缓存 / 桌面歌词 / 快捷键 / 设备
│
└── tests/
    └── README.md                      # Windows 真机验收清单（蓝牙耳机、SMTC、多屏穿透、休眠恢复）
```

## 10. 打包与系统要求

- `cargo tauri build` 生成 NSIS 用户级安装包（免管理员）与 MSI 安装包，体积目标 `< 12MB`。
- 支持 Windows 10 1809+ / Windows 11；依赖系统内置 WebView2 运行时。
- 空闲暂停状态 CPU ≈ 0%，音频播放时 CPU < 3%，常驻内存 < 130MB。
