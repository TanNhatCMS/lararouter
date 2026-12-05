use laravel::auth::Authenticated;
use laravel::model::{create, update};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::{respond, validate};
use crate::models::{ProviderConnection, User};
use crate::services::{credentials, oauth};

#[laravel::query]
pub struct AuthorizeQuery {
    redirect_uri: Option<String>,
    state: Option<String>,
    code_challenge: Option<String>,
}

/// GET /api/oauth/:provider/authorize?redirect_uri=... — trả authorize URL
/// (PKCE). Client ID lấy từ env `OAUTH_<PROVIDER>_CLIENT_ID`.
/// `state` + `code_verifier` do FE sinh, FE giữ verifier để exchange.
pub async fn authorize(
    _user: Authenticated<User>,
    Params(provider): Params<String>,
    Query(q): Query<AuthorizeQuery>,
) -> respond::ApiResult {
    let redirect_uri = q.redirect_uri.unwrap_or_default();
    let state = q.state.unwrap_or_default();
    let challenge = q.code_challenge.unwrap_or_default();
    if redirect_uri.is_empty() || state.is_empty() || challenge.is_empty() {
        return Ok(respond::bad_request("Thiếu redirect_uri, state hoặc code_challenge."));
    }
    let env_key = format!("OAUTH_{}_CLIENT_ID", provider.to_uppercase());
    let client_id = std::env::var(&env_key).unwrap_or_default();
    if client_id.is_empty() {
        return Ok(respond::bad_request(format!(
            "Chưa cấu hình {} (cần cho OAuth {}).",
            env_key, provider
        )));
    }
    match oauth::authorize_url(&provider, &client_id, &redirect_uri, &state, &challenge) {
        Some(url) => Ok(respond::ok(json!({ "url": url }))),
        None => Ok(respond::bad_request(format!(
            "Provider {} không hỗ trợ OAuth.",
            provider
        ))),
    }
}

/// POST /api/oauth/:provider/exchange — đổi code lấy token, lưu connection.
/// Body: `code`, `redirect_uri`, `code_verifier`, `name?`.
pub async fn exchange(
    _user: Authenticated<User>,
    Params(provider): Params<String>,
    request: Request,
) -> respond::ApiResult {
    let body = validate::body(&request).await;
    let code = match validate::required_str(&body, "code") {
        Ok(v) => v,
        Err(e) => return Ok(respond::bad_request(e)),
    };
    let redirect_uri = match validate::required_str(&body, "redirect_uri") {
        Ok(v) => v,
        Err(e) => return Ok(respond::bad_request(e)),
    };
    let verifier = match validate::required_str(&body, "code_verifier") {
        Ok(v) => v,
        Err(e) => return Ok(respond::bad_request(e)),
    };
    let env_prefix = provider.to_uppercase();
    let client_id = std::env::var(format!("OAUTH_{}_CLIENT_ID", env_prefix)).unwrap_or_default();
    let client_secret = std::env::var(format!("OAUTH_{}_CLIENT_SECRET", env_prefix)).unwrap_or_default();
    if client_id.is_empty() {
        return Ok(respond::bad_request(format!(
            "Chưa cấu hình OAUTH_{}_CLIENT_ID.",
            env_prefix
        )));
    }
    let raw = match oauth::exchange_code(&provider, &client_id, &client_secret, &code, &redirect_uri, &verifier).await {
        Ok(v) => v,
        Err(e) => return Ok(respond::fail(502, e.to_string())),
    };
    let normalized = oauth::normalize_credentials(&provider, &raw);
    let encrypted = match credentials::encrypt_data(&normalized) {
        Ok(v) => v,
        Err(_) => return Ok(respond::fail(500, "Không mã hóa được credentials.")),
    };
    let conn: ProviderConnection = create!(ProviderConnection {
        id: uuid::Uuid::new_v4().to_string(),
        provider: provider,
        auth_type: "oauth".to_string(),
        name: validate::as_str(&body, "name").map(str::to_string),
        email: normalized.get("email").and_then(|v| v.as_str()).map(str::to_string),
        priority: 0,
        is_active: true,
        data: encrypted,
        last_used_at: None::<laravel::time::Timestamp>,
        consecutive_use_count: 0,
    })
    .await?;
    Ok(respond::ok(crate::http::serialize::connection_json(&conn)))
}

