use laravel::auth::Authenticated;
use laravel::db::{self, col};
use laravel::model::create;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::{respond, serialize, validate};
use crate::models::{ProviderConnection, ProviderNode, User};
use crate::services::{credentials, oauth, providers as registry};

/// GET /api/providers — list connections (không trả secret) + registry.
pub async fn index(_user: Authenticated<User>) -> respond::ApiResult {
    let connections = ProviderConnection::query()
        .order_by(ProviderConnection::priority)
        .get()
        .await?;
    let nodes = ProviderNode::query().get().await?;
    let list: Vec<Value> = connections.iter().map(serialize::connection_json).collect();
    let node_list: Vec<Value> = nodes.iter().map(serialize::node_json).collect();
    let defs: Vec<Value> = registry::PROVIDERS
        .iter()
        .map(|p| {
            json!({
                "id": p.id,
                "name": p.name,
                "auth": match p.auth {
                    registry::AuthType::ApiKey => "api_key",
                    registry::AuthType::OAuth => "oauth",
                    registry::AuthType::None => "none",
                },
                "baseUrl": p.base_url,
                "models": p.models,
                "defaultModel": p.default_model,
            })
        })
        .collect();
    Ok(respond::ok(
        json!({ "connections": list, "nodes": node_list, "providers": defs }),
    ))
}

/// POST /api/providers — tạo connection. `data` (credentials) được mã
/// hóa trước khi lưu; không bao giờ trả lại `data` đầy đủ.
pub async fn store(_user: Authenticated<User>, request: Request) -> respond::ApiResult {
    let body = validate::body(&request).await;
    let provider = match validate::required_str(&body, "provider") {
        Ok(v) => v,
        Err(e) => return Ok(respond::bad_request(e)),
    };
    if registry::find_provider(&provider).is_none() {
        return Ok(respond::bad_request(format!("Provider không hỗ trợ: {}", provider)));
    }
    let auth_type = validate::as_str(&body, "authType").unwrap_or("api_key").to_string();
    let data = body.get("data").cloned().unwrap_or(json!({}));
    let encrypted = match credentials::encrypt_data(&data) {
        Ok(v) => v,
        Err(_) => return Ok(respond::fail(500, "Không mã hóa được credentials.")),
    };
    let conn: ProviderConnection = create!(ProviderConnection {
        id: uuid::Uuid::new_v4().to_string(),
        provider: provider,
        auth_type: auth_type,
        name: validate::as_str(&body, "name").map(str::to_string),
        email: validate::as_str(&body, "email").map(str::to_string),
        priority: validate::as_i64(&body, "priority").unwrap_or(0),
        is_active: validate::as_bool(&body, "isActive").unwrap_or(true),
        data: encrypted,
        last_used_at: None::<laravel::time::Timestamp>,
        consecutive_use_count: 0,
    })
    .await?;
    Ok(respond::ok(serialize::connection_json(&conn)))
}

/// DELETE /api/providers/:id
pub async fn destroy(_user: Authenticated<User>, Params(id): Params<String>) -> respond::ApiResult {
    let deleted = db::table("providerConnections")
        .filter(col("id").eq(id))
        .delete()
        .await?;
    if deleted == 0 {
        return Ok(respond::not_found("Không tìm thấy connection."));
    }
    Ok(respond::message_only("Đã xóa connection."))
}

/// POST /api/providers/:id/test — kiểm tra connection bằng endpoint nhẹ.
pub async fn test(_user: Authenticated<User>, Params(id): Params<String>) -> respond::ApiResult {
    let Some(conn) = ProviderConnection::query()
        .filter(ProviderConnection::id.eq(id))
        .first()
        .await?
    else {
        return Ok(respond::not_found("Không tìm thấy connection."));
    };
    let creds = credentials::decrypt_data(&conn.data).unwrap_or(json!({}));
    match oauth::test_connection(&conn.provider, &creds).await {
        Ok(true) => Ok(respond::ok(json!({ "ok": true }))),
        Ok(false) => Ok(respond::ok(
            json!({ "ok": false, "message": "Provider từ chối credentials (401/403) hoặc provider chưa hỗ trợ test." }),
        )),
        Err(e) => Ok(respond::fail(502, format!("Lỗi khi test: {}", e))),
    }
}

