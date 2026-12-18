# 11 · 部署与运维方案（含从现行 Python 版平滑迁移）

目标：在一台普通 Linux 服务器（1 核 512MB 内存即可）上快速部署，开放独立的网页端口与 API 端口，通过 Caddy 自动签发 HTTPS（满足 iOS 主屏幕 PWA 与 Media Session 的 HTTPS 前提），保证音乐目录严格只读并支持独立无感升级。

## 1. 端口与网络规划

### 方案 A：双子域 + 标准 443（强烈推荐，最适配 iOS PWA）

| 角色 | 对外地址 | 内部监听 | 进程 |
| --- | --- | --- | --- |
| 网页与 iOS PWA | `https://music.example.com` | `127.0.0.1:8080` | `music-player-web-host` |
| 统一 API / 音频流 / 封面 | `https://api.music.example.com` | `127.0.0.1:8081` | `music-player-server` |

### 方案 B：单域名或单端口部署（防火墙受限场景）

在 `music-player-web-host` 启用 `--api-proxy http://127.0.0.1:8081`（或在 Caddy 中将 `/api/*` 转发至 `:8081`、其余路径转发至 `:8080`）。网页与服务端仍保持两个完全独立的进程与二进制。

> [!IMPORTANT]
> **关于 iOS 添加到桌面与 HTTPS**：虽然纯局域网 HTTP 仍可在桌面浏览器测试，但 iOS Safari 对主屏幕 PWA（Service Worker + 稳定独立窗口 + Media Session 完整锁屏体验）**强烈要求有效 HTTPS**。建议在公网使用 Caddy 自动 Let's Encrypt 证书，或在纯内网使用 Caddy 内部 CA / Tailscale HTTPS。

## 2. Linux 目录与最小权限布局

```text
/usr/local/bin/
├── music-player-server          # 服务端单二进制
└── music-player-web-host        # 网页静态托管程序

/usr/local/share/music-player/
└── dist/                        # Trunk 构建的 Web 与 PWA 静态资源

/etc/music-player/               # root:musicplayer 0750
├── server.toml                  # 0640（含 Argon2id 密码哈希）
└── web.env                      # 0640（网页端口与 API_BASE）

/var/lib/music-player/           # musicplayer:musicplayer 0700（唯一可写目录）
├── music.db                     # SQLite 元数据索引与会话库（WAL）
├── secret.key                   # 0600，媒体短票 HMAC 主密钥
├── covers/                      # 96/256/512 封面缩略图缓存
└── backups/                     # 每日 SQLite 热备份

/srv/music/                      # ★ 你的音乐与 Lyrics/ 目录（服务仅拥有只读权限！）
```

创建专用低权限系统用户：

```bash
sudo useradd --system --no-create-home --shell /usr/sbin/nologin musicplayer
sudo install -d -o musicplayer -g musicplayer -m 0700 /var/lib/music-player
sudo install -d -o root -g musicplayer -m 0750 /etc/music-player
```

## 3. systemd 部署（双独立服务）

### 3.1 `music-player-server.service`

```ini
[Unit]
Description=MusicPlayer API, Streaming & Index Server
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=musicplayer
Group=musicplayer
ExecStart=/usr/local/bin/music-player-server serve --config /etc/music-player/server.toml
Restart=on-failure
RestartSec=3
TimeoutStopSec=15

# 最小权限沙箱：曲库强制只读，仅 data_dir 可写
NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ProtectHome=read-only
ReadOnlyPaths=/srv/music
ReadWritePaths=/var/lib/music-player
CapabilityBoundingSet=
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX

[Install]
WantedBy=multi-user.target
```

### 3.2 `music-player-web.service`

```ini
[Unit]
Description=MusicPlayer Web & iOS PWA Static Host
After=network-online.target

[Service]
Type=simple
User=musicplayer
Group=musicplayer
EnvironmentFile=/etc/music-player/web.env
ExecStart=/usr/local/bin/music-player-web-host
Restart=on-failure
RestartSec=3

NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ProtectHome=true
CapabilityBoundingSet=
RestrictAddressFamilies=AF_INET AF_INET6

[Install]
WantedBy=multi-user.target
```

`/etc/music-player/web.env` 示例：

```bash
MUSIC_WEB_BIND=127.0.0.1
MUSIC_WEB_PORT=8080
MUSIC_WEB_DIST=/usr/local/share/music-player/dist
MUSIC_WEB_API_BASE=https://api.music.example.com/api/v1
```

## 4. Caddy / Nginx 反向代理配置要点

### 4.1 Caddyfile（推荐）

