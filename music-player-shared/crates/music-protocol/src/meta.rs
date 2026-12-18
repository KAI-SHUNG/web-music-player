use crate::{AudioFormat, Timestamp};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct MinClientVersions {
    pub web: String,
    pub win: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct MetaResponse {
    pub name: String,
    pub server_version: String,
    pub api_version: u32,
    pub min_client_version: MinClientVersions,
    pub features: Vec<String>,
    pub supported_formats: Vec<AudioFormat>,
    pub server_time: Timestamp,
}
