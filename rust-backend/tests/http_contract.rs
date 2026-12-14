//! Kontrak HTTP yang tidak membutuhkan database (validasi, routing, auth
//! header, rate limit, error proxy yang tidak menyentuh DB).

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use dxv2tools_backend_rust::{app::build, config::Config, state::AppState};
use serde_json::{Value, json};
use tower::ServiceExt;

fn config() -> Config {
    Config {
        allowed_origins: Vec::new(),
        // Lazy pool: tidak pernah connect pada test ini.
        database_url: "postgres://user:pass@127.0.0.1:1/test".to_string(),
        admin_api_key: Some("test-admin-key".to_string()),
        admin_username: Some("admin".to_string()),
        admin_password: Some("secret".to_string()),
        discord_client_id: String::new(),
        discord_client_secret: String::new(),
        discord_redirect_uri: String::new(),
        frontend_url: "http://localhost:5173".to_string(),
        download_daily_limit: 3,
        session_ttl_days: 7,
    }
}

fn state() -> AppState {
    AppState::new(config())
}

fn state_with_origins(origins: &[&str]) -> AppState {
    let mut config = config();
    config.allowed_origins = origins.iter().map(|origin| origin.to_string()).collect();
    AppState::new(config)
}

fn get(uri: &str) -> Request<Body> {
    Request::builder().uri(uri).body(Body::empty()).unwrap()
}

fn post_json(uri: &str, body: &str, content_type: &str) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::CONTENT_TYPE, content_type)
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn put_json(uri: &str, body: &str) -> Request<Body> {
    Request::builder()
        .method("PUT")
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn with_admin_key(request: Request<Body>) -> Request<Body> {
    let (mut parts, body) = request.into_parts();
    parts
        .headers
        .insert("x-api-key", "test-admin-key".parse().unwrap());

    Request::from_parts(parts, body)
}

async fn send(router: axum::Router, request: Request<Body>) -> (StatusCode, Value) {
    let response = router.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap();

    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);

    (status, value)
}

#[tokio::test]
async fn root_and_routing_errors_match_fastapi_shape() {
    let router = build(state());

    let (status, body) = send(router.clone(), get("/rust-api")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "info": "OK" }));

    let (status, _) = send(router.clone(), get("/rust-api/")).await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = send(router.clone(), get("/rust-api/api/nope")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body, json!({ "detail": "Not Found" }));

    let request = Request::builder()
        .method("DELETE")
        .uri("/rust-api/api/admin/login")
        .body(Body::empty())
        .unwrap();
    let (status, body) = send(router, request).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(body, json!({ "detail": "Method Not Allowed" }));
}

#[tokio::test]
async fn missing_header_is_422_with_null_input() {
    let router = build(state());

    let (status, body) = send(router, get("/rust-api/api/admin/dashboard")).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body,
        json!({
            "detail": [{
                "type": "missing",
                "loc": ["header", "x-api-key"],
                "msg": "Field required",
                "input": null
            }]
        })
    );
}

#[tokio::test]
async fn depot_aggregates_path_and_header_errors() {
    let router = build(state());

    let (status, body) = send(router, get("/rust-api/api/depot/x/y")).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body,
        json!({
            "detail": [
                {
                    "type": "int_parsing",
                    "loc": ["path", "depot_id"],
                    "msg": "Input should be a valid integer, unable to parse string as an integer",
                    "input": "x"
                },
                {
                    "type": "int_parsing",
                    "loc": ["path", "manifest_id"],
                    "msg": "Input should be a valid integer, unable to parse string as an integer",
                    "input": "y"
                },
                {
                    "type": "missing",
                    "loc": ["header", "manifesthub2-depot-apikey"],
                    "msg": "Field required",
                    "input": null
                }
            ]
        })
    );
}

