# 05 · `music-player-web` 设计（网页端与 iOS 主屏幕 PWA）

`music-player-web` 同时承载**桌面网页端**与**iOS Safari / 添加到主屏幕 PWA**，包含两个独立产物：

1. **`app`**：Leptos 0.7（CSR）编写、编译为 WASM 的单页应用（SPA），复用 `music-core` 与 `music-ui`。
2. **`host`**：`music-player-web-host`，极轻量的 Rust 静态托管程序，监听**网页端口（默认 `8080`）**，提供静态资源、PWA 清单、运行时 `/config.json` 与安全响应头（含自动脚本哈希 CSP）。

网页端与服务端分进程、分端口部署，除 HTTP `/api/v1` 协议外零耦合。

## 1. 严格分层架构（`app`）

为彻底杜绝 DoToDo 早期在页面文件中混写网络、DOM 操作与状态直写的退化问题，`music-player-web/app` 强制单向分层：

```mermaid
flowchart TB
  PG["pages/<br/>薄页面组装（单文件 ≤ 250 行）<br/>login / player / settings"]
  CMP["components/ & music-ui<br/>纯展示组件 + Web 专属交互壳<br/>(LyricScrollShell / VolumePopover)"]
  VM["view_model.rs<br/>纯函数视图派生（搜索过滤/状态文案/待播摘要）"]
  SVC["services/<br/>AuthService / LibraryService / PlaybackService / MediaTokenService"]
  ST["store.rs<br/>AppStore（Leptos RwSignal，消费 music-core 状态机）"]
  subgraph ADAPTERS["平台与传输适配层（窄 Trait 实现，单一出口）"]
    BK["backend.rs<br/>HttpGateway（封装 music-client，绝不暴露 .client()）"]
    AUD["audio/web_audio.rs<br/>WebAudioPort（原生 HTML5 audio，严禁 AudioContext）"]
    MS["media_session/web_ms.rs<br/>WebMediaSession（navigator.mediaSession）"]
    STR["storage.rs<br/>localStorage / sessionStorage 唯一出口"]
    SYN["sync.rs<br/>SyncController（SSE 票据、断线退避重连、登出关闭）"]
  end

  PG --> CMP
  PG --> VM
  PG --> SVC
  PG --> ST
  SVC --> ST
  SVC --> BK
  SVC --> AUD
  SVC --> MS
  SVC --> STR
  SVC --> SYN
```

## 2. 完整文件树

