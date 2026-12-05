use laravel::auth::Authenticated;
use laravel::db::{self, col, values};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::{respond, validate};
use crate::models::{Kv, Settings, User};

/// GET /api/settings — settings (id=1) + kv theo scope.
pub async fn show(_user: Authenticated<User>) -> respond::ApiResult {
    let settings = Settings::query().filter(Settings::id.eq(1)).first().await?;
    let data: Value = settings
        .as_ref()
        .and_then(|s| serde_json::from_str(&s.data).ok())
        .unwrap_or(json!({}));
    let kv_rows = Kv::query().get().await?;
    let mut kv: serde_json::Map<String, Value> = serde_json::Map::new();
    for row in &kv_rows {
        let scope = kv.entry(row.scope.clone()).or_insert(json!({}));
        if let Some(obj) = scope.as_object_mut() {
            let value: Value = serde_json::from_str(&row.value).unwrap_or(json!(row.value.clone()));
            obj.insert(row.key.clone(), value);
        }
    }
    Ok(respond::ok(json!({ "settings": data, "kv": kv })))
}

/// PUT /api/settings — merge JSON vào settings id=1 (không ghi đè toàn bộ).
pub async fn update(_user: Authenticated<User>, request: Request) -> respond::ApiResult {
    let body = validate::body(&request).await;
    let patch = body.get("settings").cloned().unwrap_or_else(|| body.clone());
    let current = Settings::query().filter(Settings::id.eq(1)).first().await?;
    let mut data: Value = current
        .as_ref()
        .and_then(|s| serde_json::from_str(&s.data).ok())
        .unwrap_or(json!({}));
    if let (Some(dst), Some(src)) = (data.as_object_mut(), patch.as_object()) {
        for (k, v) in src {
            dst.insert(k.clone(), v.clone());
        }
    }
    match current {
        Some(_) => {
            db::table("settings")
                .filter(col("id").eq(1))
                .update(values! { data: data.to_string() })
                .await?;
        }
        None => {
            db::table("settings")
                .insert(values! { id: 1i64, data: data.to_string() })
                .await?;
        }
    }
    Ok(respond::ok(json!({ "settings": data })))
}

/// GET /api/settings/require-login — dashboard có bắt đăng nhập không.
/// Mặc định `true` khi chưa set (gốc 9router bắt login dashboard).
pub async fn require_login(_user: Authenticated<User>) -> respond::ApiResult {
    let settings = Settings::query().filter(Settings::id.eq(1)).first().await?;
    let data: Value = settings
        .as_ref()
        .and_then(|s| serde_json::from_str(&s.data).ok())
        .unwrap_or(json!({}));
    let value = data.get("requireLogin").and_then(|v| v.as_bool()).unwrap_or(true);
    Ok(respond::ok(json!({ "requireLogin": value })))
}

/// PUT /api/settings/require-login — `{requireLogin: bool}`.
pub async fn require_login_update(_user: Authenticated<User>, request: Request) -> respond::ApiResult {
    let body = validate::body(&request).await;
    let Some(value) = validate::as_bool(&body, "requireLogin") else {
        return Ok(respond::bad_request("Thiếu trường requireLogin (bool)."));
    };
    let current = Settings::query().filter(Settings::id.eq(1)).first().await?;
    let mut data: Value = current
        .as_ref()
        .and_then(|s| serde_json::from_str(&s.data).ok())
        .unwrap_or(json!({}));
    if let Some(obj) = data.as_object_mut() {
        obj.insert("requireLogin".to_string(), json!(value));
    }
    match current {
        Some(_) => {
            db::table("settings")
                .filter(col("id").eq(1))
                .update(values! { data: data.to_string() })
                .await?;
        }
        None => {
            db::table("settings")
                .insert(values! { id: 1i64, data: data.to_string() })
                .await?;
        }
    }
    Ok(respond::ok(json!({ "requireLogin": value })))
}

/// GET /api/pricing — pricing overrides (scope `pricing` trong kv).
pub async fn pricing(_user: Authenticated<User>) -> respond::ApiResult {
    let rows = Kv::query().filter(Kv::scope.eq("pricing")).get().await?;
    let mut out: serde_json::Map<String, Value> = serde_json::Map::new();
    for row in &rows {
        out.insert(
            row.key.clone(),
            serde_json::from_str(&row.value).unwrap_or(json!(row.value.clone())),
        );
    }
    Ok(respond::ok(json!(out)))
}

/// PUT /api/pricing — upsert 1 entry pricing.
pub async fn pricing_update(_user: Authenticated<User>, request: Request) -> respond::ApiResult {
    let body = validate::body(&request).await;
    let key = match validate::required_str(&body, "key") {
        Ok(v) => v,
        Err(e) => return Ok(respond::bad_request(e)),
    };
    let value = body.get("value").cloned().unwrap_or(json!(null));
    let now: laravel::time::Timestamp = laravel::now().into();
    let existing = Kv::query()
        .filter(Kv::scope.eq("pricing"))
        .filter(Kv::key.eq(key.clone()))
        .first()
        .await?;
    match existing {
        Some(row) => {
            db::table("kv")
                .filter(col("id").eq(row.id))
                .update(values! { value: value.to_string(), updated_at: now })
                .await?;
        }
        None => {
            db::table("kv")
                .insert(values! { scope: "pricing".to_string(), key: key.clone(), value: value.to_string(), created_at: now, updated_at: now })
                .await?;
        }
    }
    Ok(respond::ok(json!({ key: value })))
}
