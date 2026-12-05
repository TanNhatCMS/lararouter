use std::time::{SystemTime, UNIX_EPOCH};

use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use laravel::db::{self, col, values};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::config::JwtConfig;
use crate::http::serialize;
use crate::models::{JwtBlacklist, RefreshToken, User};

/// `iss` cố định.
pub const ISSUER: &str = "lararouter";

/// Độ dài secret tối thiểu: 32 byte (256-bit, chuẩn HS256).
pub const MIN_SECRET_LEN: usize = 32;

/// Loại token (claim `typ`): `"access"` | `"refresh"`.
pub const TOKEN_TYPE_ACCESS: &str = "access";
pub const TOKEN_TYPE_REFRESH: &str = "refresh";

/// Claims JWT — 6 claim bắt buộc (`iss, iat, exp, nbf, sub, jti`)
/// + 2 claim vòng 2-token (`typ`, `sid`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JwtClaims {
    pub iss: String,
    pub sub: String,
    pub iat: u64,
    pub exp: u64,
    pub nbf: u64,
    pub jti: String,
    pub typ: String,
    pub sid: String,
}

pub fn now_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn validation(validate_exp: bool, validate_nbf: bool) -> Validation {
    let mut validation = Validation::new(Algorithm::HS256);
    validation.leeway = 0;
    validation.validate_exp = validate_exp;
    validation.validate_nbf = validate_nbf;
    validation.set_issuer(&[ISSUER]);
    validation.set_required_spec_claims(&["iss", "iat", "exp", "nbf", "sub", "jti"]);
    validation
}

fn encoding_key(config: &JwtConfig) -> laravel::Result<EncodingKey> {
    check_secret_len(config)?;
    EncodingKey::from_secret(config.secret.as_bytes()).map_err(|_| laravel::Error::msg("Không tạo được mã token."))
}

fn decoding_key(config: &JwtConfig) -> laravel::Result<DecodingKey> {
    check_secret_len(config)?;
    DecodingKey::from_secret(config.secret.as_bytes()).map_err(|_| laravel::Error::msg("Không tạo được mã token."))
}

fn check_secret_len(config: &JwtConfig) -> laravel::Result<()> {
    if config.secret.len() < MIN_SECRET_LEN {
        return Err(laravel::Error::msg("JWT_SECRET phải có ít nhất 32 ký tự."));
    }
    Ok(())
}

pub fn issue_token(config: &JwtConfig, user: &User, typ: &str, sid: &str, exp_epoch: u64) -> laravel::Result<String> {
    let now = now_epoch();
    let claims = JwtClaims {
        iss: ISSUER.to_string(),
        sub: user.id.to_string(),
        iat: now,
        exp: exp_epoch,
        nbf: now,
        jti: uuid::Uuid::new_v4().to_string(),
        typ: typ.to_string(),
        sid: sid.to_string(),
    };
    let key = encoding_key(config)?;
    encode(&Header::new(Algorithm::HS256), &claims, &key).map_err(|_| laravel::Error::msg("Không tạo được mã token."))
}

/// Cấp cặp token cho login/register. Caller phải lưu refresh row ngay sau
/// khi cấp (xem `store_refresh_token`).
pub fn issue_pair(config: &JwtConfig, user: &User) -> laravel::Result<(String, String, String)> {
    let now = now_epoch();
    let sid = uuid::Uuid::new_v4().to_string();
    let access = issue_token(config, user, TOKEN_TYPE_ACCESS, &sid, now + config.ttl.as_secs())?;
    let refresh = issue_token(
        config,
        user,
        TOKEN_TYPE_REFRESH,
        &sid,
        now + config.refresh_ttl.as_secs(),
    )?;
    Ok((access, refresh, sid))
}

/// Cấp cặp mới khi refresh: access mới, refresh mới GIỮ NGUYÊN mốc tuyệt
/// đối `refresh_expires_at` (login + 14 ngày, không trượt), cùng `sid`.
pub fn issue_rotated_pair(
    config: &JwtConfig,
    user: &User,
    sid: &str,
    refresh_expires_at: u64,
) -> laravel::Result<(String, String)> {
    let now = now_epoch();
    let access = issue_token(config, user, TOKEN_TYPE_ACCESS, sid, now + config.ttl.as_secs())?;
    let refresh = issue_token(config, user, TOKEN_TYPE_REFRESH, sid, refresh_expires_at)?;
    Ok((access, refresh))
}