/// POST /api/providers/validate — kiểm tra hình thức credentials
/// trước khi lưu: provider có hỗ trợ không, thiếu field nào.
/// Không gọi upstream, không lưu gì.
pub async fn validate(_user: Authenticated<User>, request: Request) -> respond::ApiResult {
    let body = validate::body(&request).await;
    let provider = match validate::required_str(&body, "provider") {
        Ok(v) => v,
        Err(e) => return Ok(respond::bad_request(e)),
    };
    let Some(def) = registry::find_provider(&provider) else {
        return Ok(respond::bad_request(format!("Provider không hỗ trợ: {}", provider)));
    };
    let data = body.get("data").cloned().unwrap_or(json!({}));
    let mut errors: Vec<String> = Vec::new();
    let has_key = data
        .get("apiKey")
        .or_else(|| data.get("api_key"))
        .or_else(|| data.get("accessToken"))
        .and_then(|v| v.as_str())
        .map(|s| !s.is_empty())
        .unwrap_or(false);
    match def.auth {
        registry::AuthType::ApiKey => {
            if !has_key {
                errors.push("Thiếu apiKey trong data.".to_string());
            }
        }
        registry::AuthType::OAuth => {
            if !has_key {
                errors.push("Thiếu accessToken trong data (kết nối OAuth hoặc import token trước).".to_string());
            }
        }
        registry::AuthType::None => {}
    }
    if let Some(base_url) = data.get("baseUrl").and_then(|v| v.as_str())
        && !base_url.is_empty()
        && !(base_url.starts_with("http://") || base_url.starts_with("https://"))
    {
        errors.push("baseUrl phải bắt đầu bằng http:// hoặc https://.".to_string());
    }
    if errors.is_empty() {
        Ok(respond::ok(json!({ "ok": true, "provider": provider })))
    } else {
        Ok(respond::ok(
            json!({ "ok": false, "provider": provider, "errors": errors }),
        ))
    }
}

/// POST /api/providers/test-batch — test nhiều connection cùng lúc.
/// `{ids: ["...", ...]}` -> `[{id, ok, message?}]`.
pub async fn test_batch(_user: Authenticated<User>, request: Request) -> respond::ApiResult {
    let body = validate::body(&request).await;
    let ids = body.get("ids").cloned().unwrap_or(json!([]));
    let Some(list) = ids.as_array() else {
        return Ok(respond::bad_request("Trường ids phải là mảng."));
    };
    let mut results: Vec<Value> = Vec::new();
    for id in list {
        let Some(id) = id.as_str() else { continue };
        let Some(conn) = ProviderConnection::query()
            .filter(ProviderConnection::id.eq(id))
            .first()
            .await?
        else {
            results.push(json!({ "id": id, "ok": false, "message": "Không tìm thấy connection." }));
            continue;
        };
        let creds = credentials::decrypt_data(&conn.data).unwrap_or(json!({}));
        match oauth::test_connection(&conn.provider, &creds).await {
            Ok(true) => results.push(json!({ "id": id, "ok": true })),
            Ok(false) => results.push(json!({ "id": id, "ok": false, "message": "Provider từ chối credentials (401/403) hoặc provider chưa hỗ trợ test." })),
            Err(e) => results.push(json!({ "id": id, "ok": false, "message": format!("Lỗi khi test: {}", e) })),
        }
    }
    Ok(respond::ok(json!(results)))
}

/// GET /api/providers/suggested-models?provider=claude — model gợi ý
/// cho provider đó (registry + custom models cùng provider).
pub async fn suggested_models(_user: Authenticated<User>, Query(q): Query<SuggestedQuery>) -> respond::ApiResult {
    let provider = q.provider.clone().unwrap_or_default();
    let Some(def) = registry::find_provider(&provider) else {
        return Ok(respond::bad_request(format!("Provider không hỗ trợ: {}", provider)));
    };
    let mut models: Vec<Value> = def
        .models
        .iter()
        .map(|m| json!({ "id": format!("{}/{}", provider, m), "provider": provider }))
        .collect();
    let rows = crate::models::Kv::query()
        .filter(crate::models::Kv::scope.eq("customModels"))
        .get()
        .await?;
    for row in rows {
        if let Ok(v) = serde_json::from_str::<Value>(&row.value)
            && v.get("provider").and_then(|x| x.as_str()) == Some(provider.as_str())
            && let Some(m) = v.get("model").and_then(|x| x.as_str())
        {
            models.push(json!({ "id": format!("{}/{}", provider, m), "provider": provider, "custom": true }));
        }
    }
    Ok(respond::ok(json!(models)))
}

#[laravel::query]
pub struct SuggestedQuery {
    provider: Option<String>,
}

/// GET /api/provider-nodes — list custom nodes.
pub async fn nodes_index(_user: Authenticated<User>) -> respond::ApiResult {
    let nodes = ProviderNode::query().get().await?;
    let list: Vec<Value> = nodes.iter().map(serialize::node_json).collect();
    Ok(respond::ok(json!(list)))
}

/// POST /api/provider-nodes — tạo custom OpenAI/Anthropic node.
pub async fn nodes_store(_user: Authenticated<User>, request: Request) -> respond::ApiResult {
    let body = validate::body(&request).await;
    let data = body.get("data").cloned().unwrap_or(json!({}));
    let encrypted = match credentials::encrypt_data(&data) {
        Ok(v) => v,
        Err(_) => return Ok(respond::fail(500, "Không mã hóa được credentials.")),
    };
    let node: ProviderNode = create!(ProviderNode {
        id: uuid::Uuid::new_v4().to_string(),
        node_type: validate::as_str(&body, "type").map(str::to_string),
        name: validate::as_str(&body, "name").map(str::to_string),
        data: encrypted,
    })
    .await?;
    Ok(respond::ok(serialize::node_json(&node)))
}
