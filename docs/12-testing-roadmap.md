# 12 · 测试策略、开发里程碑与架构决策记录

## 1. 分层测试策略

沿严格解耦边界分层测试，确保所有自动化测试零公网依赖并完整覆盖原 `test_server.py` 与 `test_ui.cjs` 的全部回归点：

| 层级 | 覆盖范围 | 工具与门禁 |
| --- | --- | --- |
| **公共纯逻辑单测** | `music-protocol`（校验、序列化兼容、SseEvent 名称）、`music-core`（**稳定随机队列、历史/前进栈、`up_next` 优先级、曲库增量合并、LRC 多时间标签与同时间翻译、二分查找、`NowPlayingProjector` 全部模式**） | `cargo test --manifest-path music-player-shared/Cargo.toml` + `wasm32-unknown-unknown` 编译检查 |
| **服务端领域单测** | `domain::range`（单段/后缀/越界 416/多段降级）、`lyric_match`（精确/大小写/唯一前缀/重复 `.mp3` 后缀）、`cover_match`、`track_id` 防穿越 | `cargo test --lib --manifest-path music-player-server/Cargo.toml` |
| **服务端集成测试** | 临时目录 + 真实微型音频/封面/GB18030 LRC 夹具 + 真实 axum Router：登录限流、会话吊销、`mp_m_` 媒体短票越权 403 与改密即时失效、防符号链接逃逸、iOS `Range: bytes=0-1` 探测、封面 96/256/512 PNG/JPEG 输出、SSE `library_changed` / `session_revoked` | `cargo test --test '*' --manifest-path music-player-server/Cargo.toml` |
| **OpenAPI 契约门禁** | 校验 `music-player-server openapi` 导出与 `music-player-shared/api/openapi.json` 一致；`music-client` 真实反序列化服务端响应 | CI 强制门禁 |
| **架构解耦门禁** | `scripts/check-decoupling.sh` / `.ps1` 扫描全部 `Cargo.toml` 与源码分层红线、页面行数 ≤ 250 行 | 本地提交前 + CI 强制门禁 |
| **Web 前端测试** | `music-ui` 配合 `MockPlayerActions` 测试组件状态；`music-player-web/app` 的 `view_model` 与 `wasm32` 编译 + `trunk build` 验证 | `cargo test` + `cargo check --target wasm32-unknown-unknown` |
| **Windows 纯逻辑单测** | `desktop::overlay_sm`（锁定穿透/解锁/显隐状态转移）、`desktop::geometry`（多屏 DPI 100%–200%）、`audio::range_source`（分段缓存偏移） | `cargo test --manifest-path music-player-win/Cargo.toml`（无需 GUI） |
| **真机人工验收清单** | iPhone 主屏幕 PWA（AirPods 线控、锁屏封面、锁屏实时歌词、息屏连播、后台 30m 切回）、Windows 真机（蓝牙耳机 SMTC、托盘续播、透明穿透桌面歌词、多屏热插拔） | 见 [07-media-ios-system §7](07-media-ios-system.md) 与 `music-player-win/tests/README.md` |

## 2. 开发里程碑与小功能实现路径（先 Web 服务 → 再精细 iOS 适配 → 最后 Win 端；每 2 功能一次检查）

按“**先跑通完整 Web 服务闭环 → 再做精细 iOS PWA/耳机/锁屏歌词适配 → 最后 Windows 桌面端**”的优先级，拆分为 **F01–F16 共 16 个小功能 / C1–C8 共 8 次强制检查点**：

