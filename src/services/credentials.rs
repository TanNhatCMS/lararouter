use laravel::crypt;
use serde_json::Value;

/// Mã hóa/giải mã JSON credentials của provider connection/node.
/// Gốc 9router lưu plaintext — LaraRouter cố tình làm khác: cột `data`
/// trong DB chỉ chứa ciphertext AES-256 (`laravel::crypt`, khóa APP_KEY).
/// Giải mã lỗi (xoay APP_KEY, dữ liệu hỏng) -> `None`, caller coi như
/// connection không dùng được, không crash.
pub fn encrypt_data(data: &Value) -> laravel::Result<String> {
    crypt::encrypt_string(&data.to_string())
}

pub fn decrypt_data(ciphertext: &str) -> Option<Value> {
    let plain = crypt::decrypt_string(ciphertext).ok()?;
    serde_json::from_str(&plain).ok()
}

/// Lấy 1 field string từ JSON credentials đã giải mã.
pub fn credential_field(data: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(v) = data.get(key).and_then(|v| v.as_str())
            && !v.is_empty()
        {
            return Some(v.to_string());
        }
    }
    None
}
