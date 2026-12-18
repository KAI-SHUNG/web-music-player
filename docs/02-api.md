# 02 · 统一 API 规范（v1）

所有客户端——网页端（含 iOS Safari / 主屏幕 PWA）、Windows 桌面端、脚本、iOS 快捷指令——全部通过这一套接口与服务端通信，**不存在任何客户端专用私有接口**。OpenAPI 3.1 文档由服务端代码自动生成并提交至 `music-player-shared/api/openapi.json`；服务端运行时也在 `GET /api/v1/openapi.json` 提供（需鉴权）。

## 1. 通用约定

| 项 | 约定 |
| --- | --- |
| 基础路径 | `https://<api-host>/api/v1`，例如 `https://api.music.example.com/api/v1` |
| 编码 | JSON 端点请求与响应均为 `application/json; charset=utf-8`，字段名统一 `snake_case` |
| 常规鉴权 | `Authorization: Bearer <token>`（`mp_s_...` 会话令牌或 `mp_a_...` 只读 API 令牌）；除标注“公开”的端点外均需鉴权 |
| 媒体流/封面鉴权 | 支持 `Authorization: Bearer <token>`（Windows 原生引擎 / CLI）**或** `?mt=<media_token>`（浏览器 `<audio>` 与 iOS MediaSession 封面拉取专用只读短票 `mp_m_...`）；**严禁**在 URL query 中接受长效 `mp_s_` / `mp_a_` 令牌 |
| 时间戳 | RFC 3339（UTC 或带偏移），如 `2026-12-18T10:30:00Z` |
| 曲目 ID | `track_id`：基于相对路径规范化后的稳定确定性 ID（格式 `trk_<24位小写hex>`），重扫不变 |
| 曲库版本 | `library_id`（音乐根目录路径指纹，20 位 hex）+ `library_rev`（单调递增整数，曲库每次变化 +1） |
| 条件缓存 | `/tracks`、`/tracks/{id}/cover`、`/tracks/{id}/lyrics` 返回 `ETag`，支持 `If-None-Match` → `304 Not Modified` |
| 音频分段 | `/tracks/{id}/stream` 完整支持 `HEAD`、单段 `Range: bytes=start-end`、`If-Range`、`206 Partial Content`、`416 Range Not Satisfiable` |
| 压缩 | JSON 与歌词响应支持 `gzip` / `br`；**音频流（已压缩）、封面图片与 SSE 流排除压缩中间件** |
| 跨域 | CORS 白名单来自配置；允许头 `Authorization, Content-Type, Range, If-None-Match, If-Range`；暴露头 `ETag, Content-Range, Accept-Ranges, Content-Length, X-Library-Id, X-Library-Rev, Retry-After` |

### 1.1 统一错误格式

```json
{
  "error": {
    "code": "track_not_found",
    "message": "曲目不存在或已从曲库移除",
    "details": { "track_id": "trk_8f1c9a02b3d4e5f6a7b8c9d0" },
    "request_id": "01JF8Y6X0B4C9V2N7Q3R5T8W1Z"
  }
}
```

| HTTP | `code` | 含义 |
| --- | --- | --- |
| 400 | `bad_request` | JSON 格式错误、参数非法或封面尺寸不在允许枚举中 |
| 401 | `unauthorized` | 缺少/无效/过期/已吊销的令牌或媒体短票 |
| 401 | `invalid_password` | 登录密码错误 |
| 403 | `forbidden` | 令牌权限不足（如只读 API 令牌访问会话管理、或媒体短票访问非媒体端点） |
| 404 | `not_found` | 路由或通用资源不存在 |
| 404 | `track_not_found` | 指定曲目不存在或文件已移除 |
| 404 | `lyrics_not_found` | 指定曲目无对应歌词文件或内嵌歌词 |
| 409 | `scan_in_progress` | 曲库扫描正在进行中（可选并发保护，或直接复用当前扫描结果） |
| 416 | `range_not_satisfiable` | 请求的 `Range` 超出音频文件字节边界（附 `Content-Range: bytes */<size>`） |
| 422 | `validation_failed` | 业务参数校验失败（如设备名超长、快照格式非法） |
| 429 | `rate_limited` | 触发限流，带 `Retry-After` 响应头（秒） |
| 500 | `internal` | 服务端内部错误（详情只记日志不外泄） |
| 503 | `unavailable` | 音乐目录不可访问或数据库暂不可用 |