| 阶段 | 批次 | 小功能 | 交付内容 | 检查点（每 2 功能必过） |
| --- | --- | --- | --- | --- |
| 公共基建 | 1 | **F01** 脚手架、门禁与 `music-protocol` | `rust-toolchain.toml`、`scripts/check-decoupling.{sh,ps1}`、`music-player-shared` 与全部跨端 DTO/错误码/SSE/校验 | **C1**：`check-decoupling` + `shared` 单测 + `wasm32` + Clippy |
| 公共基建 | 1 | **F02** 纯逻辑核心 `music-core` | 稳定随机队列/历史/前进/`up_next`/单曲循环/曲库增量合并、零正则 LRC 解析同步、`NowPlayingProjector`、搜索与格式化 | ↳ 同上 C1 |
| **Web 服务闭环** | 2 | **F03** 类型化客户端 `music-client` | `Transport` trait（`native`+`wasm`）、唯一 `urls.rs`（`/stream?mt=`、`/cover?size=&v=&mt=`、`/events?ticket=`）、全端点方法与 Mock 单测 | **C2**：`check-decoupling` + `client`/服务端领域与存储单测 + `store/` 零越界核查 |
| **Web 服务闭环** | 2 | **F04** 服务端骨架、`domain/` 与 `store/` | `music-player-server` 独立工作区、SQLite 迁移、`domain/` 纯函数、`store/` 窄 Repository traits 与 `SqliteStore` 实现 | ↳ 同上 C2 |
| **Web 服务闭环** | 3 | **F05** 服务端只读媒体层 `media/` | `sandbox.rs`（默认 `recursive=false`、防符号链接逃逸）、`lofty` 增量扫描、`image` 96/256/512 封面与默认黑胶 PNG、`encoding_rs` 歌词解码、分块流 | **C3**：`check-decoupling` + 服务端全量集成测试（Range `0-1`/`mp_m_` 403/防逃逸）+ `openapi.json` 一致性 |
| **Web 服务闭环** | 3 | **F06** 服务端认证/短票/服务层/API/SSE | Argon2id、`mp_m_` 短票与吊销联动、限流、`service/`、`api/` 全端点、SSE `EventHub`、CLI 与 `openapi.json` 导出 | ↳ 同上 C3（服务端可独立运行） |
| **Web 服务闭环** | 4 | **F07** 设计令牌与共享组件 `music-ui` | `tokens.css`（浅/深/跟随系统）、`components.css`、`icons.rs`（Lucide 内联）、`gateway.rs` 与核心共享播放/列表/登录组件 | **C4**：`check-decoupling` + `host` 单测 + `web` wasm32 & `trunk build` + **端到端跑通 Web 播放服务** + `pages/` ≤ 250 行 |
| **Web 服务闭环** | 4 | **F08** `music-player-web/host` 与 Web 播放闭环 | 静态托管/SPA/动态 `/config.json`/自动哈希 CSP/可选反代；前端 `config`/`storage`/`router`/`theme`/`backend`/`sync`/`WebAudioPort`（原生 `<audio>` 禁 `AudioContext`）/`services/` + 薄 `pages/` + `LyricScrollShell` & `VolumePopover` | ↳ 同上 C4 |
| **精细 iOS 适配** | 5 | **F09** iOS 耳机操控与锁屏通知卡片（歌词+封面） | `media_session/web_ms.rs`（全量耳机动作映射、`nexttrack`/`previoustrack` 零 `await` 同步 `play()` 防 Apple Music 抢占、`mp_m_` 后台预刷新、`NowPlayingProjector` 500ms 节流锁屏歌词、512px 封面复用防闪烁、可选实验 Canvas 叠加） | **C5**：`check-decoupling` + `web` 测试与 `trunk build --release` 体积（≤ 350KB）+ iOS 7 条专项红线审计 |
| **精细 iOS 适配** | 5 | **F10** iOS 添加到主屏幕（PWA）与移动交互打磨 | `manifest.webmanifest`、180×180 `apple-touch-icon`、双 `theme-color`、`viewport-fit=cover` + `safe-area`、放行 `/api/`/`/stream`/`Range` 的 `sw.js`、`IosInstallBanner`、`visibilitychange`/`pageshow` 恢复、触控热区 ≥ 44px 与防缩放 | ↳ 同上 C5 |
| **精细 iOS 适配** | 6 | **F11** 服务端/Web 进阶与生产部署配置 | 服务端 `notify` 目录监听（防抖 2s）、Web `/state` 续播同步、Caddyfile（HTTPS + SSE 无缓冲 + `mt` 脱敏）、systemd 与 Dockerfile | **C6**：`check-decoupling` + 服务端与 Web 全量测试/Clippy/release 构建全绿（Web+iOS 可上线自托管） |
| **精细 iOS 适配** | 6 | **F12** Web + iOS 回归与真机验收基线 | 桌面键盘快捷键、断网/短票过期自动恢复边界测试、OpenAPI 与文档同步、Web+iOS v1 基线冻结 | ↳ 同上 C6 |
| **Windows 端** | 7 | **F13** Windows 核心与原生 Rust 音频引擎 | `music-player-win` 独立工作区、`keyring` 凭据、`music-client(native)`、SQLite + 音频/封面 LRU 缓存、`SymphoniaCpalEngine` 原生解码 | **C7**：`check-decoupling` + `win` 核心单测（`overlay_sm`/`geometry`/`range_source`）+ 分层核查 |
| **Windows 端** | 7 | **F14** Windows SMTC、悬浮歌词与桌面壳 | `WindowsSmtcBridge`、`desktop/`（状态机/多屏几何/穿透/全局快捷键/托盘）、`PlaybackCoordinator`、`commands/` 与 `music-cover://` | ↳ 同上 C7 |
| **Windows 端** | 8 | **F15** Windows WebView2 前端（复用 `music-ui`） | 零令牌零外网 `ui/`、`TauriGateway`、`views/{main_player,lyrics_overlay,login,settings}.rs`（≤ 250 行）、严格 CSP/capabilities 与迷你悬浮条 | **C8（最终验收）**：全四工作区测试编译全绿 + 完整通过 `AGENTS.md §6` 自检清单 |
| **Windows 端** | 8 | **F16** CI 流水线、全量回归与文档终审 | `.github/workflows/{shared,server,web,win}.yml`、`scripts/gen-openapi.sh`、`THIRD_PARTY_NOTICES.md`、`openapi.json` 与 `docs/` 终审 | ↳ 同上 C8 |

