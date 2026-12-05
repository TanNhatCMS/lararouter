use laravel::http::client;
use serde_json::{Value, json};

/// OAuth từng provider MVP. Mỗi provider có flow riêng — không ép chung:
/// - Claude: OAuth 2.0 + PKCE (`console.anthropic.com`).
/// - Codex: OAuth 2.0 + PKCE (`auth.openai.com`).
/// - Antigravity: Google OAuth 2.0.
/// - Kiro: AWS SSO — MVP không làm device flow; user paste token từ
///   `kiro-cli` qua endpoint import (xem `handlers::oauth`).
/// - GLM / MiniMax / DeepSeek / Groq: API key, không OAuth.
/// - Ollama: local, không auth.
///
/// Client ID/secret của các OAuth app lấy từ env
/// (`OAUTH_<PROVIDER>_CLIENT_ID` ...) — không hardcode, không commit.
pub struct OAuthEndpoints {
    pub authorize_url: &'static str,
    pub token_url: &'static str,
    pub scopes: &'static str,
}

pub fn endpoints(provider: &str) -> Option<OAuthEndpoints> {
    match provider {
        "claude" => Some(OAuthEndpoints {
            authorize_url: "https://console.anthropic.com/oauth/authorize",
            token_url: "https://console.anthropic.com/v1/oauth/token",
            scopes: "org:create_api_key user:profile user:inference",
        }),
        "codex" => Some(OAuthEndpoints {
            authorize_url: "https://auth.openai.com/oauth/authorize",
            token_url: "https://auth.openai.com/oauth/token",
            scopes: "openid profile email offline_access",
        }),
        "antigravity" => Some(OAuthEndpoints {
            authorize_url: "https://accounts.google.com/o/oauth2/v2/auth",
            token_url: "https://oauth2.googleapis.com/token",
            scopes: "openid email profile https://www.googleapis.com/auth/cloud-platform",
        }),
        _ => None,
    }
}

/// URL authorize cho flow PKCE. `redirect_uri` phải khớp callback đã
/// đăng ký ở provider. `state` chống CSRF, `challenge` là S256 của verifier.
pub fn authorize_url(
    provider: &str,
    client_id: &str,
    redirect_uri: &str,
    state: &str,
    challenge: &str,
) -> Option<String> {
    let ep = endpoints(provider)?;
    let query = url_encode(&[
        ("client_id", client_id),
        ("redirect_uri", redirect_uri),
        ("response_type", "code"),
        ("scope", ep.scopes),
        ("state", state),
        ("code_challenge", challenge),
        ("code_challenge_method", "S256"),
    ]);
    Some(format!("{}?{}", ep.authorize_url, query))
}

fn url_encode(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", k, percent_encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Đổi authorization code lấy token (PKCE). Trả JSON credentials thô
/// của provider — caller mã hóa rồi mới lưu DB.
pub async fn exchange_code(
    provider: &str,
    client_id: &str,
    client_secret: &str,
    code: &str,
    redirect_uri: &str,
    verifier: &str,
) -> laravel::Result<Value> {
    let ep = endpoints(provider).ok_or_else(|| laravel::Error::msg("Provider không hỗ trợ OAuth"))?;
    let resp = client::post(ep.token_url)
        .form([
            ("grant_type", "authorization_code"),
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("code_verifier", verifier),
        ])
        .await?;
    let status = resp.status().as_u16();
    let body: Value = resp.json()?;
    if !(200..300).contains(&status) {
        return Err(laravel::Error::msg(format!(
            "OAuth exchange thất bại ({}): {}",
            status,
            body.get("error_description")
                .or_else(|| body.get("error"))
                .map(|v| v.to_string())
                .unwrap_or_default()
        )));
    }
    Ok(body)
}

/// Refresh access token bằng refresh token (grant `refresh_token`).
/// Trả JSON mới — caller merge `refresh_token` cũ nếu response không
/// trả refresh token mới, rồi mã hóa + lưu.
pub async fn refresh_access_token(
    provider: &str,
    client_id: &str,
    client_secret: &str,
    refresh_token: &str,
) -> laravel::Result<Value> {
    let ep = endpoints(provider).ok_or_else(|| laravel::Error::msg("Provider không hỗ trợ OAuth"))?;
    let resp = client::post(ep.token_url)
        .form([
            ("grant_type", "refresh_token"),
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("refresh_token", refresh_token),
        ])
        .await?;
    let status = resp.status().as_u16();
    let body: Value = resp.json()?;
    if !(200..300).contains(&status) {
        return Err(laravel::Error::msg(format!("OAuth refresh thất bại ({})", status)));
    }
    Ok(body)
}

/// PKCE code challenge S256 (base64url, không padding) từ verifier.
pub fn pkce_challenge(verifier: &str) -> String {
    use base64::Engine;
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(verifier.as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(hash)
}

/// Kiểm tra connection còn dùng được không bằng cách gọi endpoint nhẹ
/// của provider (models list / messages count). Trả `Ok(true)` khi
/// 2xx, `Ok(false)` khi 401/403, `Err` khi lỗi khác.
pub async fn test_connection(provider: &str, credentials: &Value) -> laravel::Result<bool> {
    let api_key = credentials
        .get("apiKey")
        .or_else(|| credentials.get("api_key"))
        .or_else(|| credentials.get("accessToken"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let (url, header_name) = match provider {
        "claude" => ("https://api.anthropic.com/v1/models", "x-api-key"),
        "glm" => ("https://api.z.ai/api/coding/paas/v4/models", "authorization"),
        "deepseek" => ("https://api.deepseek.com/models", "authorization"),
        "groq" => ("https://api.groq.com/openai/v1/models", "authorization"),
        "minimax" => ("https://api.minimax.io/v1/models", "authorization"),
        "ollama" => ("http://localhost:11434/api/tags", ""),
        _ => return Ok(false),
    };
    let mut req = client::get(url);
    if provider == "claude" {
        req = req.header(header_name, api_key);
        req = req.header("anthropic-version", "2023-06-01");
    } else if !header_name.is_empty() {
        req = req.header(header_name, format!("Bearer {}", api_key).as_str());
    }
    let resp = req.await?;
    let status = resp.status().as_u16();
    Ok((200..300).contains(&status))
}

/// Lấy 1 field string từ credentials (dùng chung cho OAuth + API key).
pub fn field(credentials: &Value, keys: &[&str]) -> Option<String> {
    super::credentials::credential_field(credentials, keys)
}

/// Ép JSON credentials về dạng chuẩn lưu DB.
pub fn normalize_credentials(provider: &str, raw: &Value) -> Value {
    let mut out = json!({ "provider": provider });
    for (k, v) in raw.as_object().map(|o| o.iter()).into_iter().flatten() {
        out[k] = v.clone();
    }
    out
}
