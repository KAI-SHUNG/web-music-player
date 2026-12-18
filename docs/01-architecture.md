# 01 · 总体架构

## 1. 系统拓扑

```mermaid
flowchart LR
  subgraph Clients["客户端（各自独立应用）"]
    IOS["iOS Safari / 主屏幕 PWA<br/>(music-player-web 前端)<br/>HTML5 audio + Media Session"]
    WEB["桌面浏览器<br/>(music-player-web 前端)"]
    WIN["Windows 桌面端<br/>(music-player-win)<br/>Tauri 2 + 原生音频 + SMTC"]
    CLI["脚本 / iOS 快捷指令<br/>curl"]
  end

  subgraph Server["Linux 服务器"]
    CADDY["Caddy<br/>TLS 终止 :443<br/>HTTPS + Range + SSE 无缓冲"]
    HOST["music-player-web-host<br/>静态网页 :8080"]
    API["music-player-server<br/>API + 流媒体 + 封面/歌词 :8081"]
    DB[("SQLite<br/>music.db<br/>索引 / 会话 / 状态")]
    CACHE[("缩略图缓存<br/>data_dir/covers/")]
    DISK[("音乐与歌词目录<br/>严格只读挂载")]
  end

  IOS -- "HTTPS 获取页面/PWA 壳" --> CADDY
  WEB -- "HTTPS 获取页面" --> CADDY
  CADDY --> HOST
  IOS -- "REST + SSE + Range/Cover<br/>/api/v1" --> CADDY
  WEB -- "REST + SSE + Range/Cover<br/>/api/v1" --> CADDY
  WIN -- "REST + SSE + Range/Cover<br/>/api/v1" --> CADDY
  CLI -- "REST /api/v1" --> CADDY
  CADDY --> API
  API <--> DB
  API <--> CACHE
  API -- "只读扫描 / 流式读取" --> DISK
```

要点：

- **网页端口与 API 端口分离**：`music-player-web-host`（默认 `:8080`）只托管静态资源、PWA 清单、安全响应头与运行时 `/config.json`；`music-player-server`（默认 `:8081`）只提供 `/api/v1/*`（含曲库、音频流、封面、歌词、认证与 SSE）。两个进程独立重启、独立升级，甚至可部署在不同主机。
- **音乐目录严格只读**：服务端永不写入、修改或删除用户的音乐与歌词目录；索引数据库（`music.db`）和封面缩略图缓存全部存放在独立的 `data_dir`。
- **客户端平台能力清晰边界**：
  - iOS / Web 端：通过浏览器原生 `<audio>` 播放流媒体，通过 **Media Session API** 接入耳机操控与锁屏通知卡片（封面 + 实时歌词）。
  - Windows 端：通过 Rust 原生音频引擎解码播放与本地缓存，通过 **Windows SMTC** 接入耳机/多媒体键与系统媒体卡片，配合透明穿透桌面歌词窗呈现歌词；WebView2 只负责 UI 渲染，绝不接触明文令牌或直连外网。

## 2. 解耦原则（硬性约束 D1–D10）

在完整吸收 DoToDo D1–D8 经验与历史架构审查教训的基础上，确立以下 10 条不可违背的架构红线：