### 阶段汇总（M1–M4）

### M1 · 协议与核心服务端（对应 F01–F06）

- 初始化仓库四大独立目录骨架、`rust-toolchain.toml`、`scripts/check-decoupling.{sh,ps1}`。
- 实现 `music-protocol`、`music-core`（100% 迁移并超越 `test_ui.cjs` 队列与歌词单测）、`music-client`（含统一 URL 构造）。
- 实现 `music-player-server` 完整分层：SQLite 迁移、Argon2id 认证与 `mp_m_` 媒体短票、只读沙箱扫描器（`lofty` + 增量索引）、Range 音频流、多尺寸封面提取与默认黑胶 PNG、UTF-8/GB18030 歌词匹配、SSE 与 OpenAPI 导出。
- **验收**：服务端集成测试全绿；`curl` 跑通登录、曲库、Range `0-1` 探测、512px 封面与歌词。

### M2 · 网页端与 iOS 主屏幕 PWA 闭环（第 3–4 周）

- 实现 `music-ui` 共享组件、Lucide 内联图标、`tokens.css`（浅/深三档）与 `components.css`。
- 实现 `music-player-web/host`（静态托管、`/config.json`、自动哈希 CSP、可选反代）与 `music-player-web/app`（Leptos SPA、`WebAudioPort`、`WebMediaSessionBridge`、`SyncController`、`LyricScrollShell`、PWA `manifest` 与只缓存壳的 `sw.js`）。
- **验收**：经 Caddy HTTPS 部署到测试机，iPhone 添加到主屏幕后真机通过 [07-media-ios-system §7](07-media-ios-system.md) 全部 8 项 iOS 验收（耳机切歌、锁屏封面、锁屏实时歌词、息屏连播）。

### M3 · Windows 桌面端 v1（第 5–6 周）

- 实现 `music-player-win/src-tauri`：Windows 凭据管理器登录、原生 Rust 音频引擎（`symphonia` + `cpal` + Range LRU 缓存）、Windows SMTC（封面/进度/媒体键与蓝牙耳机）、全局快捷键、托盘、透明穿透桌面悬浮歌词窗。
- 实现 `music-player-win/ui`（复用 `music-ui`，零令牌隔离，接入 `music-cover://` 自定义封面协议）。
- **验收**：主窗口关闭到托盘后音乐不断，蓝牙耳机与键盘媒体键正常控制，Windows 媒体卡片显示高清封面，桌面悬浮歌词支持锁定穿透。

