use crate::{ClientError, HttpMethod, MusicClient, Transport};
use music_protocol::{
    CreateTokenRequest, CreateTokenResponse, LoginRequest, LoginResponse, MediaTokenResponse,
    RenameSessionRequest, SessionId, SessionInfo, SessionListResponse,
};

impl<T: Transport> MusicClient<T> {
    pub async fn login(&self, req: &LoginRequest) -> Result<LoginResponse, ClientError> {
        self.send_json(HttpMethod::Post, "/auth/login", Some(req), false)
            .await
    }

    pub async fn session(&self) -> Result<SessionInfo, ClientError> {
        self.send_json::<(), _>(HttpMethod::Get, "/auth/session", None, true)
            .await
    }

    pub async fn logout(&self) -> Result<(), ClientError> {
        self.send_empty(HttpMethod::Post, "/auth/logout", true)
            .await
    }

    pub async fn issue_media_token(&self) -> Result<MediaTokenResponse, ClientError> {
        self.send_json::<(), _>(HttpMethod::Post, "/media/token", None, true)
            .await
    }

    pub async fn list_sessions(&self) -> Result<SessionListResponse, ClientError> {
        self.send_json::<(), _>(HttpMethod::Get, "/sessions", None, true)
            .await
    }

    pub async fn rename_session(
        &self,
        id: SessionId,
        req: &RenameSessionRequest,
    ) -> Result<SessionInfo, ClientError> {
        self.send_json(
            HttpMethod::Patch,
            &format!("/sessions/{id}"),
            Some(req),
            true,
        )
        .await
    }

    pub async fn revoke_session(&self, id: SessionId) -> Result<(), ClientError> {
        self.send_empty(HttpMethod::Delete, &format!("/sessions/{id}"), true)
            .await
    }

    pub async fn create_token(
        &self,
        req: &CreateTokenRequest,
    ) -> Result<CreateTokenResponse, ClientError> {
        self.send_json(HttpMethod::Post, "/tokens", Some(req), true)
            .await
    }
}
