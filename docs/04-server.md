# 04 · `music-player-server` 设计

`music-player-server` 是一个单二进制 Rust 程序：只读挂载本地音乐与歌词目录，维护 SQLite 元数据索引与封面缩略图缓存，监听 API 端口（默认 `8081`）提供 REST 接口、HTTP Range 音频流、多尺寸专辑封面、UTF-8 歌词与 SSE 实时事件。它**不托管网页**，也不依赖网页端或 Windows 端的任何代码。

## 1. 严格分层架构

吸取 DoToDo 架构审查经验，服务端从第一行代码起即建立严格的五层单向调用边界，彻底杜绝“上帝 Store”与“Handler 写业务”：

```mermaid
flowchart TB
  subgraph HTTP["api/ 接口层（axum 薄适配器）"]
    R["路由 + 提取器<br/>AuthSession / MediaAuth / RangeHeader / 错误映射"]
  end
  subgraph APP["service/ 应用用例层"]
    LS["LibraryService（扫描/查询/刷新/广播）"]
    MS["MediaService（流/封面/歌词访问编排）"]
    AS["AuthService（登录/会话/短票/吊销）"]
    SS["StateService（播放快照读写）"]
    STS["SettingsService（全局设置）"]
  end
  subgraph DOMAIN["domain/ 领域层（纯函数，无 IO）"]
    LM["lyric_match：歌词匹配优先级"]
    CM["cover_match：外部封面匹配规则"]
    RG["range：HTTP Range 边界解析"]
    TF["track_fallback：文件名回退标题规则"]
  end
  subgraph PORTS["基础设施抽象 Traits"]
    ST["store::traits<br/>TrackRepo / SessionRepo / StateRepo / SettingsRepo"]
    MD["media::traits<br/>MediaScanner / AudioReader / CoverProcessor / LyricReader"]
    CLK["clock::Clock"]
  end
  subgraph INFRA["具体实现"]
    SQ["store/sqlite（纯 SQL + mapping.rs）"]
    FS["media/fs（只读沙箱、lofty、image、encoding_rs）"]
    EV["events/（EventHub + 一次性票据）"]
    SEC["security/（Argon2id / Token / MediaTicket / RateLimit）"]
    WT["watcher/（可选 notify 目录监听）"]
  end

  R --> APP
  APP --> DOMAIN
  APP --> ST
  APP --> MD
  APP --> EV
  APP --> SEC
  APP --> CLK
  WT --> LS
  SQ -.实现.-> ST
  FS -.实现.-> MD
```

**强制调用方向**：`api` → `service` → `domain` / `store::traits` / `media::traits` / `events` / `security` / `clock`。
- `api` 与 `service` **严禁**引用具体 `SqliteStore` 或直接调用 `std::fs` / `tokio::fs` / `lofty`。
- `store` **严禁**混入输入校验、密码哈希、短票签发、文件扫描、事件广播或 HTTP 概念。
- `domain` 保持 100% 零 IO 纯函数，可直接覆盖边界单元测试。

## 2. 完整文件树

