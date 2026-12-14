pub mod admin;
pub mod api;
pub mod auth;
pub mod root;

use axum::http::HeaderMap;
use serde_json::{Value, json};

use crate::{
    error::{AppError, AppResult, validation_item},
    extractors::admin_key,
    state::AppState,
    validation,
};

/// Path parameter integer dengan aturan Pydantic lax. Hasil `i128` karena
/// `int` Python tidak dibatasi 32/64 bit.
pub fn parse_path_int(raw: &str, field: &str) -> Result<i128, AppError> {
    validation::pydantic_int_string(raw).ok_or_else(|| {
        AppError::validation(vec![validation_item(
            "int_parsing",
            json!(["path", field]),
            "Input should be a valid integer, unable to parse string as an integer",
            json!(raw),
        )])
    })
}

/// Kumpulkan error validasi dari beberapa parameter, seperti FastAPI yang
/// mengembalikan seluruh error sekaligus.
pub fn collect_validation<T>(errors: &mut Vec<Value>, result: Result<T, AppError>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(AppError::Validation(Value::Array(items))) => {
            errors.extend(items);
            None
        }
        Err(error) => {
            // Error non-validasi tidak mungkin muncul dari helper parse di
            // modul ini; simpan sebagai internal agar tidak hilang diam-diam.
            tracing::error!(error = ?error, "unexpected error while parsing parameters");
            None
        }
    }
}

pub fn query_param(raw_query: Option<&str>, name: &str) -> Option<String> {
    raw_query.and_then(|query| {
        url::form_urlencoded::parse(query.as_bytes())
            .filter(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
            .last()
    })
}

/// Seperti `collect_validation`, tetapi error non-validasi (mis. 401 dari
/// `AdminKey`) langsung menggagalkan request seperti exception di FastAPI.
pub fn collect_auth(errors: &mut Vec<Value>, result: AppResult<()>) -> AppResult<()> {
    match result {
        Ok(()) => Ok(()),
        Err(AppError::Validation(Value::Array(items))) => {
            errors.extend(items);
            Ok(())
        }
        Err(error) => Err(error),
    }
}

/// Validasi endpoint admin yang menerima body: urutan error FastAPI adalah
/// dependency/header lebih dulu, lalu body (sintaks JSON sudah diperiksa
/// sebelum header).
pub fn admin_body<T>(
    state: &AppState,
    headers: &HeaderMap,
    body: validation::BodyState,
    validate: impl FnOnce(Value) -> AppResult<T>,
) -> AppResult<T> {
    let mut errors = Vec::new();

    collect_auth(&mut errors, admin_key::check(state, headers))?;

    let value = match body.resolve() {
        Ok(value) => Some(value),
        Err(AppError::Validation(Value::Array(items))) => {
            errors.extend(items);
            None
        }
        Err(error) => return Err(error),
    };

    let mut parsed = None;

    if let Some(value) = value {
        match validate(value) {
            Ok(data) => parsed = Some(data),
            Err(AppError::Validation(Value::Array(items))) => errors.extend(items),
            Err(error) => return Err(error),
        }
    }

    if !errors.is_empty() {
        return Err(AppError::validation(errors));
    }

    Ok(parsed.expect("body validated when no validation errors"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_int_follows_pydantic_lax_rules_without_32bit_limit() {
        assert_eq!(parse_path_int("1_0", "app_id").unwrap(), 10);
        assert_eq!(parse_path_int("1.0", "app_id").unwrap(), 1);
        assert_eq!(parse_path_int("+7", "app_id").unwrap(), 7);
        assert_eq!(
            parse_path_int("99999999999999999999", "app_id").unwrap(),
            99_999_999_999_999_999_999
        );

        for invalid in ["1.5", "1e3", "0x10", "", "x"] {
            assert!(parse_path_int(invalid, "app_id").is_err(), "{invalid}");
        }
    }

    #[test]
    fn duplicate_query_param_uses_last_value() {
        assert_eq!(query_param(Some("a=1&a=2"), "a").as_deref(), Some("2"));
        assert_eq!(query_param(Some("a=%201%20"), "a").as_deref(), Some(" 1 "));
    }
}
