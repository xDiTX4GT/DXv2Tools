use serde_json::Value;

/// Semantik `bool(value)` Python untuk nilai JSON.
pub fn python_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(number) => number.as_f64().is_some_and(|value| value != 0.0),
        Value::String(value) => !value.is_empty(),
        Value::Array(value) => !value.is_empty(),
        Value::Object(value) => !value.is_empty(),
    }
}

/// Semantik `str(value)` Python untuk nilai JSON yang lazim di payload API.
pub fn python_str(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::String(value) => value.clone(),
        Value::Number(number) => {
            if let Some(value) = number.as_i64() {
                value.to_string()
            } else if let Some(value) = number.as_u64() {
                value.to_string()
            } else if let Some(value) = number.as_f64() {
                // Python menampilkan float utuh sebagai `1.0`.
                if value.fract() == 0.0 {
                    format!("{value:.1}")
                } else {
                    value.to_string()
                }
            } else {
                number.to_string()
            }
        }
        Value::Array(_) | Value::Object(_) => value.to_string(),
    }
}

/// Semantik `int(value)` Python; `None` bila konversi gagal.
pub fn python_int(value: &Value) -> Option<i64> {
    match value {
        Value::Null => None,
        Value::Bool(value) => Some(i64::from(*value)),
        Value::Number(number) => {
            if let Some(value) = number.as_i64() {
                Some(value)
            } else {
                number.as_f64().map(|value| value.trunc() as i64)
            }
        }
        Value::String(value) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                None
            } else {
                // Python 3 mengizinkan underscore sebagai pemisah digit.
                trimmed.replace('_', "").parse::<i64>().ok()
            }
        }
        Value::Array(_) | Value::Object(_) => None,
    }
}

/// `int(value or 0)`: nilai falsy menjadi 0.
pub fn python_int_or_zero(value: &Value) -> Option<i64> {
    if python_truthy(value) {
        python_int(value)
    } else {
        Some(0)
    }
}

/// Format timestamp seperti `datetime.isoformat()` untuk UTC:
/// `...+00:00`, dengan 6 digit mikrodetik bila tidak nol.
pub fn python_isoformat(value: chrono::DateTime<chrono::Utc>) -> String {
    if value.timestamp_subsec_micros() == 0 {
        value.format("%Y-%m-%dT%H:%M:%S+00:00").to_string()
    } else {
        value.format("%Y-%m-%dT%H:%M:%S%.6f+00:00").to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn python_int_from_strings_and_floats() {
        assert_eq!(python_int(&json!(" 3 ")), Some(3));
        assert_eq!(python_int(&json!("1_0")), Some(10));
        assert_eq!(python_int(&json!(1.9)), Some(1));
        assert_eq!(python_int(&json!("3.0")), None);
    }

    #[test]
    fn python_str_matches_repr() {
        assert_eq!(python_str(&json!(null)), "None");
        assert_eq!(python_str(&json!(1.0)), "1.0");
        assert_eq!(python_str(&json!(true)), "True");
    }
}
