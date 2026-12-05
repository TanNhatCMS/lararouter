use laravel::auth::Authenticated;
use laravel::db::{self, col, values};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::{respond, validate};
use crate::models::{Kv, User};
use crate::services::providers::{PROVIDERS, find_provider};

/// KV theo scope — alias/custom/disabled/pricing đều lưu trong bảng
/// `kv` (scope, key) như schema gốc (xem ke-hoach §4).
async fn scope_map(scope: &str) -> laravel::Result<serde_json::Map<String, Value>> {
    let rows = Kv::query().filter(Kv::scope.eq(scope)).get().await?;
    let mut out = serde_json::Map::new();
    for row in rows {
        out.insert(
            row.key.clone(),
            serde_json::from_str(&row.value).unwrap_or(json!(row.value.clone())),
        );
    }
    Ok(out)
}

async fn upsert_kv(scope: &str, key: &str, value: Value) -> laravel::Result<()> {
    let now: laravel::time::Timestamp = laravel::now().into();
    let existing = Kv::query()
        .filter(Kv::scope.eq(scope))
        .filter(Kv::key.eq(key))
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
                .insert(values! { scope: scope.to_string(), key: key.to_string(), value: value.to_string(), created_at: now, updated_at: now })
                .await?;
        }
    }
    Ok(())
}

async fn delete_kv(scope: &str, key: &str) -> laravel::Result<u64> {
    db::table("kv")
        .filter(col("scope").eq(scope))
        .filter(col("key").eq(key))
        .delete()
        .await
}

/// GET /api/models/aliases — map alias -> `provider/model`.
pub async fn aliases(_user: Authenticated<User>) -> respond::ApiResult {
    Ok(respond::ok(json!(scope_map("modelAliases").await?)))
}

/// PUT /api/models/aliases — `{alias, target}`.
pub async fn aliases_upsert(_user: Authenticated<User>, request: Request) -> respond::ApiResult {
    let body = validate::body(&request).await;
    let alias = match validate::required_str(&body, "alias") {
        Ok(v) => v,
        Err(e) => return Ok(respond::bad_request(e)),
    };
    let target = match validate::required_str(&body, "target") {
        Ok(v) => v,
        Err(e) => return Ok(respond::bad_request(e)),
    };
    upsert_kv("modelAliases", &alias, json!(target)).await?;
    Ok(respond::ok(json!({ "alias": alias, "target": target })))
}

/// DELETE /api/models/aliases/{key}
pub async fn aliases_delete(_user: Authenticated<User>, Params(key): Params<String>) -> respond::ApiResult {
    if delete_kv("modelAliases", &key).await? == 0 {
        return Ok(respond::not_found("Không tìm thấy alias."));
    }
    Ok(respond::message_only("Đã xóa alias."))
}

/// GET /api/models/custom — map id -> `{provider, model, ...}`.
pub async fn custom(_user: Authenticated<User>) -> respond::ApiResult {
    Ok(respond::ok(json!(scope_map("customModels").await?)))
}

/// POST /api/models/custom — `{id, provider, model}` (+ field phụ tùy ý).
pub async fn custom_store(_user: Authenticated<User>, request: Request) -> respond::ApiResult {
    let body = validate::body(&request).await;
    let id = match validate::required_str(&body, "id") {
        Ok(v) => v,
        Err(e) => return Ok(respond::bad_request(e)),
    };
    let provider = match validate::required_str(&body, "provider") {
        Ok(v) => v,
        Err(e) => return Ok(respond::bad_request(e)),
    };
    if find_provider(&provider).is_none() {
        return Ok(respond::bad_request(format!("Provider không hỗ trợ: {}", provider)));
    }
    let model = match validate::required_str(&body, "model") {
        Ok(v) => v,
        Err(e) => return Ok(respond::bad_request(e)),
    };
    let mut value = json!({ "provider": provider, "model": model });
    if let Some(obj) = body.as_object() {
        for (k, v) in obj {
            if k != "id" {
                value[k] = v.clone();
            }
        }
    }
    upsert_kv("customModels", &id, value.clone()).await?;
    Ok(respond::ok(json!({ "id": id, "model": value })))
}

/// DELETE /api/models/custom/{key}
pub async fn custom_delete(_user: Authenticated<User>, Params(key): Params<String>) -> respond::ApiResult {
    if delete_kv("customModels", &key).await? == 0 {
        return Ok(respond::not_found("Không tìm thấy custom model."));
    }
    Ok(respond::message_only("Đã xóa custom model."))
}

