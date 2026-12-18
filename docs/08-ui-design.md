# 08 · UI 设计规范

界面视觉严格继承现行 `music-player/index.html` 的**浅色冷静画布 + 纯白卡片 + `#1875ea` 蓝控 + 克制留白 + 动态递进歌词**风格，补齐**专辑封面展示**与**浅色/深色/跟随系统三档主题**，并通过 `music-player-shared/assets/styles/tokens.css` 与 `music-ui` 复用到桌面网页、iOS 主屏幕 PWA 与 Windows 桌面端。

## 1. 视觉基因传承

| 视觉元素 | 现行基准值 | 改造后规范 |
| --- | --- | --- |
| 页面画布 | 浅色 `#F1F2F8`、暗色预留 `#010101` | 浅色 `#F1F2F8`、深色 `#0F141C`（移动端纯黑省电可选 `#010101`） |
| 卡片表面 | `#FFFFFF`、`radius: 14px`、柔和边框/无重阴影 | 浅色 `#FFFFFF` + `1px solid #E5E9EF`；深色 `#181F2A` + `1px solid #263142` |
| 主题蓝 | `#1875EA`（悬停 `#0962D2`、高亮文 `#1162CE`、浅蓝底 `#EDF4FF`、浅蓝描边 `#91BAFF`） | 播放主按钮、进度条、音量条、当前歌词高亮、待播激活态、焦点环 |
| 文字层级 | 主文 `#263449`、正文 `#334155`、次文 `#36516F`、辅助 `#687588` | 严格区分歌名、歌手/专辑、歌词非活跃行与状态提示 |
| 封面 / 唱片 | `58×58` 浅蓝底旋转黑胶 SVG | 有专辑封面时展示 `64×64` 圆角封面图（移动端可点击展开大图）；无封面时优雅回退为旋转黑胶 SVG（跟随实际播放状态旋转，尊重 `prefers-reduced-motion`） |
| 歌词强调 | 当前行 `+4px`（`#1162CE` 加粗）、紧邻上下行 `+1px`、其余 `0px` | 完整保留 `--lyric-emphasis` 渐变字号模型与 420ms 三次缓入缓出滚动 |
| 错误警示色 | `#B54545` | 登录失败、音频读取失败提示 |
| 图标 | Lucide 线框 SVG（`stroke-width: 1.8`，内联无 CDN） | 统一收口至 `music-ui::icons`，保留 `THIRD_PARTY_NOTICES.md` |
| 字体 | `system-ui, -apple-system, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif` | 零外部字体下载；时间进度统一 `font-variant-numeric: tabular-nums` |

## 2. 设计令牌（`music-player-shared/assets/styles/tokens.css`）

```css
:root {
  color-scheme: light dark;

  /* 浅色默认（继承现行 index.html） */
  --bg-canvas: #f1f2f8;
  --bg-card: #ffffff;
  --bg-input: #f8fafc;
  --bg-hover: #f5f8fc;
  --bg-subtle: #f3f7fc;
  --bg-accent-soft: #edf4ff;
  --bg-track-rail: #dde5ef;

  --text-primary: #263449;
  --text-body: #334155;
  --text-secondary: #36516f;
  --text-muted: #687588;
  --text-accent: #1162ce;
  --text-danger: #b54545;

  --accent: #1875ea;
  --accent-hover: #0962d2;
  --accent-ring: #91baff;

  --border-card: #e5e9ef;
  --border-control: #dce3ed;
  --border-control-hover: #afc6e3;
  --border-divider: #edf0f4;
  --border-row: #f0f2f6;

  /* 圆角与阴影 */
  --radius-card: 14px;
  --radius-cover: 12px;
  --radius-control: 8px;
  --radius-row: 7px;
  --radius-pill: 999px;
  --shadow-card: 0 4px 18px #22304a06;
  --shadow-popover: 0 6px 22px #22304a16;

  /* 尺寸与动效 */
  --control-min-h: 42px;
  --touch-min: 44px;
  --input-min-h: 46px;
  --ease-out: cubic-bezier(.2, .8, .2, 1);
  --dur-fast: 140ms;
}

:root[data-theme="dark"] {
  color-scheme: dark;
  --bg-canvas: #0f141c;
  --bg-card: #181f2a;
  --bg-input: #121822;
  --bg-hover: #1f2836;
  --bg-subtle: #1b2432;
  --bg-accent-soft: #1a2d4a;
  --bg-track-rail: #2b3749;

  --text-primary: #eef2f7;
  --text-body: #d3dbe6;
  --text-secondary: #a7b5c8;
  --text-muted: #8292a8;
  --text-accent: #5ba4ff;
  --text-danger: #f06a6a;

  --accent: #2f89f8;
  --accent-hover: #4c9bff;
  --accent-ring: #2f89f880;

  --border-card: #263142;
  --border-control: #2e3b4e;
  --border-control-hover: #465b78;
  --border-divider: #222c3c;
  --border-row: #202a38;

  --shadow-card: 0 4px 18px #00000038;
  --shadow-popover: 0 8px 26px #00000059;
}

@media (prefers-color-scheme: dark) {
  :root:not([data-theme="light"]) {
    color-scheme: dark;
    --bg-canvas: #0f141c;
    --bg-card: #181f2a;
    --bg-input: #121822;
    --bg-hover: #1f2836;
    --bg-subtle: #1b2432;
    --bg-accent-soft: #1a2d4a;
    --bg-track-rail: #2b3749;
    --text-primary: #eef2f7;
    --text-body: #d3dbe6;
    --text-secondary: #a7b5c8;
    --text-muted: #8292a8;
    --text-accent: #5ba4ff;
    --text-danger: #f06a6a;
    --accent: #2f89f8;
    --accent-hover: #4c9bff;
    --accent-ring: #2f89f880;
    --border-card: #263142;
    --border-control: #2e3b4e;
    --border-control-hover: #465b78;
    --border-divider: #222c3c;
    --border-row: #202a38;
    --shadow-card: 0 4px 18px #00000038;
    --shadow-popover: 0 8px 26px #00000059;
  }
}

/* Windows 迷你浮窗与紧凑列表密度 */
.density-compact {
  --bg-card: rgba(255, 255, 255, var(--panel-alpha, 0.90));
  --control-min-h: 34px;
  --input-min-h: 36px;
}
:root[data-theme="dark"] .density-compact {
  --bg-card: rgba(24, 31, 42, var(--panel-alpha, 0.88));
}
```

