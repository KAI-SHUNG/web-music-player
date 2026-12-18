use music_protocol::{CoverSize, TrackId};

/// Single authoritative URL constructor for `/api/v1`, audio stream, cover art, and SSE.
/// Clients MUST NOT manually strip or concatenate `/api/v1` anywhere else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiUrls {
    api_base: String,
}

impl ApiUrls {
    /// Accepts either an origin (`https://api.music.example.com`) or a full `/api/v1` base
    /// (`https://api.music.example.com/api/v1` or `/api/v1`) and normalizes to `<prefix>/api/v1`.
    pub fn new(raw: &str) -> Self {
        let trimmed = raw.trim().trim_end_matches('/');
        let api_base = if trimmed.ends_with("/api/v1") {
            trimmed.to_string()
        } else if trimmed.is_empty() {
            "/api/v1".to_string()
        } else {
            format!("{trimmed}/api/v1")
        };
        Self { api_base }
    }

    pub fn api_base(&self) -> &str {
        &self.api_base
    }

    pub fn endpoint(&self, path: &str) -> String {
        let suffix = if path.starts_with('/') {
            path.to_string()
        } else {
            format!("/{path}")
        };
        format!("{}{}", self.api_base, suffix)
    }

    /// Audio stream URL with short-lived scoped media token (`mt`).
    pub fn stream_url(&self, track_id: &TrackId, media_token: &str) -> String {
        format!(
            "{}/tracks/{}/stream?mt={}",
            self.api_base,
            urlencoding::encode(track_id.as_str()),
            urlencoding::encode(media_token)
        )
    }

    /// Audio stream URL without query token (for native clients using `Authorization: Bearer`).
    pub fn stream_url_bearer(&self, track_id: &TrackId) -> String {
        format!(
            "{}/tracks/{}/stream",
            self.api_base,
            urlencoding::encode(track_id.as_str())
        )
    }

    /// Cover artwork URL (`size` + optional cache-busting `v=cover_hash` + `mt`).
    pub fn cover_url(
        &self,
        track_id: &TrackId,
        size: CoverSize,
        cover_hash: Option<&str>,
        media_token: &str,
    ) -> String {
        let mut url = format!(
            "{}/tracks/{}/cover?size={}",
            self.api_base,
            urlencoding::encode(track_id.as_str()),
            size.px()
        );
        if let Some(hash) = cover_hash.filter(|h| !h.is_empty()) {
            url.push_str("&v=");
            url.push_str(&urlencoding::encode(hash));
        }
        url.push_str("&mt=");
        url.push_str(&urlencoding::encode(media_token));
        url
    }

    /// Cover artwork URL without query token (for native clients using `Authorization: Bearer`).
    pub fn cover_url_bearer(
        &self,
        track_id: &TrackId,
        size: CoverSize,
        cover_hash: Option<&str>,
    ) -> String {
        let mut url = format!(
            "{}/tracks/{}/cover?size={}",
            self.api_base,
            urlencoding::encode(track_id.as_str()),
            size.px()
        );
        if let Some(hash) = cover_hash.filter(|h| !h.is_empty()) {
            url.push_str("&v=");
            url.push_str(&urlencoding::encode(hash));
        }
        url
    }

    /// SSE URL with one-time ticket (for browser `EventSource`).
    pub fn events_url(&self, ticket: &str) -> String {
        format!(
            "{}/events?ticket={}",
            self.api_base,
            urlencoding::encode(ticket)
        )
    }

    /// SSE URL for native clients using `Authorization: Bearer`.
    pub fn events_url_bearer(&self) -> String {
        format!("{}/events", self.api_base)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_origin_or_api_v1_bases() {
        assert_eq!(
            ApiUrls::new("https://api.music.example.com/").api_base(),
            "https://api.music.example.com/api/v1"
        );
        assert_eq!(
            ApiUrls::new("https://api.music.example.com/api/v1/").api_base(),
            "https://api.music.example.com/api/v1"
        );
        assert_eq!(ApiUrls::new("/api/v1").api_base(), "/api/v1");
        assert_eq!(ApiUrls::new("").api_base(), "/api/v1");
    }

    #[test]
    fn constructs_stream_cover_and_events_urls() {
        let urls = ApiUrls::new("https://api.music.example.com/api/v1");
        let id = TrackId::parse("trk_0123456789abcdef01234567").unwrap();

        assert_eq!(
            urls.stream_url(&id, "mp_m_abc+1"),
            "https://api.music.example.com/api/v1/tracks/trk_0123456789abcdef01234567/stream?mt=mp_m_abc%2B1"
        );
        assert_eq!(
            urls.cover_url(&id, CoverSize::Large, Some("a1b2c3"), "mp_m_tok"),
            "https://api.music.example.com/api/v1/tracks/trk_0123456789abcdef01234567/cover?size=512&v=a1b2c3&mt=mp_m_tok"
        );
        assert_eq!(
            urls.events_url("mp_t_xyz"),
            "https://api.music.example.com/api/v1/events?ticket=mp_t_xyz"
        );
    }
}