### M4 · 进阶体验、安全审计与发布 v1.0（第 7 周）

- 补齐跨设备播放快照 `/state`、目录自动监听 `notify`、Windows 迷你悬浮条。
- 全面执行安全自检（CSP、CORS、防符号链接逃逸、`?mt=` 日志脱敏、畸形媒体图抗 OOM）、WASM 体积裁剪（≤ 350KB gzip）与性能压测。
- 补齐 GitHub Actions 自动化构建与发布流水线（Linux 静态二进制 + Windows NSIS/MSI 安装包）。

## 3. 架构决策记录（ADR）

### ADR-01：全栈 Rust + 四独立目录（参照 DoToDo 解耦模式）

- **背景**：需要同时维护服务端、网页/iOS PWA、Windows 桌面端，且要求严格解耦、各端职责清晰。
- **决策**：全栈 Rust；三个应用各自独立 Cargo workspace 与 `Cargo.lock`，零跨应用依赖；仅单向共享 `music-player-shared`。
- **权衡**：编译时间长于 Python/JS；换取跨三端 100% 编译期类型安全、播放队列与歌词同步算法零重复实现、低内存单二进制部署与免 Node.js 运行时。

### ADR-02：网页静态托管与 API 服务拆分为独立进程与端口

- **背景**：遵循 DoToDo 解耦范式，避免前端发布牵连音频服务重启。
- **决策**：`music-player-web-host`（`:8080`）仅托管静态资产与 `/config.json`；`music-player-server`（`:8081`）专注 API/流媒体/封面/歌词。
- **权衡**：多部署一个 < 10MB 内存的静态托管进程；换取网页可随时更换托管方式（或上 CDN）且互不中断。

### ADR-03：JSON API 走 `Authorization: Bearer`，音频流与锁屏封面走只读短票 `mp_m_`

- **背景**：`<audio src>` 与 iOS `MediaMetadata.artwork[].src` 无法携带自定义 HTTP 请求头；跨站 Cookie 会被 iOS Safari ITP 拦截；`blob:` URL 在 iOS 锁屏跨进程读取易失败；长效会话令牌绝不能进入 URL。
- **决策**：管理/数据接口统一 `Bearer mp_s_`；流与封面支持 `Bearer` 或 4 小时只读短票 `?mt=mp_m_`（绑定 `session_id` + `password_epoch`，吊销秒级生效，越权返回 403）。
- **权衡**：客户端需维护一个后台自动续期的 `MediaTokenService`；彻底换取跨站 iOS 锁屏封面 100% 可加载、Range 流稳定、免疫 CSRF 且不泄露长效令牌。

### ADR-04：iOS 锁屏通知卡片歌词采用 `MediaMetadata` 动态注入（附系统边界声明）

- **背景**：用户希望在 iOS 添加到桌面（PWA）形态下于通知卡片播放器看到实时歌词与专辑封面；iOS WebKit 不向 PWA 开放原生独立歌词栏或 Live Activity API。
- **决策**：由 `music-core::NowPlayingProjector` 将活跃歌词行按可配模式（默认 `artist_line`，可选 `title_line`/`off`）在切句时低频注入 `navigator.mediaSession.metadata`，复用已缓存的高清封面 URL 防闪烁；另提供默认关闭的 Canvas 封面叠加实验开关，并诚实文档化 iOS 深度息屏 JS 节流边界。
- **权衡**：在纯 Web/PWA 标准框架下获得最佳实用效果（同时惠及 Apple Watch 与车载蓝牙屏），且保持未来可零服务端改动接入原生 iOS 壳（`ActivityKit`）的演进路径。

### ADR-05：iOS Web 端强制直连 `<audio>`、严禁 `AudioContext`，切歌同步调用 `play()`