### 暗色模式行为规范

- 三档切换：`跟随系统（默认）` / `浅色` / `深色`，按设备保存在本地偏好。
- Web 端 `index.html` `<head>` 内置同步主题脚本提前写入 `html[data-theme]`（哈希由 `music-player-web-host` 自动加入 CSP），彻底消除暗色首屏闪白，并同步更新 `<meta name="theme-color">`（浅色 `#f1f2f8` / 深色 `#0f141c`）。

## 3. 核心页面线框图

### 3.1 登录卡片（Web & Windows 共用 `music-ui::<LoginCard/>`）

```text
                ┌──────────────────────────────────┐
                │  ┌────┐                          │
                │  │ 🔒 │  (44×44 #edf4ff 圆角块)  │
                │  └────┘                          │
                │  登录听歌                        │
                │  输入访问密码，开启你的音乐。      │
                │                                  │
                │  [Windows 端槽位：服务器地址]     │
                │  访问密码                        │
                │  ┌────────────────────────────┐  │
                │  │ ••••••••••••               │  │
                │  └────────────────────────────┘  │
                │  [ ] 这是公共设备（关闭后清除）   │  ← Web 端槽位
                │  ┌────────────────────────────┐  │
                │  │            登录            │  │
                │  └────────────────────────────┘  │
                │  (错误提示区，#b54545，预留高度)  │
                └──────────────────────────────────┘
```

### 3.2 桌面 Web 主界面（单列卡片，`max-width: 850px` 居中）

```text
┌──────────────────────────────────────────────────────┐
│ MusicPlayer                                [⚙] [退出] │  ← 顶栏在卡片外
├──────────────────────────────────────────────────────┤
│ ┌──────────────────────────────────────────────────┐ │
│ │ ┌──────┐  晴天                                   │ │
│ │ │ 专辑 │  周杰伦 · 叶惠美                        │ │  ← 有封面显图，无封面显旋转黑胶
│ │ │ 封面 │                                         │ │
│ │ └──────┘                                         │ │
│ │  1:12 ━━━━━━●──────────────────────────── 4:29   │ │
│ │  [⏮]  [ ⏸ ]  [⏭]                      [🔊] [🔀] │ │  ← 音量悬停浮窗；顺序/随机/单曲循环
│ │  待播 2 首 · 下一首：七里香                       │ │
│ │ ──────────────────────────────────────────────── │ │
│ │             从前从前 有个人爱你很久 (+1px)        │ │
│ │          故事的小黄花 从出生那年就飘着 (+4px 蓝)  │ │  ← 180px 隐藏滚动条
│ │             童年的荡秋千 随记忆一直晃到现在 (+1px)│ │    420ms 缓动 + 3s 手动让权
│ └──────────────────────────────────────────────────┘ │
│ ┌──────────────────────────────────────────────────┐ │
│ │ 搜索歌曲                                         │ │
│ │ ┌──────────────────────────────────────────────┐ │ │
│ │ │ 输入歌名、歌手或专辑                          │ │ │
│ │ └──────────────────────────────────────────────┘ │ │
│ └──────────────────────────────────────────────────┘ │
│ ┌──────────────────────────────────────────────────┐ │
│ │ 歌曲列表 · 共 428 首 · 随机播放        [刷新列表] │ │
│ │ ▸ 全部歌曲（默认收起）                            │ │
│ │   [封面] 晴天 · 周杰伦        已选择  [取消待播]  │ │
│ │   [封面] 七里香 · 周杰伦        播放  [下一首播放]│ │
│ └──────────────────────────────────────────────────┘ │
└──────────────────────────────────────────────────────┘
```

