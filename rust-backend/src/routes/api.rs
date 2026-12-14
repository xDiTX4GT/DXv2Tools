use axum::{
    Json,
    body::Body,
    extract::{Path, RawQuery, State},
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header},
    response::Response,
};
use futures_util::{StreamExt, stream};
use serde_json::Value;

use crate::{
    error::{AppError, AppResult, validation_item},
    extractors::current_user::CurrentUser,
    middleware::rate_limit::OptionalConnectInfo,
    routes::{collect_validation, parse_path_int, query_param},
    services::{
        depot,
        hubcap::{self, HubcapError},
        manifest::{self, ManifestError, Source},
        quota, settings,
    },
    state::AppState,
    validation,
};

fn parse_source(raw_query: Option<&str>) -> AppResult<Source> {
    let raw = query_param(raw_query, "source").unwrap_or_else(|| "ManifestHub2".to_string());

    Source::parse(&raw).ok_or_else(|| {
        let expected = "'hubcap', 'ryuu' or 'ManifestHub2'";

        let mut item = validation_item(
            "literal_error",
            serde_json::json!(["query", "source"]),
            &format!("Input should be {expected}"),
            serde_json::json!(raw),
        );

        if let Some(object) = item.as_object_mut() {
            object.insert(
                "ctx".to_string(),
                serde_json::json!({ "expected": expected }),
            );
        }

        AppError::validation(vec![item])
    })
}

pub async fn status(
    State(state): State<AppState>,
    Path(app_id): Path<String>,
) -> AppResult<Json<Value>> {
    let app_id = parse_path_int(&app_id, "app_id")?;

    let response = match hubcap::game_status(&state.db, &state.api_http, app_id).await {
        Ok(response) => response,
        Err(HubcapError::Database(error)) => return Err(AppError::internal(error)),
        // `httpx.RequestError` tidak ditangkap di endpoint Python -> 500.
        Err(HubcapError::Http(error)) => return Err(AppError::internal(error)),
    };

    let status = response.status();

    if status.as_u16() == 200 {
        let value = response.json::<Value>().await.map_err(AppError::internal)?;
        return Ok(Json(value));
    }

    if status == StatusCode::NOT_FOUND {
        return Err(AppError::message(StatusCode::NOT_FOUND, "Game not found."));
    }

    Err(AppError::upstream_status(
        status.as_u16(),
        "Failed to fetch manifest status.",
    ))
}

fn copy_stream_headers(
    upstream_headers: &reqwest::header::HeaderMap,
    out: &mut HeaderMap,
    remaining: Option<i64>,
    limit: Option<i64>,
) {
    if let Some(remaining) = remaining {
        out.insert(
            HeaderName::from_static("x-downloads-remaining"),
            HeaderValue::from_str(&remaining.to_string()).expect("integer header value"),
        );
    }

    if let Some(limit) = limit {
        out.insert(
            HeaderName::from_static("x-downloads-limit"),
            HeaderValue::from_str(&limit.to_string()).expect("integer header value"),
        );
    }

    for name in [
        header::CONTENT_TYPE,
        header::CONTENT_LENGTH,
        header::CONTENT_DISPOSITION,
        header::CONTENT_ENCODING,
    ] {
        if let Some(value) = upstream_headers.get(&name) {
            out.insert(name, value.clone());
        }
    }
}

struct RecordContext {
    pool: sqlx::PgPool,
    user_id: i32,
    app_id: i128,
    source: String,
}

pub async fn manifest(
    State(state): State<AppState>,
    Path(app_id): Path<String>,
    RawQuery(raw_query): RawQuery,
    user: CurrentUser,
) -> AppResult<Response> {
    let mut errors = Vec::new();
    let app_id = collect_validation(&mut errors, parse_path_int(&app_id, "app_id"));
    let source = collect_validation(&mut errors, parse_source(raw_query.as_deref()));

    if !errors.is_empty() {
        return Err(AppError::validation(errors));
    }

    let app_id = app_id.expect("app_id parsed when no validation errors");
    let source = source.expect("source parsed when no validation errors");
    let user = user.0;

    if settings::get_discord_guild_id(&state.db).await?.is_some() && !user.in_guild {
        return Err(AppError::message(
            StatusCode::FORBIDDEN,
            "You must be a member of the Discord server to download manifests. \
             Please join the server and login again.",
        ));
    }

    let daily_limit =
        settings::daily_limit_for_user(&state.db, &user, state.config.download_daily_limit).await?;

    if quota::quota_exceeded(&state.db, &user, state.config.download_daily_limit).await? {
        return Err(AppError::message(
            StatusCode::TOO_MANY_REQUESTS,
            format!("Daily download limit reached ({daily_limit}/day). Please try again tomorrow."),
        ));
    }

    let upstream = match manifest::open(&state.db, &state.stream_http, source, app_id).await {
        Ok(response) => response,
        Err(ManifestError::MissingHubcapKey | ManifestError::MissingRyuuCookie) => {
            // Pesan lama dipertahankan walau source-nya `ryuu`.
            return Err(AppError::message(
                StatusCode::UNAUTHORIZED,
                "Hubcap API key is not configured.",
            ));
        }
        Err(ManifestError::Database(error)) => return Err(AppError::internal(error)),
        Err(ManifestError::Http(_)) => {
            return Err(AppError::message(
                StatusCode::BAD_GATEWAY,
                format!("Failed to reach {} manifest source.", source.as_str()),
            ));
        }
    };

    let upstream_status = upstream.status();

    if upstream_status == StatusCode::NOT_FOUND {
        return Err(AppError::message(
            StatusCode::NOT_FOUND,
            format!("Manifest not found on {}.", source.as_str()),
        ));
    }

    if source == Source::Hubcap
        && (upstream_status == StatusCode::UNAUTHORIZED || upstream_status == StatusCode::FORBIDDEN)
    {
        return Err(AppError::upstream_status(
            upstream_status.as_u16(),
            "Invalid Hubcap API key.",
        ));
    }

    if upstream_status != StatusCode::OK {
        return Err(AppError::upstream_status(
            upstream_status.as_u16(),
            format!("Failed to download manifest from {}.", source.as_str()),
        ));
    }

    let remaining_before =
        quota::downloads_remaining(&state.db, &user, state.config.download_daily_limit).await?;

    let mut headers = HeaderMap::new();
    copy_stream_headers(
        upstream.headers(),
        &mut headers,
        Some((remaining_before - 1).max(0)),
        Some(daily_limit),
    );

    let record_context = RecordContext {
        pool: state.db.clone(),
        user_id: user.id,
        app_id,
        source: source.as_str().to_string(),
    };

    let body_stream = stream::unfold(
        (upstream.bytes_stream(), Some(record_context)),
        |(mut upstream, mut record_context)| async move {
            match upstream.next().await {
                Some(Ok(chunk)) => {
                    Some((Ok::<_, std::io::Error>(chunk), (upstream, record_context)))
                }
                Some(Err(error)) => Some((Err(std::io::Error::other(error)), (upstream, None))),
                None => {
                    // Catat hanya setelah seluruh body selesai normal.
                    if let Some(context) = record_context.take() {
                        let result = quota::record_download(
                            &context.pool,
                            context.user_id,
                            context.app_id,
                            &context.source,
                        )
                        .await;

                        if let Err(error) = result {
                            tracing::error!(
                                user_id = context.user_id,
                                app_id = context.app_id,
                                error = %error,
                                "failed to record download"
                            );
                        }
                    }

                    None
                }
            }
        },
    );

    let mut response = Response::new(Body::from_stream(body_stream));
    *response.status_mut() = upstream_status;
    *response.headers_mut() = headers;

    Ok(response)
}

