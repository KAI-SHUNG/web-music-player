# 03 · 数据模型与核心领域语义

## 1. 领域概念与 ER 关系

```mermaid
erDiagram
  TRACK ||--o| COVER_CACHE : "caches thumbnails"
  SESSION ||--o{ PLAYBACK_STATE : "updates"

  TRACK {
    string id PK "trk_<24 hex>"
    string rel_path UK "相对音乐目录规范化路径"
    string file_name
    string title
    string artist "nullable"
    string album "nullable"
    int duration_ms "nullable"
    string format "mp3|flac|m4a|ogg|opus|wav"
    int bitrate_kbps "nullable"
    int file_size
    int mtime_ms
    int has_cover "0|1"
    string cover_hash "nullable"
    string cover_source "embedded|sidecar|folder|none"
    int has_lyrics "0|1"
    string lyrics_hash "nullable"
    string lyrics_source "external_lrc|embedded_synced|embedded_unsynced|none"
    int sort_order "首次入库自增序号，保留已有顺序"
    int added_at
  }
  SESSION {
    uuid id PK
    bytes token_hash UK "SHA-256(token)"
    string kind "web|win|cli|api"
    string name
    string platform "nullable"
    int created_at
    int last_seen_at
    int expires_at "nullable for api"
    int revoked_at "nullable"
    int password_epoch
  }
  PLAYBACK_STATE {
    int id PK "固定 1"
    string library_id
    string current_track_id "nullable"
    real position_secs
    string mode "sequential|shuffle|repeat_one"
    json up_next_json
    string updated_by_device
    int updated_at
  }
  SETTINGS {
    int id PK "固定 1"
    json data
    int updated_at
  }
```

| 概念 | 说明 |
| --- | --- |
| **Track 曲目** | 磁盘音频文件在索引库中的映射记录；以相对路径派生稳定 `TrackId`，支持增量扫描且保留首次入库顺序（新增追加末尾，与现行版行为 100% 一致） |
| **Cover 封面** | 由服务端从音频内嵌图或目录同名图片提取并生成的 96/256/512 标准光栅缩略图，按 `cover_hash` 内容寻址缓存于 `data_dir/covers/` |
| **Lyric 歌词** | 外部 `.lrc`（优先）或内嵌歌词标签，服务端统一转为 UTF-8，由 `music-core::lyrics` 解析为时间轴行列表 |
| **PlaybackQueue 播放队列** | 客户端核心内存状态机（实现于 `music-core`），统一管理 `tracks`、当前索引、`PlaybackMode`、`up_next`、`history`、`forward`、`shuffle_order` |
| **NowPlayingProjection 媒体卡片投影** | 由 `music-core::now_playing` 纯函数计算：根据当前曲目、活跃歌词行和用户偏好生成锁屏/SMTC 的 `(title, artist, album)` |
| **Session 会话** | 已登录设备或只读 API 令牌；支持随时单设备吊销与改密码全局失效 |

## 2. 确定性 `TrackId` 与 `library_id` 策略

1. **`library_id`**：`SHA-256(canonical_music_dir_utf8)[..10]` 转 20 位小写 hex（与现行 `server.py` 语义一致）。当管理员更换音乐根目录时，`library_id` 变更，客户端自动清空旧目录的播放选中项与待播队列，防止同名曲目串台。
2. **`TrackId`**：对曲目相对于 `music_dir` 的规范化 POSIX 路径（统一 `/` 分隔、禁止 `..`）计算 `SHA-256("music-player/track/v1/" + rel_posix_path)[..12]`，格式化为 `trk_<24位小写hex>`。
   - **优势**：即使删除并重建 SQLite 索引库，只要音乐文件路径未变，所有客户端的本地播放进度、待播队列、收藏和跨端快照仍能无缝命中同一首歌。
3. **曲目顺序语义（继承现行版）**：
   - 首次全量扫描：按文件名不区分大小写（`casefold`）排序，依次赋予 `sort_order = 1, 2, 3...`。
   - 后续增量扫描：已存在曲目保持原 `sort_order` 不变，已删除曲目移除，新增曲目按文件名排序后以 `MAX(sort_order) + 1` 追加至末尾。

