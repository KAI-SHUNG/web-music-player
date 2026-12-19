# 07 · iOS 耳机操控、锁屏通知卡片歌词与跨端系统媒体集成

本文档专门针对本项目最核心、也最容易踩平台暗坑的需求做出完整工程设计：
1. **iOS 添加到桌面（PWA）接入耳机操控**（AirPods / 蓝牙耳机 / 线控的播放、暂停、下一首、上一首、进度拖动）；
2. **iOS 通知卡片（锁屏播放器 / 控制中心 / 灵动岛）显示音乐专辑图片**；
3. **iOS 通知卡片播放器显示歌词**（含可落地方案、用户配置档位与诚实的 iOS WebKit 后台能力边界说明）；
4. **Windows 桌面端 SMTC 与桌面悬浮歌词的对称集成**。

所有跨端差异统一封装在 **`SystemMediaBridge` Trait** 与 **`music-core::now_playing::NowPlayingProjector`** 之后，页面与播放业务编排层**严禁**直接调用 `navigator.mediaSession` 或 Windows SMTC API。

---

## 1. 统一跨端架构抽象

```mermaid
flowchart TB
  subgraph Shared["music-core（纯逻辑，零平台依赖）"]
    Q["PlaybackQueue<br/>队列/随机/历史状态机"]
    L["LyricEngine<br/>LRC 解析与活跃行二分查找"]
    NP["NowPlayingProjector<br/>计算卡片标题/副标题/专辑/歌词文本"]
  end

  subgraph Trait["客户端平台抽象边界"]
    B["trait SystemMediaBridge<br/>set_metadata / set_playback / set_position / on_command"]
  end

  subgraph WebIOS["music-player-web（iOS Safari / PWA / 桌面浏览器）"]
    W["WebMediaSessionBridge<br/>navigator.mediaSession + HTML5 audio"]
  end

  subgraph Win["music-player-win（Windows 桌面端）"]
    S["WindowsSmtcBridge<br/>SMTC（souvlaki / windows）"]
    O["DesktopLyricsOverlay<br/>透明穿透悬浮歌词窗"]
  end

  Q --> NP
  L --> NP
  NP --> B
  B -.Web/iOS 实现.-> W
  B -.Windows 实现.-> S
  L --> O
```

### 1.1 `NowPlayingProjector`（位于 `music-core/src/now_playing.rs`）

纯函数投影器，根据当前 `Track`、当前活跃 `Option<&LyricLine>` 以及用户偏好 `LockScreenLyricsMode`，生成系统媒体卡片要显示的 `(title, artist, album)`：

| `LockScreenLyricsMode` | 卡片主行 `title` | 卡片副行 `artist` | 卡片三行 `album` | 适用场景 |
| --- | --- | --- | --- | --- |
| `artist_line`（**默认推荐**） | `track.title` | 当前活跃歌词主句（无歌词或前奏时回退 `歌手` 或 `专辑`） | `歌手 · 专辑`（避免歌词覆盖后丢失歌手信息） | iOS 锁屏卡片既能看清歌名，又能直接在第二行看实时歌词 |
| `title_line` | 当前活跃歌词主句（无歌词/前奏回退 `track.title`） | `track.title` + ` · 歌手` | `track.album` | 锁屏大字号突出歌词，适合外语/重歌词聆听 |
| `off` | `track.title` | `track.artist`（缺失时为 `"未知歌手"`） | `track.album` | 仅展示纯净原始曲目信息 |

> [!TIP]
> **双语歌词紧凑处理**：LRC 同时间戳存在原词 + 翻译（以 `\n` 分隔）时，锁屏卡片单行空间有限，默认优先输出**第一行主歌词**（或可在设置中勾选“优先显示翻译行” / “合并以 ` / ` 连接”），避免在 iOS 锁屏卡片中被换行截断。

### 1.2 `SystemMediaBridge` Trait（客户端端口定义）

```rust
pub enum MediaRemoteCommand {
    Play,
    Pause,
    Stop,
    NextTrack,
    PreviousTrack,
    SeekTo(f64),
    SeekBy(f64),
}

pub struct MediaCardMetadata {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub artworks: Vec<MediaArtwork>, // 96 / 256 / 512 绝对 HTTPS URL（带只读 mp_m_）或 Win 本地文件路径
}

pub trait SystemMediaBridge {
    fn register_handlers(&self, on_command: Box<dyn Fn(MediaRemoteCommand) + 'static>);
    fn update_metadata(&self, meta: &MediaCardMetadata);
    fn update_playback_state(&self, state: MediaPlaybackState); // Playing / Paused / None
    fn update_position(&self, duration_secs: f64, position_secs: f64, rate: f64);
    fn clear(&self); // 退出登录或清空曲目时调用
}
```