```text
music-player-web/
├── Cargo.toml                         # 独立工作区：members = ["app", "host"]
├── Cargo.lock
├── README.md
├── Makefile.toml                      # dev / build / release（trunk build → host 嵌入）
│
├── app/                               # —— 前端 SPA（target: wasm32-unknown-unknown）——
│   ├── Cargo.toml                     # 依赖 music-protocol / music-core / music-client(wasm) / music-ui
│   ├── Trunk.toml                     # dist 输出、wasm-opt -Oz、资源内容哈希
│   ├── index.html                     # 同步防闪白主题脚本 + PWA meta + apple-touch-icon + Trunk 入口
│   ├── public/
│   │   ├── manifest.webmanifest       # PWA 清单（standalone）
│   │   ├── sw.js                      # 仅缓存应用壳，严禁拦截音频 Range / 封面 / SSE
│   │   ├── config.example.json        # 本地开发运行时配置示例
│   │   └── icons/
│   │       ├── favicon.svg
│   │       ├── icon-192.png
│   │       ├── icon-512.png
│   │       ├── maskable-512.png
│   │       └── apple-touch-icon.png   # 180×180，iOS 主屏幕图标
│   ├── styles/
│   │   ├── layout.css                 # 页面画布、顶栏、safe-area、响应式断点
│   │   ├── player.css                 # 封面唱片、进度条、音量浮窗、歌词滚动壳
│   │   └── pages.css                  # 登录页、曲库列表、设置页私有样式
│   └── src/
│       ├── main.rs                    # panic hook、mount_to_body(App)
│       ├── app.rs                     # <App/>：Context 注入（Services / Store / Router）与统一 bootstrap_session
│       ├── config.rs                  # fetch("/config.json") → RuntimeConfig { api_base, app_name }
│       ├── router.rs                  # 最小路由（/login、/、/settings）
│       ├── storage.rs                 # 浏览器 localStorage / sessionStorage 统一读写与键常量
│       ├── theme.rs                   # 浅色/深色/跟随系统 + 同步 html[data-theme] 与双 theme-color
│       ├── pwa.rs                     # SW 注册、standalone 检测、iOS 添加主屏幕指引判定
│       ├── shortcuts.rs               # 桌面键盘快捷键（Space / ← / → / ↑ / ↓ / / / M）
│       ├── store.rs                   # AppStore（持有 music_core::PlaybackQueue / LyricEngine 信号）
│       ├── view_model.rs              # 脱离 Leptos 视图的纯派生函数（可独立单测）
│       ├── backend.rs                 # HttpGateway：实现 music_ui::PlayerGateway 及内部领域 Gateway（禁止 pub fn client()）
│       ├── sync.rs                    # SyncController：SSE 生命周期、指数退避重连、visibilitychange/pageshow 恢复、登出关闭
│       ├── audio/
│       │   ├── mod.rs                 # trait AudioPort（load / play / pause / seek / set_volume / set_muted / 订阅事件）
│       │   └── web_audio.rs           # 基于 web_sys::HtmlAudioElement 的实现（严格不碰 AudioContext）
│       ├── media_session/
│       │   ├── mod.rs                 # trait SystemMediaBridge（复用或对齐 music-core 投影接口）
│       │   ├── web_ms.rs              # navigator.mediaSession：元数据、封面、位置态与耳机动作绑定
│       │   └── canvas_overlay.rs      # 可选实验模式：离屏 Canvas 合成封面+歌词（默认关闭）
│       ├── services/
│       │   ├── mod.rs                 # WebServices 聚合（通过 Leptos Context 提供给页面）
│       │   ├── auth.rs                # 登录、启动鉴权恢复、退出清理（停播 + 关 SSE + 清凭据）
│       │   ├── media_token.rs         # mp_m_ 短票自动预刷新（剩 < 30 分钟后台静默续期）
│       │   ├── library.rs             # 拉取曲库、刷新、应用 music-core 增量合并
│       │   ├── playback.rs            # 统一编排 Queue + AudioPort + LyricEngine + MediaSession + 状态持久化
│       │   └── settings.rs            # 设备管理、锁屏歌词模式偏好、主题偏好
│       ├── components/
│       │   ├── mod.rs
│       │   ├── lyric_scroll_shell.rs  # 420ms 三次缓入缓出 rAF 滚动 + 3s 手动滚动让权（封装全部 DOM scrollTop 逻辑）
│       │   ├── volume_popover.rs      # 悬停/点击展开、触屏外点收起、Esc 收起
│       │   └── ios_install_banner.rs  # 非 standalone 下的 iOS 添加到主屏幕分步指引卡片
│       └── pages/
│           ├── mod.rs
│           ├── login.rs               # 复用 music-ui::<LoginCard/>（≤ 120 行）
│           ├── player.rs              # 主播放页：薄组装 PlayerCard + SearchCard + LibraryCard（≤ 220 行）
│           └── settings.rs            # 锁屏歌词模式、主题、已登录设备管理、PWA 指引（≤ 220 行）
│
├── host/                              # —— 静态托管程序 music-player-web-host（native）——
│   ├── Cargo.toml
│   ├── build.rs                       # 可选 --features embed 将 ../app/dist 嵌入单二进制
│   └── src/
│       ├── main.rs
│       ├── config.rs                  # 端口、dist 目录、api_base、可选 api_proxy、额外 CSP
│       ├── assets.rs                  # ServeDir 或 rust-embed
│       ├── spa.rs                     # SPA 回退 index.html
│       ├── runtime_config.rs          # 动态生成 /config.json
│       ├── headers.rs                 # 严格 CSP（自动哈希内联脚本 + 放行 api_base 媒体/图片/连接）
│       └── proxy.rs                   # 可选 /api/* 反向代理（含流媒体透传与 SSE 无缓冲）
│
└── deploy/
    ├── music-player-web.service
    └── Dockerfile
```