| # | 原则 | 落实方式 |
| --- | --- | --- |
| D1 | **应用间零代码依赖** | `music-player-server`、`music-player-web`、`music-player-win` 彼此之间严禁出现 `path = "../music-player-xxx"` 依赖；CI 与本地由 `scripts/check-decoupling.sh` 强制校验 |
| D2 | **只通过 HTTP 协议耦合** | 唯一跨端契约是 `/api/v1` + `music-player-shared/api/openapi.json`；任何客户端能做的事，`curl` 都能复现，严禁任何客户端私有后门接口 |
| D3 | **公共组件单向向下依赖** | `music-protocol` ← `music-core` / `music-client` / `music-ui`；`music-player-shared` 严禁反向依赖任何应用 crate |
| D4 | **独立工作区与锁文件** | 三个应用各自拥有独立 `[workspace]` 与 `Cargo.lock`，避免 native/tokio、wasm32、Tauri 之间的 Cargo feature unification 互相污染 |
| D5 | **运行时配置注入** | Web 端的 `api_base` 由 `GET /config.json` 运行时下发，不在编译期写死；Windows 端在首次登录/设置页配置服务器地址 |
| D6 | **端口与进程隔离** | 网页与 API 分进程分端口；网页进程故障不影响 Windows 端和 API；API 短暂重启时网页仍能正常加载并展示友好离线/重连提示 |
| D7 | **协议版本化与向后兼容** | URL 前缀 `/api/v1`；`GET /api/v1/meta` 返回 `api_version` 与 `min_client_version`；客户端响应反序列化禁止 `deny_unknown_fields`，服务端请求体开启严格校验 |
| D8 | **服务端与客户端内部全 Trait 隔离** | 服务端以窄 Repository trait（`TrackRepo`、`SessionRepo`…）、`MediaScanner`/`CoverExtractor`/`LyricResolver` trait、`Clock` trait 隔离实现；客户端以 `PlayerGateway`、`AudioEngine`/`AudioPort`、`SystemMediaBridge`、`StoragePort` 隔离外部副作用 |
| D9 | **纯逻辑单一事实来源（消除多端分裂）** | 播放队列/稳定随机/历史前进后退、LRC 歌词解析与时间同步、NowPlaying 元数据/歌词文本投影全部收口在 `music-core`；通用交互组件收口在 `music-ui`，严禁各端自写一套“两张皮” |
| D10 | **长效令牌与媒体读取权限隔离** | 管理与 JSON API 统一走 `Authorization: Bearer mp_s_...`；无法自定义请求头的 `<audio>` 流与 iOS MediaSession 封面拉取统一走短 TTL、只读作用域的媒体短票 `mp_m_...`，绝不把长效会话令牌放入 URL |

```mermaid
flowchart TB
  subgraph Shared["music-player-shared（公共组件）"]
    P["music-protocol<br/>DTO / ID / 枚举 / 错误码 / 校验"]
    K["music-core<br/>队列状态机 / LRC 解析同步 / NowPlaying 投影"]
    C["music-client<br/>类型化 API 客户端 + 统一 URL 构造"]
    U["music-ui<br/>Leptos 共享组件 + 窄 Trait + 设计令牌"]
    K --> P
    C --> P
    U --> P
    U --> K
  end

  S["music-player-server"] --> P
  S --> K
  W["music-player-web"] --> C
  W --> U
  W --> K
  N["music-player-win"] --> C
  N --> U
  N --> K

  S -. "仅 HTTP /api/v1" .- W
  S -. "仅 HTTP /api/v1" .- N
```

> [!IMPORTANT]
> `music-player-server` **严禁**依赖 `music-client` 与 `music-ui`，仅允许依赖 `music-protocol`（含 `openapi` feature）和 `music-core`（零 IO 纯函数，如统一曲目显示名与歌词结构校验）。即使完全删除 `music-player-web` 与 `music-player-win` 目录，服务端仍可独立编译、测试与发布。

## 3. 仓库顶层文件树