## 3. 核心协议类型（`music-protocol`）

```rust
// music-player-shared/crates/music-protocol/src/track.rs（节选）
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Hash, Debug)]
#[serde(transparent)]
pub struct TrackId(pub String); // "trk_<24 hex>"

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum AudioFormat { Mp3, Flac, M4a, Ogg, Opus, Wav }

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Track {
    pub id: TrackId,
    pub file_name: String,
    pub rel_path: String,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
    pub format: AudioFormat,
    pub bitrate_kbps: Option<u32>,
    pub file_size: u64,
    pub has_cover: bool,
    pub cover_hash: Option<String>,
    pub has_lyrics: bool,
    pub lyrics_hash: Option<String>,
    pub added_at: Timestamp,
    pub mtime_ms: i64,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackMode {
    #[default]
    Sequential,
    Shuffle,
    RepeatOne,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum LockScreenLyricsMode {
    /// 锁屏/通知卡片副标题（artist 位）显示当前歌词句（推荐默认）
    #[default]
    ArtistLine,
    /// 锁屏/通知卡片主标题（title 位）显示当前歌词句
    TitleLine,
    /// 关闭通知卡片歌词，仅显示标准歌名/歌手/专辑
    Off,
}
```

## 4. 稳定随机队列与播放历史语义（`music-core::queue`）

完整继承现行 `music-player/index.html` 中经过 `test_ui.cjs` 严格验证的队列规则，并升级为纯 Rust 状态机供 Web 与 Windows 端共享：

### 4.1 队列数据结构

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `library_id` | `Option<String>` | 当前曲库指纹 |
| `tracks` | `Vec<Track>` | 当前有效曲库顺序 |
| `current` | `Option<TrackId>` | 当前选中曲目 |
| `mode` | `PlaybackMode` | `Sequential` / `Shuffle` / `RepeatOne` |
| `up_next` | `VecDeque<TrackId>` | 手动添加的“下一首播放” FIFO 队列（不重复） |
| `history` | `VecDeque<TrackId>` | 实际播放过的历史栈（上限 200，尾进尾出） |
| `forward` | `VecDeque<TrackId>` | 点击“上一首”后产生的待前进栈（上限 200，尾进尾出） |
| `shuffle_order` | `VecDeque<TrackId>` | 本轮剩余未播随机队列 |
| `shuffle_ready` | `bool` | 当前随机轮次是否已初始化 |

### 4.2 切歌优先级与转移规则

```mermaid
flowchart TD
  NEXT["触发 play_next(reason)"] --> R1{"reason == TrackEnded 且<br/>mode == RepeatOne?"}
  R1 -- 是 --> SAME["重播当前曲目（position=0）"]
  R1 -- 否 --> UQ{"up_next 非空?"}
  UQ -- 是 --> POP_U["弹出 up_next 队首有效曲目"]
  UQ -- 否 --> FW{"forward 非空?"}
  FW -- 是 --> POP_F["弹出 forward 栈顶有效曲目<br/>(reason=History)"]
  FW -- 否 --> SH{"mode == Shuffle 且 tracks.len() > 1?"}
  SH -- 否 --> SEQ["按 tracks 列表顺序取下一首（末尾循环回 0）"]
  SH -- 是 --> RD{"shuffle_order 为空?"}
  RD -- 是 --> NEW_R["Fisher-Yates 洗牌新一轮<br/>若首曲 == 当前曲则与第 2 首交换防连播"] --> POP_S["弹出 shuffle_order 队首"]
  RD -- 否 --> POP_S
```

关键不变量（必须在 `music-core` 单元测试中 100% 锁死）：

