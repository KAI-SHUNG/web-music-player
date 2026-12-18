# 10 · 公共组件 `music-player-shared`

`music-player-shared` 是唯一允许被三个应用共同引用的目录。它存在的意义是**“将真正跨端一致的协议、纯算法与原子/共享 UI 沉淀为单一事实来源，同时死守解耦边界”**——既避免多端重复实现导致行为漂移，也绝不允许引入任何具体数据库、浏览器 Storage 或 Windows 系统调用。

## 1. 硬性依赖规则与防“两张皮”红线

| 规则 | 约束 |
| --- | --- |
| **单向向下依赖** | 应用 → `music-player-shared`；`music-player-shared` **严禁**反向引用 `music-player-server` / `music-player-web` / `music-player-win` |
| **服务端最小暴露** | `music-player-server` 仅允许依赖 `music-protocol` 与 `music-core`，**严禁**依赖 `music-client` 与 `music-ui` |
| **Win 前端零网络隔离** | `music-player-win/ui` 仅允许依赖 `music-protocol`、`music-core`、`music-ui`，**严禁**依赖 `music-client`（网络请求由 `src-tauri` 代理） |
| **轻依赖红线** | `music-protocol` 与 `music-core` 保持零 IO、跨 native 与 `wasm32-unknown-unknown` 无缝编译，**严禁**引入 `regex`、`tokio`、`sqlx`、`web_sys`、`tauri` |
| **零死组件（防“两张皮”）** | 吸取 DoToDo 架构审查教训：`music-ui` 导出的**每一个公开组件**必须被至少一个客户端真实消费；禁止客户端另写平行控件架空 `music-ui`；也禁止把平台专属 DOM 胶水（如特定触摸手势或 Win32 逻辑）塞进 `music-ui` |
| **URL 拼接唯一出口** | 所有 `/api/v1` 路径、音频流 URL（带 `mt`）、封面 URL（带 `size`/`v`/`mt`）、SSE URL（带 `ticket`）全部由 `music-client` 统一构造，客户端严禁在其他模块手动 `strip_suffix("/api/v1")` 或手工拼路径 |

## 2. 完整文件树