```text
music-player/
├── AGENTS.md                       # ★ 面向 AI Agent 与贡献者的架构与解耦硬红线
├── README.md                       # 项目简介、快速开始、指向 docs/
├── LICENSE                         # MIT 许可证
├── THIRD_PARTY_NOTICES.md          # Lucide 图标等第三方开源许可声明
├── .gitignore
├── .editorconfig
├── rust-toolchain.toml             # 统一 Rust 稳定版（≥ 1.85）与 wasm32-unknown-unknown target
├── docs/                           # ★ 本完整技术设计文档（00–12）
│
├── music-player-shared/            # ★ 公共组件（单向被依赖，独立测试工作区）
│   ├── Cargo.toml
│   ├── README.md
│   ├── api/
│   │   ├── openapi.json            # 由 music-player-server 导出并提交，作为唯一 HTTP 契约
│   │   └── CHANGELOG.md            # 协议变更日志
│   ├── assets/
│   │   ├── icons/                  # Lucide 线框 SVG 源文件 + 应用图标矢量源
│   │   └── styles/
│   │       ├── tokens.css          # 浅色/深色/紧凑模式设计令牌
│   │       └── components.css      # music-ui 共享组件样式
│   └── crates/
│       ├── music-protocol/         # DTO、ID、枚举、错误码、SSE 事件、纯校验（无 IO）
│       ├── music-core/             # 稳定随机队列、历史栈、LRC 解析同步、NowPlaying 投影（无 IO）
│       ├── music-client/           # 类型化 HTTP 客户端（native + wasm）与统一 URL 构造
│       └── music-ui/               # Leptos 共享组件、窄 Trait、内联图标与格式化工具
│
├── music-player-server/            # ★ 应用一：曲库/流媒体/封面/歌词/鉴权服务端（独立 Cargo 工作区）
│   └── …                           # 详见 04-server.md
│
├── music-player-web/               # ★ 应用二：网页端 + iOS PWA + 静态托管程序（独立 Cargo 工作区）
│   ├── app/                        # Leptos CSR WASM 前端
│   └── host/                       # music-player-web-host 静态托管与运行时配置下发
│                                   # 详见 05-web.md
│
├── music-player-win/               # ★ 应用三：Windows 桌面端（独立 Cargo 工作区）
│   ├── src-tauri/                  # Tauri 2 Rust 核心（原生音频、SMTC、快捷键、托盘、浮窗）
│   └── ui/                         # WebView2 Leptos 前端（复用 music-ui）
│                                   # 详见 06-win.md
│
├── scripts/
│   ├── check-decoupling.sh         # Linux CI 依赖与分层边界静态防腐蚀脚本
│   ├── check-decoupling.ps1        # Windows 本地同款校验脚本
│   └── gen-openapi.sh              # 导出 openapi.json 到 music-player-shared/api/
│
└── .github/workflows/
    ├── shared.yml                  # shared crates: fmt / clippy / test / wasm32 check
    ├── server.yml                  # 仅 server/** 或 shared/** 变更触发
    ├── web.yml                     # 仅 web/** 或 shared/** 变更触发（含 trunk build）
    └── win.yml                     # windows-latest runner 构建 NSIS/MSI
```

> [!NOTE]
> 与 DoToDo 一致，不在仓库根目录放置根级 `Cargo.toml` 工作区：服务端（native + tokio + sqlx）、网页端（wasm32）、Windows 端（Tauri + Win32 + cpal）目标平台与依赖特性迥异，拆分独立工作区可彻底隔离 `Cargo.lock` 与编译目标。

## 4. 技术栈选型与理由

### 4.1 服务端 `music-player-server`

| 组件 | 选型 | 理由 |
| --- | --- | --- |
| 语言与版本 | Rust（Edition 2024，MSRV 1.85） | 单二进制、低常驻内存、高并发零 GC 停顿，音频流与并发扫描效率极高 |
| 异步运行时 / Web | `tokio` + `axum 0.8` + `tower-http` | 生态标准；流式 `Body::from_stream` 处理 Range 音频流自然且零额外拷贝 |
| 索引与状态库 | SQLite（`sqlx 0.8`，WAL 模式） | 缓存曲库元数据（加速万级曲目启动与搜索）、存储可吊销会话与播放快照，单文件易备份 |
| 音频标签与封面 | `lofty` | 纯 Rust，零 C 依赖；统一读取 MP3（ID3v2 APIC/USLT）、FLAC、MP4/M4A、OGG/Opus 元数据与内嵌专辑图 |
| 图像处理 | `image`（精简特性：jpeg/png/webp） | 纯 Rust 将提取的内嵌/外部封面缩放为 96/256/512 标准正方形 JPEG/PNG 缓存，适配 iOS 锁屏与 SMTC |
| 歌词编码探测 | `encoding_rs` | 完整保留现行版的 UTF-8 / UTF-8 BOM / GB18030 中文歌词无乱码解码 |
| 目录监听（可选） | `notify` | 音乐目录新增或删除文件时自动触发增量扫描并经 SSE 通知客户端 |
| 密码与安全 | `argon2`（Argon2id）+ `hmac` + `sha2` | 密码防离线暴力破解；媒体短票 `mp_m_` 使用 HMAC-SHA256 无状态签名 + 会话吊销校验 |
| 配置 / CLI / 文档 | `figment` + `clap 4` + `utoipa 5` + `tracing` | 与 DoToDo 保持一致的开发运维体验 |

