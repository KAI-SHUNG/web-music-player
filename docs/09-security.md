# 09 · 鉴权与安全设计

系统沿用个人/家庭自托管“单访问密码、零账号负担”定位，在安全架构上对齐 DoToDo 并针对**音频流 Range 读取**与**iOS 锁屏专辑封面跨进程拉取**设计了专用的**只读媒体短票机制（`mp_m_`）**，彻底解决鉴权安全性与 iOS Safari 兼容性之间的矛盾。

## 1. 认证与媒体访问双层令牌流程

```mermaid
sequenceDiagram
  participant C as 客户端（Web / iOS PWA / Win）
  participant S as music-player-server
  participant DB as SQLite

  C->>S: POST /api/v1/auth/login { password, device }
  S->>S: 1. 真实 IP 限流 + 全局 Argon2id 限流
  S->>S: 2. Argon2id 恒定时间校验 password
  S->>DB: 3. 写入 sessions（仅存 SHA-256(token)、password_epoch）
  S-->>C: 200 { token: "mp_s_...", media_token: { token: "mp_m_...", expires_at } }

  Note over C: JSON API 统一携带 Authorization: Bearer mp_s_...
  C->>S: GET /api/v1/tracks (Authorization: Bearer mp_s_...)
  S->>DB: 校验 SHA-256(token)、未吊销、未过期、epoch 匹配

  Note over C: Web/iOS <audio> 与 MediaSession 封面不能带自定义 Header
  C->>S: GET /api/v1/tracks/{id}/stream?mt=mp_m_... (Range: bytes=0-1)
  C->>S: GET /api/v1/tracks/{id}/cover?size=512&mt=mp_m_...
  S->>S: HMAC-SHA256 验签 + 校验 scope==media + 核对 session 未吊销与 epoch
  S-->>C: 206 Partial Content / 200 image/jpeg
```

## 2. 从现行 PBKDF2/Cookie 升级的理由

现行 Python 原型为兼容纯内网 HTTP 采用了前端 JS PBKDF2 挑战-响应 + `HttpOnly` Cookie 认证 `<audio>`。在改造为三端解耦远程部署架构后，升级为 **HTTPS + Argon2id + Bearer 会话 + 媒体短票 `mp_m_`**，原因如下：

1. **iOS 主屏幕 PWA 必须 HTTPS**：iOS Safari 的 Service Worker、PWA 独立安装、完整 Media Session 均强依赖 HTTPS；在 TLS 之上直接走标准 Argon2id 登录更安全且对 Windows 端与 `curl` 极其友好。
2. **彻底避开 iOS 跨站 Cookie 拦截（ITP）**：网页端（`:8080`）与 API 端（`:8081`）默认分域/分端口解耦部署，iOS Safari 会拦截或清除跨站 Cookie，导致 `<audio>` 和锁屏封面 401；`mp_m_` 媒体短票完全不依赖 Cookie，跨站 100% 稳定。
3. **支持按设备单独吊销**：旧版无状态签名 Cookie 无法踢掉某台丢失手机；新版会话记录入 SQLite，任意设备可一键吊销指定终端并通过 SSE 立即停播清凭据。
4. **天然免疫 CSRF**：所有写接口与管理接口仅接受 `Authorization: Bearer`，不接受 Cookie 认证。

## 3. 四类令牌设计与权限边界

| 类型 | 前缀 | 构造 | 有效期 | 允许范围 |
| --- | --- | --- | --- | --- |
| 设备会话令牌 | `mp_s_` | 32 字节 `OsRng` → base64url | 90 天（滑动续期） | 全部端点（仅通过 `Authorization: Bearer` 传输，**严禁出现在 URL**） |
| 长期只读 API 令牌 | `mp_a_` | 同上 | 可选天数或永久 | 仅曲库/媒体/歌词/状态只读；**禁止** `/sessions`、`/tokens`、`/library/refresh`、`PATCH /settings` |
| **媒体只读短票** | `mp_m_` | `base64url(json{sid,epoch,exp}).base64url(HMAC-SHA256)` | 默认 **4 小时**（客户端剩 < 30m 自动静默续期） | **仅限** `GET/HEAD /tracks/{id}/stream` 与 `GET/HEAD /tracks/{id}/cover`；访问其他任何端点返回 `403 forbidden` |
| SSE 一次性票据 | `mp_t_` | 24 字节 `OsRng`，仅存内存 | 60 秒，**单次消费** | 仅限 `GET /api/v1/events?ticket=` |

关键防线：
- 数据库只保存 `mp_s_` / `mp_a_` 的 `SHA-256` 哈希，备份泄露无法还原令牌。
- `mp_m_` 虽通过短周期 HMAC 验签避免每次 Range 请求查库，但服务端在内存中维护一张轻量**活跃吊销集合 + 当前 `password_epoch`**（随吊销与改密码即时同步）：一旦对应 `session_id` 被吊销或管理员改密，所有已发出的 `mp_m_` 在**毫秒内全部作废**。
- `music-player-server` 首次启动在 `<data_dir>/secret.key` 生成 32 字节主密钥（权限 `0600`），专用于签发 `mp_m_` 短票（也可经环境变量注入）。