pub async fn depot(
    State(state): State<AppState>,
    Path((depot_id, manifest_id)): Path<(String, String)>,
    headers: HeaderMap,
    connect: OptionalConnectInfo,
) -> AppResult<Response> {
    let mut errors = Vec::new();
    let depot_id = collect_validation(&mut errors, parse_path_int(&depot_id, "depot_id"));
    let manifest_id = collect_validation(&mut errors, parse_path_int(&manifest_id, "manifest_id"));
    let api_key = collect_validation(
        &mut errors,
        validation::required_header(&headers, crate::extractors::depot_key::DEPOT_KEY_HEADER),
    );

    if !errors.is_empty() {
        return Err(AppError::validation(errors));
    }

    let depot_id = depot_id.expect("depot_id parsed when no validation errors");
    let manifest_id = manifest_id.expect("manifest_id parsed when no validation errors");
    let api_key = api_key.expect("api key present when no validation errors");

    state.depot_limiter.enforce(
        &headers,
        crate::middleware::rate_limit::connect_ref(&connect),
    )?;

    let upstream = depot::open(&state.stream_http, &api_key, depot_id, manifest_id)
        .await
        .map_err(|_| AppError::message(StatusCode::BAD_GATEWAY, "Failed to reach depot source."))?;

    let upstream_status = upstream.status();

    if upstream_status == StatusCode::NOT_FOUND {
        return Err(AppError::message(
            StatusCode::NOT_FOUND,
            "Manifest not found on server.",
        ));
    }

    if upstream_status != StatusCode::OK {
        return Err(AppError::upstream_status(
            upstream_status.as_u16(),
            "Failed to download manifest from server.",
        ));
    }

    let mut headers = HeaderMap::new();
    copy_stream_headers(upstream.headers(), &mut headers, None, None);

    let mut response = Response::new(Body::from_stream(upstream.bytes_stream()));
    *response.status_mut() = upstream_status;
    *response.headers_mut() = headers;

    Ok(response)
}

pub async fn library_stats(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let response = match hubcap::library_stats(&state.db, &state.api_http).await {
        Ok(response) => response,
        Err(HubcapError::Database(error)) => return Err(AppError::internal(error)),
        // `httpx.RequestError` tidak ditangkap di endpoint Python -> 500.
        Err(HubcapError::Http(error)) => return Err(AppError::internal(error)),
    };

    let status = response.status();

    if status.as_u16() == 200 {
        let value = response.json::<Value>().await.map_err(AppError::internal)?;
        return Ok(Json(value));
    }

    if status == StatusCode::NOT_FOUND {
        return Err(AppError::message(
            StatusCode::NOT_FOUND,
            "Library not found.",
        ));
    }

    Err(AppError::upstream_status(
        status.as_u16(),
        "Failed to fetch library stats.",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn default_source_is_manifesthub2() {
        assert_eq!(parse_source(None).unwrap(), Source::ManifestHub2);
        assert_eq!(parse_source(Some("foo=1")).unwrap(), Source::ManifestHub2);
    }

    #[test]
    fn duplicate_query_uses_last_value() {
        assert_eq!(
            parse_source(Some("source=ryuu&source=hubcap")).unwrap(),
            Source::Hubcap
        );
    }

    #[test]
    fn invalid_source_matches_pydantic_literal_error() {
        match parse_source(Some("source=nope")).unwrap_err() {
            AppError::Validation(Value::Array(items)) => {
                assert_eq!(
                    items[0],
                    json!({
                        "type": "literal_error",
                        "loc": ["query", "source"],
                        "msg": "Input should be 'hubcap', 'ryuu' or 'ManifestHub2'",
                        "input": "nope",
                        "ctx": { "expected": "'hubcap', 'ryuu' or 'ManifestHub2'" }
                    })
                );
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }
}