### 3.3 iOS / 移动端主屏幕 PWA 布局（`< 640px`）

```text
┌──────────────────────────────┐  ← safe-area-inset-top
│ MusicPlayer       [⚙] [退出] │
├──────────────────────────────┤
│ ┌──────────────────────────┐ │
│ │  ┌────┐  晴天            │ │  ← 56×56 封面（点封面可切换大图视图）
│ │  │封面│  周杰伦 · 叶惠美 │ │
│ │  └────┘                  │ │
│ │ 1:12 ━━━━●───────── 4:29 │ │
│ │ [⏮]   [ ⏸ ]   [⏭]  [🔀] │ │  ← 按钮 ≥ 44×44；iOS 系统接管音量时折叠/提示
│ │ 待播 1 首 · 下一首：稻香 │ │
│ │ ──────────────────────── │ │
│ │      前一句歌词 (+1px)   │ │
│ │   当前高亮歌词 (+4px 蓝) │ │  ← 原生触摸滚动 + 停止 3s 后自动居中
│ │      下一句歌词 (+1px)   │ │
│ └──────────────────────────┘ │
│ ┌──────────────────────────┐ │
│ │ 搜索歌曲                  │ │
│ │ [输入歌名、歌手或专辑   ] │ │  ← font-size: 16px 防 Safari 缩放
│ └──────────────────────────┘ │
│ ┌──────────────────────────┐ │
│ │ 歌曲列表 (428)    [刷新] │ │
│ │ ▸ 全部歌曲                │ │
│ └──────────────────────────┘ │
└──────────────────────────────┘  ← safe-area-inset-bottom
```

### 3.4 Windows 桌面端（主窗口 + 透明悬浮歌词窗）

- **主窗口（`main`）**：与桌面 Web 共用 `music-ui` 卡片与列表，宽屏（≥ 860px）支持左右分栏（左：封面/控制/大歌词区；右：搜索与歌曲列表），窄屏自动退回单列，顶部增加“桌面歌词开关”和“设置”入口。
- **桌面悬浮歌词窗（`lyrics`）**：

```text
  ╭──────────────────────────────────────────────────────╮ ← 解锁悬停可见半透明背景
  │               [⏮]  [⏸]  [⏭]  [🔒锁定穿透]  [×]      │ ← 锁定后整栏隐藏，鼠标穿透
  │          故事的小黄花 从出生那年就飘着               │ ← 24px 粗体 + 柔影描边
  │            Little yellow flower of the story         │ ← 可选翻译副行 15px
  ╰──────────────────────────────────────────────────────╯
```

## 4. 歌词交互与动效规格

完整继承现行 `index.html` 的细腻手感：
- **隐藏滚动条**：`scrollbar-width: none` + `::-webkit-scrollbar { display: none }`，保持视觉纯粹。
- **自动跟随缓动**：使用 `requestAnimationFrame` 驱动 **420ms 三次缓入缓出**（`cubic ease-in-out`），不依赖各浏览器差异巨大的原生 `smooth` 滚动。
- **手动滚动让权**：监听 `wheel`、`touchstart`/`touchmove`、`pointerdown` 与方向键，一旦检测到用户手动浏览歌词，立即取消动画并保持 **3000ms** 不抢占滚动条，保留 100% 原生触摸/滚轮惯性；停止操作 3 秒后平缓回到当前句。
- **减动效支持**：`@media (prefers-reduced-motion: reduce)` 下直接定位滚动、停止唱片旋转动画。

## 5. 无障碍与对比度

- 焦点环统一 `outline: 2px solid var(--accent); outline-offset: 2px`。
- 歌名变更 `aria-live="polite"`、进度条实时同步 `aria-valuetext`（`1:12 / 4:29`）、播放/暂停与模式按钮实时同步 `aria-label` 与 `aria-pressed`、待播按钮完整播报曲名。
- 浅色与深色两套令牌的文字与背景对比度均满足 WCAG AA（正文 ≥ 7:1，辅助文字 ≥ 4.6:1）。