```text
music-player-shared/
├── Cargo.toml                         # 独立测试工作区（CI 跑 fmt / clippy / test / wasm32 check）
├── README.md                          # 公共组件开发与变更流程
├── THIRD_PARTY_NOTICES.md             # Lucide 图标（ISC 许可）声明
├── api/
│   ├── openapi.json                   # 由 music-player-server openapi 导出，契约门禁基准
│   └── CHANGELOG.md                   # 协议变更记录
├── assets/
│   ├── icons/                         # Lucide 线框 SVG 源 + 应用图标源文件
│   │   ├── app-icon.svg
│   │   ├── lock.svg
│   │   ├── disc.svg
│   │   ├── play.svg
│   │   ├── pause.svg
│   │   ├── skip-back.svg
│   │   ├── skip-forward.svg
│   │   ├── list-music.svg
│   │   ├── shuffle.svg
│   │   ├── repeat-1.svg
│   │   ├── volume-2.svg
│   │   ├── volume-1.svg
│   │   ├── volume-x.svg
│   │   ├── search.svg
│   │   ├── settings.svg
│   │   ├── refresh.svg
│   │   └── logout.svg
│   └── styles/
│       ├── tokens.css                 # 浅色/深色/紧凑设计令牌（见 08-ui-design §2）
│       └── components.css             # 仅包含 music-ui 实际导出组件的样式（零死选择器）
│
└── crates/
    ├── music-protocol/                # —— Crate 1：跨端契约 DTO 与错误码 ——
    │   ├── Cargo.toml                 # optional feature: "openapi"（仅服务端开启 utoipa::ToSchema）
    │   └── src/
    │       ├── lib.rs
    │       ├── ids.rs                 # TrackId / SessionId newtype 与格式校验
    │       ├── time.rs                # Timestamp 序列化封装（jiff）
    │       ├── track.rs               # Track / AudioFormat / TrackListResponse / RefreshSummary
    │       ├── lyrics.rs              # LyricResponse / LyricSource
    │       ├── auth.rs                # LoginRequest / LoginResponse / SessionInfo / TokenInfo / MediaTokenResponse / DeviceInfo
    │       ├── state.rs               # PlaybackMode / LockScreenLyricsMode / PlaybackStateDto
    │       ├── events.rs              # SseEvent（带 event_name() 方法，杜绝手拼 JSON）
    │       ├── settings.rs            # ServerSettings / PatchServerSettings
    │       ├── meta.rs                # MetaResponse
    │       ├── error.rs               # ErrorCode / ErrorEnvelope / ValidationError
    │       └── validate.rs            # 纯校验函数（设备名、快照长度、CoverSize 枚举）
    │
    ├── music-core/                    # —— Crate 2：三端共享纯逻辑核心（零 IO、零正则）——
    │   ├── Cargo.toml                 # 仅依赖 music-protocol + rand_core（可注入确定性 RNG）
    │   └── src/
    │       ├── lib.rs
    │       ├── queue.rs               # ★ PlaybackQueue：稳定随机、history(200)、forward(200)、up_next、repeat_one、曲库增量合并
    │       ├── lyrics.rs              # ★ parse_lrc（零正则手写扫描）+ LyricDocument + active_index 二分查找 + emphasis_px(+4/+1/0)
    │       ├── now_playing.rs         # ★ NowPlayingProjector：按 LockScreenLyricsMode 投影 title/artist/album（前奏/间奏/双语回退）
    │       ├── search.rs              # 忽略大小写匹配 file_name / title / artist / album
    │       └── format.rs              # 时长格式化（m:ss / h:mm:ss）、曲目展示副标题、待播状态文案
    │
    ├── music-client/                  # —— Crate 3：类型化 API 客户端 + 统一 URL 构造 ——
    │   ├── Cargo.toml                 # features: ["native"(reqwest), "wasm"(gloo-net)]
    │   └── src/
    │       ├── lib.rs                 # MusicClient<T: Transport> + normalize_api_base
    │       ├── urls.rs                # ★ stream_url(id, mt) / cover_url(id, size, hash, mt) / events_url(ticket)
    │       ├── transport.rs           # trait Transport（支持单元测试 MockTransport）
    │       ├── transport_native.rs
    │       ├── transport_wasm.rs
    │       ├── error.rs               # ClientError（Network / Unauthorized / Forbidden / RateLimited(u64) / NotFound / Api）
    │       ├── auth.rs                # login / session / logout / list_sessions / rename / revoke / create_token / media_token
    │       ├── library.rs             # list_tracks / get_track / refresh_library / get_lyrics
    │       ├── state.rs               # get_state / put_state
    │       └── system.rs              # meta / settings / events_ticket
    │
    └── music-ui/                      # —— Crate 4：Leptos 共享 UI 组件与窄抽象 ——
        ├── Cargo.toml                 # leptos 0.7 + music-protocol + music-core（严禁引入 music-client/web_sys 音频）
        └── src/
            ├── lib.rs
            ├── gateway.rs             # ★ trait PlayerGateway & UiError（隔离传输与平台细节）
            ├── icons.rs               # 全部内联 Lucide SVG 组件（唯一图标出口）
            └── components/
                ├── mod.rs
                ├── card.rs            # <Card/>
                ├── button.rs          # <Button/> / <IconButton/>
                ├── login_card.rs      # <LoginCard/>（Web 公共设备勾选槽位 + Win 服务器地址槽位）
                ├── cover_art.rs       # <CoverArt/>（有封面显图 + 加载失败优雅回退旋转黑胶 SVG）
                ├── progress_bar.rs    # <ProgressBar/>（自绘进度滑条 + 拖动预览 + tabular-nums 时间）
                ├── transport_bar.rs   # <TransportBar/>（上/播/下 + 模式切换 + 音量槽位）
                ├── lyric_lines.rs     # <LyricLines/>（纯展示：按 active_index 应用 +4/+1/0px 强调，滚动壳由各端包裹）
                ├── search_box.rs      # <SearchBox/>
                ├── track_row.rs       # <TrackRow/>（曲目缩略图、标题/歌手、当前选中态、“下一首播放/取消待播”按钮）
                └── status_banner.rs   # <NoticeBar/> / <QueueStatusBar/> / <ConnDot/>
```

## 3. 核心抽象边界：`music_ui::PlayerGateway`

与 DoToDo 的 `Backend` trait 对称，且提前将接口收窄并按职责清晰定义，彻底杜绝 `.client()` 穿透：