/// Decode + verify token. `validate_exp = false` chỉ dùng cho refresh và
/// logout; mọi nơi khác để `true`. Trả `None` khi chữ ký sai / thiếu
/// claim / sai `iss` / hết hạn (nếu validate).
pub fn decode_token(config: &JwtConfig, token: &str, validate_exp: bool) -> Option<JwtClaims> {
    let key = decoding_key(config).ok()?;
    let validation = validation(validate_exp, validate_exp);
    decode::<JwtClaims>(token, &key, &validation)
        .ok()
        .map(|data| data.claims)
}

pub fn subject_user_id(claims: &JwtClaims) -> Option<i64> {
    claims.sub.parse().ok()
}

/// SHA-256 hex (64 ký tự) của một chuỗi.
pub fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())
}

pub async fn is_blacklisted(jti: &str) -> laravel::Result<bool> {
    Ok(JwtBlacklist::query().filter(JwtBlacklist::jti.eq(jti)).count().await? > 0)
}

/// Thu hồi một `jti` access token (logout). Idempotent.
pub async fn blacklist_jti(jti: &str, user_id: i64, expires_at_epoch: u64) -> laravel::Result<()> {
    let now_epoch = now_epoch();
    let now_ts =
        Timestamp::from_second(now_epoch as i64).map_err(|_| laravel::Error::msg("Không tạo được mã token."))?;
    db::table("jwt_blacklist")
        .filter(col("expires_at").lt(now_ts))
        .delete()
        .await?;
    if is_blacklisted(jti).await? {
        return Ok(());
    }
    let expires_at =
        Timestamp::from_second(expires_at_epoch as i64).map_err(|_| laravel::Error::msg("Không tạo được mã token."))?;
    let now: Timestamp = laravel::now().into();
    db::table("jwt_blacklist")
        .insert(values! {
            jti: jti.to_string(),
            user_id: user_id,
            expires_at: expires_at,
            created_at: now,
            updated_at: now,
        })
        .await?;
    Ok(())
}

/// Lưu row refresh token vừa cấp (`jti_hash` = SHA-256 hex của `jti`).
pub async fn store_refresh_token(
    jti_hash: &str,
    user_id: i64,
    sid: &str,
    expires_at_epoch: u64,
) -> laravel::Result<()> {
    let now_epoch = now_epoch();
    let now_ts =
        Timestamp::from_second(now_epoch as i64).map_err(|_| laravel::Error::msg("Không tạo được mã token."))?;
    db::table("refresh_tokens")
        .filter(col("expires_at").lt(now_ts))
        .delete()
        .await?;
    let expires_at =
        Timestamp::from_second(expires_at_epoch as i64).map_err(|_| laravel::Error::msg("Không tạo được mã token."))?;
    let now: Timestamp = laravel::now().into();
    db::table("refresh_tokens")
        .insert(values! {
            jti_hash: jti_hash.to_string(),
            user_id: user_id,
            sid: sid.to_string(),
            expires_at: expires_at,
            revoked_at: None::<Timestamp>,
            created_at: now,
            updated_at: now,
        })
        .await?;
    Ok(())
}

pub async fn find_refresh_token_by_jti_hash(jti_hash: &str) -> laravel::Result<Option<RefreshToken>> {
    RefreshToken::query()
        .filter(RefreshToken::jti_hash.eq(jti_hash))
        .first()
        .await
}

pub async fn revoke_refresh_token(jti_hash: &str) -> laravel::Result<()> {
    let now: Timestamp = laravel::now().into();
    db::table("refresh_tokens")
        .filter(col("jti_hash").eq(jti_hash))
        .update(values! { revoked_at: now })
        .await?;
    Ok(())
}

/// Thu hồi TOÀN BỘ refresh token của một phiên (`sid`) của một user.
pub async fn revoke_refresh_family(sid: &str, user_id: i64) -> laravel::Result<()> {
    let now: Timestamp = laravel::now().into();
    db::table("refresh_tokens")
        .filter(col("sid").eq(sid) & col("user_id").eq(user_id))
        .update(values! { revoked_at: now })
        .await?;
    Ok(())
}

pub async fn revoke_all_user_refresh_tokens(user_id: i64) -> laravel::Result<()> {
    let now: Timestamp = laravel::now().into();
    db::table("refresh_tokens")
        .filter(col("user_id").eq(user_id))
        .update(values! { revoked_at: now })
        .await?;
    Ok(())
}

/// Envelope cấp cặp token: login 200 / register 201 / refresh 200.
pub fn respond_with_token_pair(
    user: &User,
    access: String,
    refresh: String,
    config: &JwtConfig,
    status: u16,
) -> Response {
    Json(json!({
        "success": true,
        "access_token": access,
        "refresh_token": refresh,
        "token_type": "bearer",
        "expires_in": config.ttl.as_secs(),
        "data": { "user": serialize::user_json(user) },
    }))
    .with_status(status)
}