#[tokio::test]
async fn login_validation_matches_pydantic_shapes() {
    let router = build(state());

    let (status, body) = send(
        router.clone(),
        post_json(
            "/rust-api/api/admin/login",
            r#"{"username":"admin"}"#,
            "application/json",
        ),
    )
    .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body,
        json!({
            "detail": [{
                "type": "missing",
                "loc": ["body", "password"],
                "msg": "Field required",
                "input": { "username": "admin" }
            }]
        })
    );

    let (status, body) = send(
        router.clone(),
        post_json(
            "/rust-api/api/admin/login",
            r#"{"username":""}"#,
            "application/json",
        ),
    )
    .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body,
        json!({
            "detail": [{
                "type": "string_too_short",
                "loc": ["body", "username"],
                "msg": "String should have at least 1 character",
                "input": "",
                "ctx": { "min_length": 1 }
            }]
        })
    );

    let (status, body) = send(
        router.clone(),
        post_json("/rust-api/api/admin/login", "", "application/json"),
    )
    .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body,
        json!({
            "detail": [{
                "type": "missing",
                "loc": ["body"],
                "msg": "Field required",
                "input": null
            }]
        })
    );

    let (status, body) = send(
        router,
        post_json(
            "/rust-api/api/admin/login",
            r#"{"username":"a"}"#,
            "text/plain",
        ),
    )
    .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body,
        json!({
            "detail": [{
                "type": "model_attributes_type",
                "loc": ["body"],
                "msg": "Input should be a valid dictionary or object to extract fields from",
                "input": "{\"username\":\"a\"}"
            }]
        })
    );
}

#[tokio::test]
async fn login_rate_limit_is_five_per_minute() {
    let router = build(state());
    let body = r#"{"username":"admin","password":"wrong"}"#;

    for _ in 0..5 {
        let (status, _) = send(
            router.clone(),
            post_json("/rust-api/api/admin/login", body, "application/json"),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    let (status, payload) = send(
        router,
        post_json("/rust-api/api/admin/login", body, "application/json"),
    )
    .await;

    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        payload,
        json!({ "detail": "Too many requests, please try again later. (5 per 1 minute)" })
    );
}

#[tokio::test]
async fn login_success_and_wrong_password() {
    let router = build(state());

    let (status, payload) = send(
        router.clone(),
        post_json(
            "/rust-api/api/admin/login",
            r#"{"username":"admin","password":"secret"}"#,
            "application/json",
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        payload,
        json!({ "api_key": "test-admin-key", "username": "admin" })
    );

    let (status, payload) = send(
        router,
        post_json(
            "/rust-api/api/admin/login",
            r#"{"username":"admin","password":"nope"}"#,
            "application/json",
        ),
    )
    .await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        payload,
        json!({ "detail": "Incorrect username or password." })
    );
}

#[tokio::test]
async fn discord_login_unconfigured_is_503() {
    let router = build(state());
    let (status, payload) = send(router, get("/rust-api/api/auth/discord/login")).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        payload,
        json!({ "detail": "Discord OAuth2 is not configured on the server." })
    );
}

#[tokio::test]
async fn bearer_auth_returns_www_authenticate() {
    let router = build(state());
    let response = router.oneshot(get("/rust-api/api/auth/me")).await.unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        response.headers().get(header::WWW_AUTHENTICATE).unwrap(),
        "Bearer"
    );

    let bytes = axum::body::to_bytes(response.into_body(), 1024)
        .await
        .unwrap();
    let payload: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        payload,
        json!({ "detail": "Login with Discord is required." })
    );
}

#[tokio::test]
async fn internal_error_is_plain_text() {
    use axum::response::IntoResponse;

    let error = dxv2tools_backend_rust::error::AppError::internal("boom");
    let response = error.into_response();

    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);

    let bytes = axum::body::to_bytes(response.into_body(), 1024)
        .await
        .unwrap();
    assert_eq!(&bytes[..], b"Internal Server Error");
}

