# 00 · 需求与范围

## 1. 改造背景

现行 `music-player` 是一个由单文件 `server.py`（Python 标准库）和单文件 `index.html`（原生 HTML/CSS/JS）构成的自托管 MP3 播放器。它已经沉淀了清晰克制的浅色卡片视觉风格，以及非常打磨到位的**稳定随机队列、播放历史前进/后退、下一首待播队列、LRC 歌词动态高亮缓动**等核心体验。

本次改造的目标是将它全面升级为**全栈 Rust、严格解耦、适配三端（iOS 添加到桌面 PWA、桌面网页、Windows 桌面端）**的现代个人自托管音乐系统，并在不丢失任何原有体验的前提下，补齐**专辑封面提取与展示、iOS 耳机操控、iOS 锁屏/控制中心通知卡片显示歌词与专辑图片、Windows 原生桌面播放与系统媒体键**等关键能力。

## 2. 原始需求拆解

| 编号 | 原始需求 | 设计落点 |
| --- | --- | --- |
| R1 | 适配 **iOS 添加到桌面**（主屏幕独立应用） | `music-player-web` 提供完整 Web App Manifest、180×180 `apple-touch-icon`、双 `theme-color`、安全区避让、`standalone` 独立窗口与安装引导，见 [05-web](05-web.md) |
| R2 | 适配**网页端**（桌面与移动浏览器） | 独立 SPA（Leptos WASM）+ 静态托管进程 `music-player-web-host`，响应式布局 + 快捷键，见 [05-web](05-web.md)、[08-ui-design](08-ui-design.md) |
| R3 | 适配 **Windows 桌面端** | `music-player-win`（Tauri 2 + Rust 原生音频引擎 + Leptos UI），支持主界面、迷你浮窗、桌面悬浮歌词、托盘与全局快捷键，见 [06-win](06-win.md) |
| R4 | 全栈 **Rust** 编写 | 服务端、共享库、网页 WASM、静态托管、Windows 核心与前端均使用 Rust（Edition 2024），零 Node.js 运行时依赖 |
| R5 | 参照 DoToDo 拆分各端，**严格解耦、功能明确** | `music-player-shared` / `music-player-server` / `music-player-web` / `music-player-win` 各自独立 Cargo 工作区与锁文件，应用间零代码依赖，所有模块通过 Trait 与分层边界隔离，见 [01-architecture](01-architecture.md) 与 [AGENTS.md](../AGENTS.md) |
| R6 | iOS 支持接入**耳机操控**（播放/暂停、下一首、上一首、进度跳转） | Web/iOS PWA 接入 W3C Media Session API，强制直连原生 `<audio>` 避开 `AudioContext` 后台挂起陷阱，精确维护 `playbackState` 与 `setPositionState`，见 [07-media-ios-system](07-media-ios-system.md) |
| R7 | iOS 通知卡片（锁屏/控制中心/灵动岛）播放器显示**专辑图片** | 服务端解析音频内嵌封面（ID3v2 APIC/FLAC/MP4）及目录同名封面图并输出多尺寸 JPEG/PNG 缩略图；通过只读媒体短票 URL 供 iOS 系统媒体进程无障碍拉取，见 [04-server](04-server.md)、[07-media-ios-system](07-media-ios-system.md) |
| R8 | iOS 通知卡片播放器显示**歌词** | 基于 Media Session API `MediaMetadata` 动态注入策略（支持在副标题/标题位显示当前同步歌词，可配置开关与显示位），并诚实界定 iOS WebKit 后台节流边界与可选 Canvas 封面叠加模式，见 [07-media-ios-system](07-media-ios-system.md) |
| R9 | 完整保留既有 `music-player` 播放与歌词能力 | 稳定随机队列、历史回退/前进、`upNext` 下一首待播、LRC 多时间标签与同时间翻译、UTF-8/GB18030 解码、420ms 三次缓入缓出与 3s 手动滚动让权、刷新状态恢复全部下沉到 `music-core` 与 `music-ui` |
| R10 | 独立端口、远程安全部署 | 网页 `8080`、API `8081`，对外经 Caddy 自动 HTTPS；Argon2id 单密码鉴权 + Bearer 会话 + 媒体只读短票 `mp_m_`，见 [09-security](09-security.md)、[11-deployment](11-deployment.md) |
| R11 | 严禁“两张皮”与抽象穿透 | `AGENTS.md` 硬性约束契约优先、分层红线、禁止暴露底层 Client、禁止页面写业务/DOM 胶水，并配套自动化静态检查脚本 `scripts/check-decoupling.sh` |

