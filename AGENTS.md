# AGENTS.md — MusicPlayer 开发与架构守则

本文档面向所有参与本仓库开发、重构与缺陷修复的 AI Agent（以及人类贡献者）。**无论改动大小（包括新增小功能、加一个字段、修一个小 Bug、调一个 UI 细节），都必须严格遵守以下契约、解耦与分层红线，严禁以“改动很小”或“图省事”为由抄近路击穿抽象。**

---

## 1. 动手前必读 `docs/` 与契约优先原则

在编写或修改任何代码之前，必须先查阅 `docs/` 下对应模块的设计文档，确认实现与既定协议、状态机及分层边界一致：

- **必读总览**：`docs/01-architecture.md`（解耦原则 D1–D10、依赖图）、`docs/02-api.md`（统一 API 契约）、`docs/03-data-model.md`（数据模型、队列与 LRC 语义）
- **公共组件改动**：`docs/10-shared.md`、`docs/08-ui-design.md`
- **服务端改动**：`docs/04-server.md`、`docs/09-security.md`、`docs/11-deployment.md`
- **网页端与 iOS PWA 改动**：`docs/05-web.md`、`docs/07-media-ios-system.md`、`docs/08-ui-design.md`
- **Windows 桌面端改动**：`docs/06-win.md`、`docs/07-media-ios-system.md`、`docs/08-ui-design.md`

### 契约优先（Contract-First）

1. **唯一事实来源**：所有跨端 DTO、ID、枚举、错误码、SSE 事件与纯校验规则全部定义在 `music-player-shared/crates/music-protocol`；HTTP 契约以 `music-player-shared/api/openapi.json` 为唯一基准。
2. **契约变更顺序**：新增或修改接口、字段、错误码或 SSE 事件时，必须严格按顺序同步更新：
   `music-protocol` → `music-player-server`（导出更新 `music-player-shared/api/openapi.json` 与 `music-player-shared/api/CHANGELOG.md`）→ `music-client` → 客户端调用方。
3. **禁止私自拼装协议 URL**：
   - `/api/v1` 前缀、音频流 URL（含 `?mt=`）、封面 URL（含 `?size=&v=&mt=`）与 SSE URL（含 `?ticket=`）**统一且唯一**由 `music-player-shared/crates/music-client/src/urls.rs` 构造；
   - 客户端**严禁**在 `config.rs`、`sync.rs`、`pages/` 或 `services/` 中手工 `strip_suffix("/api/v1")` 或手工字符串拼接端点路径。
4. **向后兼容反序列化**：客户端响应 DTO **严禁**使用 `#[serde(deny_unknown_fields)]`；服务端请求 DTO 保留严格校验。
5. **禁止手拼 SSE JSON**：`SseEvent` 统一在 `music-protocol` 提供 `event_name(&self) -> &'static str` 并直接 serde 序列化，严禁在 handler 中解构枚举重拼 `serde_json::json!`。

---

## 2. 跨应用与依赖方向硬性约束（D1–D10）

1. **应用间零代码依赖**：`music-player-server`、`music-player-web`、`music-player-win` 各自拥有独立 Cargo workspace 与独立 `Cargo.lock`，彼此之间**严禁**出现 `path = "../music-player-xxx"` 依赖；仓库根目录**严禁**新增覆盖全部应用的根级 `Cargo.toml` 工作区。
2. **依赖严格单向向下**：
   - `music-player-shared` 只能被应用依赖，**严禁**反向依赖任何应用 crate。
   - `music-player-server` 仅允许依赖 `music-protocol` 与 `music-core`，**严禁**依赖 `music-client` 或 `music-ui`。
   - `music-player-win/ui` 仅允许依赖 `music-protocol`、`music-core`、`music-ui`，**严禁**依赖 `music-client` 或 `reqwest`（网络请求与凭据完全收口于 `src-tauri`）。
   - `music-protocol` 与 `music-core` 必须保持零 IO、轻依赖、原生与 `wasm32` 双编译通过，**严禁**引入 `regex`、`tokio`、`sqlx`、`web-sys`、`tauri`。