#[tokio::test]
async fn admin_settings_aggregate_header_then_body_errors() {
    let router = build(state());

    let (status, body) = send(
        router.clone(),
        put_json(
            "/rust-api/api/admin/settings/source",
            r#"{"hubcap_api_key":5}"#,
        ),
    )
    .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body,
        json!({
            "detail": [
                {
                    "type": "missing",
                    "loc": ["header", "x-api-key"],
                    "msg": "Field required",
                    "input": null
                },
                {
                    "type": "string_type",
                    "loc": ["body", "hubcap_api_key"],
                    "msg": "Input should be a valid string",
                    "input": 5
                }
            ]
        })
    );

    let (status, body) = send(
        router,
        put_json(
            "/rust-api/api/admin/settings/source",
            r#"{"hubcap_api_key":5,"hubcap_cookie":6}"#,
        ),
    )
    .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["detail"].as_array().unwrap().len(), 3);

    let (status, body) = send(
        build(state()),
        with_admin_key(put_json(
            "/rust-api/api/admin/settings/source",
            r#"{"hubcap_api_key":5,"hubcap_cookie":6}"#,
        )),
    )
    .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body,
        json!({
            "detail": [
                {
                    "type": "string_type",
                    "loc": ["body", "hubcap_api_key"],
                    "msg": "Input should be a valid string",
                    "input": 5
                },
                {
                    "type": "string_type",
                    "loc": ["body", "hubcap_cookie"],
                    "msg": "Input should be a valid string",
                    "input": 6
                }
            ]
        })
    );
}

#[tokio::test]
async fn invalid_json_short_circuits_header_validation() {
    let router = build(state());

    let (status, body) = send(router, put_json("/rust-api/api/admin/settings/source", "{")).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body,
        json!({
            "detail": [{
                "type": "json_invalid",
                "loc": ["body", 1],
                "msg": "JSON decode error",
                "input": {},
                "ctx": { "error": "Expecting property name enclosed in double quotes" }
            }]
        })
    );
}

#[tokio::test]
async fn reset_downloads_aggregates_header_then_path() {
    let router = build(state());

    let request = Request::builder()
        .method("POST")
        .uri("/rust-api/api/admin/users/x/reset-downloads")
        .body(Body::empty())
        .unwrap();

    let (status, body) = send(router, request).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body,
        json!({
            "detail": [
                {
                    "type": "missing",
                    "loc": ["header", "x-api-key"],
                    "msg": "Field required",
                    "input": null
                },
                {
                    "type": "int_parsing",
                    "loc": ["path", "user_id"],
                    "msg": "Input should be a valid integer, unable to parse string as an integer",
                    "input": "x"
                }
            ]
        })
    );
}

#[tokio::test]
async fn discord_settings_aggregate_nested_role_errors() {
    let router = build(state());

    let (status, body) = send(
        router,
        with_admin_key(put_json(
            "/rust-api/api/admin/settings/discord",
            r#"{"role_limits":[{},1]}"#,
        )),
    )
    .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body,
        json!({
            "detail": [
                {
                    "type": "missing",
                    "loc": ["body", "default_daily_limit"],
                    "msg": "Field required",
                    "input": { "role_limits": [{}, 1] }
                },
                {
                    "type": "missing",
                    "loc": ["body", "role_limits", 0, "role_id"],
                    "msg": "Field required",
                    "input": {}
                },
                {
                    "type": "missing",
                    "loc": ["body", "role_limits", 0, "daily_limit"],
                    "msg": "Field required",
                    "input": {}
                },
                {
                    "type": "model_attributes_type",
                    "loc": ["body", "role_limits", 1],
                    "msg": "Input should be a valid dictionary or object to extract fields from",
                    "input": 1
                }
            ]
        })
    );

    let (status, body) = send(
        build(state()),
        with_admin_key(put_json(
            "/rust-api/api/admin/settings/discord",
            r#"{"guild_id":5,"default_daily_limit":-1,"role_limits":[{"role_id":"","daily_limit":-2}]}"#,
        )),
    )
    .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body,
        json!({
            "detail": [
                {
                    "type": "string_type",
                    "loc": ["body", "guild_id"],
                    "msg": "Input should be a valid string",
                    "input": 5
                },
                {
                    "type": "greater_than_equal",
                    "loc": ["body", "default_daily_limit"],
                    "msg": "Input should be greater than or equal to 0",
                    "input": -1,
                    "ctx": { "ge": 0 }
                },
                {
                    "type": "string_too_short",
                    "loc": ["body", "role_limits", 0, "role_id"],
                    "msg": "String should have at least 1 character",
                    "input": "",
                    "ctx": { "min_length": 1 }
                },
                {
                    "type": "greater_than_equal",
                    "loc": ["body", "role_limits", 0, "daily_limit"],
                    "msg": "Input should be greater than or equal to 0",
                    "input": -2,
                    "ctx": { "ge": 0 }
                }
            ]
        })
    );
}

