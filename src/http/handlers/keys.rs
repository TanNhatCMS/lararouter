use laravel::auth::Authenticated;
use laravel::db::{self, col};
use laravel::model::{create, update};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::{respond, serialize, validate};
use crate::models::{ApiKey, User};
use crate::services::jwt;

/// GET /api/keys — list API key (không trả key, chỉ metadata).
pub async fn index(_user: Authenticated<User>) -> respond::ApiResult {
    let keys = ApiKey::query().get().await?;
    let list: Vec<Value> = keys.iter().map(serialize::api_key_json).collect();
    Ok(respond::ok(json!(list)))
}

/// POST /api/keys — tạo key mới. Key đầy đủ (`lr_...`) chỉ trả về
/// đúng 1 lần này; DB chỉ lưu SHA-256.
pub async fn store(_user: Authenticated<User>, request: Request) -> respond::ApiResult {
    let body = validate::body(&request).await;
    let raw = format!("lr_{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
    let key: ApiKey = create!(ApiKey {
        id: uuid::Uuid::new_v4().to_string(),
        key: jwt::sha256_hex(&raw),
        name: validate::as_str(&body, "name").map(str::to_string),
        machine_id: validate::as_str(&body, "machineId").map(str::to_string),
        is_active: true,
        access_restricted: validate::as_bool(&body, "accessRestricted").unwrap_or(false),
        access_allow: validate::as_str(&body, "accessAllow").map(str::to_string),
    })
    .await?;
    let mut data = serialize::api_key_json(&key);
    data["key"] = json!(raw);
    Ok(respond::ok(data))
}

/// POST /api/keys/:id/revoke — vô hiệu hóa key.
pub async fn revoke(_user: Authenticated<User>, Params(id): Params<String>) -> respond::ApiResult {
    let Some(mut key) = ApiKey::query().filter(ApiKey::id.eq(id)).first().await? else {
        return Ok(respond::not_found("Không tìm thấy API key."));
    };
    update!(key { is_active: false }).await?;
    Ok(respond::ok(serialize::api_key_json(&key)))
}

/// DELETE /api/keys/:id
pub async fn destroy(_user: Authenticated<User>, Params(id): Params<String>) -> respond::ApiResult {
    let deleted = db::table("apiKeys").filter(col("id").eq(id)).delete().await?;
    if deleted == 0 {
        return Ok(respond::not_found("Không tìm thấy API key."));
    }
    Ok(respond::message_only("Đã xóa API key."))
}
