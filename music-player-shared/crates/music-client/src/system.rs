use crate::{ClientError, HttpMethod, MusicClient, Transport};
use music_protocol::{MetaResponse, PatchServerSettings, ServerSettings, SseTicketResponse};

impl<T: Transport> MusicClient<T> {
    pub async fn meta(&self) -> Result<MetaResponse, ClientError> {
        self.send_json::<(), _>(HttpMethod::Get, "/meta", None, false)
            .await
    }

    pub async fn events_ticket(&self) -> Result<SseTicketResponse, ClientError> {
        self.send_json::<(), _>(HttpMethod::Post, "/events/ticket", None, true)
            .await
    }

    pub async fn get_settings(&self) -> Result<ServerSettings, ClientError> {
        self.send_json::<(), _>(HttpMethod::Get, "/settings", None, true)
            .await
    }

    pub async fn patch_settings(
        &self,
        req: &PatchServerSettings,
    ) -> Result<ServerSettings, ClientError> {
        self.send_json(HttpMethod::Patch, "/settings", Some(req), true)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HttpRequest, HttpResponse};
    use async_trait::async_trait;
    use music_protocol::{ErrorCode, ErrorEnvelope};
    use std::sync::{Arc, Mutex};

    #[derive(Clone)]
    struct MockTransport {
        last_req: Arc<Mutex<Option<HttpRequest>>>,
        next_resp: HttpResponse,
    }

    #[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
    #[cfg_attr(not(target_arch = "wasm32"), async_trait)]
    impl Transport for MockTransport {
        async fn send(&self, req: HttpRequest) -> Result<HttpResponse, ClientError> {
            *self.last_req.lock().unwrap() = Some(req);
            Ok(self.next_resp.clone())
        }
    }

    fn block_on<F: std::future::Future>(fut: F) -> F::Output {
        use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};
        fn noop(_: *const ()) {}
        fn clone(p: *const ()) -> RawWaker {
            RawWaker::new(p, &VTABLE)
        }
        static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, noop, noop, noop);
        let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
        let mut cx = Context::from_waker(&waker);
        let mut fut = std::pin::pin!(fut);
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(v) => v,
            Poll::Pending => panic!("MockTransport future unexpectedly pending"),
        }
    }

    #[test]
    fn attaches_bearer_header_and_maps_rate_limit_and_lyrics_not_found() {
        let last_req = Arc::new(Mutex::new(None));
        let transport = MockTransport {
            last_req: last_req.clone(),
            next_resp: HttpResponse {
                status: 429,
                headers: vec![("Retry-After".into(), "45".into())],
                body: Vec::new(),
            },
        };
        let client = MusicClient::new("https://api.music.example.com", transport)
            .with_token("mp_s_secret");

        let err = block_on(client.events_ticket()).unwrap_err();
        assert_eq!(err, ClientError::RateLimited(45));

        let sent = last_req.lock().unwrap().clone().unwrap();
        assert_eq!(sent.url, "https://api.music.example.com/api/v1/events/ticket");
        assert!(sent
            .headers
            .iter()
            .any(|(k, v)| k == "Authorization" && v == "Bearer mp_s_secret"));

        let env = ErrorEnvelope::new(ErrorCode::LyricsNotFound, "no lyrics");
        let transport_404 = MockTransport {
            last_req: last_req.clone(),
            next_resp: HttpResponse {
                status: 404,
                headers: vec![],
                body: serde_json::to_vec(&env).unwrap(),
            },
        };
        let client_404 = MusicClient::new("https://api.music.example.com/api/v1", transport_404);
        let id = music_protocol::TrackId::parse("trk_0123456789abcdef01234567").unwrap();
        assert_eq!(
            block_on(client_404.get_lyrics(&id)).unwrap_err(),
            ClientError::NotFound(ErrorCode::LyricsNotFound)
        );
    }
}