3. **纯逻辑唯一归属（禁止各端重造轮子）**：
   - 稳定随机队列、历史/前进栈、`up_next` 待播优先级、曲库增量合并、LRC 歌词解析与二分同步、锁屏/SMTC 元数据与歌词投影（`NowPlayingProjector`）、曲目搜索过滤，**必须全部位于 `music-core`**；
   - 严禁在 `music-player-web` 或 `music-player-win` 中重新手写一套队列、LRC 解析或锁屏文案拼接逻辑。
4. **禁止死依赖与“两张皮”**：
   - 未使用的 crate 依赖必须立即删除；
   - `music-ui` 导出的每一个共享组件必须被至少一个客户端真实消费；严禁客户端在页面中另写一套平行控件把 `music-ui` 架空，也严禁 `components.css` 残留无人使用的死样式。

---

## 3. 严禁击穿 Trait 与分层边界

**总禁令**：修改代码时，**严禁**为了省事暴露底层具体实现类型（例如给 `HttpGateway` 加 `pub fn client()`、在 `service`/`api` 直接塞 `SqliteStore` 或调用 `tokio::fs`、在页面组件直接发 HTTP 请求 / 操作 `<audio>` / 操作 `navigator.mediaSession` / 写 `localStorage`）。必须沿既定 Trait 与分层扩展窄接口。

### 3.1 `music-player-server` 分层红线

调用方向严格单向：`api` → `service` → `domain` / `store::traits` / `media::traits` / `events` / `security` / `clock`。

| 层级 | 允许的职责 | 严禁越界的行为 |
| --- | --- | --- |
| `src/api/` | HTTP 参数/Header/Range 提取、鉴权提取器（复用 `extract.rs` 统一入口）、调用 `service`、HTTP 状态码与缓存/Range 头封装 | 严禁直接写 SQL、严禁引用 `SqliteStore`、严禁直接操作文件系统/`lofty`、严禁在 handler 内写全表内存过滤、业务编排或重复调用 `hub.publish*` |
| `src/service/` | 业务校验（`validate_*`）、扫描单飞协调、权限范围判定、统一事件广播（`EventHub`）、会话吊销联动媒体短票失效、用例编排 | 严禁依赖具体 `SqliteStore` 或 `FsMediaScanner`（必须通过 `store::traits` / `media::traits` 窄 Trait 交互），严禁混入 `axum` HTTP 类型 |
| `src/domain/` | 100% 零 IO 纯函数（Range 边界解析、歌词/封面匹配规则、确定性 `TrackId` 与路径规范化、文件名回退标题） | 严禁引入 SQLite 行结构（行映射归 `store/mapping.rs`）、文件系统、网络或时间副作用 |
| `src/store/` | 纯 SQLite 查询、事务原语与行映射（`mapping.rs`），实现 `store::traits` 中的窄 Repository trait | 严禁引入 `Argon2`、`Hmac`、`SecretKey`、`lofty`、`image`、`EventHub`、`validate_*`；单条查询禁止查全表再 `.find()`，列表查询禁止 N+1 |
| `src/media/` | 只读沙箱路径校验（`sandbox.rs`）、目录扫描与 `lofty` 标签读取、音频分块流、封面提取缩放缓存、`encoding_rs` 歌词解码，实现 `media::traits` | 严禁执行任何写入/删除用户 `music_dir`/`lyrics_dir` 的操作；严禁跳过 `sandbox::resolve_under` 拼接路径；严禁引入 `axum` 或 SQLite |

### 3.2 `music-player-web/app` 分层红线

调用方向严格单向：`pages` → `components` / `music-ui` / `view_model` / `services` → `store` & 平台适配层（`backend` / `audio` / `media_session` / `storage` / `sync`）→ `music-client`。

