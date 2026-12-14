//! Helper validasi request yang meniru bentuk error Pydantic/FastAPI (422).

use axum::http::{HeaderMap, header};
use bytes::Bytes;
use serde_json::{Map, Value, json};

use crate::error::{AppError, AppResult, invalid_json, validation_item};

/// Hasil parsing body sebelum validasi model.
///
/// FastAPI mem-parse JSON lebih dulu (error sintaks langsung menggagalkan
/// request), tetapi error "field body tidak ada"/"bukan object" baru
/// dilaporkan bersama error dependency seperti header.
pub enum BodyState {
    Parsed(Value),
    Invalid(Value),
}

impl BodyState {
    pub fn resolve(self) -> AppResult<Value> {
        match self {
            Self::Parsed(value) => Ok(value),
            Self::Invalid(item) => Err(AppError::validation(vec![item])),
        }
    }
}

/// Parsing body dengan aturan FastAPI 0.168 (`strict_content_type=True`):
/// body kosong dianggap field body tidak ada, content-type non-JSON tidak
/// di-parse sebagai JSON (nilai mentah diteruskan ke validasi model).
pub fn parse_body(headers: &HeaderMap, body: &Bytes) -> AppResult<Value> {
    parse_body_staged(headers, body)?.resolve()
}

/// Varian `parse_body` yang menunda error body-level agar bisa digabung
/// dengan error header/dependency (urutan FastAPI: header dulu, lalu body).
/// Hanya error sintaks JSON yang langsung dikembalikan.
pub fn parse_body_staged(headers: &HeaderMap, body: &Bytes) -> AppResult<BodyState> {
    if body.is_empty() {
        return Ok(BodyState::Invalid(validation_item(
            "missing",
            json!(["body"]),
            "Field required",
            Value::Null,
        )));
    }

    if !is_json_content_type(headers) {
        return Ok(BodyState::Invalid(validation_item(
            "model_attributes_type",
            json!(["body"]),
            "Input should be a valid dictionary or object to extract fields from",
            Value::String(String::from_utf8_lossy(body).into_owned()),
        )));
    }

    serde_json::from_slice(body)
        .map(BodyState::Parsed)
        .map_err(|error| invalid_json(body, error))
}

fn is_json_content_type(headers: &HeaderMap) -> bool {
    let Some(value) = headers.get(header::CONTENT_TYPE) else {
        return false;
    };

    let Ok(value) = value.to_str() else {
        return false;
    };

    let essence = value.split(';').next().unwrap_or("").trim().to_lowercase();

    let Some((maintype, subtype)) = essence.split_once('/') else {
        return false;
    };

    maintype == "application" && (subtype == "json" || subtype.ends_with("+json"))
}

pub fn as_object(value: &Value) -> AppResult<&Map<String, Value>> {
    value.as_object().ok_or_else(|| {
        AppError::validation(vec![validation_item(
            "model_attributes_type",
            json!(["body"]),
            "Input should be a valid dictionary or object to extract fields from",
            value.clone(),
        )])
    })
}

pub fn required_string(map: &Map<String, Value>, field: &str) -> AppResult<String> {
    required_string_at(map, field, json!(["body", field]))
}

pub fn required_string_at(map: &Map<String, Value>, field: &str, loc: Value) -> AppResult<String> {
    match map.get(field) {
        None => Err(AppError::validation(vec![validation_item(
            "missing",
            loc,
            "Field required",
            Value::Object(map.clone()),
        )])),
        Some(Value::String(value)) if value.is_empty() => {
            Err(AppError::validation(vec![validation_item_with_ctx(
                "string_too_short",
                loc,
                "String should have at least 1 character",
                json!(value),
                json!({ "min_length": 1 }),
            )]))
        }
        Some(Value::String(value)) => Ok(value.clone()),
        Some(other) => Err(AppError::validation(vec![validation_item(
            "string_type",
            loc,
            "Input should be a valid string",
            other.clone(),
        )])),
    }
}

pub fn optional_string(map: &Map<String, Value>, field: &str) -> AppResult<Option<String>> {
    optional_string_at(map, field, json!(["body", field]))
}

pub fn optional_string_at(
    map: &Map<String, Value>,
    field: &str,
    loc: Value,
) -> AppResult<Option<String>> {
    match map.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(other) => Err(AppError::validation(vec![validation_item(
            "string_type",
            loc,
            "Input should be a valid string",
            other.clone(),
        )])),
    }
}

