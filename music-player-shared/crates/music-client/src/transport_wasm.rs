use crate::{ClientError, HttpRequest, HttpResponse, Transport};
use async_trait::async_trait;

#[derive(Debug, Clone, Default)]
pub struct WasmTransport;

#[cfg(target_arch = "wasm32")]
#[async_trait(?Send)]
impl Transport for WasmTransport {
    async fn send(&self, req: HttpRequest) -> Result<HttpResponse, ClientError> {
        use crate::HttpMethod;
        use gloo_net::http::RequestBuilder;

        let method = match req.method {
            HttpMethod::Get => gloo_net::http::Method::GET,
            HttpMethod::Post => gloo_net::http::Method::POST,
            HttpMethod::Put => gloo_net::http::Method::PUT,
            HttpMethod::Patch => gloo_net::http::Method::PATCH,
            HttpMethod::Delete => gloo_net::http::Method::DELETE,
        };

        let mut builder = RequestBuilder::new(&req.url).method(method);
        for (k, v) in &req.headers {
            builder = builder.header(k, v);
        }

        let built = if let Some(body) = req.body {
            builder
                .body(body)
                .map_err(|e| ClientError::Network(e.to_string()))?
        } else {
            builder
                .build()
                .map_err(|e| ClientError::Network(e.to_string()))?
        };

        let resp = built
            .send()
            .await
            .map_err(|e| ClientError::Network(e.to_string()))?;
        let status = resp.status();
        let mut headers = Vec::new();
        for key in ["retry-after", "etag", "x-library-id", "x-library-rev"] {
            if let Some(val) = resp.headers().get(key) {
                headers.push((key.to_string(), val));
            }
        }
        let body = resp
            .binary()
            .await
            .map_err(|e| ClientError::Network(e.to_string()))?;

        Ok(HttpResponse {
            status,
            headers,
            body,
        })
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[async_trait]
impl Transport for WasmTransport {
    async fn send(&self, _req: HttpRequest) -> Result<HttpResponse, ClientError> {
        Err(ClientError::Network(
            "WasmTransport is only available on wasm32 targets".to_string(),
        ))
    }
}