## 3. 继承现行 Python 版能力对照

重构不得回退现有任何用户可见体验：

| 现行功能（`server.py` + `index.html`） | 改造后落点 | 升级点 |
| --- | --- | --- |
| 音乐目录扫描（`.mp3`，防符号链接逃逸） | `music-player-server` 扫描器 + SQLite 索引缓存 | 增量扫描（mtime/size），扩展支持 MP3/FLAC/M4A/OGG/OPUS/WAV，可选目录变更自动监听 |
| 歌词目录匹配（精确同名 → 忽略大小写 → 唯一前缀，UTF-8/BOM/GB18030） | `music-player-server::media::lyrics` | 100% 保留匹配优先级与编码回退；补充内嵌歌词标签回退（USLT/SYLT） |
| HTTP Range 流式播放（200/206/416/HEAD） | `music-player-server::api::media` + `media::stream` | 异步零拷贝分块流，正确处理 `If-Range` / `ETag` 与多格式 MIME |
| 无专辑封面（仅旋转 SVG 唱片） | `music-player-server::media::cover` + `music-ui` | 自动提取内嵌封面与同名外部封面，生成 96/256/512 缓存缩略图，缺省兜底精致黑胶封面 PNG |
| 单密码验证（PBKDF2 挑战 + Cookie/localStorage） | `music-player-server::service::auth` + `security` | 升级为 HTTPS + Argon2id + 可吊销多设备会话（`mp_s_`）+ 媒体只读短票（`mp_m_`），彻底消除 iOS 跨站 Cookie 问题 |
| 稳定随机队列 + 历史/前进栈 + 下一首待播（`upNext`） | `music-player-shared/crates/music-core` | 纯 Rust 状态机，100% 单元测试覆盖，Web 与 Windows 行为完全一致 |
| LRC 解析、二分查找、当前行 +4px / 邻行 +1px、420ms 缓动 + 3s 手动让权 | `music-core::lyrics` + `music-ui::components::lyric_view` | 逻辑与 UI 彻底解耦，并增加 `NowPlayingProjector` 向锁屏/SMTC/桌面歌词输出实时歌词行 |
| 状态记忆（刷新恢复歌曲、进度、队列、音量、搜索、展开态） | Web `storage.rs` / Win `cache.db` + 可选服务端 `/state` | 支持本机恢复（默认暂停）与跨设备“接着听”进度同步 |
| 浅色卡片 + `#1875ea` 蓝控 + Lucide 线框图标 | `music-player-shared/assets/styles/tokens.css` + `music-ui` | 原汁原味继承视觉基因，同时完整落地浅色/深色/跟随系统三档主题 |

## 4. 典型用户场景

1. **通勤用 iPhone 听歌（主屏幕 PWA + AirPods）**：从 iPhone 主屏幕点开 MusicPlayer 图标，恢复上次听到的歌；息屏放入口袋，用 AirPods 单击暂停/继续、双击切下一首、三击回上一首；点亮锁屏即可在系统播放器卡片上看到专辑封面、歌名以及当前播放到的歌词句。
2. **电脑前沉浸听歌（Windows 桌面端）**：打开 `MusicPlayer-win`，音频由原生 Rust 引擎解码播放；关闭主窗口最小化到托盘继续播放；开启桌面透明穿透悬浮歌词条，按全局快捷键或键盘多媒体键随时切歌/暂停，Windows 任务栏媒体卡片同步展示封面与进度。
3. **临时在其他设备浏览器听歌（Web 端）**：在公司电脑浏览器打开网址，勾选“公共设备”输入共享密码登录，浏览曲库、搜索歌名/歌手/专辑、把几首歌加入“下一首播放”，关闭标签页后自动清除登录凭据。
4. **往服务器曲库添加新歌**：向 Linux 服务器的音乐目录复制新 MP3/FLAC 及 `.lrc` 文件，服务端自动或手动触发增量扫描并通过 SSE 通知所有在线终端，列表自动追加新曲且不打乱当前正在进行的随机队列。

## 5. 功能清单（MoSCoW）

### Must（v1.0 必须）