---

## 2. iOS 耳机操控（AirPods / 蓝牙 / 线控）完整方案

### 2.1 接口机制：W3C Media Session API

在 iOS Safari 15+ 及添加到主屏幕的独立 PWA（`display: standalone`）中，硬件耳机按钮事件由 iOS `MPRemoteCommandCenter` 经 WebKit 桥接到浏览器的 **`navigator.mediaSession.setActionHandler`**。

必须注册的动作映射表（每个 `setActionHandler` 必须单独 `try/catch` 容错，避免不同版本 WebKit 抛异常阻断后续注册）：

| MediaSession Action | 物理触发方式（示例） | 本系统行为 |
| --- | --- | --- |
| `play` | 耳机单击 / 戴上耳机自动恢复 / 锁屏播放键 | 触发 `PlaybackService::play()` 并同步 `playbackState = "playing"` |
| `pause` | 耳机单击 / 摘下耳机 / 锁屏暂停键 | 触发 `PlaybackService::pause()` 并同步 `playbackState = "paused"` |
| `nexttrack` | **AirPods / 蓝牙耳机双击** / 锁屏下一首键 | 触发 `PlaybackService::play_next()`（严格按 `upNext > forward > shuffle/seq` 优先级） |
| `previoustrack` | **AirPods / 蓝牙耳机三击** / 锁屏上一首键 | 触发 `PlaybackService::play_previous()`（沿播放历史栈回退） |
| `seekto` | 拖动 iOS 锁屏通知卡片进度条 | 跳转到 `details.seekTime` 并立即刷新歌词与 `setPositionState` |
| `seekbackward` / `seekforward` | 部分车载蓝牙/辅助控件快退/快进 | 偏移 ±10 秒（注：**不可只注册 seekbackward 而漏注册 previoustrack**，否则 iOS 锁屏会显示 ±10s 按钮而非上一首/下一首！） |
| `stop` | 蓝牙断开 / 系统中断停止 | 暂停播放并更新 `playbackState = "paused"` |

> [!CAUTION]
> **iOS 锁屏按钮显示陷阱**：在 iOS WebKit 中，**只有显式注册了 `nexttrack` 和 `previoustrack`**，锁屏卡片才会显示“上一首 / 下一首”按钮并把耳机双击/三击路由到本 PWA。如果同时注册了 `seekbackward`/`seekforward` 导致某些 iOS 版本把切换键替换为快退快进键，Web/iOS 适配器默认**优先只注册 `play`、`pause`、`nexttrack`、`previoustrack`、`seekto`、`stop`**，确保锁屏和耳机永远是标准切歌按钮！

### 2.2 四条 iOS 后台保活与防“Apple Music 劫持”硬性准则

iOS Safari / PWA 开发中最著名的坑是“锁屏按耳机下一首，结果跳去播放了 Apple Music”或“锁屏 1 秒音乐就停”。架构上强制落实以下四条防线：

1. **严禁接入 Web Audio API（`AudioContext`）**：
   - iOS 锁屏或切后台时，系统会立即强制 `suspend` `AudioContext`。如果把 `<audio>` 通过 `createMediaElementSource` 串进 WebAudio，音频会瞬间静音并丢失媒体焦点。
   - **硬性约束**：`WebAudioPort` 必须直接使用原生 HTML5 `<audio>` 元素发声，绝不创建 `AudioContext`。
2. **明确音频时长与播放状态同步**：
   - 服务端 `/tracks/{id}/stream` 必须返回准确的 `Content-Length` 与完整的 `206 Partial Content` Range 响应，让 `<audio>.duration` 为有限正数而非 `Infinity` / `NaN`。
   - 每次 `play`、`playing`、`pause`、`ended`、`seeked`、`loadedmetadata` 事件中，严格同步 `navigator.mediaSession.playbackState` 与 `navigator.mediaSession.setPositionState({ duration, playbackRate, position })`（仅在 `duration.is_finite() && duration > 0.0 && position <= duration` 时调用，防止抛 `TypeError`）。
3. **单元素复用切歌（切歌不断流焦点）**：
   - 全程复用**同一个**已由用户手势激活的 `<audio>` DOM 元素，切歌时只更换 `audio.src` 并立即 `audio.play()`，**绝不在切歌时销毁重建 `<audio>` 标签**，避免丢失 iOS 已授予的音频会话焦点（Audio Session Ownership）。