## 3. 启动、鉴权与媒体短票续期流程

```mermaid
flowchart TD
  A["加载 index.html + WASM"] --> B["fetch /config.json<br/>获得 api_base"]
  B --> C{"storage.rs 有凭据且<br/>api_base 匹配?"}
  C -- 否 --> L["进入 /login 卡片"]
  C -- 是 --> D["GET /api/v1/auth/session"]
  D -- 200 --> E["POST /api/v1/media/token<br/>取得 mp_m_ 短票"]
  E --> F["恢复本地播放状态（保持暂停）<br/>GET /api/v1/tracks + 建立 SSE"]
  D -- 401 --> G["停播 + 清除凭据"] --> L
  D -- 网络异常 --> H["保留本地曲库快照只读提示，支持重试"]
  L --> I["POST /api/v1/auth/login"]
  I -- 200 --> J["写入凭据 + 初始 mp_m_ 短票"] --> F
  I -- 401/429 --> K["按 ErrorCode 展示提示"]
```

### 本地存储键（全部收口在 `src/storage.rs`）

| 键 | 位置 | 内容 |
| --- | --- | --- |
| `music.auth.v1` | `localStorage`（默认）或 `sessionStorage`（公共设备） | `{ token, session_id, expires_at, api_base }` |
| `music.playback.v1` | `localStorage` | `{ version: 2, library_id, current_track_id, position_secs, mode, up_next, history, forward, shuffle_order, shuffle_ready, volume, muted, query, library_expanded }` |
| `music.prefs.v1` | `localStorage` | `{ theme: "system"\|"light"\|"dark", lock_screen_lyrics: "artist_line"\|"title_line"\|"off", canvas_cover_lyrics: false }` |

- `media_token`（`mp_m_`）仅存内存（不落 `localStorage`），页面启动或过期前 30 分钟由 `MediaTokenService` 自动静默调用 `POST /api/v1/media/token` 刷新。
- 若 `<audio>` 切歌或长暂停后恢复收到 `401`（例如短票恰好到期），`PlaybackService` 自动续期一次 `mp_m_` 并按原 `position_secs` 无缝重载继续播放。

## 4. iOS 添加到桌面（PWA）全栈适配规范

| 维度 | 必须落实的方案 |
| --- | --- |
| **Web App Manifest** | `manifest.webmanifest`：`name: "MusicPlayer"`、`short_name: "Music"`、`display: "standalone"`、`start_url: "/"`、`scope: "/"`、`background_color: "#f1f2f8"`、`theme_color: "#f1f2f8"`；完整提供 `192×192`、`512×512`、`maskable-512` 与 `apple-touch-icon.png`（180×180 无透明圆角留白） |
| **iOS 独立窗口与状态栏** | `<meta name="apple-mobile-web-app-capable" content="yes">`、`<meta name="apple-mobile-web-app-title" content="MusicPlayer">`、`<meta name="apple-mobile-web-app-status-bar-style" content="default">`；配置浅/暗双 `<meta name="theme-color">` 并随 `theme.rs` 实时切换 |
| **刘海与 Home Indicator** | `viewport-fit=cover` + CSS `env(safe-area-inset-top/bottom/left/right)`，保证主界面底栏与曲库列表末项不被底部指示条遮挡 |
| **防 Safari 自动缩放** | 所有 `<input>`（密码、搜索）`font-size ≥ 16px`；播放控制按钮触控热区 ≥ `44×44px`；启用 `touch-action: manipulation` 消除 300ms 点击延迟 |
| **音频后台连续播红线** | 播放引擎**强制直连 `<audio>` 元素**，**严禁**接入 `AudioContext` / `createMediaElementSource`（iOS 锁屏会立刻挂起 WebAudio 导致断音），详见 [07-media-ios-system](07-media-ios-system.md) |
| **Service Worker 防破坏 Range 红线** | `sw.js` **仅缓存静态壳文件**（`index.html`、WASM、JS、CSS、图标）；对包含 `/api/`、`/stream`、`/cover`、`/events` 或携带 `Range` 头的请求直接 `return;` 交由浏览器原生网络栈处理，避免破坏 iOS CoreMedia 的 `bytes=0-1` 探测与 206 流式播放 |
| **前后台恢复** | 监听 `visibilitychange(visible)`、`pageshow`、`online`：立即检查 `mp_m_` 短票是否临期、重建被 iOS 挂起断开的 SSE、同步最新 `library_rev` 并立即对齐当前歌词滚动位置 |
| **HTTPS 硬性前提** | iOS Safari 主屏幕 PWA、Service Worker 与完整 Media Session 能力均强依赖合法 HTTPS 证书（由 Caddy 自动签发，见 [11-deployment](11-deployment.md)） |
| **添加引导** | 在设置页（或首次非 standalone 访问的可关闭轻量提示）展示“点击 Safari 底部分享按钮 → 添加到主屏幕”分步指引；检测到 `navigator.standalone === true` 或 `display-mode: standalone` 后自动隐藏 |

