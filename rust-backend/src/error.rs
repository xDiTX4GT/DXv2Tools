//! Error aplikasi dengan bentuk body yang sama seperti FastAPI:
//! `{"detail": ...}`. Error internal tetap 500 tanpa membocorkan detail.

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};

#[derive(Debug)]
pub enum AppError {
    /// HTTPException(status, detail) dari FastAPI.
    Http(StatusCode, Value),
    /// 401 dari bearer auth; menyertakan `WWW-Authenticate: Bearer`.
    Bearer(Value),
    /// Request validation error (422) dengan array detail ala Pydantic.
    Validation(Value),
    /// Exception tak tertangkap. Detail hanya masuk log.
    Internal(String),
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn detail(status: StatusCode, detail: impl Into<Value>) -> Self {
        Self::Http(status, detail.into())
    }

    pub fn message(status: StatusCode, message: impl Into<String>) -> Self {
        Self::Http(status, Value::String(message.into()))
    }

    /// Status dari upstream (u16) dengan detail apa adanya.
    pub fn upstream_status(status: u16, detail: impl Into<Value>) -> Self {
        let status = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        Self::Http(status, detail.into())
    }

    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::message(StatusCode::UNAUTHORIZED, message)
    }

    /// 401 dengan `WWW-Authenticate: Bearer`, dipakai extractor session.
    pub fn unauthorized_bearer(message: impl Into<String>) -> Self {
        Self::Bearer(Value::String(message.into()))
    }

    pub fn validation(items: Vec<Value>) -> Self {
        Self::Validation(Value::Array(items))
    }

    pub fn internal(error: impl std::fmt::Display) -> Self {
        let message = error.to_string();
        tracing::error!(error = %message, "unhandled application error");
        Self::Internal(message)
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        match self {
            AppError::Http(status, detail) => {
                (status, Json(json!({ "detail": detail }))).into_response()
            }
            AppError::Bearer(detail) => (
                StatusCode::UNAUTHORIZED,
                [(axum::http::header::WWW_AUTHENTICATE, "Bearer")],
                Json(json!({ "detail": detail })),
            )
                .into_response(),
            AppError::Validation(detail) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "detail": detail })),
            )
                .into_response(),
            // Starlette mengembalikan plain text untuk unhandled error.
            AppError::Internal(_) => {
                (StatusCode::INTERNAL_SERVER_ERROR, "Internal Server Error").into_response()
            }
        }
    }
}

impl From<sqlx::Error> for AppError {
    fn from(error: sqlx::Error) -> Self {
        Self::internal(error)
    }
}

impl From<serde_json::Error> for AppError {
    fn from(error: serde_json::Error) -> Self {
        Self::internal(error)
    }
}

/// Satu item error validasi dengan bentuk Pydantic v2.
pub fn validation_item(field_type: &str, loc: Value, msg: &str, input: Value) -> Value {
    json!({
        "type": field_type,
        "loc": loc,
        "msg": msg,
        "input": input,
    })
}

pub fn missing_header(name: &str) -> AppError {
    AppError::validation(vec![validation_item(
        "missing",
        json!(["header", name]),
        "Field required",
        Value::Null,
    )])
}

/// Error sintaks JSON dengan pesan/posisi yang meniru parser Pydantic
/// (`json_invalid`). Posisi dihitung best-effort dari kolom serde_json.
pub fn invalid_json(body: &[u8], error: serde_json::Error) -> AppError {
    let (message, position) = classify_json_error(body, &error);

    AppError::validation(vec![json!({
        "type": "json_invalid",
        "loc": ["body", position],
        "msg": "JSON decode error",
        "input": {},
        "ctx": { "error": message },
    })])
}