4. **切歌期间保持系统媒体会话**：
   - 支持 Audio Session API 的浏览器通过 `navigator.audioSession.type = "playback"` 声明音乐播放用途。
   - 自然曲终时，浏览器可能先派发 `pause` 再派发 `ended`。曲终触发的 `pause` 交由 `ended` 处理，连播期间保持 `"playing"`。手动暂停或播放失败时更新为 `"paused"`。退出登录或清空曲库时设置为 `"none"` 并清空元数据。
   - 下一首的 `audio.play()` 紧接在替换音源后同步调用，随后更新系统卡片、保存进度并异步读取歌词。

---

## 3. iOS 通知卡片显示专辑图片方案

### 3.1 为什么常规实现会在 iOS 锁屏裂图？

Web 开发者在给鉴权音乐系统做 iOS 锁屏封面时，常踩三个必死坑：
1. **带 `Authorization: Bearer` 头的 URL**：`navigator.mediaSession.metadata.artwork[].src` 由 iOS 原生媒体守护进程在独立上下文抓取，**无法携带自定义 HTTP 请求头**，必然 401。
2. **`blob:` URL**：在页面内 `fetch` 图片转 `URL.createObjectURL(blob)` 后传入 `MediaMetadata`，桌面 Chrome 可用，但 **iOS WebKit 的系统锁屏进程常常无法跨进程读取页面内存的 `blob:` URL**，导致锁屏封面空白。
3. **跨站 Cookie 或超大 `data:` Base64**：网页与 API 分域/分端口时 iOS Safari ITP 会拦截跨站 Cookie；而把几百 KB 原图转成 `data:image/jpeg;base64,...` 塞进 `MediaMetadata` 既可能触碰 IPC 字符串长度上限，又会导致每次更新歌词文本时重复拷贝大图引起卡顿或闪烁。
4. **SVG 封面**：iOS 锁屏播放器不渲染 `image/svg+xml`。

### 3.2 本方案的根治设计

结合 [02-api §4.2 & §6.2](02-api.md) 与 [04-server §5.2](04-server.md)：

1. **服务端预处理为标准正方形光栅图**：
   - `music-player-server` 通过 `lofty` 提取音频内嵌封面（或目录同名外部图，缺失则用预生成的浅蓝黑胶 PNG），统一缩放缓存为 `96×96`、`256×256`、`512×512` 的 **JPEG / PNG**。
2. **使用会话绑定的只读媒体短票 URL（`?mt=mp_m_...`）**：
   - `WebMediaSession` 传入标准 HTTPS 绝对 URL：
     ```json
     [
       { "src": "https://api.music.example.com/api/v1/tracks/trk_.../cover?size=96&v=a1b2c3d4&mt=mp_m_...", "sizes": "96x96", "type": "image/jpeg" },
       { "src": "https://api.music.example.com/api/v1/tracks/trk_.../cover?size=256&v=a1b2c3d4&mt=mp_m_...", "sizes": "256x256", "type": "image/jpeg" },
       { "src": "https://api.music.example.com/api/v1/tracks/trk_.../cover?size=512&v=a1b2c3d4&mt=mp_m_...", "sizes": "512x512", "type": "image/jpeg" }
     ]
     ```
   - 效果：iOS 原生锁屏进程无需 Cookie、无需 Header、无需 `blob:` 即可直接经 HTTPS 拉取高清封面，并自动基于封面主色渲染锁屏卡片氛围背景；服务端同时带 `ETag` 与 `Cache-Control: private, max-age=86400`，同一首歌反复切歌词更新 `MediaMetadata` 时**直接命中缓存零重复下载**。

---

## 4. iOS 通知卡片显示歌词方案（含系统边界透明说明）

### 4.1 客观事实：W3C 与 iOS WebKit 的真实能力边界

在设计之初必须坦诚对齐平台技术边界，不写空中楼阁：
- W3C `MediaMetadata` 规范与 iOS WebKit 只向锁屏通知卡片暴露 **4 个槽位**：`title`、`artist`、`album`、`artwork`。
- iOS 并不向网页 / PWA 开放 Apple Music 专属的锁屏滚动歌词面板，也不向 PWA 开放原生 iOS **Live Activities（灵动岛实时活动）** API。
- 因此，在**纯“iOS 添加到桌面（PWA）”形态**下，让系统通知卡片显示歌词的工程手段分为**主方案（元数据行内动态注入）**与**可选实验方案（封面 Canvas 叠加）**。

### 4.2 主方案（默认开启）：`MediaMetadata` 行内动态歌词注入

