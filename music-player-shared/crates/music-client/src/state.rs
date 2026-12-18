use crate::{ClientError, HttpMethod, MusicClient, Transport};
use music_protocol::{PlaybackStateDto, UpdatePlaybackStateRequest};

impl<T: Transport> MusicClient<T> {
    pub async fn get_state(&self) -> Result<Option<PlaybackStateDto>, ClientError> {
        match self
            .send_json::<(), PlaybackStateDto>(HttpMethod::Get, "/state", None, true)
            .await
        {
            Ok(state) => Ok(Some(state)),
            Err(ClientError::NotFound(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub async fn put_state(
        &self,
        req: &UpdatePlaybackStateRequest,
    ) -> Result<PlaybackStateDto, ClientError> {
        self.send_json(HttpMethod::Put, "/state", Some(req), true)
            .await
    }
}