- **认证与会话**：单密码 Argon2id 登录、Web 凭据缓存（含公共设备模式）、Windows 凭据管理器存储、退出登录、已登录设备管理与吊销、媒体短票 `mp_m_` 自动续期。
- **曲库与元数据**：递归配置可选（默认单层与旧版一致，可开关递归子目录）、解析音频元数据（歌名/歌手/专辑/时长/码率）、增量扫描、手动刷新与目录指纹变更检测。
- **封面与歌词**：音频内嵌封面与外部封面提取、多尺寸缩略图缓存、缺省 PNG 封面；完整兼容旧版 LRC 匹配与 UTF-8/GB18030 解码、多时间标签与同时间翻译。
- **核心播放体验**：HTTP Range 拖动、播放/暂停、上一首/下一首、顺序循环/稳定随机/单曲循环、历史回退与前进、`upNext` 下一首待播队列与取消、音量调节与静音记忆、文件名/歌名/歌手/专辑即时搜索。
- **iOS PWA 与耳机/锁屏集成**：添加到主屏幕、独立全屏窗口与安全区适配、耳机线控全动作（播放/暂停/上/下/拖动）、锁屏通知卡片显示专辑封面与动态歌词（可配置显示位置/开关）。
- **Windows 桌面端**：Tauri 2 主窗口 + 原生 Rust 音频引擎 + 本地音频缓存 + Windows SMTC（封面/进度/媒体键与蓝牙耳机）+ 全局快捷键 + 托盘控制 + 透明穿透桌面悬浮歌词窗。
- **视觉与主题**：完整继承现行浅色卡片+蓝控风格，支持浅色 / 深色 / 跟随系统三档主题（首屏零闪白）。

### Should（v1.x）

- 跨设备播放进度与最近播放同步（`GET/PUT /api/v1/state`）。
- 个人收藏（星标歌曲）与轻量自建歌单（SQLite 存储，不修改音乐目录文件）。
- 音乐目录文件变更自动监听（`notify` crate）并通过 SSE 推送 `library_changed`。
- Windows 迷你透明悬浮控制条（边缘吸附/置顶）。
- 长期只读 API 令牌（供脚本/iOS 快捷指令调用）。

### Could（v2）

- 专辑/歌手聚合浏览视图。
- 歌词点击跳转对应播放时刻（Seek-by-Lyric）。
- 睡眠定时停止播放。
- Web 端可选有限曲目离线缓存（Cache API / IndexedDB，用户主动点选缓存单曲）。
- 音频响度均衡（ReplayGain 标签读取）与均衡器（仅 Windows 原生引擎，iOS Web 端严禁接管 `AudioContext` 破坏后台播）。

### Won't（明确不做）

- 多用户账号体系、权限分级或社交评论功能。
- 网页端上传、删除、重命名或修改服务器磁盘上的音频与歌词文件（曲库目录对服务保持**严格只读**）。
- 服务端实时音频转码（直接流式传输原文件，保持低 CPU/低内存）。
- 在线抓取第三方版权曲库或未授权歌词接口（仅读取用户自托管目录内容）。

## 6. 非功能需求

| 维度 | 指标 |
| --- | --- |
| 曲库性能 | 10,000 首曲目以内，增量扫描 < 2s，`GET /api/v1/tracks` P95 < 50ms，前端搜索过滤 < 16ms |
| 首播延迟 | 局域网/公网 4G 下点击播放首包响应 < 300ms；拖动进度（Range 206）响应 < 150ms |
| 资源占用 | `music-player-server` 常驻内存 < 40MB；`music-player-web-host` < 10MB；`music-player-win` 播放中 CPU < 3%、内存 < 130MB |
| 前端体积 | Web WASM（gzip/br 后）≤ 350KB，JS 胶水 + CSS ≤ 30KB，4G 下首屏 < 2s 可交互 |
| 安全 | 音乐目录强制只读与防符号链接逃逸；对外强制 HTTPS；Argon2id 密码；令牌仅存 SHA-256；流/封面使用只读短票且可随会话吊销 |
| 兼容 | 服务端 Linux x86_64/aarch64 单二进制；Web 兼容 iOS Safari 16+（含主屏幕 PWA）、桌面 Chrome/Edge/Safari/Firefox；Windows 10 1809+ / 11 |
| 可维护 | 四个独立区域（shared + 3 应用）解耦清晰，独立构建与发版，协议有 OpenAPI 契约测试与自动化解耦门禁 |
| 无障碍 | 键盘全可达、可见焦点环、`prefers-reduced-motion`、语义化 ARIA |