```text
╭──────────────────────────────────────────╮
│  ┌──────┐  晴天                           │  ← title：歌名（或切换为当前歌词）
│  │ 专辑 │  故事的小黄花 从出生那年就飘着   │  ← artist：实时当前歌词句！
│  │ 封面 │  周杰伦 · 叶惠美                 │  ← album：保留歌手与专辑上下文
│  └──────┘                                │
│  1:12 ━━━━━━●──────────────────── 4:29   │  ← setPositionState 实时进度条
│         ⏮          ⏸          ⏭         │  ← 耳机双击/三击同步映射
╰──────────────────────────────────────────╯
```

**工程实现细节（确保流畅且不闪烁）**：

1. **仅在歌词行索引变化时更新（事件驱动 + 节流）**：
   - `PlaybackService` 在每次音频进度推进时调用 `music-core::LyricEngine::active_index(pos)`。
   - **只有当 `new_active_index != last_pushed_lyric_index`（且距上次写入 ≥ 500ms）时**，才通过 `NowPlayingProjector` 生成新文本并更新 `navigator.mediaSession.metadata`。
   - 正常一首歌 3–4 分钟约 35–60 句歌词，平均 3–5 秒才更新一次文本，几乎零 CPU 与 IPC 开销。
2. **复用稳定的 `artwork` URL 引用**：
   - 每次仅变更 `artist` / `title` 文本，`artwork` 保持完全相同的 HTTPS 缓存 URL（含 `v=<cover_hash>`），避免 iOS 重新解码封面图造成闪烁。
3. **空行/间奏与无歌词优雅回退**：
   - 前奏（`active_index < 0`）、纯音乐间奏（空文本行）或歌曲无 LRC 歌词时，`NowPlayingProjector` 自动回退显示标准 `歌手 · 专辑`（绝不让副标题变成空白或“暂无歌词”污染卡片）。
4. **多设备生态红利**：
   - 同一套 `MediaMetadata` 文本更新不仅作用于 iOS 锁屏卡片与控制中心，还会**自动同步到 Apple Watch 播放中界面、支持蓝牙 AVRCP 1.6 的车载屏幕与桌面浏览器媒体浮窗**。

### 4.3 可选实验方案（默认关闭）：离屏 Canvas 封面叠加歌词

用户可在设置页手动开启“锁屏封面叠加歌词（实验）”开关：
- 使用离屏 `<canvas>`（`512×512`）将专辑封面 + 底部暗色渐隐遮罩 + 当前句（高亮白字）+ 下一句（半透明小字）合成为轻量 JPEG（质量 0.78，约 35–55KB）`data:image/jpeg;base64,...` 写入 `artwork`。
- 明确在 UI 设置旁注明权衡：开启后会小幅增加切句时的内存/绘制开销，在部分 iOS 版本切换封面时可能有轻微闪烁，且深度锁屏后台期间受 WebKit Canvas 暂停限制将自动降级为主方案文本模式。

### 4.4 iOS 后台 JS 节流边界与未来演进预留

