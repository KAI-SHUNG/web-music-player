# music-player-shared

公共组件工作区，单向被 `music-player-server`、`music-player-web` 与 `music-player-win` 依赖，严禁反向依赖任何应用 crate。

- `crates/music-protocol`：跨端契约 DTO、ID、错误码、SSE 事件与纯校验（零 IO、轻依赖）
- `crates/music-core`：稳定随机队列、历史/前进栈、`up_next`、LRC 解析同步与 `NowPlayingProjector`（零 IO、零正则）
- `crates/music-client`（F03 落地）：类型化 HTTP 客户端与唯一 URL 构造
- `crates/music-ui`（F07 落地）：Leptos 跨端共享 UI 组件、窄 Trait 与 Lucide 内联图标
- `api/`：OpenAPI 契约与变更日志
- `assets/`：全局设计令牌与图标源文件