fn classify_json_error(body: &[u8], error: &serde_json::Error) -> (&'static str, usize) {
    let text = error.to_string();
    let column = error.column();
    let length = body.len();

    if text.contains("EOF while parsing a string") {
        return (
            "Unterminated string starting at",
            string_start(body).unwrap_or(column.min(length)),
        );
    }

    if text.contains("trailing comma") {
        // `{"a":1,}` -> properti; `[1,]` -> nilai.
        return match container_at(body, column.saturating_sub(1)) {
            Some(b'{') => (
                "Expecting property name enclosed in double quotes",
                column.saturating_sub(1),
            ),
            _ => ("Expecting value", column.saturating_sub(1)),
        };
    }

    if text.contains("EOF while parsing an object") {
        return match last_non_space(body) {
            Some(b'{') | Some(b',') => (
                "Expecting property name enclosed in double quotes",
                column.min(length),
            ),
            _ => ("Expecting ',' delimiter", column.min(length)),
        };
    }

    if text.contains("EOF while parsing a list") {
        return match last_non_space(body) {
            Some(b'[') | Some(b',') => ("Expecting value", column.min(length)),
            _ => ("Expecting ',' delimiter", column.min(length)),
        };
    }

    if text.contains("EOF while parsing a value") {
        return (
            "Expecting value",
            literal_start(body, body.len()).unwrap_or(column.min(length)),
        );
    }

    if text.contains("expected ident") {
        return ("Expecting value", literal_start(body, column).unwrap_or(0));
    }

    if text.contains("expected value") {
        return ("Expecting value", column.saturating_sub(1));
    }

    if text.contains("expected `:`") {
        return ("Expecting ':' delimiter", column.saturating_sub(1));
    }

    if text.contains("expected `,` or `}`") || text.contains("expected `,` or `]`") {
        return ("Expecting ',' delimiter", column.saturating_sub(1));
    }

    if text.contains("extra characters") || text.contains("trailing characters") {
        return ("Extra data", column.saturating_sub(1));
    }

    ("Expecting value", column.saturating_sub(1))
}

/// Container (`{`/`[`) terdalam yang belum ditutup pada posisi `end`.
fn container_at(body: &[u8], end: usize) -> Option<u8> {
    let mut stack = Vec::new();
    let mut in_string = false;
    let mut escaped = false;

    for &byte in body.iter().take(end.min(body.len())) {
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            continue;
        }

        match byte {
            b'"' => in_string = true,
            b'{' | b'[' => stack.push(byte),
            b'}' | b']' => {
                stack.pop();
            }
            _ => {}
        }
    }

    stack.pop()
}

fn last_non_space(bytes: &[u8]) -> Option<u8> {
    bytes
        .iter()
        .rev()
        .copied()
        .find(|byte| !byte.is_ascii_whitespace())
}

/// Awal token literal (`null`/`true`/`false`) yang berakhir di `end`.
fn literal_start(body: &[u8], end: usize) -> Option<usize> {
    let end = end.min(body.len());
    let mut start = end;

    while start > 0 && body[start - 1].is_ascii_alphabetic() {
        start -= 1;
    }

    (start < end).then_some(start)
}

/// Posisi tanda kutip pembuka string yang tidak pernah ditutup.
fn string_start(body: &[u8]) -> Option<usize> {
    let mut index = body.len();

    while index > 0 {
        index -= 1;

        if body[index] != b'"' {
            continue;
        }

        let backslashes = body[..index]
            .iter()
            .rev()
            .take_while(|byte| **byte == b'\\')
            .count();

        if backslashes % 2 == 0 {
            return Some(index);
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classify(body: &str) -> (&'static str, usize) {
        let error = serde_json::from_str::<Value>(body).unwrap_err();
        classify_json_error(body.as_bytes(), &error)
    }

    #[test]
    fn json_error_messages_match_pydantic_parser() {
        assert_eq!(
            classify("{"),
            ("Expecting property name enclosed in double quotes", 1)
        );
        assert_eq!(classify("   "), ("Expecting value", 3));
        assert_eq!(classify("{\"a\":}"), ("Expecting value", 5));
        assert_eq!(
            classify("{\"a\": 1,}"),
            ("Expecting property name enclosed in double quotes", 8)
        );
        assert_eq!(classify("not json"), ("Expecting value", 0));
        assert_eq!(classify("nul"), ("Expecting value", 0));
        assert_eq!(
            classify("{\"a\": \"b}"),
            ("Unterminated string starting at", 6)
        );
        assert_eq!(classify("[1,]"), ("Expecting value", 3));
        assert_eq!(classify("{\"a\" 1}"), ("Expecting ':' delimiter", 5));
        assert_eq!(classify("{\"a\": 1}extra"), ("Extra data", 8));
    }
}