async fn response_headers(
    router: axum::Router,
    request: Request<Body>,
) -> (StatusCode, axum::http::HeaderMap) {
    let response = router.oneshot(request).await.unwrap();
    let status = response.status();
    (status, response.headers().clone())
}

#[tokio::test]
async fn cors_preflight_mirrors_starlette_headers() {
    let router = build(state());

    let request = Request::builder()
        .method("OPTIONS")
        .uri("/rust-api/api/admin/login")
        .header(header::ORIGIN, "https://example.com")
        .header("access-control-request-method", "POST")
        .header("access-control-request-headers", "x-api-key, content-type")
        .body(Body::empty())
        .unwrap();

    let (status, headers) = response_headers(router, request).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::ACCESS_CONTROL_ALLOW_ORIGIN).unwrap(),
        "*"
    );
    // Starlette menulis daftar dengan ", ", tower-http tanpa spasi. Nilai
    // header setara secara HTTP (OWS opsional), jadi bandingkan per item.
    let methods: Vec<&str> = headers
        .get(header::ACCESS_CONTROL_ALLOW_METHODS)
        .unwrap()
        .to_str()
        .unwrap()
        .split(',')
        .map(str::trim)
        .collect();
    assert_eq!(
        methods,
        [
            "DELETE", "GET", "HEAD", "OPTIONS", "PATCH", "POST", "PUT", "QUERY"
        ]
    );
    assert_eq!(
        headers
            .get(header::ACCESS_CONTROL_ALLOW_HEADERS)
            .unwrap()
            .to_str()
            .unwrap(),
        "x-api-key, content-type"
    );
    assert_eq!(headers.get(header::ACCESS_CONTROL_MAX_AGE).unwrap(), "600");
    assert!(
        headers
            .get(header::ACCESS_CONTROL_ALLOW_CREDENTIALS)
            .is_none()
    );
}

#[tokio::test]
async fn cors_simple_response_matches_origin_configuration() {
    let wildcard = build(state());
    let request = Request::builder()
        .uri("/rust-api")
        .header(header::ORIGIN, "https://example.com")
        .body(Body::empty())
        .unwrap();

    let (status, headers) = response_headers(wildcard, request).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::ACCESS_CONTROL_ALLOW_ORIGIN).unwrap(),
        "*"
    );
    assert!(
        headers
            .get(header::ACCESS_CONTROL_ALLOW_CREDENTIALS)
            .is_none()
    );

    let explicit = build(state_with_origins(&["https://app.example.com"]));
    let request = Request::builder()
        .uri("/rust-api")
        .header(header::ORIGIN, "https://app.example.com")
        .body(Body::empty())
        .unwrap();

    let (status, headers) = response_headers(explicit, request).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::ACCESS_CONTROL_ALLOW_ORIGIN).unwrap(),
        "https://app.example.com"
    );
    assert_eq!(
        headers
            .get(header::ACCESS_CONTROL_ALLOW_CREDENTIALS)
            .unwrap(),
        "true"
    );

    let rejected = build(state_with_origins(&["https://app.example.com"]));
    let request = Request::builder()
        .uri("/rust-api")
        .header(header::ORIGIN, "https://evil.example.com")
        .body(Body::empty())
        .unwrap();

    let (status, headers) = response_headers(rejected, request).await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers.get(header::ACCESS_CONTROL_ALLOW_ORIGIN).is_none());
}