```rust
// music-player-shared/crates/music-ui/src/gateway.rs
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiError {
    pub code: Option<music_protocol::ErrorCode>,
    pub message: String,
    pub retry_after_secs: Option<u64>,
}

/// UI 层用于触发播放与曲库意图的窄接口：
/// - music-player-web/app 经 WebServices 实现
/// - music-player-win/ui 经 TauriGateway（invoke）实现
/// - 单测经 MockGateway 实现
pub trait PlayerActions: Clone + 'static {
    fn play_track(&self, id: TrackId);
    fn toggle_play(&self);
    fn play_next(&self);
    fn play_previous(&self);
    fn seek_to(&self, position_secs: f64);
    fn cycle_mode(&self);
    fn toggle_up_next(&self, id: TrackId);
    fn set_volume(&self, volume: f32);
    fn refresh_library(&self);
}
```

> [!NOTE]
> `music-ui` 组件只接收只读信号/props 和回调（或 `PlayerActions`），**绝不直接调用 HTTP 客户端、绝不直接读写 `localStorage`、绝不直接操作 `<audio>` 或 `navigator.mediaSession`**。

## 4. `music-core` 纯逻辑单一事实清单

所有容易在 Web 与 Windows 两端产生细微差异的核心算法全部固化在 `music-core`：

| 模块 | 职责 | 测试要求 |
| --- | --- | --- |
| `queue.rs` | 稳定随机队列、历史栈、前进栈、`up_next` 去重/优先、单曲循环、曲库增量合并与目录更换重置 | 完整移植现行 `test_ui.cjs` 全部队列用例 + 新增 `RepeatOne` 边界用例 |
| `lyrics.rs` | 零正则 LRC 解析（`[offset:]`、多标签、同时间翻译、卡拉 OK 清洗、纯文本回退）、二分查找、强调字号梯度 | 覆盖中英双语、负数偏移、乱序时间戳、空歌词、临界时间点 |
| `now_playing.rs` | `LockScreenLyricsMode`（`ArtistLine` / `TitleLine` / `Off`）投影、双语截取、前奏/间奏/无歌词回退 | 覆盖全部 3 模式 × 4 状态（有词/前奏/间奏/无词）组合 |
| `search.rs` | Unicode 大小写折叠搜索（匹配 `title`、`artist`、`album`、`file_name`） | 覆盖中文、英文混合、空白查询、特殊字符 |

## 5. 防腐蚀检查脚本（`scripts/check-decoupling.sh` / `.ps1`）

实施阶段在仓库 `scripts/` 中落地自动化静态门禁，并在每次提交与 CI 中强制执行：

1. **Cargo 依赖方向校验**：
   - `music-player-server/**/Cargo.toml` 禁含：`music-player-web`、`music-player-win`、`music-client`、`music-ui`；
   - `music-player-web/**/Cargo.toml` 禁含：`music-player-server`、`music-player-win`；
   - `music-player-win/**/Cargo.toml` 禁含：`music-player-server`、`music-player-web`；
   - `music-player-win/ui/Cargo.toml` 禁含：`music-client`、`reqwest`；
   - `music-player-shared/**/Cargo.toml` 禁含任何应用目录；
   - `music-protocol/Cargo.toml` 与 `music-core/Cargo.toml` 禁含：`regex`、`tokio`、`sqlx`、`web-sys`、`tauri`。
2. **源码分层边界正则扫描**：
   - `music-player-web/app/src/pages/**` 禁含：`music_client`、`.client(`、`HtmlAudioElement`、`AudioContext`、`MediaSession`、`local_storage`、`session_storage`、`parse_lrc`、`request_animation_frame`；
   - `music-player-web/app/src/**` 全局禁含：`AudioContext`、`create_media_element_source`（守护 iOS 后台播红线）；
   - `music-player-server/src/store/**` 禁含：`Argon2`、`Hmac`、`lofty`、`EventHub`、`validate_`；
   - `music-player-server/src/{api,service}/**` 禁含：`SqliteStore`、`std::fs`、`tokio::fs`、`lofty`；
   - `music-player-win/ui/src/**` 禁含：`music_client`、`reqwest`、`local_storage` 存令牌。
3. **契约与体量门禁**：
   - `music-player-server openapi` 输出与 `music-player-shared/api/openapi.json` diff 必须为空；
   - `music-player-web/app/src/pages/*.rs` 与 `music-player-win/ui/src/views/*.rs` 单文件不得超过 250 行。