所有错误码由 `music-protocol::ErrorCode` 枚举定义，客户端据此展示本地化提示。

## 2. 端点总览

| 分组 | 方法 | 路径 | 说明 | 鉴权 |
| --- | --- | --- | --- | --- |
| 系统 | GET | `/healthz` | 存活探针，返回 `ok` | 公开 |
| 系统 | GET | `/readyz` | 就绪探针（检查 SQLite 与音乐目录可读） | 公开 |
| 系统 | GET | `/meta` | 服务版本、API 版本、最低客户端版本、特性开关、曲库摘要 | 公开 |
| 鉴权 | POST | `/auth/login` | 纯密码登录，换取设备会话令牌 + 初始媒体短票 | 公开（限流） |
| 鉴权 | GET | `/auth/session` | 校验当前会话并滑动续期 | ✔ |
| 鉴权 | POST | `/auth/logout` | 吊销当前会话（同时使该会话签发的媒体短票失效） | ✔ |
| 会话 | GET | `/sessions` | 列出全部已登录设备与 API 令牌 | ✔（非 API 令牌） |
| 会话 | PATCH | `/sessions/{id}` | 重命名设备 | ✔（非 API 令牌） |
| 会话 | DELETE | `/sessions/{id}` | 吊销指定设备/令牌（通过 SSE 踢下线） | ✔（非 API 令牌） |
| 会话 | POST | `/tokens` | 创建长期只读 API 令牌（仅返回一次明文） | ✔（非 API 令牌） |
| 媒体票据 | POST | `/media/token` | 为当前会话签发/续期只读媒体短票 `mp_m_`（默认 4 小时） | ✔ |
| 曲库 | GET | `/tracks` | 获取曲库列表（含元数据、封面哈希、歌词标记与 `library_rev`） | ✔ |
| 曲库 | GET | `/tracks/{id}` | 获取单曲详细元数据 | ✔ |
| 曲库 | POST | `/library/refresh` | 触发增量扫描（可合并并发扫描），返回变更统计 | ✔（非 API 令牌） |
| 媒体 | GET / HEAD | `/tracks/{id}/stream` | 音频流式读取（支持 `Range`、`If-Range`） | ✔ 或 `?mt=` |
| 媒体 | GET / HEAD | `/tracks/{id}/cover` | 专辑封面图（`?size=96\|256\|512`，强制 JPEG/PNG，无封面返回默认黑胶 PNG） | ✔ 或 `?mt=` |
| 歌词 | GET / HEAD | `/tracks/{id}/lyrics` | 获取曲目歌词（UTF-8 归一化文本 + 可选结构化行，见 §6.3） | ✔ |
| 播放状态 | GET | `/state` | 获取云端保存的最近播放快照（跨设备续播，v1.x） | ✔ |
| 播放状态 | PUT | `/state` | 上报本机当前播放快照（曲目、进度、队列、模式） | ✔ |
| 实时 | POST | `/events/ticket` | 换取 60 秒一次性 SSE 票据 `mp_t_`（浏览器用） | ✔ |
| 实时 | GET | `/events` | SSE 事件流 | ✔ 或 `?ticket=` |
| 设置 | GET | `/settings` | 获取服务端全局只读/可配设置 | ✔ |
| 设置 | PATCH | `/settings` | 修改服务端运行设置（如默认锁屏歌词展示策略建议值、自动监听开关） | ✔（非 API 令牌） |
| 文档 | GET | `/openapi.json` | OpenAPI 3.1 文档 | ✔ |

## 3. 系统端点

### `GET /meta`（公开）

```json
{
  "name": "MusicPlayer",
  "server_version": "1.0.0",
  "api_version": 1,
  "min_client_version": { "web": "1.0.0", "win": "1.0.0" },
  "features": ["covers", "lyrics", "sse", "playback_state", "range_stream"],
  "supported_formats": ["mp3", "flac", "m4a", "ogg", "opus", "wav"],
  "server_time": "2026-12-18T17:20:00Z"
}
```