```caddyfile
music.example.com {
    reverse_proxy 127.0.0.1:8080
}

api.music.example.com {
    # 关键：关闭缓冲保证 SSE 零延迟，同时不干扰 Range 音频分块流
    reverse_proxy 127.0.0.1:8081 {
        flush_interval -1
        header_up X-Forwarded-For {remote_host}
    }
    log {
        # 避免将媒体短票 mt 或 SSE ticket 写入访问日志
        format filter {
            fields {
                request>uri query {
                    replace mt REDACTED
                    replace ticket REDACTED
                }
            }
        }
    }
}
```

### 4.2 Nginx 关键指令

- `/api/v1/events`：`proxy_buffering off; proxy_cache off; proxy_read_timeout 3600s; proxy_http_version 1.1; proxy_set_header Connection "";`
- `/api/v1/tracks/*/stream`：`proxy_force_ranges on; proxy_buffering off;`（确保透传 iOS 的 `Range: bytes=0-1` 与 `206 Partial Content`）。

## 5. Docker Compose（独立容器）

```yaml
services:
  music-player-server:
    image: ghcr.io/<org>/music-player-server:1
    restart: unless-stopped
    volumes:
      - /srv/music:/srv/music:ro
      - ./data:/var/lib/music-player
      - ./server.toml:/etc/music-player/server.toml:ro
    ports:
      - "127.0.0.1:8081:8081"

  music-player-web:
    image: ghcr.io/<org>/music-player-web:1
    restart: unless-stopped
    environment:
      MUSIC_WEB_BIND: "0.0.0.0"
      MUSIC_WEB_PORT: "8080"
      MUSIC_WEB_API_BASE: "https://api.music.example.com/api/v1"
    ports:
      - "127.0.0.1:8080:8080"

  caddy:
    image: caddy:2-alpine
    restart: unless-stopped
    ports:
      - "80:80"
      - "443:443"
    volumes:
      - ./Caddyfile:/etc/caddy/Caddyfile:ro
      - caddy_data:/data
      - caddy_config:/config

volumes:
  caddy_data:
  caddy_config:
```

## 6. 从现行 Python `server.py` 平滑迁移指南

现有用户无需改动音乐目录结构即可无缝切换到 Rust 新版：

1. **曲库与歌词目录 100% 兼容**：直接将 `server.toml` 的 `library.music_dir` 指向你现有的 MP3 文件夹、`lyrics_dir` 保持默认 `<music_dir>/Lyrics`、`recursive = false`；原有所有 `.mp3` 与 `.lrc`（含 UTF-8 / GB18030 / 前缀匹配命名）零改动直接识别。
2. **密码迁移**：旧版使用 PBKDF2 哈希，新版出于安全升级为 Argon2id；部署时执行一次 `music-player-server hash-password` 生成新哈希填入 `server.toml`。
3. **并存灰度切换**：可先停用旧 `music-player.service`（或在新端口并行试跑），验证新 Web、iOS 主屏幕 PWA 与 Windows 客户端均正常后，再将反代切到新版端口。
4. **回滚安全**：因为新版对音乐目录严格只读，任何时候停掉新版重启旧 `server.py` 都零数据风险。

## 7. 备份、独立升级与排查

根目录的 `update.sh` 用于已安装 Rust 版两项 systemd 服务的主机。脚本快进拉取当前分支，构建并安装二进制与 Web 资源，再重启服务并检查 `/api/v1/readyz` 和 `/config.json`。通过 `MUSIC_PLAYER_SERVER_URL` 和 `MUSIC_PLAYER_WEB_URL` 指定探活基址。

Kaishung 通过 iStoreOS 的 Nginx 在 `https://tool.waterdr1p.com` 终止 TLS。网页转发到 `192.168.100.203:8000`，`/api/` 保留原路径转发到 `192.168.100.203:18081`。`MUSIC_WEB_API_BASE` 使用同源 `/api/v1`，API 转发关闭缓冲与缓存，并关闭该路径的请求日志以避免写入短票。升级命令如下。

```bash
MUSIC_PLAYER_SERVER_URL=http://192.168.100.203:18081 \
MUSIC_PLAYER_WEB_URL=http://192.168.100.203:8000 \
./update.sh
```

- **备份**：仅需备份 `/var/lib/music-player/backups/`（每日自动热备 `music.db`）；`covers/` 与曲库索引本身皆可从只读音乐目录随时无损重建。
- **独立升级**：
  - 升级服务端：替换 `music-player-server` 并重启，中断 < 2 秒，在线客户端 SSE 自动重连、播放缓冲不中断；
  - 升级网页端：替换 `music-player-web-host` 并重启，API 零影响；
  - 升级 Windows 端：运行新版本 NSIS 安装包覆盖安装，自动保留凭据管理器令牌与 `settings.toml`。
- **监控探活**：`GET /api/v1/healthz`（进程存活）、`GET /api/v1/readyz`（SQLite + 音乐目录可读检查）。