```text
music-player-server/
├── Cargo.toml                         # 独立工作区（[workspace] 仅含本 crate）
├── Cargo.lock
├── README.md                          # 构建、运行、配置速查
├── build.rs                           # 注入 git commit / 构建时间
├── config/
│   └── music-player-server.example.toml
├── migrations/
│   ├── 0001_init.sql                  # 见 03-data-model §6
│   └── 0002_fts.sql                   # tracks_fts 虚表与同步触发器
├── src/
│   ├── main.rs                        # 入口：解析 CLI → 分发子命令
│   ├── cli.rs                         # clap：serve / hash-password / scan / migrate / backup / openapi / check-config / rotate-password
│   ├── lib.rs                         # 对外暴露 build_app() 供集成测试
│   ├── config.rs                      # Config 结构、figment 分层加载（默认 < TOML < MUSIC_SERVER_* < CLI）
│   ├── state.rs                       # AppState：仅持有各 Service 的 Arc + EventHub + 限流器
│   ├── app.rs                         # 组装 axum Router 与中间件栈
│   ├── error.rs                       # AppError ↔ music_protocol::ErrorCode ↔ HTTP 状态码
│   ├── clock.rs                       # trait Clock { now() }；SystemClock / MockClock
│   ├── shutdown.rs                    # 优雅停机（SIGTERM / Ctrl-C）
│   ├── telemetry.rs                   # tracing 初始化与请求 ID
│   │
│   ├── api/                           # —— 接口层：纯 HTTP 协议适配 ——
│   │   ├── mod.rs                     # /api/v1/* 路由表（区分 JSON 路由与流媒体/SSE 路由）
│   │   ├── extract.rs                 # AuthSession / MediaAuth（Bearer 或 ?mt=）/ RangeHeader / ValidatedJson
│   │   ├── system.rs                  # /healthz /readyz /meta /openapi.json
│   │   ├── auth.rs                    # /auth/login /auth/session /auth/logout /media/token
│   │   ├── sessions.rs                # /sessions /tokens
│   │   ├── tracks.rs                  # /tracks /tracks/{id} /library/refresh
│   │   ├── media.rs                   # /tracks/{id}/stream（200/206/416） /tracks/{id}/cover /tracks/{id}/lyrics
│   │   ├── state.rs                   # /state
│   │   ├── events.rs                  # /events/ticket /events（SSE）
│   │   ├── settings.rs                # /settings
│   │   └── openapi.rs                 # utoipa 聚合导出
│   │
│   ├── service/                       # —— 应用层：用例编排、权限判定与副作用触发 ——
│   │   ├── mod.rs
│   │   ├── auth_service.rs            # 登录限流、密码校验、令牌签发/续期、媒体短票签发与校验、吊销广播
│   │   ├── library_service.rs         # 扫描防重入锁、增量比对入库、曲库查询、广播 library_changed
│   │   ├── media_service.rs           # 音频打开与 Range 计算、封面按需缓存与默认封面回退、歌词解析返回
│   │   ├── state_service.rs           # 跨设备播放快照校验与广播 state_changed
│   │   └── settings_service.rs        # 全局设置读写
│   │
│   ├── domain/                        # —— 领域层：100% 纯函数，无 IO ——
│   │   ├── mod.rs
│   │   ├── range.rs                   # RFC 9110 单段 Range 解析与边界计算
│   │   ├── lyric_match.rs             # 精确同名 → 忽略大小写 → 唯一前缀（含去除重复 .mp3 后缀）
│   │   ├── cover_match.rs             # 同名图 → 专辑目录 cover/folder 图匹配规则
│   │   ├── track_id.rs                # 相对路径规范化、防穿越检查、确定性 TrackId 与 library_id
│   │   └── fallback_meta.rs           # 无标签时从文件名提取标题（不臆造歌手）
│   │
│   ├── store/                         # —— 持久层 ——
│   │   ├── mod.rs
│   │   ├── traits.rs                  # 窄 Repository trait：TrackRepo / SessionRepo / StateRepo / SettingsRepo
│   │   ├── mapping.rs                 # SQLite 行 ↔ 领域/协议模型映射
│   │   └── sqlite/
│   │       ├── mod.rs                 # 连接池、PRAGMA、迁移、热备、事务封装
│   │       ├── tracks.rs
│   │       ├── sessions.rs
│   │       ├── state.rs
│   │       ├── settings.rs
│   │       └── maintenance.rs         # 过期会话清理、PRAGMA optimize
│   │
│   ├── media/                         # —— 媒体文件与编解码适配层（严格只读访问曲库）——
│   │   ├── mod.rs
│   │   ├── traits.rs                  # MediaScanner / AudioReader / CoverStore / LyricReader
│   │   ├── sandbox.rs                 # 路径规范化 + canonicalize 父目录边界校验（杜绝符号链接逃逸）
│   │   ├── scanner.rs                 # 目录遍历 + lofty 提取元数据/内嵌封面/内嵌歌词
│   │   ├── stream.rs                  # tokio::fs::File 分块流（64KB chunk）
│   │   ├── cover.rs                   # image 缩放 96/256/512、JPEG/PNG 编码缓存、默认黑胶封面生成
│   │   └── lyrics.rs                  # encoding_rs（UTF-8 / BOM / GB18030）读取外部/内嵌歌词
│   │
│   ├── events/
│   │   ├── mod.rs
│   │   ├── hub.rs                     # EventHub（tokio::sync::broadcast）
│   │   └── tickets.rs                 # 60s 一次性 SSE 票据表
│   │
│   ├── security/
│   │   ├── mod.rs
│   │   ├── password.rs                # Argon2id 校验与生成
│   │   ├── token.rs                   # mp_s_ / mp_a_ 生成与 SHA-256 哈希
│   │   ├── media_ticket.rs            # mp_m_ HMAC-SHA256 签发与验签
│   │   ├── rate_limit.rs              # 登录 IP 递增锁定、会话令牌桶
│   │   └── client_ip.rs               # 受信任反代下解析真实 IP
│   │
│   └── watcher/
│       └── mod.rs                     # 可选 notify 文件监听（防抖 2s → 调用 LibraryService::refresh）
│
├── tests/                             # 集成测试（临时目录 + 真实音频夹具 + 真实 axum Router）
│   ├── common/mod.rs
│   ├── auth_and_media_ticket.rs       # 登录、吊销、短票越权 403、改密码失效
│   ├── library_scan.rs                # 增量扫描、排序稳定性、防符号链接逃逸
│   ├── stream_range.rs                # 200 / 206（含 0-1 iOS 探测）/ 416 / HEAD / If-Range
│   ├── cover_and_lyrics.rs            # ID3 封面、外部封面、默认 PNG、GB18030 LRC、前缀匹配
│   ├── sse_events.rs                  # hello / library_changed / session_revoked
│   └── contract_openapi.rs            # 导出 OpenAPI 与 shared/api/openapi.json 一致性门禁
│
└── deploy/
    ├── music-player-server.service
    └── Dockerfile
```

