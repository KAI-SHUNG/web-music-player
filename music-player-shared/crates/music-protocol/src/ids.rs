use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;
use uuid::Uuid;

/// Deterministic track identifier derived from canonical relative POSIX path: `trk_<24 lowercase hex>`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(
    feature = "openapi",
    schema(value_type = String, example = "trk_8f1c9a02b3d4e5f6a7b8c9d0")
)]
pub struct TrackId(pub String);

impl TrackId {
    pub const PREFIX: &'static str = "trk_";
    pub const HEX_LEN: usize = 24;

    pub fn new_unchecked(raw: impl Into<String>) -> Self {
        Self(raw.into())
    }

    pub fn parse(raw: &str) -> Result<Self, TrackIdError> {
        if Self::is_valid_str(raw) {
            Ok(Self(raw.to_string()))
        } else {
            Err(TrackIdError)
        }
    }

    pub fn is_valid_str(raw: &str) -> bool {
        let Some(hex) = raw.strip_prefix(Self::PREFIX) else {
            return false;
        };
        hex.len() == Self::HEX_LEN
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }

    pub fn is_valid(&self) -> bool {
        Self::is_valid_str(&self.0)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for TrackId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for TrackId {
    type Err = TrackIdError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("invalid track id; expected trk_<24 lowercase hex>")]
pub struct TrackIdError;

/// Session or API token identifier (UUIDv7 on server).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(value_type = String, format = "uuid"))]
pub struct SessionId(pub Uuid);

impl SessionId {
    #[cfg(feature = "uuid-v7")]
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }

    pub fn from_uuid(uuid: Uuid) -> Self {
        Self(uuid)
    }

    pub fn as_uuid(&self) -> &Uuid {
        &self.0
    }
}

impl fmt::Display for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for SessionId {
    type Err = uuid::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Uuid::parse_str(s).map(Self)
    }
}

impl From<Uuid> for SessionId {
    fn from(value: Uuid) -> Self {
        Self(value)
    }
}

impl From<SessionId> for Uuid {
    fn from(value: SessionId) -> Self {
        value.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_track_id_format() {
        assert!(TrackId::parse("trk_0123456789abcdef01234567").is_ok());
        assert!(TrackId::parse("trk_0123456789ABCDEF01234567").is_err());
        assert!(TrackId::parse("trk_short").is_err());
        assert!(TrackId::parse("bad_0123456789abcdef01234567").is_err());
        assert!(TrackId::parse("trk_0123456789abcdef0123456g").is_err());
    }
}
