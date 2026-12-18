use crate::{
    CreateTokenRequest, DeviceKind, LoginRequest, RenameSessionRequest, UpdatePlaybackStateRequest,
    ValidationError,
};

pub const MAX_PASSWORD_BYTES: usize = 1024;
pub const MAX_DEVICE_NAME_CHARS: usize = 64;
pub const MAX_PLATFORM_CHARS: usize = 64;
pub const MAX_UP_NEXT_ITEMS: usize = 200;
pub const MAX_TOKEN_EXPIRES_DAYS: u32 = 3650;

pub fn validate_login_request(req: &LoginRequest) -> Result<(), ValidationError> {
    if req.password.is_empty() {
        return Err(ValidationError::new("password", "required", "请输入访问密码"));
    }
    if req.password.len() > MAX_PASSWORD_BYTES {
        return Err(ValidationError::new(
            "password",
            "too_long",
            "密码长度超出限制",
        ));
    }
    if req.device.kind == DeviceKind::Api {
        return Err(ValidationError::new(
            "device.kind",
            "invalid",
            "登录设备类型不能为 api",
        ));
    }
    validate_device_name(&req.device.name, "device.name")?;
    if let Some(platform) = &req.device.platform {
        if platform.chars().count() > MAX_PLATFORM_CHARS {
            return Err(ValidationError::new(
                "device.platform",
                "too_long",
                "设备平台名称过长",
            ));
        }
    }
    Ok(())
}

pub fn validate_device_name(name: &str, field: &'static str) -> Result<(), ValidationError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(ValidationError::new(field, "required", "设备名称不能为空"));
    }
    if trimmed.chars().count() > MAX_DEVICE_NAME_CHARS {
        return Err(ValidationError::new(field, "too_long", "设备名称过长"));
    }
    Ok(())
}

pub fn validate_rename_session(req: &RenameSessionRequest) -> Result<(), ValidationError> {
    validate_device_name(&req.name, "name")
}

pub fn validate_create_token(req: &CreateTokenRequest) -> Result<(), ValidationError> {
    validate_device_name(&req.name, "name")?;
    if let Some(days) = req.expires_in_days {
        if days == 0 || days > MAX_TOKEN_EXPIRES_DAYS {
            return Err(ValidationError::new(
                "expires_in_days",
                "out_of_range",
                "令牌有效天数必须在 1 到 3650 之间",
            ));
        }
    }
    Ok(())
}

pub fn validate_update_playback_state(
    req: &UpdatePlaybackStateRequest,
) -> Result<(), ValidationError> {
    if req.library_id.trim().is_empty() || req.library_id.len() > 64 {
        return Err(ValidationError::new(
            "library_id",
            "invalid",
            "曲库标识无效",
        ));
    }
    if !req.position_secs.is_finite() || req.position_secs < 0.0 {
        return Err(ValidationError::new(
            "position_secs",
            "invalid",
            "播放进度必须为非负有限数",
        ));
    }
    if let Some(id) = &req.current_track_id {
        if !id.is_valid() {
            return Err(ValidationError::new(
                "current_track_id",
                "invalid",
                "当前曲目 ID 格式非法",
            ));
        }
    }
    if req.up_next.len() > MAX_UP_NEXT_ITEMS {
        return Err(ValidationError::new(
            "up_next",
            "too_many",
            "待播队列数量超出上限",
        ));
    }
    for id in &req.up_next {
        if !id.is_valid() {
            return Err(ValidationError::new(
                "up_next",
                "invalid",
                "待播队列包含非法曲目 ID",
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DeviceInfo, PlaybackMode, TrackId};

    #[test]
    fn validates_login_and_rejects_api_kind() {
        let ok = LoginRequest {
            password: "secret".into(),
            device: DeviceInfo {
                name: "iPhone PWA".into(),
                kind: DeviceKind::Web,
                platform: Some("iOS 19".into()),
            },
        };
        assert!(validate_login_request(&ok).is_ok());

        let bad_kind = LoginRequest {
            device: DeviceInfo {
                kind: DeviceKind::Api,
                ..ok.device.clone()
            },
            ..ok
        };
        assert_eq!(
            validate_login_request(&bad_kind).unwrap_err().field,
            "device.kind"
        );
    }

    #[test]
    fn validates_playback_state_and_rejects_nan_or_bad_track_id() {
        let valid_id = TrackId::parse("trk_0123456789abcdef01234567").unwrap();
        let req = UpdatePlaybackStateRequest {
            library_id: "9f86d081884c7d659a2f".into(),
            current_track_id: Some(valid_id.clone()),
            position_secs: 42.5,
            mode: PlaybackMode::Shuffle,
            up_next: vec![valid_id],
        };
        assert!(validate_update_playback_state(&req).is_ok());

        let bad_pos = UpdatePlaybackStateRequest {
            position_secs: f64::NAN,
            ..req.clone()
        };
        assert!(validate_update_playback_state(&bad_pos).is_err());

        let bad_id = UpdatePlaybackStateRequest {
            current_track_id: Some(TrackId::new_unchecked("bad")),
            ..req
        };
        assert!(validate_update_playback_state(&bad_id).is_err());
    }

    #[test]
    fn response_dtos_ignore_unknown_fields_for_forward_compatibility() {
        let json = r#"{
            "library_id": "abc",
            "library_rev": 3,
            "total": 0,
            "tracks": [],
            "future_server_field": true
        }"#;
        let parsed: crate::TrackListResponse = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.library_rev, 3);
    }
}