> [!IMPORTANT]
> **必须如实知晓的 iOS 系统行为边界**：
> - **息屏连续播歌与耳机切歌**依赖 iOS 继续调度网页媒体回调。主屏幕 PWA 的连播仍需按目标 iOS 版本真机验收。WebKit 已记录曲终后需回到前台才能续播的情况。[WebKit 缺陷 261858](https://bugs.webkit.org/show_bug.cgi?id=261858)
> - **息屏后的歌词实时刷新**：
>   - 屏幕点亮（锁屏界面可见 / 控制中心下拉 / 灵动岛展开）时，iOS 通常允许 `<audio>` 的 `timeupdate` 回调继续触发（约 0.5–1s 精度），通知卡片歌词随之滚动更新；
>   - 设备长时间**完全黑屏深度休眠**后，iOS WebKit 为省电可能会对后台页面 JS 回调降频甚至短暂挂起；当用户再次抬腕亮屏或切歌时，页面恢复调度并立即对齐当前歌词行。
> - **架构平滑演进能力**：得益于本设计的彻底解耦，如果未来希望突破 WebKit 后台节流、实现原生级 **iOS 灵动岛 Live Activity 实时歌词**，只需新增一个极薄的 `music-player-ios`（SwiftUI / Tauri Mobile）壳调用原生 `MPNowPlayingInfoCenter` + `ActivityKit`，**`music-player-server` 与 `music-player-shared` 无需任何修改**。

---

## 5. 切歌瞬间同步触发红线（解决 iOS 后台耳机切歌失败）

这是 iOS Safari / PWA 最关键的一条隐蔽工程细节：

```mermaid
sequenceDiagram
  participant HP as AirPods 双击
  participant WK as iOS WebKit
  participant MS as WebMediaSession
  participant SVC as PlaybackService
  participant AUD as HTML5 audio

  HP->>WK: Remote NextTrack
  WK->>MS: nexttrack callback（用户交互激活窗口极短）
  MS->>SVC: handle_remote_command(NextTrack)
  Note over SVC: ★ 同步步骤（零 await！）★<br/>1. music-core 同步算出 next_track<br/>2. 使用内存预刷新好的 mp_m_ 同步拼出 stream_url<br/>3. 同步设置 audio.src = stream_url 并调用 audio.play()
  SVC->>AUD: audio.src = ...; audio.play()
  Note over SVC: ★ 异步步骤（放后台 spawn_local）★<br/>4. 异步拉取 /tracks/{id}/lyrics<br/>5. 更新 MediaMetadata 封面与首句歌词
```

- 如果在 `nexttrack` 回调里先 `await fetch('/media/token')` 或 `await fetch('/tracks/{id}/lyrics')` 再调用 `audio.play()`，iOS 会判定脱离了媒体远程控制的用户激活上下文而**静默拒绝播放**！
- 因此，`MediaTokenService` 必须在后台**提前保持有效短票在内存中可用**，`nexttrack` / `previoustrack` 回调必须**同步算出下一首 URL、同步赋值 `audio.src` 并同步调用 `audio.play()`**，歌词请求与元数据刷新全部异步滞后执行。

---

## 6. Windows 桌面端对称集成（SMTC + 悬浮歌词）

| 能力 | iOS / Web 端 | Windows 桌面端 |
| --- | --- | --- |
| 耳机 / 媒体键接入 | `navigator.mediaSession.setActionHandler` | Rust 原生 SMTC（`souvlaki` / `windows`） + 全局快捷键 |
| 系统卡片专辑封面 | `GET /tracks/{id}/cover?size=512&mt=...` | Rust 核心缓存封面到本地文件，写入 SMTC `Thumbnail` |
| 系统卡片实时歌词 | `MediaMetadata` 动态注入（`artist_line` / `title_line`） | SMTC 默认标准曲目信息（也可选项开启同款 `artist_line` 同步到蓝牙耳机/车载屏）+ **透明穿透桌面悬浮歌词窗** |
| 后台连续播放 | 原生 `<audio>`（禁 WebAudio） | Rust 原生 `Symphonia + CPAL`（独立于 WebView2） |

---

## 7. iOS 与 Windows 真机验收矩阵

实施完成后，必须在真实设备（而非仅桌面模拟器）逐项通过以下验收：

| # | 平台 | 测试项 | 预期结果 |
| --- | --- | --- | --- |
| 1 | iPhone PWA | Safari 添加到主屏幕后打开 | 独立无地址栏全屏窗口、刘海与底条安全区正常、主屏幕图标清晰 |
| 2 | iPhone PWA | 播放带内嵌封面的 MP3，下拉控制中心 & 锁屏 | 锁屏通知卡片正确展示高清 512×512 专辑图片，背景随封面取色 |
| 3 | iPhone PWA | 播放无封面的 MP3 | 锁屏卡片展示系统默认浅蓝黑胶 PNG，无空白/裂图 |
| 4 | iPhone PWA | 播放带 LRC 歌词歌曲，亮屏观察锁屏通知卡片 | 卡片第二行（或所选槽位）随歌曲推进实时切换当前歌词，封面不闪烁 |
| 5 | iPhone PWA | 息屏后佩戴 AirPods / 蓝牙耳机单击/双击/三击 | 单击暂停/继续、双击切下一首（按 `upNext`/随机顺序）、三击回上一首，不被 Apple Music 抢占 |
| 6 | iPhone PWA | 锁屏卡片拖动进度条 | 音频精准跳转对应位置，歌词立即同步到新位置 |
| 7 | iPhone PWA | 息屏连续播放完一整首歌 | 自动无缝连播下一首，不中断 |
| 8 | iPhone PWA | 退至后台 30 分钟后切回前台 | 自动续期短票、重连 SSE，继续播放无 401 报错 |
| 9 | Windows 桌面 | 关闭主窗口到托盘并连接蓝牙耳机 / 按键盘媒体键 | 播放不中断，耳机与媒体键响应播放/暂停/切歌，Windows 音量浮窗展示专辑封面与进度 |
| 10 | Windows 桌面 | 开启桌面悬浮歌词并点击“锁定穿透” | 鼠标点击穿透至下方应用，歌词与音频毫秒级同步 |