/// `int(value)` versi Pydantic lax: bool diterima, float utuh diterima,
/// string boleh memakai underscore / tanda plus / akhiran `.0`.
pub fn pydantic_int(value: &Value) -> Result<i64, (&'static str, &'static str)> {
    match value {
        Value::Bool(value) => Ok(i64::from(*value)),
        Value::Number(number) => {
            if let Some(value) = number.as_i64() {
                Ok(value)
            } else if let Some(value) = number.as_u64() {
                i64::try_from(value).map_err(|_| ("int_type", "Input should be a valid integer"))
            } else if let Some(value) = number.as_f64() {
                if value.fract() == 0.0 {
                    Ok(value as i64)
                } else {
                    Err((
                        "int_from_float",
                        "Input should be a valid integer, got a number with a fractional part",
                    ))
                }
            } else {
                Err(("int_type", "Input should be a valid integer"))
            }
        }
        Value::String(value) => parse_int_string(value)
            .ok()
            .and_then(|parsed| i64::try_from(parsed).ok())
            .ok_or((
                "int_parsing",
                "Input should be a valid integer, unable to parse string as an integer",
            )),
        _ => Err(("int_type", "Input should be a valid integer")),
    }
}

/// Parsing integer Pydantic (mode lax) untuk path parameter. Python `int`
/// tidak dibatasi 32/64 bit, jadi hasil dikembalikan sebagai `i128`.
pub fn pydantic_int_string(raw: &str) -> Option<i128> {
    parse_int_string(raw).ok()
}

fn parse_int_string(raw: &str) -> Result<i128, ()> {
    let trimmed = raw.trim();

    if trimmed.is_empty() {
        return Err(());
    }

    let (integer_part, fractional_part) = match trimmed.split_once('.') {
        Some((integer_part, fractional_part)) => (integer_part, Some(fractional_part)),
        None => (trimmed, None),
    };

    if integer_part.contains(['e', 'E']) {
        return Err(());
    }

    if let Some(fractional_part) = fractional_part
        && (fractional_part.is_empty() || !fractional_part.bytes().all(|byte| byte == b'0'))
    {
        return Err(());
    }

    let cleaned = integer_part.replace('_', "");

    if cleaned.is_empty() {
        return Err(());
    }

    cleaned.parse::<i128>().map_err(|_| ())
}

pub fn int_from_json(value: &Value) -> Option<i64> {
    pydantic_int(value).ok()
}

pub fn required_int_ge_zero(map: &Map<String, Value>, field: &str, loc: Value) -> AppResult<i64> {
    let Some(value) = map.get(field) else {
        return Err(AppError::validation(vec![validation_item(
            "missing",
            loc,
            "Field required",
            Value::Object(map.clone()),
        )]));
    };

    let parsed = match pydantic_int(value) {
        Ok(parsed) => parsed,
        Err((kind, message)) => {
            return Err(AppError::validation(vec![validation_item(
                kind,
                loc,
                message,
                value.clone(),
            )]));
        }
    };

    if parsed < 0 {
        return Err(AppError::validation(vec![validation_item_with_ctx(
            "greater_than_equal",
            loc,
            "Input should be greater than or equal to 0",
            json!(parsed),
            json!({ "ge": 0 }),
        )]));
    }

    Ok(parsed)
}

/// `role_limits` opsional; `null` ditolak seperti Pydantic `list[...]`.
pub fn optional_list(map: &Map<String, Value>, field: &str) -> AppResult<Vec<Value>> {
    match map.get(field) {
        None => Ok(Vec::new()),
        Some(Value::Array(items)) => Ok(items.clone()),
        Some(other) => Err(AppError::validation(vec![validation_item(
            "list_type",
            json!(["body", field]),
            "Input should be a valid list",
            other.clone(),
        )])),
    }
}

fn validation_item_with_ctx(
    field_type: &str,
    loc: Value,
    msg: &str,
    input: Value,
    ctx: Value,
) -> Value {
    let mut item = validation_item(field_type, loc, msg, input);

    if let Value::Object(object) = &mut item {
        object.insert("ctx".to_string(), ctx);
    }

    item
}

/// Header wajib untuk endpoint depot (dipakai agar error path + header bisa
/// digabung seperti FastAPI). Nilai header di-decode lossy seperti Starlette
/// (latin-1), tidak ditolak hanya karena bukan ASCII.
pub fn required_header(headers: &HeaderMap, name: &str) -> AppResult<String> {
    let header_name =
        axum::http::HeaderName::from_bytes(name.as_bytes()).expect("static header name is valid");

    match headers.get(&header_name) {
        Some(value) => Ok(String::from_utf8_lossy(value.as_bytes()).into_owned()),
        None => Err(crate::error::missing_header(name)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pydantic_int_matches_pydantic_lax_mode() {
        assert_eq!(pydantic_int(&json!(true)), Ok(1));
        assert_eq!(pydantic_int(&json!(1.0)), Ok(1));
        assert_eq!(pydantic_int(&json!(" 1_0 ")), Ok(10));
        assert_eq!(pydantic_int(&json!("1.0")), Ok(1));
        assert_eq!(pydantic_int(&json!("+2")), Ok(2));

        assert_eq!(
            pydantic_int(&json!(1.5)),
            Err((
                "int_from_float",
                "Input should be a valid integer, got a number with a fractional part"
            ))
        );
        assert_eq!(
            pydantic_int(&json!("1.5")),
            Err((
                "int_parsing",
                "Input should be a valid integer, unable to parse string as an integer"
            ))
        );
        assert!(pydantic_int(&Value::Null).is_err());
    }
}
