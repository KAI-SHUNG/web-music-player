use clap::Parser;
use std::path::PathBuf;

#[derive(Debug, Clone, Parser)]
#[command(name = "music-player-web-host", version, about = "MusicPlayer static web & PWA host")]
pub struct HostConfig {
    #[arg(long, env = "MUSIC_WEB_BIND", default_value = "127.0.0.1")]
    pub bind: String,

    #[arg(long, env = "MUSIC_WEB_PORT", default_value_t = 8080)]
    pub port: u16,

    #[arg(long, env = "MUSIC_WEB_DIST", default_value = "./dist")]
    pub dist: PathBuf,

    #[arg(long, env = "MUSIC_WEB_API_BASE", default_value = "/api/v1")]
    pub api_base: String,

    #[arg(long, env = "MUSIC_WEB_API_PROXY")]
    pub api_proxy: Option<String>,

    #[arg(long, env = "MUSIC_WEB_APP_NAME", default_value = "MusicPlayer")]
    pub app_name: String,

    #[arg(long, env = "MUSIC_WEB_CSP_CONNECT_EXTRA")]
    pub csp_connect_extra: Option<String>,
}

impl HostConfig {
    pub fn effective_api_base(&self) -> String {
        if self.api_proxy.is_some() {
            "/api/v1".to_string()
        } else {
            self.api_base.clone()
        }
    }
}