## 4. 密码存储与轮换

- **算法**：Argon2id（`m = 19456 KiB`、`t = 2`、`p = 1`，每盐 16 字节随机）。
- **禁止内置默认弱密码**：服务启动若未配置 `auth.password_hash`（配置文件或环境变量 `MUSIC_SERVER_AUTH__PASSWORD_HASH`），直接拒绝启动并提示运行 `music-player-server hash-password`。
- **一键轮换**：`music-player-server rotate-password` 更新哈希并递增 `kv.password_epoch`，旧设备令牌与旧媒体短票立刻全部失效。

## 5. 客户端凭据隔离

| 客户端 | 凭据保存方式 | 额外隔离 |
| --- | --- | --- |
| `music-player-web`（默认） | `localStorage["music.auth.v1"]`（含 `api_base` 绑定） | 严格 CSP（自动哈希脚本、零 `unsafe-inline`）+ Leptos 默认转义禁用 `inner_html`；`mp_m_` 仅驻留内存不落盘 |
| `music-player-web`（公共设备） | `sessionStorage["music.auth.v1"]` | 关闭标签页自动销毁，不写入曲库快照 |
| `music-player-win` | Windows 凭据管理器（`keyring`） | **WebView2 前端完全隔离，绝不持有任何令牌、不直连外网**；所有音频与封面请求均由 Rust 核心代发 |

## 6. 曲库文件系统安全沙箱

继承并强化现行 `server.py` 的目录访问隔离：
1. **严格只读原则**：服务端对 `music_dir`、`lyrics_dir`、`covers_dir` 仅做只读打开，systemd 部署同时启用 `ProtectSystem=strict` 与 `ReadOnlyPaths`。
2. **禁止路径穿越与符号链接逃逸**：
   - API 仅接受确定性 `TrackId`（`trk_<24 hex>`），不再直接把 URL 文件名拼接到磁盘路径；
   - 扫描器与文件读取器共用 `media::sandbox::resolve_under(root, rel_path)`：验证无 `..`/盘符/反斜杠，并且 `canonicalize()` 必须严格落在 `canonical_root` 子树内（`recursive = false` 时要求 `parent() == canonical_root`），任何指向目录外的符号链接均被静默跳过。
3. **只放行白名单音频与图片/歌词扩展名**：禁止通过 `/stream`、`/cover`、`/lyrics` 读取目录中意外混入的 `.txt`、`.env`、`.db` 等非媒体文件。

## 7. 传输安全、限流与日志脱敏

- **TLS**：生产强制经 Caddy 对外提供 HTTPS（TLS 1.2+，HSTS）。客户端向非 HTTPS 的公网地址登录时明确告警（仅放行 `localhost` / 私有局域网测试）。
- **CORS**：`music-player-server` 仅放行 `cors.allowed_origins` 显式白名单，禁止 `*`。
- **CSP**：`music-player-web-host` 按 [05-web §5](05-web.md) 下发严格 CSP。
- **日志脱敏**：
  - 使用 `Secret<T>` 包装密码、主密钥、会话令牌，`Debug`/`Display` 固定输出 `***`；
  - `TraceLayer` 与访问日志**强制脱敏 query 参数中的 `mt=` 和 `ticket=`**（记录为 `?mt=***` / `?ticket=***`），防止媒体短票和 SSE 票据进入 `journald` 或反代日志（Caddyfile 亦配置脱敏规则）。
- **防暴力破解**：按可信反代解析的真实 IP，5 分钟内登录失败 10 次触发锁定（5m → 10m → 20m → 40m → 60m）；全局登录限流 60 req/min 保护 Argon2id CPU。

## 8. 威胁模型速览

| 威胁 | 缓解措施 |
| --- | --- |
| 在线密码爆破 | Argon2id + IP 递增锁定 + 全局登录限流 + 禁止默认弱密码 |
| 长效令牌经 `<audio>` URL 泄露至历史/日志 | 长效 `mp_s_` 严禁进 URL；媒体拉取专用 4 小时只读 `mp_m_`，越权返回 403 且访问日志自动脱敏 |
| 设备丢失后被持续听歌或拉取曲库 | 在其他设备“设置 → 设备管理”一键吊销，旧 `mp_s_` 与其派生 `mp_m_` 立即失效并通过 SSE 强制停播登出 |
| 目录穿越 / 恶意符号链接读取 `/etc/passwd` | 接口仅认 `TrackId` + `canonicalize` 父目录边界强校验 + 扩展名白名单 + systemd `ReadOnlyPaths` |
| XSS 窃取浏览器 `localStorage` | 严格无 `unsafe-inline` CSP + Leptos 编译期转义 + 零第三方脚本/CDN |
| 畸形音频/恶意超大内嵌封面引发 OOM | `lofty` 读取上限与 `image` 解码像素上限（单图 ≤ 16MP / 20MB），超限安全跳过并回退默认封面 |