- **背景**：iOS 锁屏立即挂起 `AudioContext`；在 `nexttrack` 远程控制回调里先 `await` 网络请求会导致失去媒体激活上下文而切歌静音或被 Apple Music 劫持。
- **决策**：在 `AGENTS.md` 与 `check-decoupling` 中将 `AudioContext` 列为 Web 端禁令；`MediaTokenService` 内存常驻预刷新有效短票，保证耳机切歌回调内同步拼接 URL 并立即 `audio.play()`。
- **权衡**：Web 端放弃基于 WebAudio 的客户端频谱可视化/均衡器（仅 Windows 原生引擎可提供）；换取 iOS 息屏播放与耳机线控的高可靠性。

### ADR-06：Windows 端采用 Rust 原生音频引擎 + WebView2 零令牌隔离

- **背景**：若在 Tauri WebView2 里用 `<audio>` 播歌，既需要暴露认证凭据给前端，又会受窗口隐藏节能影响且与自建 SMTC 冲突。
- **决策**：音频流预读、LRU 缓存、解码输出（`symphonia` + `cpal`）与 Windows SMTC 全部收口在 `src-tauri` Rust 核心；WebView2 仅通过 IPC 驱动 UI、经 `music-cover://` 读取本地缓存封面。
- **权衡**：核心侧音频模块代码量多于直接套 `<audio>`；换取支持 FLAC/MP3/AAC/OGG 全格式、关闭窗口缩托盘稳定续播、原生 SMTC 零冲突和最高级别的凭据安全隔离。

### ADR-07：将队列状态机、LRC 引擎与 NowPlaying 投影下沉至 `music-core`

- **背景**：现行版最受好评的稳定随机/历史/待播队列与 LRC 解析规则非常细致，若在 Web 与 Windows 端各写一遍必然出现边界差异。
- **决策**：全部下沉为无 IO、零正则的纯 Rust crate `music-core`，两客户端 100% 共享。
- **权衡**：无显著缺点，大幅降低测试与维护成本。

### ADR-08：曲库元数据索引落 SQLite，曲目 ID 采用路径确定性派生

- **背景**：万级曲库每次启动或刷新重读全部 ID3 标签与封面太慢；随机 UUID 在重建索引后会导致客户端进度与待播队列失效。
- **决策**：SQLite（WAL）缓存曲库元数据与 FTS5 索引，基于 `mtime`/`size` 增量更新；`TrackId` 由规范化相对路径哈希确定性生成。
- **权衡**：增加一个单文件索引库（与会话库合并）；换取毫秒级启动/搜索、可随时无损重建索引且不丢失客户端播放记忆。

## 4. 风险与缓解

| 风险 | 影响 | 缓解方案 |
| --- | --- | --- |
| iOS 某小版本 WebKit 深度黑屏后暂停 `timeupdate`，锁屏歌词短暂滞后 | 仅影响纯息屏状态下的歌词刷新，不影响继续播歌与耳机切歌 | 在文档与设置页透明说明系统边界；亮屏/切歌瞬间立即对齐；保留未来新增薄原生 iOS 壳接入 `ActivityKit` 的架构空间 |
| iOS 耳机双击被 Apple Music 抢占 | 耳机切歌体验中断 | 严格落实 ADR-05（直连 `<audio>`、注册 `nexttrack`/`previoustrack`、同步 `audio.play()`、切歌不置 `playbackState="none"`）并纳入真机验收必测项 |
| Service Worker 误拦截音频流破坏 Range 206 | iOS 无法播放或无法拖动进度 | `sw.js` 明确仅缓存静态壳路径，对 `/api/`、`/stream`、`Range` 请求强制直通放行 |
| 大体积高清封面原图拖慢移动网络或撑爆服务端内存 | 首屏卡顿或 OOM | 服务端解码限制像素上限，统一缩放生成 96/256/512 JPEG 缓存（512px 约 30–60KB）并下发 `ETag` 强缓存 |
| 迭代中出现页面上帝化或绕开 `music-ui` / Trait 的“两张皮” | 解耦架构退化 | 在仓库根目录 [AGENTS.md](../AGENTS.md) 写死分层红线、单文件 ≤ 250 行上限，并由 `scripts/check-decoupling.sh` 自动化阻断 |
