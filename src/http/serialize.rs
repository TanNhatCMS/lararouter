use serde_json::{Value, json};

use crate::models::{ApiKey, Combo, ProviderConnection, ProviderNode, ProxyPool, User};

pub fn user_json(user: &User) -> Value {
    json!({
        "id": user.id,
        "name": user.name,
        "email": user.email,
        "is_admin": user.is_admin,
        "created_at": user.created_at,
        "updated_at": user.updated_at,
    })
}

fn decrypt_or_empty(data: &str) -> Value {
    crate::services::credentials::decrypt_data(data).unwrap_or(json!({}))
}

/// Connection: không bao giờ trả `data` đầy đủ — chỉ trả cờ có
/// credentials + loại auth, giống dashboard gốc che secret.
pub fn connection_json(conn: &ProviderConnection) -> Value {
    let data = decrypt_or_empty(&conn.data);
    let has_key = data.get("apiKey").or_else(|| data.get("api_key")).is_some() || data.get("accessToken").is_some();
    json!({
        "id": conn.id,
        "provider": conn.provider,
        "authType": conn.auth_type,
        "name": conn.name,
        "email": conn.email,
        "priority": conn.priority,
        "isActive": conn.is_active,
        "hasCredentials": has_key,
        "lastUsedAt": conn.last_used_at,
        "consecutiveUseCount": conn.consecutive_use_count,
        "createdAt": conn.created_at,
        "updatedAt": conn.updated_at,
    })
}

pub fn node_json(node: &ProviderNode) -> Value {
    json!({
        "id": node.id,
        "type": node.node_type,
        "name": node.name,
        "hasCredentials": !decrypt_or_empty(&node.data).as_object().map(|o| o.is_empty()).unwrap_or(true),
        "createdAt": node.created_at,
        "updatedAt": node.updated_at,
    })
}

pub fn proxy_pool_json(pool: &ProxyPool) -> Value {
    json!({
        "id": pool.id,
        "isActive": pool.is_active,
        "testStatus": pool.test_status,
        "createdAt": pool.created_at,
        "updatedAt": pool.updated_at,
    })
}

pub fn api_key_json(key: &ApiKey) -> Value {
    json!({
        "id": key.id,
        "name": key.name,
        "machineId": key.machine_id,
        "isActive": key.is_active,
        "accessRestricted": key.access_restricted,
        "accessAllow": key.access_allow,
        "createdAt": key.created_at,
    })
}

pub fn combo_json(combo: &Combo) -> Value {
    let models: Value = serde_json::from_str(&combo.models).unwrap_or(json!([]));
    json!({
        "id": combo.id,
        "name": combo.name,
        "kind": combo.kind,
        "models": models,
        "createdAt": combo.created_at,
        "updatedAt": combo.updated_at,
    })
}