## 4. 鉴权、会话与媒体短票

### 4.1 `POST /auth/login`

```http
POST /api/v1/auth/login
Content-Type: application/json

{
  "password": "your-long-shared-password",
  "device": { "name": "iPhone PWA", "kind": "web", "platform": "iOS 19" }
}
```

`device.kind` ∈ `web | win | cli`。响应 `200 OK`：

```json
{
  "token": "mp_s_9dQm1sV2…（43 字符 base64url）",
  "token_type": "Bearer",
  "session": {
    "id": "0193f5c2-7a1e-7c4b-9d0e-1f2a3b4c5d6e",
    "name": "iPhone PWA",
    "kind": "web",
    "created_at": "2026-12-18T17:20:00Z",
    "last_seen_at": "2026-12-18T17:20:00Z",
    "expires_at": "2027-03-18T17:20:00Z",
    "current": true
  },
  "media_token": {
    "token": "mp_m_eyJz….<sig>",
    "expires_at": "2026-12-18T21:20:00Z"
  }
}
```

登录时随响应一并返回初始 `media_token`，避免网页登录后首播还要多等一次往返。

### 4.2 `POST /media/token`

用于网页 / iOS PWA 在媒体短票剩余有效期不足（默认 < 30 分钟）或收到流媒体 `401` 时静默续期：

```json
// 响应 200 OK
{
  "token": "mp_m_eyJz….<sig>",
  "expires_at": "2026-12-18T21:20:00Z",
  "ttl_secs": 14400
}
```

- `media_token` 仅允许访问 `GET/HEAD /api/v1/tracks/{id}/stream` 与 `GET/HEAD /api/v1/tracks/{id}/cover`，访问其他任何接口均返回 `403 forbidden`。
- 令牌载体携带 `session_id`、`password_epoch`、`exp` 并由服务端主密钥做 HMAC-SHA256 签名；校验时核对内存/DB 中的会话吊销表与 `password_epoch`，吊销设备或改密码后**立即失效**。

## 5. 曲库端点

### 5.1 曲目对象（`Track`）

```json
{
  "id": "trk_8f1c9a02b3d4e5f6a7b8c9d0",
  "file_name": "晴天 - 周杰伦.mp3",
  "rel_path": "晴天 - 周杰伦.mp3",
  "title": "晴天",
  "artist": "周杰伦",
  "album": "叶惠美",
  "duration_ms": 269000,
  "format": "mp3",
  "bitrate_kbps": 320,
  "file_size": 10762432,
  "has_cover": true,
  "cover_hash": "a1b2c3d4e5f60718",
  "has_lyrics": true,
  "lyrics_hash": "f0e1d2c3b4a59687",
  "added_at": "2026-12-10T08:00:00Z",
  "mtime_ms": 1765353600000
}
```

字段语义说明：
- 若音频文件无 ID3/标签标题，`title` 自动回退为去除扩展名后的文件名；`artist` / `album` 为 `null`（客户端按需尝试从 `歌名 - 歌手` 做展示兜底或显示“未知歌手”）。
- `has_cover: false` 时，调用 `/tracks/{id}/cover` 仍返回 `200`（系统生成的默认黑胶 PNG 封面，保证 iOS 锁屏与 SMTC 永不出现空白裂图）；客户端通过 `cover_hash` 决定是否显示旋转黑胶兜底或缓存刷新（`?v=<cover_hash>` 破缓存）。
- `file_name` 始终保留，便于搜索与兼容旧版按文件名习惯。

### 5.2 `GET /tracks`

查询参数：

| 参数 | 说明 |
| --- | --- |
| `q` | 可选模糊搜索关键词（服务端走 FTS5/LIKE，客户端通常拉全量在内存毫秒级过滤） |
| `sort` | `added_asc`（默认，保留曲库原有顺序并把新歌排在末尾）\| `name_asc` \| `title_asc` \| `artist_asc` \| `mtime_desc` |

响应头附带 `ETag: "<library_id>:<library_rev>"`、`X-Library-Id`、`X-Library-Rev`。

