use laravel::prelude::*;
use serde_json::Value;

/// Đọc body JSON của request. Body rỗng / không phải JSON -> `{}`.
pub async fn body(request: &Request) -> Value {
    request.parse::<Value>().unwrap_or(Value::Null)
}

pub fn as_str<'a>(body: &'a Value, key: &str) -> Option<&'a str> {
    body.get(key).and_then(|v| v.as_str())
}

pub fn as_bool(body: &Value, key: &str) -> Option<bool> {
    body.get(key).and_then(|v| v.as_bool())
}

pub fn as_i64(body: &Value, key: &str) -> Option<i64> {
    body.get(key).and_then(|v| v.as_i64())
}

pub fn required_str(body: &Value, key: &str) -> Result<String, String> {
    match as_str(body, key) {
        Some(s) if !s.trim().is_empty() => Ok(s.to_string()),
        _ => Err(format!("Thiếu trường {}.", key)),
    }
}