/// POST /api/oauth/kiro/import — Kiro không có device flow trong MVP:
/// user paste token lấy từ `kiro-cli` (accessKeyId/secretAccessKey/
/// sessionToken) vào đây, server mã hóa rồi lưu connection.
pub async fn kiro_import(_user: Authenticated<User>, request: Request) -> respond::ApiResult {
    let body = validate::body(&request).await;
    let data = body.get("data").cloned().unwrap_or_else(|| body.clone());
    for key in ["accessKeyId", "secretAccessKey"] {
        if data.get(key).and_then(|v| v.as_str()).unwrap_or("").is_empty() {
            return Ok(respond::bad_request(format!(
                "Thiếu {}. Lấy token từ kiro-cli rồi paste vào.",
                key
            )));
        }
    }
    let normalized = oauth::normalize_credentials("kiro", &data);
    let encrypted = match credentials::encrypt_data(&normalized) {
        Ok(v) => v,
        Err(_) => return Ok(respond::fail(500, "Không mã hóa được credentials.")),
    };
    let conn: ProviderConnection = create!(ProviderConnection {
        id: uuid::Uuid::new_v4().to_string(),
        provider: "kiro".to_string(),
        auth_type: "oauth".to_string(),
        name: validate::as_str(&body, "name").map(str::to_string),
        email: None::<String>,
        priority: 0,
        is_active: true,
        data: encrypted,
        last_used_at: None::<laravel::time::Timestamp>,
        consecutive_use_count: 0,
    })
    .await?;
    Ok(respond::ok(crate::http::serialize::connection_json(&conn)))
}

/// POST /api/oauth/:provider/refresh/:id — refresh access token của 1 connection.
pub async fn refresh_connection(
    _user: Authenticated<User>,
    Params((provider, id)): Params<(String, String)>,
) -> respond::ApiResult {
    let Some(conn) = ProviderConnection::query()
        .filter(ProviderConnection::id.eq(id))
        .first()
        .await?
    else {
        return Ok(respond::not_found("Không tìm thấy connection."));
    };
    let creds = credentials::decrypt_data(&conn.data).unwrap_or(json!({}));
    let Some(refresh_token) = creds.get("refresh_token").and_then(|v| v.as_str()).map(str::to_string) else {
        return Ok(respond::bad_request("Connection này không có refresh token."));
    };
    let env_prefix = provider.to_uppercase();
    let client_id = std::env::var(format!("OAUTH_{}_CLIENT_ID", env_prefix)).unwrap_or_default();
    let client_secret = std::env::var(format!("OAUTH_{}_CLIENT_SECRET", env_prefix)).unwrap_or_default();
    let mut raw = match oauth::refresh_access_token(&provider, &client_id, &client_secret, &refresh_token).await {
        Ok(v) => v,
        Err(e) => return Ok(respond::fail(502, e.to_string())),
    };
    // Response refresh thường không trả refresh token mới: giữ lại cái cũ.
    if raw.get("refresh_token").is_none() {
        raw["refresh_token"] = Value::String(refresh_token);
    }
    let normalized = oauth::normalize_credentials(&provider, &raw);
    let encrypted = match credentials::encrypt_data(&normalized) {
        Ok(v) => v,
        Err(_) => return Ok(respond::fail(500, "Không mã hóa được credentials.")),
    };
    let now: laravel::time::Timestamp = laravel::now().into();
    let mut conn = conn;
    update!(conn {
        data: encrypted,
        updated_at: now
    })
    .await?;
    Ok(respond::ok(crate::http::serialize::connection_json(&conn)))
}