/// GET /api/models/disabled — danh sách id model bị tắt.
pub async fn disabled(_user: Authenticated<User>) -> respond::ApiResult {
    let map = scope_map("disabledModels").await?;
    let list: Vec<Value> = map.keys().map(|k| json!(k)).collect();
    Ok(respond::ok(json!(list)))
}

/// PUT /api/models/disabled — `{models: ["provider/model", ...]}`:
/// thay toàn bộ danh sách disabled.
pub async fn disabled_update(_user: Authenticated<User>, request: Request) -> respond::ApiResult {
    let body = validate::body(&request).await;
    let models = body.get("models").cloned().unwrap_or(json!([]));
    let Some(list) = models.as_array() else {
        return Ok(respond::bad_request("Trường models phải là mảng."));
    };
    db::table("kv")
        .filter(col("scope").eq("disabledModels"))
        .delete()
        .await?;
    for m in list {
        if let Some(s) = m.as_str() {
            upsert_kv("disabledModels", s, json!(true)).await?;
        }
    }
    Ok(respond::ok(json!(list)))
}

/// GET /api/models/availability — từng model registry + custom +
/// combo: có connection active không, có bị disabled không.
pub async fn availability(_user: Authenticated<User>) -> respond::ApiResult {
    let disabled = scope_map("disabledModels").await?;
    let custom = scope_map("customModels").await?;
    let aliases = scope_map("modelAliases").await?;
    let connections = crate::models::ProviderConnection::query()
        .filter(crate::models::ProviderConnection::is_active.eq(true))
        .get()
        .await?;
    let mut has_conn: std::collections::HashSet<String> = std::collections::HashSet::new();
    for c in &connections {
        has_conn.insert(c.provider.clone());
    }
    let mut data: Vec<Value> = Vec::new();
    for p in PROVIDERS {
        for m in p.models {
            let id = format!("{}/{}", p.id, m);
            data.push(json!({
                "id": id,
                "provider": p.id,
                "available": has_conn.contains(p.id) && !disabled.contains_key(&id),
                "disabled": disabled.contains_key(&id),
            }));
        }
    }
    for (id, v) in &custom {
        let provider = v.get("provider").and_then(|x| x.as_str()).unwrap_or("");
        let model_id = v
            .get("model")
            .and_then(|x| x.as_str())
            .map(|m| format!("{}/{}", provider, m))
            .unwrap_or_else(|| id.clone());
        data.push(json!({
            "id": model_id,
            "provider": provider,
            "available": has_conn.contains(provider) && !disabled.contains_key(&model_id),
            "disabled": disabled.contains_key(&model_id),
            "custom": true,
        }));
    }
    for (alias, target) in &aliases {
        data.push(json!({
            "id": alias,
            "provider": "alias",
            "target": target,
            "available": true,
            "disabled": disabled.contains_key(alias),
        }));
    }
    Ok(respond::ok(json!(data)))
}

/// POST /api/models/test — `{model}`: resolve model rồi test
/// connection của provider đó (xem `oauth::test_connection`).
/// Trả `{ok, provider?, message?}`; provider chưa hỗ trợ test thì
/// `ok: false` + message rõ ràng (xem thay-doi.md F12).
pub async fn test(_user: Authenticated<User>, request: Request) -> respond::ApiResult {
    let body = validate::body(&request).await;
    let model = match validate::required_str(&body, "model") {
        Ok(v) => v,
        Err(e) => return Ok(respond::bad_request(e)),
    };
    let targets = crate::services::router::resolve_targets(&model).await?;
    let Some(target) = targets.first() else {
        return Ok(respond::ok(json!({
            "ok": false,
            "message": "Model không hợp lệ hoặc bị tắt: dùng dạng provider/model, alias hoặc custom model.",
        })));
    };
    match crate::services::oauth::test_connection(&target.provider_id, &target.credentials).await {
        Ok(true) => Ok(respond::ok(json!({ "ok": true, "provider": target.provider_id }))),
        Ok(false) => Ok(respond::ok(json!({
            "ok": false,
            "provider": target.provider_id,
            "message": "Provider từ chối credentials (401/403) hoặc provider chưa hỗ trợ test (codex/antigravity/kiro/generic).",
        }))),
        Err(e) => Ok(respond::fail(502, format!("Lỗi khi test: {}", e))),
    }
}