## 3. 关键依赖（`Cargo.toml` 规划）

```toml
[package]
name = "music-player-server"
version = "1.0.0"
edition = "2024"
rust-version = "1.85"

[workspace]

[dependencies]
music-protocol = { path = "../music-player-shared/crates/music-protocol", features = ["openapi"] }
music-core     = { path = "../music-player-shared/crates/music-core" }
async-trait    = "0.1"
axum           = { version = "0.8", features = ["macros"] }
tokio          = { version = "1", features = ["full"] }
tokio-util     = { version = "0.7", features = ["io"] }
tokio-stream   = { version = "0.1", features = ["sync"] }
tower-http     = { version = "0.6", features = ["cors", "compression-gzip", "compression-br", "trace", "timeout", "limit", "request-id"] }
sqlx           = { version = "0.8", default-features = false, features = ["runtime-tokio", "sqlite", "migrate"] }
lofty          = "0.22"
image          = { version = "0.25", default-features = false, features = ["jpeg", "png", "webp"] }
encoding_rs    = "0.8"
notify         = { version = "8", optional = true }
serde          = { version = "1", features = ["derive"] }
serde_json     = "1"
jiff           = { version = "0.2", default-features = false, features = ["std", "alloc", "serde", "tz-system", "tzdb-bundle-always"] }
uuid           = { version = "1", features = ["v7", "serde"] }
argon2         = "0.5"
hmac           = "0.12"
sha2           = "0.10"
base64         = "0.22"
figment        = { version = "0.10", features = ["toml", "env"] }
clap           = { version = "4", features = ["derive", "env"] }
tracing        = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter", "json"] }
utoipa         = { version = "5", features = ["axum_extras", "uuid"] }
thiserror      = "2"
futures        = "0.3"
```

## 4. 配置与 CLI

### 4.1 配置示例（`music-player-server.example.toml`）

```toml
[server]
bind = "127.0.0.1"
port = 8081
trusted_proxies = ["127.0.0.1/32", "::1/128"]
request_timeout_secs = 30         # 仅作用于 JSON API，流媒体与 SSE 排除
max_body_bytes = 262144

[cors]
allowed_origins = ["https://music.example.com"]

[library]
music_dir = "/srv/music"          # 必填，音频目录（服务只读访问）
lyrics_dir = "/srv/music/Lyrics"  # 可选，默认 <music_dir>/Lyrics
covers_dir = ""                   # 可选，独立外部封面目录
recursive = false                 # 默认 false（保持与现行版单层扫描一致），按需开启子目录递归
extensions = ["mp3", "flac", "m4a", "ogg", "opus", "wav"]
watch = true                      # 目录变更自动增量扫描（debounce 2s）
scan_on_startup = true

[storage]
data_dir = "/var/lib/music-player"  # music.db、secret.key、covers/、backups/
cover_jpeg_quality = 85
backup_keep = 14

[auth]
# 使用 `music-player-server hash-password` 生成；未配置则拒绝启动
password_hash = "$argon2id$v=19$m=19456,t=2,p=1$..."
session_ttl_days = 90
media_token_ttl_secs = 14400      # 媒体短票 4 小时
login_max_failures = 10
login_window_secs = 300

[log]
level = "info"
format = "text"                   # text | json
```

### 4.2 CLI 子命令

```text
music-player-server serve           [--config PATH] [--music-dir DIR] [--lyrics-dir DIR] [--port N] [--bind ADDR] [--no-migrate]
music-player-server hash-password                  # 交互式输入两次密码，输出 Argon2id 哈希
music-player-server scan            [--config PATH] [--rebuild]  # 手动触发扫描或重建索引
music-player-server migrate         [--config PATH]
music-player-server backup          [--config PATH] [--out FILE]
music-player-server openapi         [--out FILE]   # 导出到 music-player-shared/api/openapi.json
music-player-server check-config    [--config PATH]
music-player-server rotate-password [--config PATH] # 递增 password_epoch 使旧会话与旧媒体短票全部失效
```

## 5. 核心子系统实现要点

### 5.1 文件系统只读沙箱与扫描器（`media/sandbox.rs` + `media/scanner.rs`）

