use reqwest::{Client, Response};
use sqlx::PgPool;

use crate::{
    config::{HUBCAP_MANIFEST_API, MANIFESTHUB2_MANIFEST_API, RYUU_MANIFEST_API, RYUU2_REFERER},
    services::authorization,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Hubcap,
    Ryuu,
    ManifestHub2,
}

impl Source {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "hubcap" => Some(Self::Hubcap),
            "ryuu" => Some(Self::Ryuu),
            "ManifestHub2" => Some(Self::ManifestHub2),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hubcap => "hubcap",
            Self::Ryuu => "ryuu",
            Self::ManifestHub2 => "ManifestHub2",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    #[error("hubcap API key is not configured")]
    MissingHubcapKey,
    #[error("ryuu cookie is not configured")]
    MissingRyuuCookie,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    #[error(transparent)]
    Http(#[from] reqwest::Error),
}

pub async fn open(
    pool: &PgPool,
    client: &Client,
    source: Source,
    app_id: i128,
) -> Result<Response, ManifestError> {
    let response = match source {
        Source::Hubcap => {
            let api_key = authorization::get_hubcap_api_key(pool)
                .await?
                .ok_or(ManifestError::MissingHubcapKey)?;

            client
                .get(HUBCAP_MANIFEST_API.replace("{app_id}", &app_id.to_string()))
                .header(reqwest::header::AUTHORIZATION, format!("Bearer {api_key}"))
                .header(
                    reqwest::header::ACCEPT,
                    "application/zip, application/octet-stream, */*",
                )
                .send()
                .await?
        }
        Source::Ryuu => {
            let cookie = authorization::get_ryuu2_cookie(pool)
                .await?
                .ok_or(ManifestError::MissingRyuuCookie)?;

            client
                .get(RYUU_MANIFEST_API.replace("{app_id}", &app_id.to_string()))
                .header(reqwest::header::COOKIE, cookie)
                .header(reqwest::header::REFERER, RYUU2_REFERER)
                .send()
                .await?
        }
        Source::ManifestHub2 => {
            client
                .get(MANIFESTHUB2_MANIFEST_API.replace("{app_id}", &app_id.to_string()))
                .header(
                    reqwest::header::ACCEPT,
                    "application/zip, application/octet-stream, */*",
                )
                .send()
                .await?
        }
    };

    Ok(response)
}
