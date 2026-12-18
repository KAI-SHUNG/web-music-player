use crate::{ClientError, HttpMethod, MusicClient, Transport};
use music_protocol::{
    LyricResponse, RefreshSummary, Track, TrackId, TrackListResponse, TrackSort,
};

impl<T: Transport> MusicClient<T> {
    pub async fn list_tracks(
        &self,
        query: Option<&str>,
        sort: Option<TrackSort>,
    ) -> Result<TrackListResponse, ClientError> {
        let mut params = Vec::new();
        if let Some(q) = query.map(str::trim).filter(|q| !q.is_empty()) {
            params.push(format!("q={}", urlencoding::encode(q)));
        }
        if let Some(s) = sort {
            let s_str = match s {
                TrackSort::AddedAsc => "added_asc",
                TrackSort::NameAsc => "name_asc",
                TrackSort::TitleAsc => "title_asc",
                TrackSort::ArtistAsc => "artist_asc",
                TrackSort::MtimeDesc => "mtime_desc",
            };
            params.push(format!("sort={s_str}"));
        }
        let path = if params.is_empty() {
            "/tracks".to_string()
        } else {
            format!("/tracks?{}", params.join("&"))
        };
        self.send_json::<(), _>(HttpMethod::Get, &path, None, true)
            .await
    }

    pub async fn get_track(&self, id: &TrackId) -> Result<Track, ClientError> {
        let path = format!("/tracks/{}", urlencoding::encode(id.as_str()));
        self.send_json::<(), _>(HttpMethod::Get, &path, None, true)
            .await
    }

    pub async fn refresh_library(&self) -> Result<RefreshSummary, ClientError> {
        self.send_json::<(), _>(HttpMethod::Post, "/library/refresh", None, true)
            .await
    }

    pub async fn get_lyrics(&self, id: &TrackId) -> Result<LyricResponse, ClientError> {
        let path = format!("/tracks/{}/lyrics", urlencoding::encode(id.as_str()));
        self.send_json::<(), _>(HttpMethod::Get, &path, None, true)
            .await
    }
}