- **防路径穿越与符号链接逃逸**：所有来自 URL 或数据库的路径进入 `sandbox::resolve_under(root, rel_path)`，强制检查不包含 `..`、绝对路径或反斜杠，且 `canonicalize()` 后的真实路径必须位于 `canonical_root` 之内（当 `recursive = false` 时严格要求 `resolved.parent() == Some(canonical_root)`，100% 继承现行版安全标准）。
- **增量扫描**：启动或刷新时，遍历目标文件收集 `(rel_path, file_size, mtime_ms)`，与 `tracks` 表对比：
  - `mtime_ms` 与 `file_size` 未变的曲目跳过昂贵的 `lofty` 磁盘读（仅快速检查外部 `.lrc`/封面文件 mtime）；
  - 变更或新增曲目在 `tokio::task::spawn_blocking` 有界并发池中解析标签、提取封面哈希、匹配歌词，再单事务批量写入 SQLite。
- **防并发踩踏**：`LibraryService::refresh()` 持有单飞锁（singleflight），并发请求合并等待同一轮扫描结果。

### 5.2 专辑封面提取、缩放与默认兜底（`media/cover.rs`）

提取优先级（`domain/cover_match.rs` 定义规则）：
1. **音频内嵌封面**：`lofty::TaggedFile::primary_tag()` 中 `PictureType::CoverFront`（若无则取第一张内嵌图片）。
2. **同名外部图片**：在曲目同目录或 `covers_dir` 下查找 `<stem>.(jpg|jpeg|png|webp)`（忽略大小写）。
3. **目录公共封面**（仅当 `recursive = true` 且曲目位于独立专辑子目录时）：查找同子目录下 `cover.(jpg|png|webp)` 或 `folder.(jpg|png|webp)`。
4. **默认兜底封面**：服务启动时按需生成并缓存 `default_96.png`、`default_256.png`、`default_512.png`（浅蓝底 `#edf4ff` + `#1875ea` 精致黑胶图形，纯 Rust 栅格化或内嵌预烘焙 PNG），确保 iOS 锁屏卡片与 Windows SMTC 永不缺图。

缩放与缓存策略：
- 对原图内容取 `SHA-256` 前 8 字节作为 `cover_hash`。
- 首次请求某 `(cover_hash, size)` 时居中裁剪为正方形并按 Lanczos3/Triangle 缩放至 `size × size`，输出至 `<data_dir>/covers/<hash>_<size>.jpg`（含透明通道则 `.png`），后续请求直接零 CPU 静态回传。

### 5.3 歌词匹配与编码兼容（`domain/lyric_match.rs` + `media/lyrics.rs`）

100% 继承现行 `server.py::find_lyrics` 优先级：
1. 候选 `stems` 列表：`[track.stem]`，若末尾重复 `.mp3`（忽略大小写）则逐层追加剥离后的 stem。
2. 在 `lyrics_dir` 中仅匹配位于其直接目录内、防符号链接逃逸的 `.lrc` 文件：
   - 优先字面完全同名 `stem + ".lrc"`；
   - 其次不区分大小写唯一匹配 `p.stem.casefold() == stem.casefold()`；
   - 再其次唯一前缀匹配 `p.stem.casefold().starts_with(stem.casefold())`（存在多个候选时不猜测）。
3. 外部 `.lrc` 未命中时，回退读取音频内嵌歌词标签（ID3v2 `SYLT` / `USLT` 或 Vorbis `LYRICS`）。
4. 字节解码：优先 UTF-8（自动剥离 UTF-8 BOM），失败回退 `encoding_rs::GB18030` 解码，统一输出 UTF-8。

### 5.4 中间件栈差异化配置

路由树拆分为两条分支，防止流媒体与 SSE 被错误拦截：

| 中间件 | JSON API 分支 | 音频流 `/stream` & 封面 `/cover` | SSE `/events` |
| --- | :---: | :---: | :---: |
| `SetRequestId` + `TraceLayer`（屏蔽 Authorization / `?mt=` / `?ticket=`） | ✔ | ✔ | ✔ |
| `CorsLayer`（白名单 + 暴露 Range/Library 头） | ✔ | ✔ | ✔ |
| `CompressionLayer`（gzip/br） | ✔ | ✗（音/图已压缩且破坏 Range 字节偏移） | ✗（防止流缓冲） |
| `TimeoutLayer`（30s） | ✔ | ✗（大文件播放可能持续数十分钟） | ✗（长连接） |
| `RequestBodyLimitLayer`（256KB） | ✔ | ✔ | ✔ |

## 6. 性能与资源预算

| 场景 | 目标 |
| --- | --- |
| 10,000 首曲目增量刷新（无变化） | < 300ms |
| 10,000 首曲目 `GET /api/v1/tracks` | < 40ms（gzip 后 ~350KB，命中 ETag 304 < 2ms） |
| 音频 Range 206 首包延迟 | < 5ms（服务端处理耗时） |
| 常驻内存（空闲 / 播放中） | ~18MB / < 40MB |
