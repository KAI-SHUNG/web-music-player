# MusicPlayer Rust 跨端改造设计与技术方案

> 一个自托管、全栈 Rust、三端解耦的个人音乐播放器：服务端统一管理本地曲库、流式音频、封面提取与歌词匹配；网页端（含 iOS Safari / 添加到主屏幕 PWA）与 Windows 桌面端通过**同一套 HTTP 协议**交互，完整支持耳机线控、iOS 锁屏通知卡片显示歌词与专辑图片、Windows SMTC 与桌面悬浮歌词。

文档版本：v1.0（2026-12） · 状态：设计定稿，待实施（基于现行 Python 单体原型全面重构）

## 一句话目标

**一个服务、三个独立应用、一套协议**：`music-player-server` 提供曲库索引、音频分段流、封面/歌词服务与事件推送；`music-player-web` 提供网页与 iOS 主屏幕 PWA；`music-player-win` 提供 Windows 原生音频桌面客户端与悬浮歌词；三者互不引用代码，只通过 `/api/v1` 协议通信，共享的仅是 `music-player-shared` 中的协议类型、纯逻辑核心、客户端 SDK 与 UI 组件。

## 文档目录

| # | 文档 | 内容 |
| --- | --- | --- |
| 00 | [需求与范围](00-requirements.md) | 改造目标、原始需求拆解、继承能力清单、用户场景、MoSCoW 范围、非功能指标 |
| 01 | [总体架构](01-architecture.md) | 系统拓扑、解耦原则（D1–D10）、依赖图、仓库文件树、技术栈选型、关键数据流 |
| 02 | [统一 API 规范](02-api.md) | REST 约定、鉴权与媒体短票、全部端点、HTTP Range 流、封面与歌词接口、SSE 事件 |
| 03 | [数据模型](03-data-model.md) | 领域模型、协议类型、稳定随机队列与历史状态机、LRC 歌词语义、SQLite 索引表结构 |
| 04 | [music-player-server](04-server.md) | 服务端分层、曲库扫描与安全沙箱、ID3/封面提取与缩略图缓存、音频流、配置与文件树 |
| 05 | [music-player-web](05-web.md) | 网页 SPA 与静态托管程序、音频播放边界、状态恢复、iOS PWA 添加到主屏幕、文件树 |
| 06 | [music-player-win](06-win.md) | Tauri 2 原生音频引擎、Windows SMTC、全局快捷键、迷你浮窗与桌面歌词、托盘、文件树 |
| 07 | [iOS 媒体控制、锁屏歌词与跨端系统集成](07-media-ios-system.md) | Media Session API、耳机线控、锁屏专辑封面鉴权与格式、锁屏通知卡片歌词方案与系统边界、Windows SMTC |
| 08 | [UI 设计规范](08-ui-design.md) | 继承现行浅色卡片+蓝色控件基因、暗色模式、设计令牌、三端线框图、动态歌词动效与无障碍 |
| 09 | [鉴权与安全](09-security.md) | Argon2id 纯密码鉴权、Bearer 会话令牌、媒体专用短票 `mp_m_`、路径逃逸防护、限流与 CSP |
| 10 | [公共组件 music-player-shared](10-shared.md) | `music-protocol` / `music-core` / `music-client` / `music-ui` 四个公共 crate 职责边界与防腐蚀检查 |
| 11 | [部署与运维](11-deployment.md) | 端口规划、systemd、Caddy/Nginx（HTTPS + Range + SSE）、Docker、从现行 Python 版平滑迁移 |
| 12 | [测试、里程碑与决策记录](12-testing-roadmap.md) | 分层测试策略、真机验收清单、M1–M4 实施路线、ADR 决策记录、风险与缓解 |

## 阅读路径

- **想快速了解全貌**：00 → 01 → 07 → 08
- **实现公共层**：01 → 02 → 03 → 10
- **实现服务端**：01 → 02 → 03 → 04 → 09 → 11
- **实现网页端与 iOS PWA**：01 → 02 → 05 → 07 → 08 → 10
- **实现 Windows 桌面端**：01 → 02 → 06 → 07 → 08 → 10
- **开发红线与提交前检查**：仓库根目录 [AGENTS.md](../AGENTS.md)

## 核心决策速览

| 主题 | 决策 |
| --- | --- |
| 语言 | 全栈 Rust（服务端、网页前端 WASM、Windows 客户端、公共逻辑核心） |
| 服务端 | `axum` + `tokio` + `sqlx`（SQLite 索引与会话）+ `lofty`（标签/封面）+ `image`（缩略图）+ `encoding_rs`（LRC 编码） |
| 网页端 / iOS PWA | `Leptos`（CSR，编译为 WASM）+ `Trunk`；附带极轻量的 `music-player-web-host` 静态托管进程；PWA 支持 iOS 添加到主屏幕独立运行 |
| Windows 端 | `Tauri 2`（WebView2）+ `Leptos` 前端（复用 `music-ui`）；Rust 核心负责**原生音频解码播放**（`symphonia` + `cpal`/`rodio`）、Windows SMTC、全局快捷键、托盘与悬浮歌词 |
| 公共核心 | `music-core` 承载稳定随机队列/历史/待播状态机、LRC 歌词解析与同步算法、NowPlaying 元数据/歌词投影器，网页与桌面行为 100% 一致 |
| iOS 耳机与锁屏 | 基于 W3C **Media Session API** 响应耳机播放/暂停/切歌/跳转；通过媒体短票 URL 提供高分辨率 JPEG/PNG 专辑封面；通过 `MediaMetadata` 动态注入在锁屏通知卡片展示实时歌词（附可选模式与系统边界说明） |
| 鉴权 | 单一访问密码（Argon2id）→ 不透明 Bearer 令牌（`mp_s_`）；`<audio>` 流与封面请求使用会话绑定的只读短票（`mp_m_`），避免长效令牌进入 URL 且绕开 iOS 跨站 Cookie 拦截 |
| 实时 | SSE（Server-Sent Events）推送曲库变更（`library_changed`）、会话吊销（`session_revoked`）与跨端播放快照同步 |
| 端口 | 网页 `8080`、API `8081`（对外由 Caddy 统一终止 TLS；iOS PWA 强依赖 HTTPS） |
| 解耦 | 三个应用各自独立 Cargo workspace 与 `Cargo.lock`，应用间零代码依赖；仅单向依赖 `music-player-shared` |