1. **开启随机**：以可注入 `Rng`（生产 `SmallRng`，测试固定种子）生成除当前曲外所有曲目的洗牌序列；之后手动点歌、搜索、刷新列表、点击上一首/下一首**均不重洗**剩余 `shuffle_order`。
2. **直接点歌（`select`）**：将原当前曲压入 `history`；清空 `forward`；若目标曲目在 `shuffle_order` 或 `up_next` 中，仅移除该曲本身，保留其余曲目相对顺序。
3. **上一首（`previous`）**：当前曲压入 `forward`；优先从 `history` 弹出最近一首仍存在于曲库的曲目；`history` 为空时按列表顺序回退上一首（0 回绕至末尾）。
4. **手动“下一首播放”（`toggle_up_next`）**：若已存在则移除（取消待播），否则追加到 `up_next` 末尾；不打断当前播放。
5. **曲库增量合并（`apply_library_update`）**：
   - 若 `library_id` 变化：清空 `current`、`history`、`forward`、`up_next`、`shuffle_order`。
   - 若 `library_id` 未变：保留原列表存活曲目顺序，末尾追加新曲；从 `history`/`forward`/`up_next`/`shuffle_order` 过滤已删曲目；随机模式下将新曲单独洗牌并追加到 `shuffle_order` 末尾；仅当当前曲被删除时清空选中状态。

## 5. LRC 歌词解析与同步语义（`music-core::lyrics`）

完整保留现行版解析能力，手写零正则扫描器（不引入 `regex`，保 WASM 体积）：

| 规则 | 行为 |
| --- | --- |
| BOM 与换行 | 剥离 UTF-8 BOM（`\u{FEFF}`），兼容 `\r\n` 与 `\n` |
| 时间偏移 | 解析 `[offset:±ms]`（忽略大小写），应用 `effective_time = tag_time - offset_ms / 1000.0` |
| 多时间标签 | 一行含多个 `[mm:ss.xx]` / `[mm:ss:xx]` / `[mm:ss]` 时拆分为多条时间项 |
| 卡拉 OK 标签 | 剥离行内 `<mm:ss.xx>` 逐字标签（v1 先输出整行，v2 可扩展逐字高亮） |
| 同时间翻译合并 | 相同有效时间戳（毫秒级相等）的非空去重文本以 `\n` 合并为同一 `LyricLine`（同时保留 `primary_text` 首行与 `secondary_text` 翻译行，便于锁屏卡片简洁显示） |
| 标签头过滤 | 忽略 `[ti:]`、`[ar:]`、`[al:]`、`[by:]` 等元信息行（可选提取为辅助显示） |
| 纯文本回退 | 无任何合法时间标签时，保留非空行作为静态文本 `LyricDocument::Plain` |
| 活跃行定位 | 对有序 `lines` 执行二分查找 `active_index(position_secs)`，时间复杂度 $O(\log N)$ |
| 视觉强调梯度 | 与现行一致：当前行 `distance == 0 → +4px`、紧邻上下行 `distance == 1 → +1px`、其余 `0px` |

## 6. SQLite 数据库表结构（`music-player-server`）

数据库文件：`<data_dir>/music.db`，PRAGMA：`journal_mode=WAL`、`synchronous=NORMAL`、`foreign_keys=ON`、`busy_timeout=5000`。时间统一存 **Unix 毫秒（UTC）整数**。