| 层级 | 允许的职责 | 严禁越界的行为 |
| --- | --- | --- |
| `src/pages/` | 薄页面组装与用户意图派发，通过 Context 消费 `AppStore` 与 `WebServices`；**单文件严格 ≤ 250 行** | 严禁出现 `music_client`、`.client(`、`HttpGateway` 具体类型、`HtmlAudioElement`、`AudioContext`、`MediaSession`、`local_storage`、`session_storage`、`request_animation_frame`、`scroll_top`、`parse_lrc`、手写内联业务 `<svg>` |
| `src/services/` | 用例协调（认证、短票续期、曲库刷新、播放状态机联动、媒体卡片投影推送），通过窄 Trait 操作后端、音频、媒体会话与存储 | 严禁向 UI 泄漏 `music_client::ClientError` 或具体传输实现（错误统一映射为 `UiError`） |
| `src/backend.rs` | 唯一封装 `MusicClient<WasmTransport>` 并实现应用/UI 所需 Gateway trait 的基础设施层 | **严禁**对外暴露 `pub fn client(...)` 穿透抽象 |
| `src/audio/` & `src/media_session/` | 唯一封装浏览器 `<audio>`（`AudioPort`）与 `navigator.mediaSession`（`SystemMediaBridge`）的平台适配层 | 严禁在适配层外部直接操作 DOM 音频或 MediaSession；严禁把播放队列规则写进适配层 |
| `src/components/` & `music-ui` | 跨端通用组件沉淀至 `music-ui`；Web 专属 DOM 交互壳（如 `LyricScrollShell`、`VolumePopover`、`IosInstallBanner`）归 `src/components/` | 严禁在通用/交互壳组件内耦合业务网络请求或直接改写存储 |
| `src/view_model.rs` | 脱离 Leptos 视图渲染的纯函数派生（搜索、文案、分组），可独立单测 | 严禁引入 DOM、网络或存储副作用 |
| 基础设施单一出口 | Storage 唯一出口 `src/storage.rs`；SSE 生命周期（含退避重连、页面可见性恢复与登出 `close()`）唯一出口 `src/sync.rs`；路由唯一出口 `src/router.rs` | 严禁在页面或业务模块零散读写浏览器 Storage，严禁裸建 `EventSource` 后丢弃句柄或 `.forget()` 泄漏闭包 |

### 3.3 `music-player-web/host` 分层红线

- 仅负责静态文件托管（目录/嵌入）、SPA 回退、运行时 `/config.json` 生成、自动脚本哈希 CSP 与可选 `/api/*` 反代。
- **严禁**混入任何曲库、鉴权或播放业务逻辑，**严禁**依赖 `music-player-server`。

### 3.4 `music-player-win` 分层红线

- **`src-tauri` 内部**：调用方向严格单向 `commands` → `service` → `audio::AudioEngine` trait / `media::SystemMediaBridge` trait / `core` / `desktop`；`commands/` 仅为薄 IPC 适配层，禁止写解码、队列或网络逻辑；桌面歌词窗状态机（`overlay_sm.rs`）与多屏几何（`geometry.rs`）必须保持纯 Rust 无 Win32 耦合以便单测。
- **`ui/`（WebView2 前端）**：
  - 仅通过 `TauriGateway`（`bridge.rs`）与 Rust 核心交互，复用 `music-ui`；**单视图文件严格 ≤ 250 行**。
  - **严禁**直接访问外部 HTTP、**严禁**持有或持久化任何 Bearer/媒体令牌、**严禁**在 WebView 内创建 `<audio>` 与 Rust 原生引擎抢占音频或 SMTC。

---

## 4. 媒体、iOS PWA 与安全专项硬红线

以下 7 条为本音乐播放器领域最易引发线上回归或安全事故的绝对禁令，任何提交均不可触碰：

1. **Web/iOS 严禁接入 `AudioContext`**：`music-player-web/app` 全局禁止创建 `AudioContext` 或调用 `createMediaElementSource`（iOS 锁屏会立即挂起 WebAudio 导致断播与耳机控制失效），必须直连原生 HTML5 `<audio>` 并复用同一元素切歌。
2. **耳机切歌回调内严禁先 `await` 再 `play()`**：`nexttrack` / `previoustrack` 回调中必须使用内存预刷新的有效 `mp_m_` 短票**同步**计算下一首流 URL 并立刻调用 `audio.play()`，歌词拉取与封面刷新异步执行，防止 iOS 撤销媒体激活上下文并移交 Apple Music。
3. **锁屏/SMTC 封面严禁使用 SVG 或 `blob:` URL**：服务端 `/tracks/{id}/cover` 必须始终返回 `96`/`256`/`512` 的 JPEG/PNG（缺封面返回默认黑胶 PNG）；Web/iOS 端必须传入带 `?mt=` 的 HTTPS 绝对 URL；Windows 端传入本地缓存文件路径。
4. **通知卡片歌词严禁逐帧刷写**：仅当 `music-core::LyricEngine` 返回的 `active_index` 发生变化且满足节流阈值（≥ 500ms）时，才通过 `NowPlayingProjector` 更新 `MediaMetadata`，且保持 `artwork` URL 不变避免封面闪烁。
5. **严禁将长效令牌 `mp_s_` / `mp_a_` 放入 URL**：`<audio>` 与封面请求仅允许携带只读、短 TTL、可随会话秒级吊销的 `mp_m_` 短票；服务端鉴权必须拒绝 `mp_m_` 访问除 `GET/HEAD /tracks/{id}/stream` 与 `/cover` 以外的一切端点；服务端与反代日志必须对 `mt=` 与 `ticket=` 脱敏。
6. **Service Worker 严禁拦截音频流与 API**：`sw.js` 仅缓存静态应用壳，对 `/api/`、`/stream`、`/cover`、`/events` 及携带 `Range` 头的请求必须直接放行，防止破坏 iOS CoreMedia 的 `Range: bytes=0-1` 探测。
7. **曲库目录严格只读与防符号链接逃逸**：所有曲库文件打开必须经 `media::sandbox::resolve_under` 校验真实路径边界，禁止任何对音乐/歌词目录的写操作。