```json
{
  "library_id": "9f86d081884c7d659a2f",
  "library_rev": 14,
  "total": 428,
  "tracks": [ { "...": "Track 对象" } ]
}
```

### 5.3 `POST /library/refresh`

触发服务端增量扫描音乐与歌词目录：

```json
// 响应 200 OK
{
  "library_id": "9f86d081884c7d659a2f",
  "library_rev": 15,
  "added": 3,
  "updated": 1,
  "removed": 0,
  "total": 431,
  "duration_ms": 142
}
```

若发生变更（`added + updated + removed > 0`），服务端向所有在线 SSE 客户端广播 `library_changed`。

## 6. 音频流、专辑封面与歌词端点

### 6.1 `GET / HEAD /tracks/{id}/stream`

- 鉴权：`Authorization: Bearer <token>` 或 `?mt=<media_token>`。
- 响应头：
  - `Content-Type`：按格式映射（`audio/mpeg`、`audio/flac`、`audio/mp4`、`audio/ogg`、`audio/wav`）
  - `Accept-Ranges: bytes`
  - `ETag: "<track_id>-<mtime_ms>-<file_size>"`
  - `Cache-Control: private, max-age=3600`（仅私有缓存，允许浏览器/iOS Range 复用缓存段，禁止公共代理缓存）
  - `X-Content-Type-Options: nosniff`
- `Range` 规范（完全兼容 RFC 9110 与 iOS CoreMedia 探测行为）：
  - iOS Safari / AVFoundation 播放前必发首包探测 `Range: bytes=0-1`，服务端必须返回 `206 Partial Content`、`Content-Length: 2`、`Content-Range: bytes 0-1/<total>`，否则 iOS 将拒绝拖动或拒绝播放。
  - 支持 `bytes=start-`、`bytes=start-end`、`bytes=-suffix`；多段 Range 降级为完整 `200 OK`；非法越界返回 `416` + `Content-Range: bytes */<total>`。
  - 若带 `If-Range` 且与当前 `ETag` 不一致，忽略 `Range` 返回 `200 OK` 完整新文件。

### 6.2 `GET / HEAD /tracks/{id}/cover`

- 鉴权：`Authorization: Bearer <token>` 或 `?mt=<media_token>`。
- 查询参数：
  - `size`：`96` \| `256` \| `512`（默认 `512`；iOS MediaSession 与 Windows SMTC 强推荐使用 `512`；列表小缩略图使用 `96` 节省带宽）。
  - `v`：可选缓存版本参数（传 `cover_hash`），用于更换封面后绕过客户端图片缓存。
- 响应规范：
  - **永远返回光栅图**（`image/jpeg` 用于无透明通道封面，`image/png` 用于含透明通道或默认兜底封面），**严禁返回 `image/svg+xml`**（iOS 锁屏与 Windows SMTC 均不渲染 SVG 封面）。
  - 响应头：`ETag: "<cover_hash>-<size>"`、`Cache-Control: private, max-age=86400`、`X-Content-Type-Options: nosniff`。
  - 缺省兜底：当曲目无内嵌封面且无外部封面图时，返回预渲染的 `512×512`（或按请求 `size`）浅蓝唱片风格默认 PNG 封面，确保锁屏卡片视觉完整。

### 6.3 `GET / HEAD /tracks/{id}/lyrics`

- 鉴权：`Authorization: Bearer <token>`。
- 查询参数：`format=json`（默认）\| `raw`（纯 UTF-8 LRC 原文）。
- 响应 `200 OK`（`format=json`）：

```json
{
  "track_id": "trk_8f1c9a02b3d4e5f6a7b8c9d0",
  "source": "external_lrc",
  "lyrics_hash": "f0e1d2c3b4a59687",
  "raw_lrc": "[00:00.00]前奏\n[00:05.20]故事的小黄花\n..."
}
```

- `source` ∈ `external_lrc | embedded_synced | embedded_unsynced`。
- 服务端只负责**文件匹配、编码探测（UTF-8/BOM/GB18030 → UTF-8）与内嵌歌词提取**；LRC 时间轴解析统一由 `music-core::lyrics::parse_lrc` 完成（客户端解析保证解析逻辑单一来源，无重复 DTO 膨胀）。
- 无歌词时返回 `404 lyrics_not_found`（客户端静默显示“暂无歌词”，不视为错误）。