### 4.2 网页端与 iOS PWA `music-player-web`

| 组件 | 选型 | 理由 |
| --- | --- | --- |
| UI 框架与构建 | `Leptos 0.7`（CSR）+ `Trunk` | 全 Rust 响应式前端，WASM 体积可控，与 Windows 端共享 `music-ui` 组件 |
| 音频播放 | 浏览器原生 `HtmlAudioElement`（封装于 `audio/` 适配层） | **iOS 后台连续播放与锁屏媒体控制硬性前提**：不串接 `AudioContext`，确保息屏不中断 |
| 系统媒体与耳机 | W3C `navigator.mediaSession`（封装于 `media_session/` 适配层） | 原生响应 iOS 耳机按键、锁屏进度条，展示专辑封面与动态注入歌词 |
| HTTP 与实时 | `music-client`（`gloo-net`）+ `EventSource` | 与 Windows 端共用类型化客户端；SSE 走 60s 一次性票据 |
| 静态托管 | `music-player-web-host`（`axum` + `ServeDir`/`rust-embed`） | 独立进程监听网页端口，动态下发 `/config.json` 与自动哈希计算 CSP |
| PWA | `manifest.webmanifest` + 壳缓存 `sw.js` | 支持 iOS 添加到主屏幕独立运行，Service Worker 严格绕过 `/stream` 避免破坏 Range 拖动 |

### 4.3 Windows 桌面端 `music-player-win`

| 组件 | 选型 | 理由 |
| --- | --- | --- |
| 桌面外壳 | `Tauri 2`（WebView2） | 安装包小（< 12MB）、官方托盘/快捷键/单实例/自启插件齐全，透明穿透悬浮歌词窗支持成熟 |
| 前端 UI | `Leptos`（复用 `music-ui` + `music-core`） | 与 Web 端共享视觉与交互组件；WebView 仅通过 Tauri IPC 与核心通信，不接触令牌 |
| 原生音频引擎 | `symphonia` + `cpal`（或 `rodio` 封装，抽象于 `AudioEngine` trait） | 独立于 WebView2 生命周期，支持 MP3/FLAC/AAC/OGG/WAV 全格式解码，关窗缩托盘不停播，支持本地 LRU 缓冲缓存 |
| 系统媒体集成 | `souvlaki` / `windows`（SMTC，抽象于 `SystemMediaBridge` trait） | 原生对接 Windows 音量/媒体浮窗、键盘多媒体键与蓝牙耳机按键，避免与 WebView2 内置 SMTC 冲突 |
| 凭据与本地缓存 | `keyring`（Windows 凭据管理器）+ `rusqlite` / LRU 文件缓存 | 令牌不落明文文件，音频与封面本地缓存让切歌/拖动秒开 |

## 5. 关键数据流

### 5.1 Web / iOS PWA：播放歌曲、加载封面与锁屏歌词同步