---

## 5. 样式、图标与资源规范

- 全局设计令牌统一定义在 `music-player-shared/assets/styles/tokens.css`（浅色 / 深色 / 跟随系统 / 紧凑密度），共享组件样式定义在 `music-player-shared/assets/styles/components.css`。
- 各端私有样式按职责拆分为多个清晰文件（如 `layout.css`、`player.css`、`pages.css`），**禁止**重新堆砌上千行单一 CSS 大杂烩，禁止与 `components.css` 重复冲突定义。
- 全部线框图标统一收口到 `music-player-shared/crates/music-ui/src/icons.rs`，**严禁**在页面或视图文件中手写内联 `<svg>`，并持续维护 `THIRD_PARTY_NOTICES.md`。

---

## 6. 提交前的强制自检清单

每次完成功能开发、重构或 Bug 修复后，提交前**必须全部通过**以下检查：

1. **自动化解耦与边界门禁**：运行 `./scripts/check-decoupling.sh`（Windows 下运行 `pwsh ./scripts/check-decoupling.ps1`），确认无任何跨应用依赖与分层越界。
2. **关键静态边界复核**：
   - `music-player-web/app/src/pages/` 中不存在 `music_client`、`.client(`、`HtmlAudioElement`、`AudioContext`、`MediaSession`、`local_storage`、`session_storage`、`request_animation_frame`、`scroll_top`、`parse_lrc`。
   - `music-player-web/app/src/` 全局不存在 `AudioContext`、`create_media_element_source`。
   - `music-player-server/src/store/` 中不存在 `Argon2`、`Hmac`、`lofty`、`image::`、`EventHub`、`validate_`。
   - `music-player-server/src/api/` 与 `src/service/` 中不存在 `SqliteStore`、`std::fs`、`tokio::fs`、`lofty`。
   - `music-player-win/ui/src/` 中不存在 `music_client`、`reqwest` 或令牌存储代码。
3. **文件体量与单元测试**：
   - `music-player-web/app/src/pages/*.rs` 与 `music-player-win/ui/src/views/*.rs` 单文件均 ≤ 250 行。
   - 新增或修改纯逻辑（`music-core`、`domain`、`view_model`、`overlay_sm`、`geometry`）必须同步补充单元测试。
4. **受影响工作区编译与测试全绿**：
   - `cargo test --manifest-path music-player-shared/Cargo.toml`
   - `cargo check --target wasm32-unknown-unknown --manifest-path music-player-shared/crates/music-core/Cargo.toml`
   - `cargo test --manifest-path music-player-server/Cargo.toml`
   - `cargo test --manifest-path music-player-web/Cargo.toml`
   - `cargo check --target wasm32-unknown-unknown --manifest-path music-player-web/app/Cargo.toml`（涉及 Web 前端时）
   - `cargo test --manifest-path music-player-win/Cargo.toml`（涉及 Windows 端时）
5. **契约与文档同步**：
   - 涉及接口/字段/错误码/事件变更时，重新导出并比对 `music-player-shared/api/openapi.json`，同步更新 `docs/` 对应文档与 `music-player-shared/api/CHANGELOG.md`。