## 7. 跨设备播放快照（`/state`）

### `GET /state` 与 `PUT /state`

用于跨设备“接着听”（可选同步，不强制覆盖本机正在播放的音频）：

```json
{
  "library_id": "9f86d081884c7d659a2f",
  "current_track_id": "trk_8f1c9a02b3d4e5f6a7b8c9d0",
  "position_secs": 84.5,
  "mode": "shuffle",
  "up_next": ["trk_11223344556677889900aabb"],
  "updated_by_device": "iPhone PWA",
  "updated_at": "2026-12-18T17:18:10Z"
}
```

## 8. 实时事件（SSE）

### 8.1 建立连接

- **Windows 原生端 / CLI**：`GET /api/v1/events` 带 `Authorization: Bearer <token>`。
- **浏览器 / iOS PWA**：先 `POST /api/v1/events/ticket` 换取 60 秒一次性票据 `mp_t_...`，再 `new EventSource(events_url)`（URL 由 `music-client` 统一构造）。

### 8.2 事件类型

```text
event: hello
data: {"session_id":"…","library_id":"…","library_rev":14,"server_time":"2026-12-18T17:20:00Z"}

event: library_changed
data: {"library_id":"…","library_rev":15,"added":3,"removed":0}

event: state_changed
data: {"origin_session":"…","updated_at":"2026-12-18T17:21:00Z"}

event: session_revoked
data: {"session_id":"…"}

: ping
```

| 事件 | 接收方 | 说明 |
| --- | --- | --- |
| `hello` | 所有连接 | 首条事件；客户端对比 `library_rev` 决定是否补拉 `/tracks` |
| `library_changed` | 所有连接 | 曲库增删改后推送，客户端自动刷新列表并保持随机队列连贯 |
| `state_changed` | 所有连接 | 另一台设备更新了云端播放快照（`origin_session == 自身` 时忽略） |
| `session_revoked` | 被吊销的会话 | 立即暂停播放、清空音频源与凭据并回到登录页 |
| `: ping` | 所有连接 | 每 25 秒心跳注释，防止反代断开长连接 |

## 9. 限流与配额

| 范围 | 限制 |
| --- | --- |
| `POST /auth/login` | 每真实 IP 5 分钟失败 10 次 → 锁定 5 分钟递增至 60 分钟；全局每分钟 ≤ 60 次 Argon2id 校验 |
| 常规已鉴权 JSON 接口 | 每会话令牌桶 600 req/min |
| `POST /library/refresh` | 全局每 5 秒最多执行一次实际磁盘扫描（冷却内复用上次结果或合并等待） |
| 音频流 `/stream` 与封面 `/cover` | 独立宽松配额（单曲拖动可能触发数十次 Range 请求，不与 JSON 令牌桶互相挤占） |
| SSE 连接 | 每会话最多 3 条并发连接，超出时关闭最旧连接 |

## 10. curl 速查

```bash
API=https://api.music.example.com/api/v1

# 1. 登录并提取会话令牌与媒体短票
LOGIN=$(curl -s "$API/auth/login" -H 'Content-Type: application/json' \
  -d '{"password":"your-password","device":{"name":"bash","kind":"cli"}}')
TOKEN=$(echo "$LOGIN" | jq -r .token)
MT=$(echo "$LOGIN" | jq -r .media_token.token)

# 2. 获取曲库列表
TRACK_ID=$(curl -s "$API/tracks" -H "Authorization: Bearer $TOKEN" | jq -r '.tracks[0].id')

# 3. 验证 Range 206 流式读取（模拟 iOS 首包探测）
curl -i -H "Range: bytes=0-1" "$API/tracks/$TRACK_ID/stream?mt=$MT"

# 4. 下载 512x512 专辑封面
curl -s "$API/tracks/$TRACK_ID/cover?size=512&mt=$MT" -o cover.jpg

# 5. 获取歌词
curl -s "$API/tracks/$TRACK_ID/lyrics" -H "Authorization: Bearer $TOKEN"
```
