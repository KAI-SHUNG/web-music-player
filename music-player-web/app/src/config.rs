use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct RuntimeConfig {
    pub api_base: String,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            api_base: "/api/v1".to_string(),
        }
    }
}

pub async fn load_runtime_config() -> RuntimeConfig {
    let Ok(resp) = gloo_net::http::Request::get("/config.json")
        .cache(web_sys::RequestCache::NoStore)
        .send()
        .await
    else {
        return RuntimeConfig::default();
    };
    if !resp.ok() {
        return RuntimeConfig::default();
    }
    resp.json::<RuntimeConfig>()
        .await
        .unwrap_or_else(|_| RuntimeConfig::default())
}