## 5. `music-player-web-host` 与 CSP

### CLI 与环境变量

```text
music-player-web-host [--bind 0.0.0.0] [--port 8080]
                      [--dist ./dist]
                      --api-base https://api.music.example.com/api/v1
                      [--api-proxy http://127.0.0.1:8081]
环境变量：MUSIC_WEB_BIND / MUSIC_WEB_PORT / MUSIC_WEB_DIST / MUSIC_WEB_API_BASE / MUSIC_WEB_API_PROXY
```

### 严格 CSP（自动注入 `api_base` 来源）

```text
default-src 'self';
script-src 'self' 'wasm-unsafe-eval' 'sha256-<主题防闪白脚本哈希>' 'sha256-<Trunk 启动脚本哈希>';
style-src 'self';
img-src 'self' data: https://api.music.example.com;
media-src 'self' https://api.music.example.com;
connect-src 'self' https://api.music.example.com;
manifest-src 'self';
worker-src 'self';
frame-ancestors 'none';
base-uri 'none';
form-action 'self';
object-src 'none'
```

- `media-src` 与 `img-src` 显式放行 `api_base` 的 origin，确保 `<audio>` 流与专辑封面在分域部署时正常加载且不放开任意第三方域名。
- 启动时读取 `index.html` 自动计算内联 `<script>` 的 SHA-256，全程零 `'unsafe-inline'`。

## 6. 桌面浏览器键盘快捷键

| 快捷键 | 动作（焦点不在输入框时生效） |
| --- | --- |
| `Space` | 播放 / 暂停 |
| `Shift + ←` / `Shift + →` | 上一首 / 下一首 |
| `←` / `→` | 后退 5 秒 / 前进 5 秒 |
| `↑` / `↓` | 音量 +5% / -5% |
| `M` | 静音切换 |
| `S` | 切换顺序 / 随机 / 单曲循环 |
| `/` | 聚焦搜索框 |
| `Esc` | 关闭音量浮窗或清空搜索焦点 |

## 7. 构建与体积预算

```bash
# 本地开发热重载
cd music-player-web/app && trunk serve --port 8080 --proxy-backend=http://127.0.0.1:8081/api/

# 生产构建（前端编译 + 嵌入 host 单二进制）
cd music-player-web/app && trunk build --release
cd ../host && cargo build --release --features embed
```

| 产物 | 体积预算（gzip / br 后） |
| --- | --- |
| `app_bg.wasm` | ≤ 350KB（`opt-level="z"`、`lto=true`、`codegen-units=1`、`wasm-opt -Oz`、`panic="abort"`） |
| JS 胶水 + CSS | ≤ 30KB |
| 图标 | 全部内联 Lucide SVG，无外部 CDN 与图标字体 |
