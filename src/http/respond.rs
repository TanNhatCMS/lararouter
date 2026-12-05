use laravel::prelude::*;
use serde_json::{Value, json};

/// Envelope JSON gốc 9router/LaraNAS: `{success, message?, data?}`.
/// Lỗi validation -> 400, không tìm thấy -> 404, chưa đăng nhập -> 401.
pub type ApiResult = laravel::Result<Response>;

pub fn ok(data: Value) -> Response {
    Json(json!({ "success": true, "data": data })).into_response()
}

pub fn ok_msg(message: impl Into<String>, data: Value) -> Response {
    Json(json!({ "success": true, "message": message.into(), "data": data })).into_response()
}

pub fn message_only(message: impl Into<String>) -> Response {
    Json(json!({ "message": message.into() })).into_response()
}

pub fn fail(status: u16, message: impl Into<String>) -> Response {
    Json(json!({ "success": false, "message": message.into() })).with_status(status)
}

pub fn bad_request(message: impl Into<String>) -> Response {
    fail(400, message)
}

pub fn not_found(message: impl Into<String>) -> Response {
    fail(404, message)
}

pub fn forbidden(message: impl Into<String>) -> Response {
    fail(403, message)
}

pub fn unauthorized(message: impl Into<String>) -> Response {
    fail(401, message)
}