```mermaid
sequenceDiagram
  participant U as 用户 / 蓝牙耳机
  participant UI as music-ui & Pages
  participant SVC as PlaybackService<br/>(消费 music-core)
  participant AUD as WebAudioPort<br/>(HTML5 audio)
  participant MS as WebMediaSession<br/>(Media Session API)
  participant API as music-player-server

  U->>UI: 点击曲目（或耳机双击 nexttrack）
  UI->>SVC: play_track(track_id) / play_next()
  SVC->>SVC: music-core::PlaybackQueue 状态转移
  SVC->>API: 确保有效媒体短票 mp_m_（快过期则 POST /media/token）
  SVC->>AUD: load_and_play(stream_url?mt=...)
  AUD->>API: GET /api/v1/tracks/{id}/stream?mt=... (Range: bytes=0-)
  API-->>AUD: 206 Partial Content (audio/mpeg)
  par 并行拉取歌词与更新系统媒体卡片
    SVC->>API: GET /api/v1/tracks/{id}/lyrics (Bearer mp_s_)
    API-->>SVC: 200 LyricResponse（解析交由 music-core::LyricEngine）
  and
    SVC->>MS: set_metadata(title, artist, album, cover_url?size=512&mt=...)
    MS->>API: 系统媒体进程拉取 GET /tracks/{id}/cover?size=512&mt=...
    API-->>MS: 200 image/jpeg (512×512)
  end
  loop 播放推进 (timeupdate)
    AUD-->>SVC: on_position(pos, dur)
    SVC->>SVC: music-core::LyricEngine 二分查找 active_line
    alt 活跃歌词行发生变化
      SVC->>MS: update_lyric_line(NowPlayingProjector 投影文本)
      Note over MS: iOS 锁屏/控制中心通知卡片<br/>显示当前歌词 + 专辑图片
    end
  end
  U->>MS: 耳机双击（nexttrack）
  MS-->>SVC: MediaCommand::Next
  SVC->>SVC: 触发下一首（优先级：upNext > forward > shuffle/seq）
```

### 5.2 Windows 桌面端：原生音频解码、SMTC 与悬浮歌词

```mermaid
sequenceDiagram
  participant HK as 耳机/媒体键/全局快捷键
  participant SMTC as Windows SMTC
  participant CORE as src-tauri 核心<br/>(PlaybackCoordinator + AudioEngine)
  participant API as music-player-server
  participant WV as WebView2 (主窗 & 桌面歌词窗)

  HK->>SMTC: MediaControlEvent::Next
  SMTC->>CORE: Command::Next
  CORE->>CORE: music-core::PlaybackQueue 计算下一首
  CORE->>API: GET /api/v1/tracks/{id}/stream (Authorization: Bearer)
  API-->>CORE: 206 分段流 → 本地 LRU 缓存 + Symphonia 解码 → CPAL 输出
  CORE->>API: GET /api/v1/tracks/{id}/cover?size=512 (缓存到本地临时路径)
  CORE->>SMTC: 更新标题/歌手/封面/进度/播放态
  CORE--)WV: emit player://state-changed & lyrics://active-line
  Note over WV: 主窗口高亮更新；<br/>透明穿透桌面歌词窗同步滚动当前句
```

### 5.3 服务器曲库变更并实时同步到各端

```mermaid
sequenceDiagram
  participant FS as 服务器音乐目录
  participant SVR as music-player-server
  participant DB as SQLite 索引
  participant CL as 在线 Web / Win 客户端

  FS-->>SVR: 新增/删除文件（notify 触发或 POST /library/refresh）
  SVR->>SVR: MediaScanner 增量比对 mtime/size，lofty 提取元数据与封面哈希
  SVR->>DB: 单事务更新 tracks、track_fts、library_rev + 1
  SVR-)CL: SSE event: library_changed { library_id, library_rev }
  CL->>SVR: GET /api/v1/tracks
  SVR-->>CL: 返回最新曲库列表 + library_id + library_rev
  CL->>CL: music-core 合并曲库：保留旧顺序、追加新歌、保留未播随机队列
```

## 6. 版本与兼容策略

- **独立版本**：`music-player-server`、`music-player-web`、`music-player-win` 各自独立遵循 SemVer，互不绑定发版节奏。
- **协议版本**：`api_version`（整数，当前 `1`）+ `music-protocol` SemVer。向后兼容的新增可选字段只升 minor；破坏性变更走 `/api/v2` 并保留 `/api/v1` 至少一个主版本周期。
- **反序列化兼容**：客户端对所有响应 DTO **禁止** `#[serde(deny_unknown_fields)]`，确保老版本客户端能忽略服务端新增字段；服务端对请求体开启严格校验以尽早捕获拼写错误。
- **启动握手**：客户端连接时调用 `GET /api/v1/meta`，校验 `api_version` 与 `min_client_version[kind]`，不满足时给出明确升级提示。
