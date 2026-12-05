use laravel::auth::RequestGuard;
use laravel::config::Section;
use laravel::container::singleton;
use laravel::prelude::*;

use crate::config::JwtConfig;
use crate::models::{ApiKey, User};
use crate::services::jwt;

/// Lý do xác thực thất bại ở guard.
#[derive(Debug, thiserror::Error)]
pub enum AuthFailure {
    #[error("missing credentials")]
    Missing,
    #[error("invalid credentials")]
    Invalid,
    #[error("token expired")]
    Expired,
}

impl AuthFailure {
    pub fn message(&self) -> String {
        match self {
            AuthFailure::Missing | AuthFailure::Invalid => "Thông tin đăng nhập không đúng.".to_string(),
            AuthFailure::Expired => "Phiên đăng nhập đã hết hạn.".to_string(),
        }
    }
}

/// Dual auth session OR Bearer cho `/api/*` quản lý.
/// 1. Có `Authorization: Bearer <token>` -> CHỈ đi đường JWT: verify chữ
///    ký + `iss` + đủ claim + leeway 0 + `jti` không blacklist + user còn
///    tồn tại. Lỗi xác thực -> 401, KHÔNG fallback session.
/// 2. Không có Bearer -> fallback session.
/// 3. Chỉ chấp nhận access token (`typ == "access"`).
pub struct JwtAuth {
    config: JwtConfig,
}

#[singleton]
async fn jwt_auth(config: Section<JwtConfig>) -> laravel::Result<JwtAuth> {
    if config.secret.len() < jwt::MIN_SECRET_LEN {
        return Err(laravel::Error::msg("JWT_SECRET phải có ít nhất 32 ký tự."));
    }
    Ok(JwtAuth {
        config: (*config).clone(),
    })
}

impl RequestGuard for JwtAuth {
    type User = User;

    async fn user(&self, request: &Request) -> laravel::Result<Option<User>> {
        let Some(token) = request.bearer_token() else {
            return match request.user::<User>().await? {
                Some(user) => Ok(Some(user)),
                None => Err(laravel::Error::new(401, AuthFailure::Missing)),
            };
        };

        let Some(claims) = jwt::decode_token(&self.config, token, false) else {
            return Err(laravel::Error::new(401, AuthFailure::Invalid));
        };
        if claims.exp <= jwt::now_epoch() {
            return Err(laravel::Error::new(401, AuthFailure::Expired));
        }
        if claims.typ != jwt::TOKEN_TYPE_ACCESS {
            return Err(laravel::Error::new(401, AuthFailure::Invalid));
        }
        if jwt::is_blacklisted(&claims.jti).await? {
            return Err(laravel::Error::new(401, AuthFailure::Invalid));
        }
        let Some(user_id) = jwt::subject_user_id(&claims) else {
            return Err(laravel::Error::new(401, AuthFailure::Invalid));
        };
        let user = User::find(user_id).await?;
        match user {
            Some(user) => Ok(Some(user)),
            None => Err(laravel::Error::new(401, AuthFailure::Invalid)),
        }
    }
}

/// Định danh caller của `/v1` — dùng để ghi usage (không phải user).
pub struct V1Identity {
    pub user_id: Option<i64>,
    /// Nhãn ghi usage: `jwt:<user_id>` hoặc `key:<id>`.
    pub label: String,
}

/// Xác thực `/v1` trong handler (không dùng RequestGuard vì `/v1` chấp
/// nhận 2 loại credential):
/// 1. Bearer là JWT access token (JWT 2-token, theo Q4 user chốt) -> user
///    từ `sub`, phải còn hiệu lực và không blacklist.
/// 2. Bearer/`X-API-Key` là API key (`lr_...`, lưu SHA-256) còn active.
///
/// Token nào cũng sai -> `AuthFailure`.
pub async fn authenticate_v1(request: &Request, config: &JwtConfig) -> Result<V1Identity, AuthFailure> {
    let token = request
        .bearer_token()
        .or_else(|| request.headers().get("x-api-key").and_then(|v| v.to_str().ok()))
        .ok_or(AuthFailure::Missing)?;
    // Thử JWT access trước.
    if let Some(claims) = jwt::decode_token(config, token, true)
        && claims.typ == jwt::TOKEN_TYPE_ACCESS
    {
        if jwt::is_blacklisted(&claims.jti).await.unwrap_or(true) {
            return Err(AuthFailure::Invalid);
        }
        let Some(user_id) = jwt::subject_user_id(&claims) else {
            return Err(AuthFailure::Invalid);
        };
        return Ok(V1Identity {
            user_id: Some(user_id),
            label: format!("jwt:{}", user_id),
        });
    }
    // Thử API key (SHA-256 của key trình bày).
    let hash = jwt::sha256_hex(token);
    let key = ApiKey::query()
        .filter(ApiKey::key.eq(hash))
        .first()
        .await
        .map_err(|_| AuthFailure::Invalid)?;
    match key {
        Some(k) if k.is_active => Ok(V1Identity {
            user_id: None,
            label: format!("key:{}", k.id),
        }),
        _ => Err(AuthFailure::Invalid),
    }
}