```sql
-- migrations/0001_init.sql

CREATE TABLE kv (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
INSERT INTO kv(key, value) VALUES
  ('library_id', ''),
  ('library_rev', '0'),
  ('password_epoch', '1');

CREATE TABLE tracks (
  id             TEXT PRIMARY KEY,              -- trk_<24 hex>
  rel_path       TEXT NOT NULL UNIQUE,          -- 规范化相对 POSIX 路径
  file_name      TEXT NOT NULL,
  title          TEXT NOT NULL,
  artist         TEXT,
  album          TEXT,
  duration_ms    INTEGER,
  format         TEXT NOT NULL CHECK (format IN ('mp3','flac','m4a','ogg','opus','wav')),
  bitrate_kbps   INTEGER,
  file_size      INTEGER NOT NULL,
  mtime_ms       INTEGER NOT NULL,
  has_cover      INTEGER NOT NULL DEFAULT 0,
  cover_hash     TEXT,
  cover_source   TEXT NOT NULL DEFAULT 'none'
                 CHECK (cover_source IN ('embedded','sidecar','folder','none')),
  has_lyrics     INTEGER NOT NULL DEFAULT 0,
  lyrics_hash    TEXT,
  lyrics_source  TEXT NOT NULL DEFAULT 'none'
                 CHECK (lyrics_source IN ('external_lrc','embedded_synced','embedded_unsynced','none')),
  lyrics_relpath TEXT,                          -- 匹配到的外部歌词相对路径（相对于 lyrics_dir）
  sort_order     INTEGER NOT NULL,              -- 首次入库顺序，增量扫描保持稳定
  added_at       INTEGER NOT NULL,
  updated_at     INTEGER NOT NULL
);
CREATE INDEX idx_tracks_sort   ON tracks(sort_order);
CREATE INDEX idx_tracks_artist ON tracks(artist);
CREATE INDEX idx_tracks_album  ON tracks(album);

-- 全文搜索（trigram 对中文歌名/歌手友好；少于 3 字符回退 LIKE）
CREATE VIRTUAL TABLE tracks_fts USING fts5(
  file_name, title, artist, album,
  content='tracks', content_rowid='rowid',
  tokenize='trigram'
);
-- 触发器 tracks_ai / tracks_ad / tracks_au 同步 FTS（位于 migrations/0002_fts.sql）

CREATE TABLE sessions (
  id              TEXT PRIMARY KEY,             -- UUIDv7
  token_hash      BLOB NOT NULL UNIQUE,         -- SHA-256(token)
  kind            TEXT NOT NULL CHECK (kind IN ('web','win','cli','api')),
  name            TEXT NOT NULL,
  platform        TEXT,
  created_at      INTEGER NOT NULL,
  last_seen_at    INTEGER NOT NULL,
  last_ip         TEXT,
  expires_at      INTEGER,                      -- NULL = 永不过期（仅 api 令牌）
  revoked_at      INTEGER,
  password_epoch  INTEGER NOT NULL
);
CREATE INDEX idx_sessions_active ON sessions(revoked_at, expires_at);

CREATE TABLE playback_state (
  id                INTEGER PRIMARY KEY CHECK (id = 1),
  library_id        TEXT NOT NULL,
  current_track_id  TEXT,
  position_secs     REAL NOT NULL DEFAULT 0,
  mode              TEXT NOT NULL DEFAULT 'sequential'
                    CHECK (mode IN ('sequential','shuffle','repeat_one')),
  up_next_json      TEXT NOT NULL DEFAULT '[]',
  updated_by_device TEXT NOT NULL DEFAULT '',
  updated_at        INTEGER NOT NULL
);

CREATE TABLE settings (
  id          INTEGER PRIMARY KEY CHECK (id = 1),
  data        TEXT NOT NULL,
  updated_at  INTEGER NOT NULL
);
```

## 7. 缓存与数据保留策略

| 数据 | 位置 | 保留与清理策略 |
| --- | --- | --- |
| 封面缩略图缓存 | `<data_dir>/covers/<hash>_<size>.(jpg\|png)` | 每日维护任务对比 `tracks.cover_hash` 清理孤立缓存文件 |
| 已吊销/过期会话 | `sessions` 表 | 30 天后物理清理 |
| SSE 一次性票据 | 服务端内存 | 60 秒 TTL，单次消费后即删除，每 60 秒 GC |
| 曲库索引 | `tracks` 表 | 与磁盘同步，可随时通过 `music-player-server scan --rebuild` 无损重建（不丢失 `sessions`） |

## 8. 迁移规范

- 使用 `sqlx migrate`，迁移脚本 `NNNN_描述.sql` 只增不改，服务启动默认自动执行（可用 `--no-migrate` 关闭）。
- 每次执行新迁移前自动在线热备旧库至 `<data_dir>/backups/pre-migrate-<ver>-<timestamp>.db`。
